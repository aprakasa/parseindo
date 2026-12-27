// Tanpa jendela konsol di versi rilis.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod buku;
mod clipboard;
mod gambar;
mod ingatan;
mod mesin;
mod salin;
mod tema;
mod tentang;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use cpui::{
    Align, App, AppControl, Bitmap, Color, CursorIcon, FileDialog, IconName, Options, Scrollbar,
    Shortcut, Sizing, Ui, Waker,
};
use parseindo_ocr::dokumen::{Dokumen, Field, Jenis, gabung_bpkb};
use parseindo_ocr::sumber::{self, Sumber};
use parseindo_ocr::tanpa_panik;

use gambar::Gambar;
use ingatan::{Ingatan, Kunci};
use mesin::Hasil;
use salin::{Baris, sel_excel, tabel_banyak, tabel_banyak_kk, tabel_excel, tabel_kk};
use tema::Tema;

#[derive(Clone)]
struct Isian {
    nama: &'static str,
    nilai: String,
    /// Sebelum diubah pengguna.
    awal: String,
    catatan: Option<&'static str>,
    perlu_dicek: bool,
    /// Ditandai sudah dicek oleh pengguna.
    dicek: bool,
}

impl From<Field> for Isian {
    fn from(f: Field) -> Self {
        Self {
            nama: f.nama,
            perlu_dicek: f.perlu_dicek(),
            catatan: f.catatan,
            dicek: false,
            awal: f.nilai.clone(),
            nilai: f.nilai,
        }
    }
}

impl Isian {
    fn field(&self) -> Field {
        Field {
            nama: self.nama,
            nilai: self.nilai.clone(),
            catatan: self.catatan,
        }
    }

    /// Sudah diurus pengguna, jadi catatan dari hasil bacanya tidak berlaku lagi.
    fn beres(&self) -> bool {
        self.dicek || self.nilai != self.awal
    }
}

fn nama_ragu(isian: &[Isian]) -> impl Iterator<Item = String> {
    let ragu = isian.iter().filter(|f| f.perlu_dicek && !f.beres());
    ragu.map(|f| f.nama.to_owned())
}

/// Satu baris isian yang ditampilkan. Untuk BPKB yang digabung, isinya bisa milik halaman lain.
struct Letak {
    berkas: usize,
    isian: usize,
    catatan: Option<&'static str>,
    perlu_dicek: bool,
}

enum Status {
    Antre,
    Selesai {
        jenis: Jenis,
        isian: Vec<Isian>,
        /// Per anggota keluarga; hanya terisi untuk KK.
        anggota: Vec<Vec<Isian>>,
        teks: String,
        peringatan: Option<&'static str>,
    },
    Gagal(String),
}

/// Yang diminta lewat bilah BPKB.
enum Aksi {
    /// Dengan buku berkas ini.
    Gabungkan(usize),
    Pisahkan,
}

enum Tugas {
    /// PDF yang jumlah halamannya belum diketahui.
    BukaPdf(PathBuf),
    Baca(Sumber),
}

struct Berkas {
    id: usize,
    /// Sama untuk semua halaman dari satu PDF.
    asal: usize,
    /// Kosong bila keterangan filenya tidak bisa dibaca.
    kunci: Option<Kunci>,
    nama: String,
    /// Kosong untuk halaman PDF yang belum diproses.
    gambar: Option<Gambar>,
    /// Pekerjaan yang belum dimulai.
    tugas: Option<Tugas>,
    status: Status,
    /// Sama untuk foto-foto dari satu BPKB.
    buku: Option<usize>,
    /// Pernah dipisahkan pengguna, jadi jangan digabung sendiri lagi.
    dipisah: bool,
}

/// Satu pekerjaan yang diambil dari antrean.
struct Kerja {
    id: usize,
    kunci: Option<Kunci>,
    tugas: Tugas,
}

/// Bagian lebar jendela untuk daftar berkas dan gambar.
const LEBAR_KIRI: f32 = 0.45;

/// Ukuran jendela terkecil. Tingginya masih muat di layar 1366x768 dengan skala 125%.
const UKURAN_MIN: (f32, f32) = (480.0, 520.0);

/// Di bawah lebar ini tombol salin tidak muat di kolom kanan, jadi hasilnya pindah ke bawah gambar.
const LEBAR_DUA_KOLOM: f32 = 860.0;

fn sempit(ui: &Ui<'_>) -> bool {
    ui.window_size().0 < LEBAR_DUA_KOLOM
}

const ZOOM: std::ops::RangeInclusive<f32> = 0.25..=6.0;

impl Berkas {
    fn ambil_tugas(&mut self) -> Option<Kerja> {
        Some(Kerja {
            id: self.id,
            tugas: self.tugas.take()?,
            kunci: self.kunci.clone(),
        })
    }

    fn bpkb(&self) -> Option<&[Isian]> {
        match &self.status {
            Status::Selesai {
                jenis: Jenis::Bpkb,
                isian,
                ..
            } => Some(isian),
            _ => None,
        }
    }

    /// Folder, nama buku, dan nomor halaman, bila nama fotonya menunjukkan itu.
    fn halaman_bpkb(&self) -> Option<(&Path, String, u32)> {
        let Some(Gambar::Foto(path)) = &self.gambar else {
            return None;
        };
        self.bpkb()?;
        let (nama, halaman) = buku::nama_halaman(&self.nama)?;
        Some((path.parent()?, nama, halaman))
    }

    /// Hasil baca beserta perubahan pengguna, untuk dipakai lagi tanpa OCR.
    fn hasil(&self) -> Option<Hasil> {
        let Status::Selesai {
            jenis,
            isian,
            anggota,
            teks,
            peringatan,
        } = &self.status
        else {
            return None;
        };
        let field = |isian: &Vec<Isian>| {
            let field = |f: &Isian| Field {
                catatan: f.catatan.filter(|_| !f.beres()),
                ..f.field()
            };
            isian.iter().map(field).collect()
        };
        Some(Hasil {
            dokumen: Dokumen {
                jenis: *jenis,
                field: field(isian),
                anggota: anggota.iter().map(field).collect(),
            },
            teks: teks.clone(),
            peringatan: *peringatan,
            halaman: match &self.gambar {
                Some(Gambar::Halaman(jpeg)) => Some(jpeg.clone()),
                _ => None,
            },
        })
    }

    /// Nama isian yang kosong atau diragukan.
    fn isian_perlu_dicek(&self) -> Vec<String> {
        let Status::Selesai { isian, anggota, .. } = &self.status else {
            return vec![];
        };
        let anggota = anggota
            .iter()
            .enumerate()
            .flat_map(|(n, a)| nama_ragu(a).map(move |nama| format!("{nama} anggota {}", n + 1)));
        nama_ragu(isian).chain(anggota).collect()
    }
}

/// Hasil pekerjaan dari thread latar, beserta id berkasnya.
enum Kabar {
    Halaman(usize, anyhow::Result<Vec<Sumber>>),
    Hasil(usize, Option<Kunci>, Box<anyhow::Result<Hasil>>),
    /// Kosong bila gambarnya tidak bisa dibuka.
    Gambar(usize, Option<Bitmap>),
}

struct Aplikasi {
    berkas: Vec<Berkas>,
    ingatan: Ingatan,
    terpilih: usize,
    id_berikut: usize,
    /// Jumlah gambar yang pernah ditempel, untuk namanya.
    tempelan: usize,
    tampil_teks: bool,
    /// 1.0 berarti gambar selebar panel.
    zoom: f32,
    /// Berkas yang baris daftarnya harus digulir sampai terlihat.
    gulir_ke: Option<usize>,
    /// Antrean sedang berjalan.
    bekerja: bool,
    /// Gambar yang sedang dilihat. Hanya satu yang disimpan: foto 12 MP memakan 48 MB.
    gambar: Option<(usize, Option<Bitmap>)>,
    /// Id berkas yang gambarnya sedang dibuka.
    membuka: Option<usize>,
    tema: Tema,
    kirim: Sender<Kabar>,
    kabar: Receiver<Kabar>,
}

impl Aplikasi {
    fn baru(awal: Vec<PathBuf>, tema: Tema) -> Self {
        let (kirim, kabar) = channel();
        let mut app = Self {
            berkas: vec![],
            ingatan: Ingatan::default(),
            terpilih: 0,
            id_berikut: 0,
            tempelan: 0,
            tampil_teks: false,
            zoom: 1.0,
            gulir_ke: None,
            bekerja: false,
            gambar: None,
            membuka: None,
            tema,
            kirim,
            kabar,
        };
        app.tambah(awal);
        app
    }

    fn id_baru(&mut self) -> usize {
        self.id_berikut += 1;
        self.id_berikut
    }

    fn tambah(&mut self, paths: Vec<PathBuf>) {
        let pertama = self.berkas.len();
        let paths = paths.into_iter().flat_map(|path| {
            match path.is_dir().then(|| sumber::isi_folder(&path)) {
                Some(Ok(isi)) if !isi.is_empty() => isi,
                // Folder kosong tetap masuk daftar, supaya alasannya terlihat.
                _ => vec![path],
            }
        });
        for path in paths {
            let nama = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let folder = path.is_dir();
            let foto = !folder && sumber::gambar(&path);
            let tugas = if foto {
                Some(Tugas::Baca(Sumber::Foto(path.clone())))
            } else {
                (!folder && sumber::pdf(&path)).then(|| Tugas::BukaPdf(path.clone()))
            };
            let id = self.id_baru();
            self.berkas.push(Berkas {
                id,
                asal: id,
                kunci: Kunci::baru(&path),
                nama,
                gambar: foto.then_some(Gambar::Foto(path)),
                status: if tugas.is_some() {
                    Status::Antre
                } else if folder {
                    Status::Gagal(
                        "Tidak ada foto atau PDF yang bisa dibuka langsung di folder ini. \
                         Isi subfoldernya tidak ikut dibuka."
                            .into(),
                    )
                } else {
                    Status::Gagal(
                        "Jenis berkas ini belum didukung. Pakai PDF, JPG, PNG, WEBP, atau BMP."
                            .into(),
                    )
                },
                tugas,
                buku: None,
                dipisah: false,
            });
        }
        if let Some(b) = self.berkas.get(pertama) {
            self.gulir_ke = Some(b.id);
            self.terpilih = pertama;
            self.tampil_teks = false;
            self.pulihkan();
        }
    }

    /// Menambahkan gambar dari clipboard. Bila gambar yang sama masih ada di daftar, cukup
    /// dipilih, supaya menahan Ctrl+V tidak memenuhi daftar.
    fn tempel(&mut self, isi: Vec<u8>) {
        let kunci = Kunci::tempelan(&isi);
        let ada = self.berkas.iter();
        let ada = ada
            .map(|b| &b.kunci)
            .position(|k| k.as_ref() == Some(&kunci));
        self.terpilih = ada.unwrap_or(self.berkas.len());
        self.tampil_teks = false;
        if ada.is_none() {
            let isi: Arc<[u8]> = isi.into();
            let id = self.id_baru();
            self.tempelan += 1;
            self.berkas.push(Berkas {
                id,
                asal: id,
                kunci: Some(kunci),
                nama: format!("Tempelan {}", self.tempelan),
                gambar: Some(Gambar::Tempelan(isi.clone())),
                tugas: Some(Tugas::Baca(Sumber::Tempelan(isi))),
                status: Status::Antre,
                buku: None,
                dipisah: false,
            });
            self.pulihkan();
        }
        self.gulir_ke = self.berkas.get(self.terpilih).map(|b| b.id);
    }

    fn tempel_dari_clipboard(&mut self, ui: &mut Ui<'_>) {
        match clipboard::gambar(ui) {
            Some(isi) => self.tempel(isi),
            None => {
                ui.toast("Tidak ada gambar di clipboard. File bisa ditarik ke jendela ini.");
            }
        }
    }

    /// Pekerjaan berikutnya: berkas yang sedang dilihat dulu, lalu menurut urutan.
    fn ambil_tugas(&mut self) -> Option<Kerja> {
        let dilihat = self.terpilih.min(self.berkas.len());
        let (depan, belakang) = self.berkas.split_at_mut(dilihat);
        belakang
            .iter_mut()
            .take(1)
            .find_map(Berkas::ambil_tugas)
            .or_else(|| {
                depan
                    .iter_mut()
                    .chain(belakang)
                    .find_map(Berkas::ambil_tugas)
            })
    }

    /// Menjalankan `kerja` di thread latar, lalu membangunkan jendela dengan hasilnya.
    fn di_latar(&self, bangun: &Waker, kerja: impl FnOnce() -> Kabar + Send + 'static) {
        let (kirim, bangun) = (self.kirim.clone(), bangun.clone());
        std::thread::spawn(move || {
            // Gagal hanya bila aplikasinya sudah ditutup.
            let _ = kirim.send(kerja());
            bangun.wake();
        });
    }

    /// OCR sudah memakai semua inti CPU, jadi antrean dikerjakan satu per satu.
    /// Berkas yang dibersihkan otomatis keluar dari antrean.
    fn jalankan(&mut self, bangun: &Waker) {
        if !self.bekerja
            && let Some(Kerja { id, kunci, tugas }) = self.ambil_tugas()
        {
            self.bekerja = true;
            self.di_latar(bangun, move || match tugas {
                Tugas::BukaPdf(path) => {
                    let buka = tanpa_panik("PDF ini gagal dibuka.", || Sumber::buka(&path));
                    Kabar::Halaman(id, buka.flatten())
                }
                Tugas::Baca(sumber) => Kabar::Hasil(id, kunci, Box::new(mesin::proses(&sumber))),
            });
        }
        self.buka_gambar(bangun);
    }

    /// Membuka gambar berkas yang dilihat bila belum, satu per satu supaya memorinya tidak
    /// menumpuk saat pengguna berpindah berkas dengan cepat.
    fn buka_gambar(&mut self, bangun: &Waker) {
        let dilihat = self.berkas.get(self.terpilih);
        let id = dilihat.map(|b| b.id);
        if self.gambar.as_ref().is_some_and(|(i, _)| Some(*i) != id) {
            self.gambar = None;
        }
        if self.gambar.is_none()
            && self.membuka.is_none()
            && let Some(b) = dilihat
            && let Some(gambar) = b.gambar.clone()
        {
            let id = b.id;
            self.membuka = Some(id);
            self.di_latar(bangun, move || Kabar::Gambar(id, gambar.buka().ok()));
        }
    }

    fn terima_kabar(&mut self) {
        while let Ok(kabar) = self.kabar.try_recv() {
            match kabar {
                Kabar::Halaman(id, hasil) => {
                    self.bekerja = false;
                    self.terima_halaman(id, hasil);
                }
                Kabar::Hasil(id, kunci, hasil) => {
                    self.bekerja = false;
                    self.terima(id, kunci, *hasil);
                }
                Kabar::Gambar(id, gambar) => {
                    self.membuka = None;
                    self.gambar = Some((id, gambar));
                }
            }
        }
    }

    /// Mengganti satu baris PDF di daftar dengan halaman-halamannya.
    fn terima_halaman(&mut self, id: usize, hasil: anyhow::Result<Vec<Sumber>>) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        let halaman = match hasil {
            Ok(h) => h,
            Err(e) => {
                self.berkas[i].status = Status::Gagal(format!("{e:#}"));
                return;
            }
        };
        let (nama, jumlah) = (self.berkas[i].nama.clone(), halaman.len());
        let kunci = self.berkas[i].kunci.clone();
        let baru: Vec<Berkas> = halaman
            .into_iter()
            .enumerate()
            .map(|(n, sumber)| Berkas {
                id: self.id_baru(),
                asal: id,
                kunci: kunci.as_ref().map(|k| k.halaman(n)),
                nama: if jumlah == 1 {
                    nama.clone()
                } else {
                    format!("{nama} (hal. {} dari {jumlah})", n + 1)
                },
                gambar: None,
                tugas: Some(Tugas::Baca(sumber)),
                status: Status::Antre,
                buku: None,
                dipisah: false,
            })
            .collect();
        self.berkas.splice(i..=i, baru);
        if self.terpilih > i {
            self.terpilih += jumlah - 1;
        }
        self.pulihkan();
    }

    fn terima(&mut self, id: usize, kunci: Option<Kunci>, hasil: anyhow::Result<Hasil>) {
        if let Some(i) = self.berkas.iter().position(|b| b.id == id) {
            self.isi(i, hasil);
        } else if let (Some(kunci), Ok(hasil)) = (kunci, hasil) {
            // Berkasnya dibuang selagi diproses.
            self.ingatan.simpan(kunci, hasil);
        }
        self.pulihkan();
    }

    /// Mengisi berkas dalam antrean yang hasilnya sudah ada: pernah dibuang dari daftar,
    /// atau file yang sama masih ada di daftar.
    fn pulihkan(&mut self) {
        for i in 0..self.berkas.len() {
            let Berkas {
                kunci: Some(kunci),
                tugas: Some(Tugas::Baca(_)),
                ..
            } = &self.berkas[i]
            else {
                continue;
            };
            let hasil = self
                .berkas
                .iter()
                .filter(|b| b.kunci.as_ref() == Some(kunci))
                .find_map(Berkas::hasil)
                .or_else(|| self.ingatan.ambil(kunci));
            if let Some(hasil) = hasil {
                self.berkas[i].tugas = None;
                self.isi(i, Ok(hasil));
            }
        }
        self.kelompokkan();
    }

    fn isi(&mut self, i: usize, hasil: anyhow::Result<Hasil>) {
        let berkas = &mut self.berkas[i];
        let isian = |f: Vec<Field>| f.into_iter().map(Isian::from).collect();
        berkas.status = match hasil {
            Ok(h) => {
                if let Some(isi) = h.halaman {
                    berkas.gambar = Some(Gambar::Halaman(isi));
                }
                Status::Selesai {
                    jenis: h.dokumen.jenis,
                    isian: isian(h.dokumen.field),
                    anggota: h.dokumen.anggota.into_iter().map(isian).collect(),
                    teks: h.teks,
                    peringatan: h.peringatan,
                }
            }
            Err(e) => Status::Gagal(format!("{e:#}")),
        };
    }

    /// Mengeluarkan satu baris dari daftar; file aslinya tidak disentuh. Bila sedang
    /// diproses, hasilnya nanti diingat oleh `terima`.
    fn buang(&mut self, id: usize) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        let berkas = self.berkas.remove(i);
        self.ingat(berkas);
        if i == self.terpilih {
            self.tampil_teks = false;
        }
        self.terpilih = terpilih_setelah_buang(self.terpilih, i, self.berkas.len());
    }

    fn bersihkan(&mut self) {
        for berkas in std::mem::take(&mut self.berkas) {
            self.ingat(berkas);
        }
        self.terpilih = 0;
    }

    fn ingat(&mut self, berkas: Berkas) {
        if let Some(hasil) = berkas.hasil()
            && let Some(kunci) = berkas.kunci
        {
            self.ingatan.simpan(kunci, hasil);
        }
    }

    /// Letak semua foto dari buku yang sama, termasuk `i` sendiri.
    fn sebuku(&self, i: usize) -> Vec<usize> {
        match self.berkas[i].buku {
            None => vec![i],
            buku => (0..self.berkas.len())
                .filter(|&j| self.berkas[j].buku == buku)
                .collect(),
        }
    }

    /// Halaman keberapa dari berapa, bila fotonya bagian dari BPKB yang digabung.
    fn letak_di_buku(&self, i: usize) -> Option<(usize, usize)> {
        let sebuku = self.sebuku(i);
        let n = sebuku.iter().position(|&j| j == i)? + 1;
        (sebuku.len() > 1).then_some((n, sebuku.len()))
    }

    /// Menggabungkan foto BPKB yang namanya hanya berbeda nomor halaman.
    fn kelompokkan(&mut self) {
        let nomor = |app: &Self, i: usize| app.berkas[i].halaman_bpkb().map(|(_, _, n)| n);
        let field = |app: &Self, i: usize| -> Option<Vec<Field>> {
            Some(app.berkas[i].bpkb()?.iter().map(Isian::field).collect())
        };
        let cocok = |app: &Self, i: usize, j: usize| {
            let (a, b) = (&app.berkas[i], &app.berkas[j]);
            if a.dipisah || b.dipisah || (a.buku.is_some() && a.buku == b.buku) {
                return false;
            }
            let (Some(x), Some(y)) = (a.halaman_bpkb(), b.halaman_bpkb()) else {
                return false;
            };
            (x.0, &x.1) == (y.0, &y.1)
                && app.sebuku(i).into_iter().all(|m| {
                    app.sebuku(j).into_iter().all(|n| {
                        nomor(app, m) != nomor(app, n)
                            && matches!((field(app, m), field(app, n)),
                                (Some(a), Some(b)) if !buku::bertentangan(&a, &b))
                    })
                })
        };
        loop {
            let n = self.berkas.len();
            let pasangan = (0..n)
                .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
                .find(|&(i, j)| cocok(self, i, j));
            let Some((i, j)) = pasangan else {
                break;
            };
            self.satukan(i, j);
        }
    }

    /// Menjadikan buku berkas `i` dan `j` satu, dan menaruh semua fotonya berurutan.
    fn satukan(&mut self, i: usize, j: usize) {
        let mut letak = self.sebuku(i);
        for n in self.sebuku(j) {
            if !letak.contains(&n) {
                letak.push(n);
            }
        }
        let halaman: Option<Vec<u32>> = letak
            .iter()
            .map(|&n| self.berkas[n].halaman_bpkb().map(|(_, _, n)| n))
            .collect();
        let mut id: Vec<usize> = letak.iter().map(|&n| self.berkas[n].id).collect();
        if let Some(halaman) = halaman {
            let mut urut: Vec<(u32, usize)> = halaman.into_iter().zip(id).collect();
            urut.sort_by_key(|(n, _)| *n);
            id = urut.into_iter().map(|(_, id)| id).collect();
        }
        let buku = self.id_baru();
        let awal = letak.into_iter().min().unwrap_or(0);
        self.pindahkan(&id, awal);
        for b in self.berkas.iter_mut().filter(|b| id.contains(&b.id)) {
            b.buku = Some(buku);
        }
    }

    /// Menaruh berkas dengan urutan `id` mulai dari baris `awal`. Pilihan mengikuti
    /// berkasnya.
    fn pindahkan(&mut self, id: &[usize], awal: usize) {
        let dilihat = self.berkas.get(self.terpilih).map(|b| b.id);
        let (mut pindah, mut sisa): (Vec<_>, Vec<_>) = std::mem::take(&mut self.berkas)
            .into_iter()
            .partition(|b| id.contains(&b.id));
        pindah.sort_by_key(|b| id.iter().position(|i| *i == b.id));
        let awal = awal.min(sisa.len());
        sisa.splice(awal..awal, pindah);
        self.berkas = sisa;
        if let Some(i) = self.berkas.iter().position(|b| Some(b.id) == dilihat) {
            self.terpilih = i;
        }
    }

    /// Digabung sendiri oleh pengguna.
    fn gabungkan(&mut self, id: usize, id_lain: usize) {
        let letak = |id| self.berkas.iter().position(|b| b.id == id);
        let (Some(i), Some(j)) = (letak(id), letak(id_lain)) else {
            return;
        };
        if self.berkas[i].bpkb().is_none() || self.berkas[j].bpkb().is_none() {
            return;
        }
        self.satukan(i, j);
        for n in self.sebuku(self.berkas.iter().position(|b| b.id == id).unwrap_or(i)) {
            self.berkas[n].dipisah = false;
        }
    }

    /// Mengeluarkan satu foto dari bukunya.
    fn pisahkan(&mut self, id: usize) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        let sebuku = self.sebuku(i);
        self.berkas[i].buku = None;
        self.berkas[i].dipisah = true;
        // Tepat di bawah sisa bukunya.
        self.pindahkan(&[id], sebuku.last().copied().unwrap_or(i));
    }

    /// Isian yang ditampilkan untuk berkas `i`. Untuk BPKB yang digabung, tiap isian memakai
    /// milik salah satu halamannya, jadi perubahan pengguna tetap ada walau halamannya
    /// ditambah atau dipisahkan.
    fn letak_isian(&self, i: usize) -> Vec<Letak> {
        let Status::Selesai { isian, .. } = &self.berkas[i].status else {
            return vec![];
        };
        let sebuku = self.sebuku(i);
        let halaman: Vec<&[Isian]> = sebuku
            .iter()
            .filter_map(|&n| self.berkas[n].bpkb())
            .collect();
        if sebuku.len() < 2 || halaman.len() != sebuku.len() {
            let letak = |(n, f): (usize, &Isian)| Letak {
                berkas: i,
                isian: n,
                catatan: f.catatan.filter(|_| !f.beres()),
                perlu_dicek: f.perlu_dicek && !f.beres(),
            };
            return isian.iter().enumerate().map(letak).collect();
        }
        // Halamannya dipilih dari hasil baca awal. Kalau dari isi sekarang, isiannya bisa
        // berganti saat pengguna mengosongkannya untuk mengetik ulang.
        let kosong = |nama: &str| {
            let mut sama = halaman.iter().flat_map(|h| *h).filter(|f| f.nama == nama);
            sama.all(|f| f.awal.is_empty())
        };
        let field: Vec<Vec<Field>> = halaman
            .iter()
            .map(|h| {
                let mut field: Vec<Field> = h.iter().map(Isian::field).collect();
                for (f, isian) in field.iter_mut().zip(*h) {
                    if !kosong(f.nama) {
                        f.nilai.clone_from(&isian.awal);
                    }
                }
                field
            })
            .collect();
        gabung_bpkb(&field)
            .into_iter()
            .filter_map(|(n, f)| {
                let isian = halaman[n].iter().position(|a| a.nama == f.nama)?;
                let beres = halaman[n][isian].beres();
                Some(Letak {
                    berkas: sebuku[n],
                    isian,
                    catatan: f.catatan.filter(|_| !beres),
                    perlu_dicek: f.perlu_dicek() && !beres,
                })
            })
            .collect()
    }

    /// Salinan isian yang ditampilkan, untuk disalin ke clipboard.
    fn isian(&self, i: usize) -> Vec<Isian> {
        self.letak_isian(i)
            .into_iter()
            .filter_map(|l| match &self.berkas[l.berkas].status {
                Status::Selesai { isian, .. } => isian.get(l.isian).cloned(),
                _ => None,
            })
            .collect()
    }

    /// Nama isian berkas `i` yang harus dicek. Di BPKB yang digabung, tiap isian hanya
    /// dihitung di halaman asalnya.
    fn isian_perlu_dicek(&self, i: usize) -> Vec<String> {
        let berkas = &self.berkas[i];
        let (Some(isian), 2..) = (berkas.bpkb(), self.sebuku(i).len()) else {
            return berkas.isian_perlu_dicek();
        };
        self.letak_isian(i)
            .into_iter()
            .filter(|l| l.berkas == i && l.perlu_dicek)
            .map(|l| isian[l.isian].nama.to_owned())
            .collect()
    }

    fn perlu_dicek(&self, i: usize) -> bool {
        let gambar_buruk = matches!(
            self.berkas[i].status,
            Status::Selesai {
                peringatan: Some(_),
                ..
            }
        );
        gambar_buruk || !self.isian_perlu_dicek(i).is_empty()
    }

    /// Dokumen yang sudah diurai, dikelompokkan menurut jenisnya. BPKB yang digabung dihitung
    /// satu, dan diwakili halaman pertamanya.
    fn per_jenis(&self) -> Vec<(Jenis, Vec<usize>)> {
        let mut hasil: Vec<(Jenis, Vec<usize>)> = vec![];
        for (i, b) in self.berkas.iter().enumerate() {
            let Status::Selesai { jenis, isian, .. } = &b.status else {
                continue;
            };
            if isian.is_empty() || self.sebuku(i)[0] != i {
                continue;
            }
            match hasil.iter_mut().find(|(j, _)| j == jenis) {
                Some((_, letak)) => letak.push(i),
                None => hasil.push((*jenis, vec![i])),
            }
        }
        hasil
    }

    /// Tabel untuk dokumen-dokumen yang sejenis.
    fn excel_sejenis(&self, letak: &[usize]) -> String {
        let baris = |isian: &[Isian], ragu: Vec<String>, berkas: &str| -> Baris {
            let isi = isian.iter().map(|f| (f.nama, f.nilai.clone()));
            let ujung = [
                (salin::PERLU_DICEK, ringkas_nama(&ragu)),
                (salin::NAMA_BERKAS, berkas.to_owned()),
            ];
            isi.chain(ujung).collect()
        };
        let (mut kartu, mut semua_anggota, mut ada_kk) = (vec![], vec![], false);
        for &i in letak {
            let sebuku = self.sebuku(i);
            let nama: Vec<&str> = sebuku.iter().map(|&n| &*self.berkas[n].nama).collect();
            let nama = nama.join(", ");
            let isian = self.isian(i);
            let mut ragu = vec![];
            for &n in &sebuku {
                if let Status::Selesai {
                    peringatan: Some(_),
                    ..
                } = &self.berkas[n].status
                {
                    ragu.push("gambar kurang jelas".to_owned());
                    break;
                }
            }
            if let Status::Selesai {
                jenis: Jenis::Kk,
                anggota,
                ..
            } = &self.berkas[i].status
            {
                ada_kk = true;
                // Yang diragukan di anggota ditulis di baris anggotanya.
                ragu.extend(nama_ragu(&isian));
                let nomor = isian.iter().find(|f| f.nama == salin::NOMOR_KK);
                let nomor = nomor.map(|f| f.nilai.clone()).unwrap_or_default();
                for a in anggota {
                    let mut isi = baris(a, nama_ragu(a).collect(), &nama);
                    isi.push((salin::NOMOR_KK, nomor.clone()));
                    semua_anggota.push(isi);
                }
            } else {
                ragu.extend(sebuku.iter().flat_map(|&n| self.isian_perlu_dicek(n)));
            }
            kartu.push(baris(&isian, ragu, &nama));
        }
        if ada_kk {
            tabel_banyak_kk(&kartu, &semua_anggota)
        } else {
            tabel_banyak(&kartu)
        }
    }

    /// Tombol untuk menyalin semua dokumen di daftar. Bila jenisnya campur, pengguna memilih
    /// salah satu, karena kolomnya berbeda.
    fn tombol_semua(&self, ui: &mut Ui<'_>) {
        let per_jenis = self.per_jenis();
        if per_jenis
            .iter()
            .map(|(_, letak)| letak.len())
            .sum::<usize>()
            < 2
        {
            return;
        }
        let tombol = ui.button("Semua ke Excel").icon(IconName::Copy);
        let tombol = tombol.ghost().small();
        let tombol = tombol.tooltip("Salin semua dokumen di daftar, satu baris per dokumen");
        let mut pilih = None;
        if let [satu] = &per_jenis[..] {
            pilih = tombol.clicked().then_some(satu);
        } else {
            let tombol = tombol.response();
            ui.dropdown_menu(&tombol).align(Align::End).children(|ui| {
                for satu @ (jenis, letak) in &per_jenis {
                    let nama = format_args!("{} ({})", jenis.nama(), letak.len());
                    if ui.menu_item(nama).clicked() {
                        pilih = Some(satu);
                    }
                }
            });
        }
        let Some((jenis, letak)) = pilih else {
            return;
        };
        ui.copy_text(self.excel_sejenis(letak));
        let mut kabar = format!("{} {} disalin.", letak.len(), jenis.nama());
        let antre = self.berkas.iter();
        let antre = antre.filter(|b| matches!(b.status, Status::Antre)).count();
        if antre > 0 {
            kabar.push_str(&format!(" {antre} berkas masih diproses, belum ikut."));
        }
        ui.toast(kabar);
    }

    /// Jumlah berkas yang dimasukkan dan keadaannya, misalnya
    /// "3 berkas (5 halaman) · 1 diproses · 2 perlu dicek".
    fn ringkasan(&self) -> String {
        let hitung = |f: &dyn Fn(&Berkas) -> bool| self.berkas.iter().filter(|b| f(b)).count();
        let perlu_dicek = (0..self.berkas.len())
            .filter(|&i| self.perlu_dicek(i))
            .count();
        let asal: HashSet<usize> = self.berkas.iter().map(|b| b.asal).collect();
        let mut bagian = vec![if asal.len() == self.berkas.len() {
            format!("{} berkas", asal.len())
        } else {
            format!("{} berkas ({} halaman)", asal.len(), self.berkas.len())
        }];
        for (jumlah, keterangan) in [
            (hitung(&|b| matches!(b.status, Status::Antre)), "diproses"),
            (perlu_dicek, "perlu dicek"),
            (hitung(&|b| matches!(b.status, Status::Gagal(_))), "gagal"),
        ] {
            if jumlah > 0 {
                bagian.push(format!("{jumlah} {keterangan}"));
            }
        }
        bagian.join(" · ")
    }

    fn kepala(&mut self, ui: &mut Ui<'_>) {
        ui.row().w_fill().px(16).py(8).gap(8).children(|ui| {
            ui.text("Diproses di komputer ini. Isi dokumen tidak disimpan.")
                .text_sm()
                .muted()
                .w_fill();
            ui.row().gap(4).children(|ui| {
                for t in Tema::SEMUA {
                    let tombol = ui.button(t.keterangan()).icon(t.ikon()).icon_only();
                    let tombol = tombol.small().tooltip(t.keterangan());
                    if tombol.when(self.tema != t, |b| b.ghost()).clicked() {
                        self.tema = t;
                        ui.set_appearance(t.tampilan());
                        t.simpan();
                    }
                }
            });
            tentang::tombol(ui);
            // Di jendela sempit cukup ikonnya, supaya keterangan di kirinya tidak terjepit.
            let ikon_saja = sempit(ui);
            let tombol = ui.button("Tempel gambar").icon(IconName::Clipboard);
            let tombol = tombol.outline().small().when(ikon_saja, |b| b.icon_only());
            let petunjuk = format_args!("Tempel gambar dari clipboard ({})", clipboard::PINTASAN);
            if tombol.tooltip(petunjuk).clicked() {
                self.tempel_dari_clipboard(ui);
            }
            let tombol = ui.button("Pilih berkas").icon(IconName::Plus);
            if tombol.primary().small().clicked() {
                pilih_file(ui);
            }
        });
        ui.separator();
    }

    fn daftar(&mut self, ui: &mut Ui<'_>) {
        ui.row().w_fill().pl(16).pr(8).pt(8).gap(8).children(|ui| {
            ui.text(self.ringkasan())
                .text_sm()
                .font_semibold()
                .truncate()
                .w_fill();
            self.tombol_semua(ui);
            let tombol = ui.button("Bersihkan").ghost().small();
            if tombol.tooltip("Buang semua dari daftar").clicked() {
                self.bersihkan();
            }
        });
        const TINGGI: f32 = 32.0;
        const JARAK: f32 = 4.0;
        let tinggi = self.berkas.len() as f32 * (TINGGI + JARAK) - JARAK + 16.0;
        // Di jendela sempit daftarnya berbagi tinggi dengan gambar dan hasil.
        let batas = if sempit(ui) {
            (ui.window_size().1 * 0.16).clamp(80.0, 180.0)
        } else {
            180.0
        };
        let (mut pilih, mut buang) = (None, None);
        let keterangan: Vec<_> = (0..self.berkas.len())
            .map(|i| (self.letak_di_buku(i), self.label_status(i, ui)))
            .collect();
        ui.scroll()
            .w_fill()
            .h(tinggi.clamp(0.0, batas))
            .p(8)
            .gap(JARAK)
            .scrollbar(Scrollbar::Auto)
            .children(|ui| {
                for (i, b) in self.berkas.iter().enumerate() {
                    ui.key(b.id, |ui| {
                        let t = ui.theme();
                        let baris = ui.row().w_fill().h(TINGGI).px(8).gap(8).rounded_md();
                        let baris = baris
                            .hover(|s| s.bg(t.muted))
                            .when(i == self.terpilih, |s| s.bg(t.accent.alpha(0.12)));
                        let ((), baris) = baris.children_with_response(|ui| {
                            ui.text(format_args!("{}.", i + 1))
                                .text_sm()
                                .muted()
                                .w(28)
                                .text_align(Align::End);
                            let (di_buku, (label, warna, penjelasan)) = &keterangan[i];
                            // Halaman lanjutan BPKB menjorok di bawah halaman pertamanya.
                            if di_buku.is_some_and(|(n, _)| n > 1) {
                                ui.column().w(4);
                            }
                            ui.text(&b.nama).text_sm().truncate().w_fill();
                            ui.text(label)
                                .text_sm()
                                .text_color(*warna)
                                .when_some(penjelasan.as_ref(), |s, isi| s.tooltip(isi));
                            let silang = ui.button("Buang dari daftar").icon(IconName::Close);
                            let silang = silang.icon_only().ghost().small();
                            if silang.tooltip("Buang dari daftar").clicked() {
                                buang = Some(b.id);
                            }
                        });
                        if self.gulir_ke == Some(b.id) {
                            self.gulir_ke = None;
                            ui.scroll_into_view(&baris);
                        }
                        if baris.hovered() {
                            ui.set_cursor(CursorIcon::Pointer);
                        }
                        if baris.clicked() {
                            pilih = Some(i);
                        }
                    });
                }
            });
        ui.separator();
        if let Some(id) = buang {
            self.buang(id);
        } else if let Some(i) = pilih {
            self.terpilih = i;
            self.tampil_teks = false;
        }
    }

    /// Label pendek di daftar, dan penjelasannya saat kursor di atasnya.
    fn label_status(&self, i: usize, ui: &Ui<'_>) -> (String, Color, Option<String>) {
        let t = ui.theme();
        match &self.berkas[i].status {
            Status::Antre => ("memproses".into(), t.muted_foreground, None),
            Status::Gagal(pesan) => ("gagal".into(), t.danger, Some(pesan.clone())),
            Status::Selesai {
                jenis,
                peringatan: Some(pesan),
                ..
            } => (
                label_kurang_jelas(*jenis),
                t.warning,
                Some((*pesan).to_owned()),
            ),
            Status::Selesai { jenis, .. } => {
                let dicek = self.isian_perlu_dicek(i);
                if !dicek.is_empty() {
                    let label = format!("{} perlu dicek", dicek.len());
                    return (label, t.warning, Some(ringkas_nama(&dicek)));
                }
                let label = match self.letak_di_buku(i) {
                    Some((n, dari)) => format!("BPKB {n}/{dari}"),
                    None => jenis.nama().into(),
                };
                (label, t.muted_foreground, None)
            }
        }
    }

    /// Keterangan halaman BPKB, dengan tombol untuk menggabungkan dan memisahkan.
    fn bilah_bpkb(&self, i: usize, ui: &mut Ui<'_>) -> Option<Aksi> {
        let sebuku = self.sebuku(i);
        // Satu pilihan untuk tiap buku lain.
        let mut lain: Vec<(usize, String)> = vec![];
        for (n, b) in self.berkas.iter().enumerate() {
            let halaman = self.sebuku(n);
            if b.bpkb().is_none() || sebuku.contains(&n) || halaman[0] != n {
                continue;
            }
            let nama = match halaman.len() {
                1 => format!("{}. {}", n + 1, b.nama),
                jumlah => format!("{}. {} ({jumlah} halaman)", n + 1, b.nama),
            };
            lain.push((b.id, nama));
        }
        let keterangan = match self.letak_di_buku(i) {
            Some((n, dari)) => {
                format!("Halaman {n} dari {dari}. Isian di bawah gabungan semuanya.")
            }
            None if lain.is_empty() => {
                "Baru satu halaman. Tambahkan foto halaman lainnya untuk melengkapi isian.".into()
            }
            None => "Baru satu halaman. Gabungkan dengan halaman lain dari buku yang sama.".into(),
        };
        let mut aksi = None;
        ui.row().w_fill().px(16).py(8).gap(8).children(|ui| {
            ui.text(keterangan).text_sm().muted().w_fill();
            if sebuku.len() > 1 {
                let tombol = ui.button("Pisahkan").ghost().small();
                let tombol = tombol.tooltip("Keluarkan halaman ini dari gabungan");
                if tombol.clicked() {
                    aksi = Some(Aksi::Pisahkan);
                }
            }
            if !lain.is_empty() {
                let tombol = ui.button("Gabungkan").outline().small().response();
                ui.dropdown_menu(&tombol).align(Align::End).children(|ui| {
                    for (id, nama) in &lain {
                        ui.key(*id, |ui| {
                            if ui.menu_item(nama).clicked() {
                                aksi = Some(Aksi::Gabungkan(*id));
                            }
                        });
                    }
                });
            }
        });
        ui.separator();
        aksi
    }

    fn panel_gambar(&mut self, ui: &mut Ui<'_>) {
        let bilah = ui.row().w_fill().px(16).py(8).gap(4).justify_end();
        bilah.children(|ui| {
            let (kecil, besar) = (self.zoom <= *ZOOM.start(), self.zoom >= *ZOOM.end());
            let mut ubah = |ui: &mut Ui<'_>, nama, ikon, kali: f32, mati| {
                let tombol = ui.button(nama).icon(ikon).icon_only().ghost().small();
                if tombol.disabled(mati).tooltip(nama).clicked() {
                    self.zoom = (self.zoom * kali).clamp(*ZOOM.start(), *ZOOM.end());
                }
                self.zoom
            };
            let zoom = ubah(ui, "Perkecil", IconName::Minus, 0.8, kecil);
            let persen = ui.button(format_args!("{:.0}%", zoom * 100.0));
            let kembali = persen.ghost().small().tooltip("Kembali selebar panel");
            let kembali = kembali.clicked();
            ubah(ui, "Perbesar", IconName::Plus, 1.25, besar);
            if kembali {
                self.zoom = 1.0;
            }
        });
        ui.separator();
        // Posisi gulir tersendiri untuk tiap berkas.
        let id = self.berkas.get(self.terpilih).map(|b| b.id);
        if matches!(&self.gambar, Some((i, None)) if Some(*i) == id) {
            let terbaca = self.berkas[self.terpilih].hasil().is_some();
            ui.column().fill().p(16).gap(4).center().children(|ui| {
                ui.text("Gambar tidak bisa dibuka.").muted();
                // Tadi bisa dibaca, jadi filenya yang berubah.
                if terbaca {
                    ui.text("Mungkin filenya sudah dipindah atau dihapus.")
                        .text_sm()
                        .muted()
                        .text_align(Align::Center);
                }
            });
            return;
        }
        ui.key(("gambar", id), |ui| {
            // Dikurangi jarak tepi 16 px di kedua sisi dan garis pembatas panel.
            let bagian = if sempit(ui) { 1.0 } else { LEBAR_KIRI };
            let lebar = (ui.window_size().0 * bagian - 33.0) * self.zoom;
            let area = ui.scroll().both_axes().fill().p(16).center();
            area.scrollbar(Scrollbar::Auto).children(|ui| {
                if let Some((i, Some(gambar))) = &self.gambar
                    && Some(*i) == id
                {
                    let (w, h) = gambar.size();
                    ui.image(gambar)
                        .size(lebar, lebar * h as f32 / w as f32)
                        .alt("Gambar dokumen");
                }
            });
        });
    }

    fn panel_hasil(&mut self, ui: &mut Ui<'_>) {
        let i = self.terpilih;
        let Some(berkas) = self.berkas.get(i) else {
            return;
        };
        let id = berkas.id;
        let (jenis, peringatan) = match &berkas.status {
            Status::Antre => {
                ui.column().fill().center().gap(12).children(|ui| {
                    ui.spinner();
                    ui.text("Membaca dokumen").muted();
                });
                return;
            }
            Status::Gagal(pesan) => {
                ui.column().fill().center().p(24).children(|ui| {
                    let warna = ui.theme().danger;
                    ui.text(pesan).text_color(warna);
                });
                return;
            }
            Status::Selesai {
                jenis, peringatan, ..
            } => (*jenis, *peringatan),
        };
        let letak = self.letak_isian(i);
        let mentah = self.tampil_teks || letak.is_empty();
        let mut ditempel = false;
        let aksi = ui.key(("hasil", id), |ui| {
            self.kepala_hasil(i, jenis, mentah, ui);
            ui.separator();
            let aksi = (jenis == Jenis::Bpkb)
                .then(|| self.bilah_bpkb(i, ui))
                .flatten();
            if let Some(pesan) = peringatan {
                let warna = ui.theme().warning;
                let pita = ui.row().w_fill().px(16).py(8).gap(8).bg(warna.alpha(0.12));
                pita.children(|ui| {
                    ui.icon(IconName::Warning).text_color(warna);
                    ui.text(pesan).text_sm().w_fill();
                });
                ui.separator();
            }
            let area = ui.scroll().fill().p(16).scrollbar(Scrollbar::Auto);
            if mentah {
                if let Status::Selesai { teks, .. } = &self.berkas[i].status {
                    ui_teks(area, teks);
                }
                return aksi;
            }
            area.gap(8).children(|ui| {
                for l in &letak {
                    if let Status::Selesai { isian, .. } = &mut self.berkas[l.berkas].status {
                        ditempel |= baris_isian(ui, &mut isian[l.isian], l.catatan, l.perlu_dicek);
                    }
                }
                let Status::Selesai { anggota, .. } = &mut self.berkas[i].status else {
                    return;
                };
                let jumlah = anggota.len();
                for (n, a) in anggota.iter_mut().enumerate() {
                    ui.column().w_fill().pt(16).gap(8).children(|ui| {
                        ui.text(format_args!("Anggota {} dari {jumlah}", n + 1))
                            .font_semibold();
                        ui.separator();
                        for f in a {
                            let beres = f.beres();
                            let catatan = f.catatan.filter(|_| !beres);
                            let perlu_dicek = f.perlu_dicek && !beres;
                            ditempel |= baris_isian(ui, f, catatan, perlu_dicek);
                        }
                    });
                }
            });
            aksi
        });
        match aksi {
            Some(Aksi::Gabungkan(lain)) => self.gabungkan(id, lain),
            Some(Aksi::Pisahkan) => self.pisahkan(id),
            None => {}
        }
        // Teks di clipboard sudah masuk ke kotak isiannya.
        if ditempel
            && !clipboard::ada_teks(ui)
            && let Some(isi) = clipboard::gambar(ui)
        {
            self.tempel(isi);
        }
    }

    /// Jenis dokumen dan tombol-tombol untuk menyalinnya.
    fn kepala_hasil(&mut self, i: usize, jenis: Jenis, mentah: bool, ui: &mut Ui<'_>) {
        let mut ganti = false;
        let app = &*self;
        let Status::Selesai {
            isian,
            anggota,
            teks,
            ..
        } = &app.berkas[i].status
        else {
            return;
        };
        ui.row().w_fill().px(16).py(8).gap(8).children(|ui| {
            ui.text(jenis.nama()).font_semibold().w_fill();
            if !isian.is_empty() {
                let label = if mentah { "Lihat field" } else { "Lihat teks" };
                ganti = ui.button(label).ghost().small().clicked();
            }
            if mentah {
                let petunjuk = Some("Baris dan kolom mengikuti gambar");
                tombol_salin(ui, "Salin untuk Excel", petunjuk, || tabel_excel(teks));
                tombol_salin(ui, "Salin teks", None, || teks.clone());
            } else {
                let petunjuk = Some(if anggota.is_empty() {
                    "Satu baris, tiap field satu kolom"
                } else {
                    "Data kartu di atas, lalu tabel anggota keluarga"
                });
                tombol_salin(ui, "Salin untuk Excel", petunjuk, || {
                    salin_excel(&app.isian(i), anggota)
                });
                tombol_salin(ui, "Salin semua", None, || {
                    salin_semua(&app.isian(i), anggota)
                });
            }
        });
        if ganti {
            self.tampil_teks = !self.tampil_teks;
        }
    }
}
fn ui_teks(area: cpui::Container<'_, '_>, teks: &str) {
    // Satu teks utuh, supaya beberapa baris bisa diblok sekaligus.
    area.children(|ui| {
        ui.text(teks.replace('\t', "    "))
            .line_height(24)
            .selectable()
            .w_fill();
    });
}

impl App for Aplikasi {
    fn update(&mut self, app: &mut AppControl<'_>) {
        if app.windows().is_empty() {
            app.quit();
            return;
        }
        self.terima_kabar();
        self.jalankan(&app.waker());
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        let mut baru = ui.dropped_files().to_vec();
        baru.extend_from_slice(ui.file_dialog_result(DIALOG).unwrap_or_default());
        self.tambah(baru);
        // Tidak berlaku saat kursor ada di kotak isian; itu ditangani `panel_hasil`.
        if ui.shortcut_pressed(Shortcut::command('v')) {
            self.tempel_dari_clipboard(ui);
        }

        let sorot = ui.theme().accent.alpha(0.08);
        let hampir_dilepas = ui.files_hovering();
        let isi = ui.column().fill().when(hampir_dilepas, |s| s.bg(sorot));
        isi.children(|ui| {
            self.kepala(ui);
            if self.berkas.is_empty() {
                kosong(ui);
                return;
            }
            let sempit = sempit(ui);
            let wadah = if sempit { ui.column() } else { ui.row() };
            wadah.fill().items_stretch().children(|ui| {
                let berkas = if sempit {
                    ui.column().w_fill().h(Sizing::Percent(0.55))
                } else {
                    ui.column().w(Sizing::Percent(LEBAR_KIRI)).h_fill()
                };
                berkas.children(|ui| {
                    self.daftar(ui);
                    self.panel_gambar(ui);
                });
                if sempit {
                    ui.separator();
                } else {
                    ui.vertical_separator();
                }
                ui.column().fill().children(|ui| self.panel_hasil(ui));
            });
        });
        // Setelah tampilan, karena berkas bisa ditambah, dipilih, atau dibuang di atas.
        self.jalankan(&ui.waker());
    }
}

const DIALOG: &str = "pilih-berkas";

fn pilih_file(ui: &mut Ui<'_>) {
    let dialog = FileDialog::open_files().title("Pilih foto atau PDF dokumen");
    ui.show_file_dialog(DIALOG, dialog);
}

fn kosong(ui: &mut Ui<'_>) {
    let t = ui.theme();
    let area = ui.column().fill().m(24).p(16).gap(8).center().rounded_md();
    let area = area.border(2, t.border_strong).border_dashed();
    let ((), area) = area.hover(|s| s.bg(t.muted)).children_with_response(|ui| {
        ui.text("Tarik foto atau PDF dokumen ke sini").text_size(20);
        ui.text(
            "KTP, KK, akta kelahiran, SIM, STNK, BPKB, NPWP, BPJS, dan paspor diurai per field.",
        )
        .muted()
        .text_align(Align::Center);
        ui.text(format_args!(
            "Screenshot atau gambar yang disalin bisa ditempel dengan {}.",
            clipboard::PINTASAN
        ))
        .muted()
        .text_align(Align::Center);
    });
    if area.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    if area.clicked() {
        pilih_file(ui);
    }
}

/// Semua field yang terisi sebagai "Nama: nilai", termasuk perubahan pengguna.
fn salin_semua(isian: &[Isian], anggota: &[Vec<Isian>]) -> String {
    let bagian = |isian: &[Isian]| {
        isian
            .iter()
            .filter(|f| !f.nilai.is_empty())
            .map(|f| format!("{}: {}", f.nama, f.nilai))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut hasil = bagian(isian);
    for (i, a) in anggota.iter().enumerate() {
        hasil.push_str(&format!("\n\nAnggota {}\n{}", i + 1, bagian(a)));
    }
    hasil
}

fn salin_excel(isian: &[Isian], anggota: &[Vec<Isian>]) -> String {
    if anggota.is_empty() {
        let sel: Vec<String> = isian.iter().map(|f| sel_excel(&f.nilai)).collect();
        return sel.join("\t");
    }
    let nilai = |isian: &[Isian]| -> Vec<(&'static str, String)> {
        isian.iter().map(|f| (f.nama, f.nilai.clone())).collect()
    };
    let anggota: Vec<_> = anggota.iter().map(|a| nilai(a)).collect();
    tabel_kk(&nilai(isian), &anggota)
}

/// Tombol yang berubah menjadi centang sebentar setelah isinya disalin.
fn tombol_salin(
    ui: &mut Ui<'_>,
    label: &str,
    petunjuk: Option<&str>,
    isi: impl FnOnce() -> String,
) {
    if ikon_salin(ui, label, petunjuk, false) {
        ui.copy_text(isi());
    }
}

fn ikon_salin(ui: &mut Ui<'_>, label: &str, petunjuk: Option<&str>, ikon_saja: bool) -> bool {
    const LAMA: Duration = Duration::from_secs(2);
    let sekarang = ui.elapsed();
    ui.key(("salin", label), |ui| {
        let sisa = ui.local_mut(
            "disalin",
            || None::<Duration>,
            |d| d.and_then(|d| (d + LAMA).checked_sub(sekarang)),
        );
        let ikon = match sisa {
            Some(sisa) => {
                ui.request_repaint_after(sisa);
                IconName::Check
            }
            None => IconName::Copy,
        };
        let tombol = ui.button(label).icon(ikon).ghost().small();
        let tombol = tombol.when(ikon_saja, |b| b.icon_only());
        let diklik = tombol.when_some(petunjuk, |b, p| b.tooltip(p)).clicked();
        if diklik {
            ui.local_mut("disalin", || None, |d| *d = Some(sekarang));
        }
        diklik
    })
}

/// Satu baris: label, kotak isian, tombol salin, dan alasan bila perlu dicek. `true` bila
/// pengguna menempel sesuatu di kotaknya.
fn baris_isian(
    ui: &mut Ui<'_>,
    f: &mut Isian,
    catatan: Option<&'static str>,
    perlu_dicek: bool,
) -> bool {
    let mut ditempel = false;
    ui.column().w_fill().gap(2).children(|ui| {
        ui.row().w_fill().gap(8).children(|ui| {
            ui.text(f.nama).text_sm().muted().w(140);
            let kotak = ui.text_input(&mut f.nilai).small().w_fill();
            ditempel = kotak.aria_label(f.nama).response().pasted();
            if ikon_salin(ui, &format!("Salin {}", f.nama), Some("Salin"), true) {
                ui.copy_text(&f.nilai);
            }
        });
        if let Some(catatan) = catatan {
            ui.row().w_fill().pl(148).gap(8).children(|ui| {
                let t = ui.theme();
                if perlu_dicek {
                    ui.text(format_args!("Perlu dicek: {catatan}"))
                        .text_size(12)
                        .text_color(t.warning)
                        .w_fill();
                    let tombol = ui.button("Sudah dicek").icon(IconName::Check);
                    let tombol = tombol.ghost().small();
                    let nama = format_args!("Sudah dicek: {}", f.nama);
                    f.dicek = tombol.aria_label(nama).clicked();
                } else {
                    ui.text(catatan).text_size(12).muted();
                }
            });
        }
    });
    ditempel
}

/// Jenisnya ikut disebut bila dikenali, misalnya "KTP - kurang jelas".
fn label_kurang_jelas(jenis: Jenis) -> String {
    match jenis {
        Jenis::Lain => "kurang jelas".into(),
        _ => format!("{} - kurang jelas", jenis.nama()),
    }
}

/// Paling banyak lima nama, supaya keterangannya tidak menutupi jendela.
fn ringkas_nama(nama: &[String]) -> String {
    const MAKS: usize = 5;
    let awal = nama[..nama.len().min(MAKS)].join(", ");
    match nama.len().saturating_sub(MAKS) {
        0 => awal,
        sisa => format!("{awal}, dan {sisa} lainnya"),
    }
}

/// Pilihan tetap di berkas yang sama. Bila berkas itu yang dibuang, pindah ke berikutnya,
/// atau ke yang terakhir bila tidak ada lagi sesudahnya.
fn terpilih_setelah_buang(terpilih: usize, dibuang: usize, sisa: usize) -> usize {
    let baru = if dibuang < terpilih {
        terpilih - 1
    } else {
        terpilih
    };
    baru.min(sisa.saturating_sub(1))
}

const JUDUL: &str = concat!("Parseindo ", env!("CARGO_PKG_VERSION"));

fn main() -> Result<(), cpui::Error> {
    let awal: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    // Model dimuat dari sekarang supaya berkas pertama tidak menunggu.
    std::thread::spawn(mesin::siapkan);
    let tema = Tema::muat();
    let mut opsi = Options::new(JUDUL)
        .size(1100, 760)
        .min_size(UKURAN_MIN.0, UKURAN_MIN.1)
        .centered()
        .appearance(tema.tampilan());
    if let Ok(ikon) = Bitmap::from_png(include_bytes!("../../../packaging/parseindo.png")) {
        opsi = opsi.icon(ikon);
    }
    cpui::run(opsi, Aplikasi::baru(awal, tema))
}

#[cfg(test)]
mod tests {
    use super::{Jenis, label_kurang_jelas, ringkas_nama, terpilih_setelah_buang};

    #[test]
    fn label_kurang_jelas_menyebut_jenis_yang_dikenali() {
        assert_eq!(label_kurang_jelas(Jenis::Ktp), "KTP - kurang jelas");
        assert_eq!(label_kurang_jelas(Jenis::Lain), "kurang jelas");
    }

    #[test]
    fn daftar_nama_isian_dibatasi() {
        let nama: Vec<String> = [
            "NIK",
            "Nama",
            "Agama",
            "Alamat",
            "RT/RW",
            "Pekerjaan",
            "Provinsi",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(ringkas_nama(&nama[..2]), "NIK, Nama");
        assert_eq!(
            ringkas_nama(&nama),
            "NIK, Nama, Agama, Alamat, RT/RW, dan 2 lainnya"
        );
    }

    #[test]
    fn pilihan_tidak_berpindah_sendiri_saat_membuang() {
        // Daftar A B C D, dengan C terpilih.
        assert_eq!(terpilih_setelah_buang(2, 0, 3), 1); // buang A: tetap C
        assert_eq!(terpilih_setelah_buang(2, 3, 3), 2); // buang D: tetap C
        assert_eq!(terpilih_setelah_buang(2, 2, 3), 2); // buang C: pindah ke D
        assert_eq!(terpilih_setelah_buang(3, 3, 3), 2); // buang yang terakhir: ke C
        assert_eq!(terpilih_setelah_buang(0, 0, 0), 0);
    }
}

/// Menjalankan tampilannya tanpa jendela, lewat peran dan nama seperti pembaca layar.
#[cfg(test)]
mod tes_tampilan {
    use cpui_test::{Harness, Role, Setup};

    use super::*;

    fn isian(nama: &'static str, nilai: &str) -> Isian {
        Isian {
            nama,
            nilai: nilai.into(),
            awal: nilai.into(),
            catatan: None,
            perlu_dicek: false,
            dicek: false,
        }
    }

    fn aplikasi(anggota: usize) -> Harness<Aplikasi> {
        aplikasi_seukuran(anggota, 1100.0, 760.0)
    }

    fn aplikasi_seukuran(anggota: usize, lebar: f32, tinggi: f32) -> Harness<Aplikasi> {
        let mut app = Aplikasi::baru(vec![], Tema::Terang);
        for nama in ["satu.jpg", "dua.jpg", "tiga.jpg"] {
            let id = app.id_baru();
            app.berkas.push(Berkas {
                id,
                asal: id,
                kunci: None,
                nama: nama.into(),
                gambar: None,
                tugas: None,
                status: Status::Selesai {
                    jenis: Jenis::Ktp,
                    isian: vec![isian("NIK", "3273015508900003"), isian("Nama", "SITI")],
                    anggota: (0..anggota)
                        .map(|_| vec![isian("Agama", "ISLAM")])
                        .collect(),
                    teks: "PROVINSI\tJAWA BARAT".into(),
                    peringatan: None,
                },
                buku: None,
                dipisah: false,
            });
        }
        Harness::with(Setup::new().size(lebar, tinggi), app)
    }

    #[test]
    fn perubahan_pengguna_ikut_disalin() {
        let mut h = aplikasi(0);
        h.click(Role::TextInput, "Nama");
        h.key(cpui::Key::End);
        h.type_text(" RAHAYU");
        let salinan = |h: &mut Harness<Aplikasi>, tombol| h.click(Role::Button, tombol).clipboard;
        assert_eq!(
            salinan(&mut h, "Salin semua").as_deref(),
            Some("NIK: 3273015508900003\nNama: SITI RAHAYU")
        );
        assert_eq!(
            salinan(&mut h, "Salin untuk Excel").as_deref(),
            Some("=\"3273015508900003\"\tSITI RAHAYU")
        );
        assert_eq!(
            salinan(&mut h, "Salin Nama").as_deref(),
            Some("SITI RAHAYU")
        );
        h.click(Role::Button, "Lihat teks");
        assert_eq!(
            salinan(&mut h, "Salin teks").as_deref(),
            Some("PROVINSI\tJAWA BARAT")
        );
    }

    #[test]
    fn tanda_perlu_dicek_hilang_setelah_diurus() {
        let mut h = aplikasi(1);
        let ragu = |nama, nilai| Isian {
            catatan: Some("keyakinan rendah"),
            perlu_dicek: true,
            ..isian(nama, nilai)
        };
        let Status::Selesai { isian, anggota, .. } = &mut h.app.berkas[0].status else {
            panic!("belum selesai");
        };
        *isian = vec![ragu("NIK", "327301"), ragu("Nama", "SITI")];
        anggota[0] = vec![ragu("Agama", "ISLAM")];
        h.frame();
        let tanda = |h: &Harness<Aplikasi>| {
            let label = h.all(Role::Label);
            let tanda = |n: &str| n == "Perlu dicek: keyakinan rendah";
            label.iter().filter(|l| l.name().is_some_and(tanda)).count()
        };
        assert_eq!((h.app.isian_perlu_dicek(0).len(), tanda(&h)), (3, 3));
        h.click(Role::TextInput, "NIK");
        h.key(cpui::Key::End);
        h.type_text("5508900003");
        h.click(Role::Button, "Sudah dicek: Nama");
        h.frame();
        assert_eq!(h.app.isian_perlu_dicek(0), ["Agama anggota 1"]);
        assert_eq!(tanda(&h), 1);
        h.click(Role::Button, "Sudah dicek: Agama");
        h.frame();
        assert!(!h.app.perlu_dicek(0));
        assert_eq!(tanda(&h), 0);
        assert_eq!(h.app.isian(0)[0].nilai, "3273015508900003");
    }

    #[test]
    fn gambar_yang_hilang_dijelaskan() {
        let mut h = aplikasi(0);
        let pesan = |h: &Harness<Aplikasi>| h.find(Role::Label, "Gambar tidak bisa dibuka.");
        assert!(pesan(&h).is_none());
        h.app.gambar = Some((h.app.berkas[0].id, None));
        h.frame();
        assert!(pesan(&h).is_some());
        h.click(Role::Label, "dua.jpg");
        h.frame();
        assert!(pesan(&h).is_none());
    }

    #[test]
    fn teks_bisa_diblok_sebagian() {
        let mut h = aplikasi(0);
        if let Status::Selesai { teks, .. } = &mut h.app.berkas[0].status {
            *teks = "SATU\nDUA\tKOLOM\nTIGA".into();
        }
        h.click(Role::Button, "Lihat teks");
        h.frame();
        let r = h.get(Role::Label, "SATU\nDUA    KOLOM\nTIGA").rect();
        h.drag_at((r.x + 1.0, r.y + 36.0), (r.x + 1.0, r.y + 60.0));
        let salinan = h.shortcut(cpui::Shortcut::command('c')).clipboard;
        assert_eq!(salinan.as_deref(), Some("DUA    KOLOM\n"));
    }

    #[test]
    fn semua_dokumen_sejenis_disalin_sekaligus() {
        let mut h = aplikasi(0);
        h.click(Role::TextInput, "Nama");
        h.key(cpui::Key::End);
        h.type_text(" RAHAYU");
        let salinan = h.click(Role::Button, "Semua ke Excel").clipboard.unwrap();
        let baris: Vec<&str> = salinan.lines().collect();
        assert_eq!(baris.len(), 4);
        assert_eq!(baris[0], "NIK\tNama\tPerlu Dicek\tNama Berkas");
        assert_eq!(baris[1], "=\"3273015508900003\"\tSITI RAHAYU\t\tsatu.jpg");
        h.settle();
        assert!(h.find(Role::Label, "3 KTP disalin.").is_some());
        // Satu dokumen sudah cukup dengan tombol di panel hasil.
        for _ in 0..2 {
            h.app.buang(h.app.berkas[0].id);
        }
        h.frame();
        assert!(h.find(Role::Button, "Semua ke Excel").is_none());
    }

    #[test]
    fn banyak_kk_disalin_tanpa_mengulang_data_kartu() {
        let mut h = aplikasi(2);
        for (n, b) in h.app.berkas.iter_mut().take(2).enumerate() {
            let Status::Selesai {
                jenis,
                isian: kartu,
                anggota,
                ..
            } = &mut b.status
            else {
                panic!("belum selesai");
            };
            *jenis = Jenis::Kk;
            *kartu = vec![
                isian("Nomor KK", &format!("327301230412000{n}")),
                isian("Alamat", "JL. SETIABUDI"),
            ];
            anggota[1][0].perlu_dicek = true;
        }
        h.app.berkas[2].status = Status::Antre;
        h.app.bekerja = true;
        h.frame();
        // Jenisnya campur, jadi harus memilih.
        let mut ktp = aplikasi(0);
        std::mem::swap(&mut h.app.berkas[2], &mut ktp.app.berkas[2]);
        h.frame();
        h.click(Role::Button, "Semua ke Excel");
        h.settle();
        assert!(h.find(Role::MenuItem, "KTP (1)").is_some());
        let salinan = h.click(Role::MenuItem, "Kartu Keluarga (2)").clipboard;
        let salinan = salinan.unwrap();
        assert_eq!(salinan.matches("JL. SETIABUDI").count(), 2);
        let baris: Vec<Vec<&str>> = salinan.lines().map(|b| b.split('\t').collect()).collect();
        assert_eq!(
            baris[0],
            ["Nomor KK", "Alamat", "Perlu Dicek", "Nama Berkas"]
        );
        assert_eq!(baris[2][0], "=\"3273012304120001\"");
        assert_eq!(baris[3], [""]);
        assert_eq!(baris[4][..2], ["Nomor KK", "Nama"]);
        assert_eq!(baris.len(), 9);
        assert!(baris[4..].iter().all(|b| b.len() == baris[4].len()));
        let akhir = baris.last().unwrap();
        assert_eq!(akhir[0], "=\"3273012304120001\"");
        assert_eq!(akhir[akhir.len() - 2..], ["Agama", "dua.jpg"]);
    }

    #[test]
    fn membuang_tidak_ikut_memilih() {
        let mut h = aplikasi(0);
        h.click(Role::Label, "dua.jpg");
        assert_eq!(h.app.terpilih, 1);
        let silang = h.all(Role::Button);
        let silang: Vec<_> = silang
            .iter()
            .filter(|b| b.name() == Some("Buang dari daftar"))
            .collect();
        h.click_at(silang[0].center());
        let nama: Vec<_> = h.app.berkas.iter().map(|b| b.nama.as_str()).collect();
        assert_eq!((nama, h.app.terpilih), (vec!["dua.jpg", "tiga.jpg"], 0));
        h.click(Role::Button, "Bersihkan");
        h.frame();
        assert!(
            h.find(Role::Label, "Tarik foto atau PDF dokumen ke sini")
                .is_some()
        );
    }

    #[test]
    fn tentang_menampilkan_versi_dan_bisa_ditutup() {
        let mut h = aplikasi(0);
        let judul = concat!("Parseindo ", env!("CARGO_PKG_VERSION"));
        assert!(h.find(Role::Dialog, judul).is_none());
        h.click(Role::Button, "Tentang Parseindo");
        h.settle();
        assert!(h.find(Role::Dialog, judul).is_some());
        assert!(h.find(Role::Label, "PaddleOCR").is_some());
        let (lebar, tinggi) = UKURAN_MIN;
        let mut kecil = aplikasi_seukuran(0, lebar, tinggi);
        kecil.click(Role::Button, "Tentang Parseindo");
        kecil.settle();
        for nama in ["Lihat versi terbaru", "Kode sumber", "Tutup"] {
            let r = kecil.get(Role::Button, nama).rect();
            assert!(r.x >= 0.0 && r.x + r.w <= lebar, "{nama} keluar");
            assert!(r.y >= 0.0 && r.y + r.h <= tinggi, "{nama} keluar");
        }
        h.click(Role::Button, "Tutup");
        h.settle();
        assert!(h.find(Role::Dialog, judul).is_none());
    }

    #[test]
    fn tata_letak_mengikuti_lebar_jendela() {
        let (min_lebar, min_tinggi) = UKURAN_MIN;
        for lebar in [
            min_lebar,
            640.0,
            LEBAR_DUA_KOLOM - 1.0,
            LEBAR_DUA_KOLOM,
            1100.0,
        ] {
            let mut h = aplikasi_seukuran(1, lebar, min_tinggi);
            h.settle();
            for tombol in h.all(Role::Button) {
                let r = tombol.rect();
                let nama = tombol.name().unwrap_or_default();
                assert!(r.x >= 0.0 && r.x + r.w <= lebar, "{nama} keluar di {lebar}");
            }
            let perbesar = h.get(Role::Button, "Perbesar").rect();
            let excel = h.get(Role::Button, "Salin untuk Excel").rect();
            let teks = h.get(Role::Button, "Lihat teks").rect();
            let nik = h.get(Role::TextInput, "NIK").rect();
            assert!(teks.x + teks.w <= excel.x, "tombol bertumpuk di {lebar}");
            assert!(nik.w >= 200.0, "kotak isian terlalu sempit di {lebar}");
            assert!(
                nik.y + nik.h <= min_tinggi,
                "isian tidak terlihat di {lebar}"
            );
            if lebar < LEBAR_DUA_KOLOM {
                assert!(excel.y > perbesar.y + perbesar.h, "hasil di bawah: {lebar}");
            } else {
                assert!(excel.x > perbesar.x + perbesar.w, "hasil di kanan: {lebar}");
            }
        }
    }

    #[test]
    fn zoom_berhenti_di_batasnya() {
        let mut h = aplikasi(0);
        for _ in 0..20 {
            h.click(Role::Button, "Perbesar");
        }
        assert_eq!(h.app.zoom, *ZOOM.end());
        h.click(Role::Button, "600%");
        assert_eq!(h.app.zoom, 1.0);
    }

    #[test]
    fn anggota_keluarga_bisa_digulir() {
        let mut h = aplikasi(20);
        let letak = |h: &Harness<Aplikasi>| h.get(Role::Label, "Anggota 1 dari 20").rect().y;
        let awal = letak(&h);
        h.scroll_at((800.0, 500.0), 0.0, 120.0);
        h.settle();
        assert_ne!(letak(&h), awal);
    }
}

/// Antrean tanpa OCR: hasil bacanya dikarang.
#[cfg(test)]
mod tes_antrean {
    use cpui_test::{Harness, Role, Setup};

    use super::*;

    struct Uji {
        app: Aplikasi,
        folder: PathBuf,
    }

    impl Drop for Uji {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.folder).ok();
        }
    }

    impl Uji {
        fn baru(nama: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("parseindo-cpui-{nama}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let mut app = Aplikasi::baru(vec![], Tema::Terang);
            // Antrean tidak dijalankan sendiri, supaya tesnya tidak memanggil OCR.
            app.bekerja = true;
            Self { app, folder }
        }

        /// Foto sungguhan yang isinya hanya satu warna.
        fn foto(&self, nama: &str, sisi: u32) -> PathBuf {
            let path = self.folder.join(nama);
            // BMP 24 bit tanpa kompresi.
            let baris = (sisi * 3).div_ceil(4) * 4;
            let mut isi = b"BM".to_vec();
            for n in [54 + baris * sisi, 0, 54, 40, sisi, sisi, 1 | 24 << 16] {
                isi.extend(n.to_le_bytes());
            }
            isi.extend([0; 24]);
            isi.resize((54 + baris * sisi) as usize, 200);
            std::fs::write(&path, isi).unwrap();
            path
        }

        fn tambah(&mut self, path: &Path) {
            self.app.tambah(vec![path.to_owned()]);
        }

        fn tambah_foto(&mut self, nama: &[&str]) {
            for (n, nama) in nama.iter().enumerate() {
                let path = self.foto(nama, 4 + n as u32);
                self.tambah(&path);
            }
        }

        /// Mengerjakan satu tugas dengan hasil karangan. `false` bila antreannya kosong.
        fn baca(&mut self, nilai: &str) -> bool {
            let Some(kerja) = self.app.ambil_tugas() else {
                return false;
            };
            self.app.terima(kerja.id, kerja.kunci, Ok(hasil(nilai)));
            true
        }

        /// Seperti `baca`, untuk berkas tertentu.
        fn baca_hasil(&mut self, nama: &str, hasil: Hasil) {
            let berkas = self.app.berkas.iter_mut().find(|b| b.nama == nama);
            let kerja = berkas.unwrap().ambil_tugas().unwrap();
            self.app.terima(kerja.id, kerja.kunci, Ok(hasil));
        }

        fn id(&self, nama: &str) -> usize {
            self.app.berkas.iter().find(|b| b.nama == nama).unwrap().id
        }

        fn buang(&mut self, i: usize) {
            self.app.buang(self.app.berkas[i].id);
        }

        /// Seperti mengetik di isian ke-`n` yang ditampilkan untuk berkas ke-`i`.
        fn ketik(&mut self, i: usize, n: usize, nilai: &str) {
            let l = &self.app.letak_isian(i)[n];
            let Status::Selesai { isian, .. } = &mut self.app.berkas[l.berkas].status else {
                panic!("belum selesai");
            };
            isian[l.isian].nilai = nilai.into();
        }

        /// Nilai isian pertama tiap berkas; `None` bila belum dibaca.
        fn nilai(&self) -> Vec<Option<String>> {
            let nilai = |b: &Berkas| Some(b.hasil()?.dokumen.field[0].nilai.clone());
            self.app.berkas.iter().map(nilai).collect()
        }
    }

    fn daftar(app: &Aplikasi) -> Vec<(&str, Option<(usize, usize)>)> {
        (0..app.berkas.len())
            .map(|i| (app.berkas[i].nama.as_str(), app.letak_di_buku(i)))
            .collect()
    }

    /// Isian yang ditampilkan untuk berkas ke-`i`.
    fn isian(app: &Aplikasi, i: usize) -> Vec<String> {
        app.isian(i).into_iter().map(|f| f.nilai).collect()
    }

    fn hasil(nilai: &str) -> Hasil {
        Hasil {
            dokumen: Dokumen {
                jenis: Jenis::Ktp,
                field: vec![Field {
                    nama: "Nama",
                    nilai: nilai.into(),
                    catatan: Some("keyakinan rendah"),
                }],
                anggota: vec![],
            },
            teks: nilai.into(),
            peringatan: None,
            halaman: None,
        }
    }

    fn isi(nilai: &str) -> Option<String> {
        Some(nilai.into())
    }

    /// Halaman BPKB: isian yang tidak disebut dianggap tidak ikut terfoto.
    fn bpkb(isi: &[(&str, &str)]) -> Hasil {
        let field = ["Nomor Polisi", "Merk", "Nomor Rangka", "Nomor BPKB"].map(|nama| {
            let nilai = isi.iter().find(|(n, _)| *n == nama).map(|(_, v)| *v);
            Field {
                nama,
                nilai: nilai.unwrap_or_default().into(),
                catatan: nilai
                    .is_none()
                    .then_some("tidak ada di halaman yang difoto"),
            }
        });
        let mut hasil = hasil("");
        hasil.dokumen.jenis = Jenis::Bpkb;
        hasil.dokumen.field = field.into();
        hasil
    }

    const DEPAN: &[(&str, &str)] = &[("Nomor Polisi", "D 1846 QZB"), ("Merk", "TOYOTA")];
    const RANGKA: &str = "MHKM5EA3JJK081562";

    #[test]
    fn berkas_yang_dibuang_kembali_beserta_suntingannya() {
        let mut uji = Uji::baru("suntingan");
        let foto = uji.foto("a.bmp", 8);
        uji.tambah(&foto);
        assert_eq!(uji.nilai(), [None]);
        assert!(uji.baca("BUDl"));
        uji.ketik(0, 0, "BUDI");
        uji.buang(0);
        assert!(uji.nilai().is_empty());
        uji.tambah(&foto);
        assert_eq!(uji.nilai(), [isi("BUDI")]);
        // Yang sudah dibetulkan tidak ditandai lagi.
        assert!(!uji.app.perlu_dicek(0));
        assert!(!uji.baca("dibaca ulang"));
    }

    #[test]
    fn bersihkan_juga_diingat_dan_file_yang_berubah_dibaca_ulang() {
        let mut uji = Uji::baru("bersihkan");
        let (a, b) = (uji.foto("a.bmp", 8), uji.foto("b.bmp", 8));
        for (foto, nilai) in [(&a, "A"), (&b, "B")] {
            uji.tambah(foto);
            assert!(uji.baca(nilai));
        }
        uji.app.bersihkan();
        uji.foto("b.bmp", 16);
        uji.tambah(&a);
        uji.tambah(&b);
        assert_eq!(uji.nilai(), [isi("A"), None]);
        assert!(uji.baca("B baru"));
        assert_eq!(uji.nilai(), [isi("A"), isi("B baru")]);
    }

    #[test]
    fn file_yang_sama_cukup_dibaca_sekali() {
        let mut uji = Uji::baru("sama");
        let foto = uji.foto("a.bmp", 8);
        uji.tambah(&foto);
        uji.tambah(&foto);
        assert!(uji.baca("A"));
        assert_eq!(uji.nilai(), [isi("A"), isi("A")]);
        assert!(!uji.baca("dibaca ulang"));
    }

    #[test]
    fn folder_dibuka_isinya() {
        let mut uji = Uji::baru("folder");
        std::fs::create_dir_all(uji.folder.join("ktp/lama.jpg")).unwrap();
        for nama in ["ktp/b.bmp", "ktp/A.bmp", "ktp/._a.bmp", "ktp/catatan.txt"] {
            uji.foto(nama, 4);
        }
        uji.foto("ktp/lama.jpg/c.bmp", 4);
        uji.tambah(&uji.folder.join("ktp"));
        let nama: Vec<_> = uji.app.berkas.iter().map(|b| b.nama.as_str()).collect();
        assert_eq!(nama, ["A.bmp", "b.bmp"]);
        assert_eq!(uji.nilai(), [None, None]);

        std::fs::create_dir_all(uji.folder.join("kosong.pdf")).unwrap();
        uji.tambah(&uji.folder.join("kosong.pdf"));
        let akhir = uji.app.berkas.last().unwrap();
        assert!(matches!(&akhir.status, Status::Gagal(p) if p.contains("folder ini")));
        assert!(akhir.tugas.is_none() && akhir.gambar.is_none());
    }

    #[test]
    fn tempelan_yang_sama_tidak_ganda_dan_diingat() {
        let mut uji = Uji::baru("tempelan");
        uji.app.tempel(b"satu".to_vec());
        uji.app.tempel(b"dua".to_vec());
        uji.app.tempel(b"satu".to_vec());
        let nama: Vec<_> = uji.app.berkas.iter().map(|b| b.nama.as_str()).collect();
        assert_eq!(
            (nama, uji.app.terpilih),
            (vec!["Tempelan 1", "Tempelan 2"], 0)
        );
        assert!(uji.baca("BUDl"));
        uji.ketik(0, 0, "BUDI");
        uji.buang(0);
        uji.app.tempel(b"satu".to_vec());
        assert_eq!(uji.nilai(), [None, isi("BUDI")]);
        assert_eq!(uji.app.terpilih, 1);
    }

    #[test]
    fn menempel_di_kotak_isian_tidak_salah_tempat() {
        const PNG: &[u8] = include_bytes!("../../../packaging/parseindo.png");
        let mut uji = Uji::baru("menempel");
        uji.app.tempel(b"ktp".to_vec());
        assert!(uji.baca("SITI"));
        let app = std::mem::replace(&mut uji.app, Aplikasi::baru(vec![], Tema::Terang));
        let mut h = Harness::with(Setup::new().size(1100, 760), app);
        let tempel = |h: &mut Harness<Aplikasi>, teks, gambar| {
            clipboard::isi(teks, gambar);
            h.shortcut(Shortcut::command('v'));
            // Bukan `settle`: berkas yang menunggu dibaca menampilkan putaran tanpa henti.
            h.frame();
            h.app.berkas.len()
        };
        let kabar = "Tidak ada gambar di clipboard. File bisa ditarik ke jendela ini.";
        h.click(Role::TextInput, "Nama");
        // Excel menaruh teks dan gambar sekaligus.
        assert_eq!(tempel(&mut h, true, Some(PNG)), 1);
        assert_eq!(tempel(&mut h, false, None), 1);
        assert!(h.find(Role::Label, kabar).is_none());
        assert_eq!(tempel(&mut h, false, Some(PNG)), 2);
        assert_eq!(h.app.terpilih, 1);
        assert_eq!(isian(&h.app, 0), ["SITI"]);

        // Tanpa kotak isian: berkas baru masih menunggu dibaca.
        assert_eq!(tempel(&mut h, false, None), 2);
        assert!(h.find(Role::Label, kabar).is_some());
        assert_eq!(tempel(&mut h, false, Some(b"lain")), 3);
        clipboard::isi(false, Some(b"lewat tombol"));
        h.click(Role::Button, "Tempel gambar");
        assert_eq!(h.app.berkas.len(), 4);
    }

    #[test]
    fn halaman_pdf_kembali_beserta_gambarnya() {
        let mut uji = Uji::baru("pdf");
        let pdf = uji.foto("a.pdf", 8);
        let buka = |uji: &mut Uji| {
            uji.tambah(&pdf);
            let kerja = uji.app.ambil_tugas().unwrap();
            assert!(matches!(kerja.tugas, Tugas::BukaPdf(_)));
            let halaman = vec![Sumber::Foto(PathBuf::new()); 3];
            uji.app.terima_halaman(kerja.id, Ok(halaman));
        };
        buka(&mut uji);
        for n in [1u8, 2] {
            let mut hasil = hasil(&format!("hal. {n}"));
            hasil.halaman = Some([n].into());
            let kerja = uji.app.ambil_tugas().unwrap();
            uji.app.terima(kerja.id, kerja.kunci, Ok(hasil));
        }
        uji.app.bersihkan();
        buka(&mut uji);
        // Halaman ketiga belum sempat dibaca.
        assert_eq!(uji.nilai(), [isi("hal. 1"), isi("hal. 2"), None]);
        for (n, b) in uji.app.berkas[..2].iter().enumerate() {
            assert!(matches!(&b.gambar, Some(Gambar::Halaman(g)) if g[..] == [n as u8 + 1]));
        }
    }

    #[test]
    fn dibuang_selagi_diproses_lalu_ditambah_lagi() {
        let mut uji = Uji::baru("diproses");
        let foto = uji.foto("a.bmp", 8);
        uji.tambah(&foto);
        let kerja = uji.app.ambil_tugas().unwrap();
        uji.buang(0);
        uji.tambah(&foto);
        assert_eq!(uji.nilai(), [None]);
        uji.app.terima(kerja.id, kerja.kunci, Ok(hasil("A")));
        assert_eq!(uji.nilai(), [isi("A")]);
        assert!(!uji.baca("dibaca ulang"));
    }

    #[test]
    fn foto_bpkb_digabung_menurut_nama_file() {
        let mut uji = Uji::baru("buku");
        uji.tambah_foto(&[
            "01_bpkb_budi.bmp",
            "01_bpkb_sari.bmp",
            "02_bpkb_budi.bmp",
            "02_bpkb_sari.bmp",
        ]);
        let sari = [("Nomor Polisi", "B 2719 KXR"), ("Merk", "HONDA")];
        uji.baca_hasil("02_bpkb_sari.bmp", bpkb(&[("Nomor BPKB", "P05318846")]));
        uji.baca_hasil("01_bpkb_budi.bmp", bpkb(DEPAN));
        uji.baca_hasil("01_bpkb_sari.bmp", bpkb(&sari));
        uji.baca_hasil("02_bpkb_budi.bmp", bpkb(&[("Nomor Rangka", RANGKA)]));
        assert_eq!(
            daftar(&uji.app),
            [
                ("01_bpkb_budi.bmp", Some((1, 2))),
                ("02_bpkb_budi.bmp", Some((2, 2))),
                ("01_bpkb_sari.bmp", Some((1, 2))),
                ("02_bpkb_sari.bmp", Some((2, 2))),
            ]
        );
        for i in [0, 1] {
            assert_eq!(isian(&uji.app, i), ["D 1846 QZB", "TOYOTA", RANGKA, ""]);
        }
        assert_eq!(isian(&uji.app, 3), ["B 2719 KXR", "HONDA", "", "P05318846"]);
        // Yang dilihat tetap foto yang sama, walau letaknya berubah.
        assert_eq!(
            uji.app.berkas[uji.app.terpilih].nama,
            uji.app.berkas.last().unwrap().nama
        );
        // Satu baris Excel untuk satu buku, juga bila semuanya disalin sekaligus.
        assert_eq!(uji.app.per_jenis(), [(Jenis::Bpkb, vec![0, 2])]);
        let semua = uji.app.excel_sejenis(&[0, 2]);
        assert_eq!(semua.lines().count(), 3);
        assert!(semua.contains("=\"01_bpkb_budi.bmp, 02_bpkb_budi.bmp\""));
        let excel = salin_excel(&uji.app.isian(0), &[]);
        assert_eq!(excel.lines().count(), 1);
        for nilai in ["D 1846 QZB", "TOYOTA", RANGKA] {
            assert_eq!(excel.matches(nilai).count(), 1, "{nilai}");
        }
    }

    #[test]
    fn bpkb_yang_bertentangan_tidak_digabung_sendiri() {
        let mut uji = Uji::baru("tentang");
        uji.tambah_foto(&["01_bpkb_budi.bmp", "02_bpkb_budi.bmp"]);
        uji.baca_hasil("01_bpkb_budi.bmp", bpkb(DEPAN));
        uji.baca_hasil("02_bpkb_budi.bmp", bpkb(&[("Nomor Polisi", "B 2719 KXR")]));
        assert!(daftar(&uji.app).iter().all(|(_, letak)| letak.is_none()));
        // Pengguna tetap boleh menggabungkannya, tetapi bedanya terlihat.
        let (a, b) = (uji.id("01_bpkb_budi.bmp"), uji.id("02_bpkb_budi.bmp"));
        uji.app.gabungkan(a, b);
        assert!(daftar(&uji.app).iter().all(|(_, letak)| letak.is_some()));
        assert!(uji.app.perlu_dicek(0));
        let halaman = uji.app.letak_isian(0)[0].berkas;
        if let Status::Selesai { isian, .. } = &mut uji.app.berkas[halaman].status {
            isian[0].dicek = true;
        }
        assert!(!uji.app.perlu_dicek(0) && !uji.app.perlu_dicek(1));
        // Mengosongkan isian untuk mengetik ulang tidak menggantinya dengan nilai dari
        // halaman lain.
        uji.ketik(0, 0, "");
        assert_eq!(isian(&uji.app, 0)[0], "");
    }

    /// Lewat tombolnya, supaya bilah dan menunya ikut teruji.
    #[test]
    fn suntingan_tetap_ada_saat_bpkb_digabung_dan_dipisah() {
        let mut uji = Uji::baru("pisah");
        uji.tambah_foto(&["depan.bmp", "ktp.bmp", "belakang.bmp"]);
        uji.baca_hasil("belakang.bmp", bpkb(&[("Nomor Rangka", RANGKA)]));
        uji.baca_hasil("depan.bmp", bpkb(DEPAN));
        uji.baca_hasil("ktp.bmp", hasil("SITI"));
        // KTP tidak bisa ikut digabung.
        let (depan, ktp) = (uji.id("depan.bmp"), uji.id("ktp.bmp"));
        uji.app.gabungkan(depan, ktp);
        assert!(daftar(&uji.app).iter().all(|(_, letak)| letak.is_none()));

        let app = std::mem::replace(&mut uji.app, Aplikasi::baru(vec![], Tema::Terang));
        let mut h = Harness::with(Setup::new().size(1100, 760), app);
        h.click(Role::Label, "depan.bmp");
        h.click(Role::Button, "Gabungkan");
        h.settle();
        h.click(Role::MenuItem, "3. belakang.bmp");
        h.settle();
        assert_eq!(isian(&h.app, 0), ["D 1846 QZB", "TOYOTA", RANGKA, ""]);
        // Mengubah isian milik halaman lain, dan mengisi yang kosong.
        for (nama, tambahan) in [("Nomor Rangka", "X"), ("Nomor BPKB", "N08152647")] {
            h.click(Role::TextInput, nama);
            h.key(cpui::Key::End);
            h.type_text(tambahan);
        }
        let rangka = format!("{RANGKA}X");
        let lengkap = ["D 1846 QZB", "TOYOTA", &rangka, "N08152647"];
        assert_eq!(isian(&h.app, 1), lengkap);

        h.click(Role::Label, "belakang.bmp");
        h.click(Role::Button, "Pisahkan");
        h.settle();
        let nama: Vec<&str> = daftar(&h.app).into_iter().map(|(n, _)| n).collect();
        assert_eq!(nama, ["depan.bmp", "belakang.bmp", "ktp.bmp"]);
        assert_eq!(isian(&h.app, 1)[2], rangka);
        h.click(Role::Button, "Gabungkan");
        h.settle();
        h.click(Role::MenuItem, "1. depan.bmp");
        h.settle();
        assert_eq!(isian(&h.app, 0), lengkap);

        // Membuang satu halaman menyisakan halaman lainnya.
        let belakang = h.app.berkas.iter().position(|b| b.nama == "belakang.bmp");
        let id = h.app.berkas[belakang.unwrap()].id;
        h.app.buang(id);
        let i = h.app.berkas.iter().position(|b| b.nama == "depan.bmp");
        assert_eq!(isian(&h.app, i.unwrap())[0], "D 1846 QZB");
        assert_eq!(h.app.letak_di_buku(i.unwrap()), None);
    }
}
