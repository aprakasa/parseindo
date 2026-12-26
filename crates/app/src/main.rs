// Tanpa jendela konsol di versi rilis.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod buku;
mod gambar;
mod ingatan;
mod menu;
mod mesin;
mod salin;
mod tema;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::base::StyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, Selectable, Sizable, TitleBar, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use parseindo_ocr::dokumen::{Dokumen, Field, Jenis, gabung_bpkb};
use parseindo_ocr::sumber::{self, Sumber};

use gambar::Gambar;
use ingatan::{Ingatan, Kunci};
use mesin::Hasil;
use salin::{sel_excel, tabel_excel, tabel_kk};
use tema::{Tema, warna_peringatan};

#[derive(Clone)]
struct Isian {
    nama: &'static str,
    input: Entity<InputState>,
    /// Sebelum diubah pengguna.
    awal: SharedString,
    catatan: Option<&'static str>,
    perlu_dicek: bool,
}

fn field_dari(isian: &[Isian], cx: &App) -> Vec<Field> {
    isian
        .iter()
        .map(|f| Field {
            nama: f.nama,
            nilai: f.input.read(cx).value().to_string(),
            catatan: f.catatan,
        })
        .collect()
}

enum Status {
    Antre,
    Selesai {
        jenis: Jenis,
        isian: Vec<Isian>,
        /// Per anggota keluarga; hanya terisi untuk KK.
        anggota: Vec<Vec<Isian>>,
        teks: SharedString,
        peringatan: Option<&'static str>,
    },
    Gagal(SharedString),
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
    nama: SharedString,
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

/// Bagian lebar jendela untuk daftar berkas dan gambar.
const LEBAR_KIRI: f32 = 0.45;
const ZOOM: std::ops::RangeInclusive<f32> = 0.25..=6.0;

/// Satu pekerjaan yang diambil dari antrean.
struct Kerja {
    id: usize,
    kunci: Option<Kunci>,
    tugas: Tugas,
}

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

    /// Nama isian yang kosong atau diragukan.
    fn isian_perlu_dicek(&self) -> Vec<String> {
        let Status::Selesai { isian, anggota, .. } = &self.status else {
            return vec![];
        };
        let kartu = isian
            .iter()
            .filter(|f| f.perlu_dicek)
            .map(|f| f.nama.to_owned());
        let anggota = anggota.iter().enumerate().flat_map(|(n, a)| {
            a.iter()
                .filter(|f| f.perlu_dicek)
                .map(move |f| format!("{} anggota {}", f.nama, n + 1))
        });
        kartu.chain(anggota).collect()
    }

    /// Hasil baca beserta perubahan pengguna, untuk dipakai lagi tanpa OCR.
    fn hasil(&self, cx: &App) -> Option<Hasil> {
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
        Some(Hasil {
            dokumen: Dokumen {
                jenis: *jenis,
                field: field_dari(isian, cx),
                anggota: anggota.iter().map(|a| field_dari(a, cx)).collect(),
            },
            teks: teks.to_string(),
            peringatan: *peringatan,
            halaman: match &self.gambar {
                Some(Gambar::Halaman(jpeg)) => Some(jpeg.clone()),
                _ => None,
            },
        })
    }
}

/// Gambar berkas yang sedang dilihat.
struct Tampil {
    id: usize,
    /// Kosong selama masih dibuka, atau bila gambarnya tidak bisa dibuka.
    gambar: Option<Arc<RenderImage>>,
    /// Pembukaannya batal bila berkas lain keburu dipilih.
    _tugas: Task<()>,
}

struct Aplikasi {
    berkas: Vec<Berkas>,
    ingatan: Ingatan,
    tampil: Option<Tampil>,
    terpilih: usize,
    id_berikut: usize,
    tampil_teks: bool,
    /// 1.0 berarti gambar selebar panel.
    zoom: f32,
    gulir_daftar: ScrollHandle,
    /// Antrean sedang berjalan.
    bekerja: bool,
    tema: Tema,
}

impl Aplikasi {
    fn baru(awal: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut app = Self {
            berkas: vec![],
            ingatan: Ingatan::default(),
            tampil: None,
            terpilih: 0,
            id_berikut: 0,
            tampil_teks: false,
            zoom: 1.0,
            gulir_daftar: ScrollHandle::new(),
            bekerja: false,
            tema: Tema::muat(),
        };
        app.tema.terapkan(window, cx);
        cx.observe_window_appearance(window, |_, window, cx| {
            // Ditunda karena gpui mewarnai ulang bilah judul setelah panggilan ini.
            cx.spawn_in(window, async move |app, cx| {
                app.update_in(cx, |app, window, cx| app.tema.terapkan(window, cx))
            })
            .detach();
        })
        .detach();
        app.tambah(awal, window, cx);
        app
    }

    fn id_baru(&mut self) -> usize {
        self.id_berikut += 1;
        self.id_berikut
    }

    fn tambah(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let pertama = self.berkas.len();
        for path in paths {
            let nama = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let foto = sumber::gambar(&path);
            let tugas = if foto {
                Some(Tugas::Baca(Sumber::Foto(path.clone())))
            } else {
                sumber::pdf(&path).then(|| Tugas::BukaPdf(path.clone()))
            };
            let id = self.id_baru();
            let berkas = Berkas {
                id,
                asal: id,
                kunci: Kunci::baru(&path),
                nama: nama.into(),
                gambar: foto.then_some(Gambar::Foto(path)),
                status: if tugas.is_some() {
                    Status::Antre
                } else {
                    Status::Gagal(
                        "Jenis berkas ini belum didukung. Pakai PDF, JPG, PNG, WEBP, atau BMP."
                            .into(),
                    )
                },
                tugas,
                buku: None,
                dipisah: false,
            };
            self.berkas.push(berkas);
        }
        if self.berkas.len() > pertama {
            self.terpilih = pertama;
            self.gulir_daftar.scroll_to_item(pertama);
            self.tampil_teks = false;
            self.pulihkan(window, cx);
            self.jalankan(window, cx);
            cx.notify();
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

    /// OCR sudah memakai semua inti CPU, jadi antrean dikerjakan satu per satu.
    /// Berkas yang dibersihkan otomatis keluar dari antrean.
    fn jalankan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bekerja {
            return;
        }
        self.bekerja = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let tugas = this.update(cx, |app, _| {
                    let tugas = app.ambil_tugas();
                    app.bekerja = tugas.is_some();
                    tugas
                });
                let Ok(Some(Kerja { id, kunci, tugas })) = tugas else {
                    break;
                };
                match tugas {
                    Tugas::BukaPdf(path) => {
                        let hasil = cx
                            .background_spawn(async move { Sumber::buka(&path) })
                            .await;
                        this.update_in(cx, |app, window, cx| {
                            app.terima_halaman(id, hasil, window, cx)
                        })
                        .ok();
                    }
                    Tugas::Baca(sumber) => {
                        let hasil = cx
                            .background_spawn(async move { mesin::proses(&sumber) })
                            .await;
                        this.update_in(cx, |app, window, cx| {
                            app.terima(id, kunci, hasil, window, cx)
                        })
                        .ok();
                    }
                }
            }
        })
        .detach();
    }

    /// Mengganti satu baris PDF di daftar dengan halaman-halamannya.
    fn terima_halaman(
        &mut self,
        id: usize,
        hasil: anyhow::Result<Vec<Sumber>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        cx.notify();
        let halaman = match hasil {
            Ok(h) => h,
            Err(e) => {
                self.berkas[i].status = Status::Gagal(format!("{e:#}").into());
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
                    format!("{nama} (hal. {} dari {jumlah})", n + 1).into()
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
        self.pulihkan(window, cx);
    }

    fn terima(
        &mut self,
        id: usize,
        kunci: Option<Kunci>,
        hasil: anyhow::Result<Hasil>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(i) = self.berkas.iter().position(|b| b.id == id) {
            self.isi(i, hasil, window, cx);
        } else if let (Some(kunci), Ok(hasil)) = (kunci, hasil) {
            // Berkasnya dibuang selagi diproses.
            self.ingatan.simpan(kunci, hasil);
        }
        self.pulihkan(window, cx);
    }

    /// Mengisi berkas dalam antrean yang hasilnya sudah ada: pernah dibuang dari daftar,
    /// atau file yang sama masih ada di daftar.
    fn pulihkan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                .find_map(|b| b.hasil(cx))
                .or_else(|| self.ingatan.ambil(kunci));
            if let Some(hasil) = hasil {
                self.berkas[i].tugas = None;
                self.isi(i, Ok(hasil), window, cx);
            }
        }
        self.kelompokkan(cx);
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

    /// Menggabungkan foto BPKB yang namanya hanya berbeda nomor halaman.
    fn kelompokkan(&mut self, cx: &mut Context<Self>) {
        let nomor = |app: &Self, i: usize| app.berkas[i].halaman_bpkb().map(|(_, _, n)| n);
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
                        let field =
                            |i: usize| app.berkas[i].bpkb().map(|isian| field_dari(isian, cx));
                        nomor(app, m) != nomor(app, n)
                            && matches!((field(m), field(n)),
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
        cx.notify();
    }

    /// Menjadikan buku berkas `i` dan `j` satu, dan menaruh semua fotonya berurutan.
    fn satukan(&mut self, i: usize, j: usize) {
        let mut letak = self.sebuku(i);
        letak.extend(
            self.sebuku(j)
                .into_iter()
                .filter(|n| !letak.contains(n))
                .collect::<Vec<_>>(),
        );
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
    fn gabungkan(&mut self, id: usize, id_lain: usize, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    /// Mengeluarkan satu foto dari bukunya.
    fn pisahkan(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        let sebuku = self.sebuku(i);
        self.berkas[i].buku = None;
        self.berkas[i].dipisah = true;
        // Tepat di bawah sisa bukunya.
        self.pindahkan(&[id], sebuku.last().copied().unwrap_or(i));
        cx.notify();
    }

    /// Isian yang ditampilkan untuk berkas `i`, beserta letak berkas asalnya. Untuk BPKB
    /// yang digabung, tiap isian memakai kotak milik salah satu halamannya, jadi
    /// perubahan pengguna tetap ada walau halamannya ditambah atau dipisahkan.
    fn isian(&self, i: usize, cx: &App) -> Vec<(usize, Isian)> {
        let Status::Selesai { isian, .. } = &self.berkas[i].status else {
            return vec![];
        };
        let sebuku = self.sebuku(i);
        let halaman: Vec<&[Isian]> = sebuku
            .iter()
            .filter_map(|&n| self.berkas[n].bpkb())
            .collect();
        if sebuku.len() < 2 || halaman.len() != sebuku.len() {
            return isian.iter().map(|f| (i, f.clone())).collect();
        }
        // Halamannya dipilih dari hasil baca awal. Kalau dari isi sekarang, kotaknya bisa
        // berganti saat pengguna mengosongkannya untuk mengetik ulang.
        let kosong = |nama: &str| {
            let mut sama = halaman.iter().flat_map(|h| *h).filter(|f| f.nama == nama);
            sama.all(|f| f.awal.is_empty())
        };
        let field: Vec<Vec<Field>> = halaman
            .iter()
            .map(|h| {
                let mut field = field_dari(h, cx);
                for (f, isian) in field.iter_mut().zip(*h) {
                    if !kosong(f.nama) {
                        f.nilai = isian.awal.to_string();
                    }
                }
                field
            })
            .collect();
        gabung_bpkb(&field)
            .into_iter()
            .filter_map(|(n, f)| {
                let asal = halaman[n].iter().find(|a| a.nama == f.nama)?;
                let isian = Isian {
                    catatan: f.catatan,
                    perlu_dicek: f.perlu_dicek(),
                    ..asal.clone()
                };
                Some((sebuku[n], isian))
            })
            .collect()
    }

    /// Nama isian berkas `i` yang harus dicek. Di BPKB yang digabung, tiap isian hanya
    /// dihitung di halaman asalnya.
    fn isian_perlu_dicek(&self, i: usize, cx: &App) -> Vec<String> {
        if self.sebuku(i).len() < 2 {
            return self.berkas[i].isian_perlu_dicek();
        }
        self.isian(i, cx)
            .into_iter()
            .filter(|(n, f)| *n == i && f.perlu_dicek)
            .map(|(_, f)| f.nama.to_owned())
            .collect()
    }

    fn perlu_dicek(&self, i: usize, cx: &App) -> bool {
        let gambar_buruk = matches!(
            self.berkas[i].status,
            Status::Selesai {
                peringatan: Some(_),
                ..
            }
        );
        gambar_buruk || !self.isian_perlu_dicek(i, cx).is_empty()
    }
    fn isi(
        &mut self,
        i: usize,
        hasil: anyhow::Result<Hasil>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let berkas = &mut self.berkas[i];
        let mut isian = |field: Vec<Field>| -> Vec<Isian> {
            field
                .into_iter()
                .map(|f| Isian {
                    nama: f.nama,
                    perlu_dicek: f.perlu_dicek(),
                    catatan: f.catatan,
                    awal: f.nilai.clone().into(),
                    input: cx.new(|cx| InputState::new(window, cx).default_value(f.nilai)),
                })
                .collect()
        };
        berkas.status = match hasil {
            Ok(h) => {
                if let Some(jpeg) = h.halaman {
                    berkas.gambar = Some(Gambar::Halaman(jpeg));
                }
                Status::Selesai {
                    jenis: h.dokumen.jenis,
                    isian: isian(h.dokumen.field),
                    anggota: h.dokumen.anggota.into_iter().map(&mut isian).collect(),
                    teks: h.teks.into(),
                    peringatan: h.peringatan,
                }
            }
            Err(e) => Status::Gagal(format!("{e:#}").into()),
        };
        cx.notify();
    }

    /// Mengeluarkan satu baris dari daftar; file aslinya tidak disentuh. Bila sedang
    /// diproses, hasilnya nanti masuk ke ingatan.
    fn buang(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        let berkas = self.berkas.remove(i);
        self.ingat(berkas, cx);
        if i == self.terpilih {
            self.tampil_teks = false;
        }
        self.terpilih = terpilih_setelah_buang(self.terpilih, i, self.berkas.len());
        cx.notify();
    }

    fn bersihkan(&mut self, cx: &mut Context<Self>) {
        for berkas in std::mem::take(&mut self.berkas) {
            self.ingat(berkas, cx);
        }
        self.terpilih = 0;
        cx.notify();
    }

    fn ingat(&mut self, berkas: Berkas, cx: &App) {
        if let Some(hasil) = berkas.hasil(cx)
            && let Some(kunci) = berkas.kunci
        {
            self.ingatan.simpan(kunci, hasil);
        }
    }

    /// Membuka gambar berkas yang dilihat, dan melepas gambar sebelumnya dari memori.
    fn siapkan_gambar(&mut self, cx: &mut Context<Self>) {
        let perlu = self
            .berkas
            .get(self.terpilih)
            .and_then(|b| Some((b.id, b.gambar.clone()?)));
        if self.tampil.as_ref().map(|t| t.id) == perlu.as_ref().map(|(id, _)| *id) {
            return;
        }
        self.tampil = perlu.map(|(id, gambar)| {
            let svg = cx.svg_renderer();
            let buka = cx.background_spawn(async move { gambar.buka(svg) });
            Tampil {
                id,
                gambar: None,
                _tugas: cx.spawn(async move |app, cx| {
                    let gambar = buka.await.ok();
                    app.update(cx, |app, cx| {
                        if let Some(t) = app.tampil.as_mut().filter(|t| t.id == id) {
                            t.gambar = gambar;
                            cx.notify();
                        }
                    })
                    .ok();
                }),
            }
        });
    }
    fn pilih_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pilihan = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Pilih foto atau PDF dokumen".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = pilihan.await {
                this.update_in(cx, |app, window, cx| app.tambah(paths, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Semua field yang terisi sebagai "Nama: nilai", termasuk perubahan pengguna.
    fn salin_semua(isian: &[Isian], anggota: &[Vec<Isian>], cx: &App) -> String {
        let bagian = |isian: &[Isian]| {
            isian
                .iter()
                .map(|f| (f.nama, f.input.read(cx).value()))
                .filter(|(_, v)| !v.is_empty())
                .map(|(n, v)| format!("{n}: {v}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut hasil = bagian(isian);
        for (i, a) in anggota.iter().enumerate() {
            hasil.push_str(&format!("\n\nAnggota {}\n{}", i + 1, bagian(a)));
        }
        hasil
    }

    fn salin_excel(isian: &[Isian], anggota: &[Vec<Isian>], cx: &App) -> String {
        let nilai = |isian: &[Isian]| -> Vec<(&'static str, String)> {
            isian
                .iter()
                .map(|f| (f.nama, f.input.read(cx).value().to_string()))
                .collect()
        };
        if anggota.is_empty() {
            let sel: Vec<String> = nilai(isian).iter().map(|(_, v)| sel_excel(v)).collect();
            sel.join("\t")
        } else {
            let anggota: Vec<_> = anggota.iter().map(|a| nilai(a)).collect();
            tabel_kk(&nilai(isian), &anggota)
        }
    }
    fn kepala(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .px_4()
            .py_2()
            .gap_2()
            .justify_between()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Diproses di komputer ini. Isi dokumen tidak disimpan."),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(h_flex().gap_1().children(Tema::SEMUA.map(|t| {
                        Button::new(("tema", t as usize))
                            .ghost()
                            .small()
                            .icon(t.ikon())
                            .tooltip(t.keterangan())
                            .selected(self.tema == t)
                            .toggled(self.tema == t)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.tema = t;
                                t.terapkan(window, cx);
                                t.simpan();
                                cx.notify();
                            }))
                    })))
                    .child(
                        Button::new("buka")
                            .primary()
                            .small()
                            .icon(IconName::Plus)
                            .label("Pilih berkas")
                            .on_click(cx.listener(|app, _, window, cx| app.pilih_file(window, cx))),
                    ),
            )
    }

    fn kosong(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("area-drop")
            .flex_1()
            .m_6()
            .gap_2()
            .items_center()
            .justify_center()
            .rounded(cx.theme().radius)
            .border_2()
            .border_dashed()
            .border_color(cx.theme().border)
            .cursor_pointer()
            .hover(|s| s.bg(cx.theme().muted))
            .on_click(cx.listener(|app, _, window, cx| app.pilih_file(window, cx)))
            .child(div().text_xl().child("Tarik foto atau PDF dokumen ke sini"))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("KTP, KK, akta kelahiran, SIM, STNK, BPKB, NPWP, BPJS, dan paspor diurai per field."),
            )
    }

    /// Jumlah berkas yang dimasukkan dan keadaannya, misalnya
    /// "3 berkas (5 halaman) · 1 diproses · 2 perlu dicek".
    fn ringkasan(&self, cx: &App) -> String {
        let hitung = |f: &dyn Fn(&Berkas) -> bool| self.berkas.iter().filter(|b| f(b)).count();
        let perlu_dicek = (0..self.berkas.len())
            .filter(|&i| self.perlu_dicek(i, cx))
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

    fn daftar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .flex_none()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .pl_4()
                    .pr_2()
                    .pt_2()
                    .gap_2()
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_semibold()
                            .child(self.ringkasan(cx)),
                    )
                    .child(
                        Button::new("bersihkan")
                            .ghost()
                            .small()
                            .label("Bersihkan")
                            .tooltip("Buang semua dari daftar")
                            .on_click(cx.listener(|app, _, _, cx| app.bersihkan(cx))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .child(self.isi_daftar(cx))
                    .vertical_scrollbar(&self.gulir_daftar),
            )
    }

    fn isi_daftar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("daftar")
            .max_h(px(180.))
            .overflow_y_scroll()
            .track_scroll(&self.gulir_daftar)
            .p_2()
            .gap_1()
            .children(self.berkas.iter().enumerate().map(|(i, b)| {
                // Label pendek di daftar, dan penjelasannya saat kursor di atasnya.
                let redup = cx.theme().muted_foreground;
                let letak_di_buku = self.letak_di_buku(i);
                let (label, warna, penjelasan): (SharedString, Hsla, Option<SharedString>) =
                    match &b.status {
                        Status::Antre => ("memproses".into(), redup, None),
                        Status::Gagal(pesan) => {
                            ("gagal".into(), cx.theme().danger, Some(pesan.clone()))
                        }
                        Status::Selesai {
                            jenis,
                            peringatan: Some(pesan),
                            ..
                        } => (
                            label_kurang_jelas(*jenis).into(),
                            warna_peringatan(cx),
                            Some((*pesan).into()),
                        ),
                        Status::Selesai { jenis, .. } => {
                            let dicek = self.isian_perlu_dicek(i, cx);
                            if dicek.is_empty() {
                                let label = match letak_di_buku {
                                    Some((n, dari)) => format!("BPKB {n}/{dari}").into(),
                                    None => jenis.nama().into(),
                                };
                                (label, redup, None)
                            } else {
                                (
                                    format!("{} perlu dicek", dicek.len()).into(),
                                    warna_peringatan(cx),
                                    Some(ringkas_nama(&dicek).into()),
                                )
                            }
                        }
                    };
                h_flex()
                    .id(("berkas", b.id))
                    .px_2()
                    .py_1()
                    .gap_2()
                    .justify_between()
                    .text_sm()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .when(i == self.terpilih, |s| s.bg(cx.theme().list_active))
                    .hover(|s| s.bg(cx.theme().muted))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.terpilih = i;
                        app.tampil_teks = false;
                        cx.notify();
                    }))
                    .flex_none()
                    .child(
                        div()
                            .w(px(28.))
                            .flex_none()
                            .text_right()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("{}.", i + 1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(letak_di_buku.is_some_and(|(n, _)| n > 1), |s| s.pl_3())
                            .child(b.nama.clone()),
                    )
                    .child(
                        div()
                            .id(("label", b.id))
                            .flex_none()
                            .text_color(warna)
                            .child(label)
                            .when_some(penjelasan, |s, isi| {
                                s.tooltip(move |window, cx| {
                                    Tooltip::new(isi.clone()).build(window, cx)
                                })
                            }),
                    )
                    .child({
                        let id = b.id;
                        Button::new(("buang", id))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Buang dari daftar")
                            .on_click(cx.listener(move |app, _, _, cx| {
                                // Jangan sampai ikut memilih baris yang dibuang.
                                cx.stop_propagation();
                                app.buang(id, cx);
                            }))
                    })
            }))
    }

    /// Halaman keberapa dari berapa, bila fotonya bagian dari BPKB yang digabung.
    fn letak_di_buku(&self, i: usize) -> Option<(usize, usize)> {
        let sebuku = self.sebuku(i);
        let n = sebuku.iter().position(|&j| j == i)? + 1;
        (sebuku.len() > 1).then_some((n, sebuku.len()))
    }

    /// Keterangan halaman BPKB, dengan tombol untuk menggabungkan dan memisahkan.
    fn bilah_bpkb(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = self.berkas[i].id;
        let sebuku = self.sebuku(i);
        // Satu pilihan untuk tiap buku lain.
        let mut lain: Vec<(usize, SharedString)> = vec![];
        for (n, b) in self.berkas.iter().enumerate() {
            let halaman = self.sebuku(n);
            if b.bpkb().is_none() || sebuku.contains(&n) || halaman[0] != n {
                continue;
            }
            let nama = match halaman.len() {
                1 => format!("{}. {}", n + 1, b.nama),
                jumlah => format!("{}. {} ({jumlah} halaman)", n + 1, b.nama),
            };
            lain.push((b.id, nama.into()));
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
        let app = cx.entity();
        h_flex()
            .flex_none()
            .px_4()
            .py_2()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_sm()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(cx.theme().muted_foreground)
                    .child(keterangan),
            )
            .when(sebuku.len() > 1, |s| {
                s.child(
                    Button::new(("pisahkan", id))
                        .ghost()
                        .small()
                        .label("Pisahkan")
                        .tooltip("Keluarkan halaman ini dari gabungan")
                        .on_click(cx.listener(move |app, _, _, cx| app.pisahkan(id, cx))),
                )
            })
            .when(!lain.is_empty(), |s| {
                s.child(
                    Button::new(("gabungkan", id))
                        .small()
                        .label("Gabungkan")
                        .dropdown_menu(move |menu, _, _| {
                            lain.iter()
                                .fold(menu.max_w(px(360.)), |menu, (id_lain, nama)| {
                                    let (app, id_lain) = (app.clone(), *id_lain);
                                    menu.item(PopupMenuItem::new(nama.clone()).on_click(
                                        move |_, _, cx| {
                                            app.update(cx, |app, cx| app.gabungkan(id, id_lain, cx))
                                        },
                                    ))
                                })
                        }),
                )
            })
    }

    fn perbesar(&mut self, kali: f32, cx: &mut Context<Self>) {
        self.zoom = (self.zoom * kali).clamp(*ZOOM.start(), *ZOOM.end());
        cx.notify();
    }

    fn panel_gambar(
        &self,
        berkas: &Berkas,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Dikurangi jarak tepi 16 px di kedua sisi dan garis pembatas panel.
        let lebar = window.viewport_size().width * LEBAR_KIRI - px(33.);
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                h_flex()
                    .flex_none()
                    .px_4()
                    .py_2()
                    .gap_1()
                    .justify_end()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("perkecil")
                            .ghost()
                            .small()
                            .icon(IconName::Minus)
                            .tooltip("Perkecil")
                            .disabled(self.zoom <= *ZOOM.start())
                            .on_click(cx.listener(|app, _, _, cx| app.perbesar(0.8, cx))),
                    )
                    .child(
                        Button::new("pas-lebar")
                            .ghost()
                            .small()
                            .label(format!("{:.0}%", self.zoom * 100.0))
                            .tooltip("Kembali selebar panel")
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.zoom = 1.0;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("perbesar")
                            .ghost()
                            .small()
                            .icon(IconName::Plus)
                            .tooltip("Perbesar")
                            .disabled(self.zoom >= *ZOOM.end())
                            .on_click(cx.listener(|app, _, _, cx| app.perbesar(1.25, cx))),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    h_flex()
                        .size_full()
                        .p_4()
                        .items_center()
                        .justify_center()
                        // Tinggi mengikuti rasio gambar.
                        .when_some(
                            self.tampil.as_ref().and_then(|t| t.gambar.clone()),
                            |s, g| s.child(img(g).flex_none().w(lebar * self.zoom)),
                        )
                        .overflow_scrollbar()
                        // Posisi gulir tersendiri untuk tiap berkas.
                        .id(("gulir-gambar", berkas.id)),
                ),
            )
    }

    fn panel_hasil(&self, letak: usize, cx: &mut Context<Self>) -> AnyElement {
        let berkas = &self.berkas[letak];
        match &berkas.status {
            Status::Antre => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Spinner::new())
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child("Membaca dokumen"),
                )
                .into_any_element(),
            Status::Gagal(pesan) => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .p_6()
                .child(div().text_color(cx.theme().danger).child(pesan.clone()))
                .into_any_element(),
            Status::Selesai {
                jenis,
                anggota,
                teks,
                peringatan,
                ..
            } => {
                let isian: Vec<Isian> = self.isian(letak, cx).into_iter().map(|(_, f)| f).collect();
                let mentah = self.tampil_teks || isian.is_empty();
                let semua = (isian.clone(), anggota.clone());
                let semua_excel = semua.clone();
                let id = berkas.id;

                let bilah = h_flex()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .justify_between()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(div().font_semibold().child(jenis.nama()))
                    .child(
                        h_flex()
                            .gap_2()
                            .when(!isian.is_empty(), |s| {
                                s.child(
                                    Button::new("ganti-tampilan")
                                        .ghost()
                                        .small()
                                        .label(if mentah { "Lihat field" } else { "Lihat teks" })
                                        .on_click(cx.listener(|app, _, _, cx| {
                                            app.tampil_teks = !app.tampil_teks;
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(mentah, |s| {
                                s.child(
                                    Clipboard::new(("salin-tabel", id))
                                        .small()
                                        .label("Salin untuk Excel")
                                        .tooltip("Baris dan kolom mengikuti gambar")
                                        .value(tabel_excel(teks)),
                                )
                                .child(
                                    Clipboard::new(("salin-teks", id))
                                        .small()
                                        .label("Salin teks")
                                        .value(teks.clone()),
                                )
                            })
                            .when(!mentah, |s| {
                                s.child(
                                    Clipboard::new(("salin-excel", id))
                                        .small()
                                        .label("Salin untuk Excel")
                                        .tooltip(if anggota.is_empty() {
                                            "Satu baris, tiap field satu kolom"
                                        } else {
                                            "Data kartu di atas, lalu tabel anggota keluarga"
                                        })
                                        .value_fn(move |_, cx| {
                                            Self::salin_excel(&semua_excel.0, &semua_excel.1, cx)
                                                .into()
                                        }),
                                )
                                .child(
                                    Clipboard::new(("salin-semua", id))
                                        .small()
                                        .label("Salin semua")
                                        .value_fn(move |_, cx| {
                                            Self::salin_semua(&semua.0, &semua.1, cx).into()
                                        }),
                                )
                            }),
                    );

                let isi = if mentah {
                    v_flex()
                        .p_4()
                        .gap_1()
                        .children(teks.lines().map(|b| div().child(b.replace('\t', "    "))))
                } else {
                    v_flex()
                        .p_4()
                        .gap_2()
                        .children(
                            isian
                                .iter()
                                .enumerate()
                                .map(|(i, f)| baris_isian(f, f.nama.into(), id * 1000 + i, cx)),
                        )
                        .children(anggota.iter().enumerate().map(|(n, a)| {
                            v_flex()
                                .pt_4()
                                .gap_2()
                                .child(
                                    div()
                                        .pb_1()
                                        .border_b_1()
                                        .border_color(cx.theme().border)
                                        .font_semibold()
                                        .child(format!("Anggota {} dari {}", n + 1, anggota.len())),
                                )
                                .children(a.iter().enumerate().map(|(i, f)| {
                                    // Tanpa nomornya, semua anggota terdengar sama di pembaca layar.
                                    let nama = format!("{} anggota {}", f.nama, n + 1);
                                    baris_isian(f, nama.into(), id * 1000 + (n + 1) * 30 + i, cx)
                                }))
                        }))
                };
                v_flex()
                    .size_full()
                    .child(bilah)
                    .when(*jenis == Jenis::Bpkb, |s| {
                        s.child(self.bilah_bpkb(letak, cx))
                    })
                    .when_some(*peringatan, |s, pesan| {
                        s.child(
                            h_flex()
                                .flex_none()
                                .px_4()
                                .py_2()
                                .gap_2()
                                .border_b_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().warning.opacity(0.12))
                                .text_sm()
                                .child(
                                    Icon::new(IconName::TriangleAlert)
                                        .small()
                                        .flex_none()
                                        .text_color(warna_peringatan(cx)),
                                )
                                .child(div().flex_1().min_w_0().child(pesan)),
                        )
                    })
                    .child(
                        div().flex_1().min_h_0().child(
                            div()
                                .size_full()
                                .child(isi)
                                .overflow_y_scrollbar()
                                .id(("gulir-hasil", id)),
                        ),
                    )
                    .into_any_element()
            }
        }
    }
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

/// Satu baris: label, kotak isian, tombol salin, dan alasan bila perlu dicek.
/// `nama` dibacakan oleh pembaca layar.
fn baris_isian(f: &Isian, nama: SharedString, id: usize, cx: &App) -> impl IntoElement + use<> {
    let input = f.input.clone();
    v_flex()
        .gap_0p5()
        .child(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .w(px(140.))
                        .flex_none()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(f.nama),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&f.input).small().aria_label(nama.clone())),
                )
                .child(
                    Clipboard::new(("salin", id))
                        .accessibility_label(format!("Salin {nama}"))
                        .value_fn(move |_, cx| input.read(cx).value()),
                ),
        )
        .when_some(f.catatan, |s, catatan| {
            s.child(
                div()
                    .pl(px(148.))
                    .text_xs()
                    .text_color(if f.perlu_dicek {
                        warna_peringatan(cx)
                    } else {
                        cx.theme().muted_foreground
                    })
                    .child(if f.perlu_dicek {
                        format!("Perlu dicek: {catatan}")
                    } else {
                        catatan.to_owned()
                    }),
            )
        })
}

impl Render for Aplikasi {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.siapkan_gambar(cx);
        let isi = match self.berkas.get(self.terpilih) {
            None => self.kosong(cx).into_any_element(),
            Some(b) => h_flex()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .child(
                    v_flex()
                        .w(relative(LEBAR_KIRI))
                        .flex_none()
                        .min_h_0()
                        .border_r_1()
                        .border_color(cx.theme().border)
                        .child(self.daftar(cx))
                        .child(self.panel_gambar(b, window, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .child(self.panel_hasil(self.terpilih, cx)),
                )
                .into_any_element(),
        };

        let target = cx.theme().drop_target;
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(target))
            .on_drop(cx.listener(|app, paths: &ExternalPaths, window, cx| {
                app.tambah(paths.paths().to_vec(), window, cx)
            }))
            // Sebagian desktop Linux, misalnya GNOME, tidak menggambar bilah judul sendiri.
            .when(
                matches!(window.window_decorations(), Decorations::Client { .. }),
                |s| s.child(TitleBar::new().child(JUDUL)),
            )
            .child(self.kepala(cx))
            .child(isi)
    }
}

const JUDUL: &str = concat!("Parseindo ", env!("CARGO_PKG_VERSION"));

fn main() {
    let awal: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    application().with_assets(tema::Aset).run(move |cx| {
        init(cx);
        if cfg!(target_os = "macos") {
            menu::pasang(cx);
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let opsi = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1100.), px(760.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some(JUDUL.into()),
                ..Default::default()
            }),
            // Mencocokkan jendela dengan parseindo.desktop di Linux.
            app_id: Some("parseindo".into()),
            ..Default::default()
        };
        // Model dimuat dari sekarang supaya berkas pertama tidak menunggu.
        cx.background_spawn(async { mesin::siapkan() }).detach();
        open_window(opsi, cx, move |window, cx| {
            cx.new(|cx| Aplikasi::baru(awal, window, cx))
        })
        .detach_and_log_err(cx);
    });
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

/// Menjalankan aplikasi tanpa jendela. OCR-nya diganti hasil karangan lewat `terima`.
#[cfg(test)]
mod tes_antrean {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    // Bukan `super::*`: isinya termasuk makro `test` milik gpui, yang menutupi `#[test]` biasa.
    use gpui_kit::{
        Context, Entity, Keystroke, OwnedMenuItem, TestAppContext, VisualTestContext, Window, init,
    };
    use parseindo_ocr::dokumen::{Dokumen, Field, Jenis};

    use super::{Aplikasi, Gambar, Hasil, Status, Sumber, Tugas};

    struct Uji {
        app: Entity<Aplikasi>,
        cx: VisualTestContext,
        folder: PathBuf,
    }

    impl Drop for Uji {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.folder).ok();
        }
    }

    impl Uji {
        fn baru(nama: &str, cx: &mut TestAppContext) -> Self {
            cx.update(init);
            let folder =
                std::env::temp_dir().join(format!("parseindo-{nama}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let window = cx.add_window(|window, cx| {
                let mut app = Aplikasi::baru(vec![], window, cx);
                // Antrean tidak dijalankan sendiri, supaya tesnya tidak memanggil OCR.
                app.bekerja = true;
                app
            });
            Self {
                app: window.root(cx).unwrap(),
                cx: VisualTestContext::from_window(window.into(), cx),
                folder,
            }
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

        fn ubah<T>(
            &mut self,
            f: impl FnOnce(&mut Aplikasi, &mut Window, &mut Context<Aplikasi>) -> T,
        ) -> T {
            let hasil = self.app.update_in(&mut self.cx, f);
            self.cx.run_until_parked();
            hasil
        }

        fn tambah(&mut self, path: &Path) {
            let paths = vec![path.to_owned()];
            self.ubah(|app, window, cx| app.tambah(paths, window, cx));
        }

        /// Mengerjakan satu tugas dengan hasil karangan. `false` bila antreannya kosong.
        fn baca(&mut self, nilai: &str) -> bool {
            let hasil = Ok(hasil(nilai));
            self.ubah(|app, window, cx| {
                let Some(kerja) = app.ambil_tugas() else {
                    return false;
                };
                app.terima(kerja.id, kerja.kunci, hasil, window, cx);
                true
            })
        }

        /// Seperti `baca`, untuk berkas tertentu.
        fn baca_hasil(&mut self, nama: &str, hasil: Hasil) {
            self.ubah(|app, window, cx| {
                let berkas = app.berkas.iter_mut().find(|b| b.nama == nama).unwrap();
                let kerja = berkas.ambil_tugas().unwrap();
                app.terima(kerja.id, kerja.kunci, Ok(hasil), window, cx);
            });
        }

        fn daftar(&mut self) -> Vec<(String, Option<(usize, usize)>)> {
            self.ubah(|app, _, _| {
                (0..app.berkas.len())
                    .map(|i| (app.berkas[i].nama.to_string(), app.letak_di_buku(i)))
                    .collect()
            })
        }

        /// Isian yang ditampilkan untuk berkas ke-`i`.
        fn isian(&mut self, i: usize) -> Vec<String> {
            self.ubah(|app, _, cx| {
                app.isian(i, cx)
                    .iter()
                    .map(|(_, f)| f.input.read(cx).value().to_string())
                    .collect()
            })
        }

        fn buang(&mut self, i: usize) {
            self.ubah(|app, _, cx| app.buang(app.berkas[i].id, cx));
        }

        /// Nilai isian pertama tiap berkas; `None` bila belum dibaca.
        fn nilai(&mut self) -> Vec<Option<String>> {
            self.ubah(|app, _, cx| {
                app.berkas
                    .iter()
                    .map(|b| Some(b.hasil(cx)?.dokumen.field[0].nilai.clone()))
                    .collect()
            })
        }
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

    #[gpui_kit::test]
    fn foto_bpkb_digabung_menurut_nama_file(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("buku", cx);
        for (n, nama) in [
            "01_bpkb_budi.bmp",
            "01_bpkb_sari.bmp",
            "02_bpkb_budi.bmp",
            "02_bpkb_sari.bmp",
        ]
        .into_iter()
        .enumerate()
        {
            let path = uji.foto(nama, 4 + n as u32);
            uji.tambah(&path);
        }
        let sari = [("Nomor Polisi", "B 2719 KXR"), ("Merk", "HONDA")];
        // Antrean mendahulukan berkas yang sedang dilihat, yaitu yang terakhir.
        uji.baca_hasil("02_bpkb_sari.bmp", bpkb(&[("Nomor BPKB", "P05318846")]));
        uji.baca_hasil("01_bpkb_budi.bmp", bpkb(DEPAN));
        uji.baca_hasil("01_bpkb_sari.bmp", bpkb(&sari));
        uji.baca_hasil("02_bpkb_budi.bmp", bpkb(&[("Nomor Rangka", RANGKA)]));
        assert_eq!(
            uji.daftar(),
            [
                ("01_bpkb_budi.bmp".to_owned(), Some((1, 2))),
                ("02_bpkb_budi.bmp".to_owned(), Some((2, 2))),
                ("01_bpkb_sari.bmp".to_owned(), Some((1, 2))),
                ("02_bpkb_sari.bmp".to_owned(), Some((2, 2))),
            ]
        );
        for i in [0, 1] {
            assert_eq!(uji.isian(i), ["D 1846 QZB", "TOYOTA", RANGKA, ""]);
        }
        assert_eq!(uji.isian(3), ["B 2719 KXR", "HONDA", "", "P05318846"]);
        // Yang dilihat tetap foto yang sama, walau letaknya berubah.
        let dilihat = uji.ubah(|app, _, _| app.berkas[app.terpilih].nama.to_string());
        assert_eq!(dilihat, "02_bpkb_sari.bmp");
        // Satu baris Excel untuk satu buku.
        let excel = uji.ubah(|app, _, cx| {
            let isian: Vec<_> = app.isian(0, cx).into_iter().map(|(_, f)| f).collect();
            Aplikasi::salin_excel(&isian, &[], cx)
        });
        assert_eq!(excel.lines().count(), 1);
        for nilai in ["D 1846 QZB", "TOYOTA", RANGKA] {
            assert_eq!(excel.matches(nilai).count(), 1, "{nilai}");
        }
    }

    #[gpui_kit::test]
    fn bpkb_yang_bertentangan_tidak_digabung_sendiri(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("tentang", cx);
        for (n, nama) in ["01_bpkb_budi.bmp", "02_bpkb_budi.bmp"]
            .into_iter()
            .enumerate()
        {
            let path = uji.foto(nama, 4 + n as u32);
            uji.tambah(&path);
        }
        uji.baca_hasil("01_bpkb_budi.bmp", bpkb(DEPAN));
        uji.baca_hasil("02_bpkb_budi.bmp", bpkb(&[("Nomor Polisi", "B 2719 KXR")]));
        assert!(uji.daftar().iter().all(|(_, letak)| letak.is_none()));
        // Pengguna tetap boleh menggabungkannya, tetapi bedanya terlihat.
        uji.ubah(|app, _, cx| app.gabungkan(app.berkas[0].id, app.berkas[1].id, cx));
        assert!(uji.daftar().iter().all(|(_, letak)| letak.is_some()));
        assert!(uji.ubah(|app, _, cx| app.perlu_dicek(0, cx)));
        // Mengosongkan isian untuk mengetik ulang tidak menggantinya dengan nilai dari
        // halaman lain.
        let tetap = uji.ubah(|app, window, cx| {
            let input = app.isian(0, cx)[0].1.input.clone();
            input.update(cx, |input, cx| input.set_value("", window, cx));
            app.isian(0, cx)[0].1.input == input
        });
        assert!(tetap);
        assert_eq!(uji.isian(0)[0], "");
    }

    #[gpui_kit::test]
    fn suntingan_tetap_ada_saat_bpkb_digabung_dan_dipisah(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("pisah", cx);
        for (n, nama) in ["depan.bmp", "ktp.bmp", "belakang.bmp"]
            .into_iter()
            .enumerate()
        {
            let path = uji.foto(nama, 4 + n as u32);
            uji.tambah(&path);
        }
        uji.baca_hasil("belakang.bmp", bpkb(&[("Nomor Rangka", RANGKA)]));
        uji.baca_hasil("depan.bmp", bpkb(DEPAN));
        uji.baca_hasil("ktp.bmp", hasil("SITI"));
        assert!(uji.daftar().iter().all(|(_, letak)| letak.is_none()));

        let [depan, ktp, belakang] = uji.ubah(|app, _, _| [0, 1, 2].map(|i| app.berkas[i].id));
        // KTP tidak bisa ikut digabung.
        uji.ubah(|app, _, cx| app.gabungkan(depan, ktp, cx));
        assert!(uji.daftar().iter().all(|(_, letak)| letak.is_none()));

        uji.ubah(|app, _, cx| app.gabungkan(depan, belakang, cx));
        assert_eq!(uji.isian(1), ["D 1846 QZB", "TOYOTA", RANGKA, ""]);
        // Mengubah isian milik halaman lain, dan mengisi yang kosong.
        for (n, nilai) in [(2, "RANGKA BARU"), (3, "N08152647")] {
            uji.ubah(|app, window, cx| {
                let input = app.isian(0, cx)[n].1.input.clone();
                input.update(cx, |input, cx| input.set_value(nilai, window, cx));
            });
        }
        let lengkap = ["D 1846 QZB", "TOYOTA", "RANGKA BARU", "N08152647"];
        assert_eq!(uji.isian(0), lengkap);

        uji.ubah(|app, _, cx| app.pisahkan(belakang, cx));
        let nama: Vec<String> = uji.daftar().into_iter().map(|(n, _)| n).collect();
        assert_eq!(nama, ["depan.bmp", "belakang.bmp", "ktp.bmp"]);
        assert_eq!(uji.isian(1)[2], "RANGKA BARU");
        uji.ubah(|app, _, cx| app.gabungkan(belakang, depan, cx));
        assert_eq!(uji.isian(0), lengkap);

        // Membuang satu halaman menyisakan halaman lainnya.
        uji.ubah(|app, _, cx| app.buang(belakang, cx));
        assert_eq!(uji.isian(0)[0], "D 1846 QZB");
        assert_eq!(uji.daftar()[0].1, None);
    }

    #[gpui_kit::test]
    fn pintasan_macos(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("menu", cx);
        uji.cx.update(|_, cx| super::menu::pasang(cx));
        // Semua isi menu harus punya penangan. Menu Edit ditangani kotak isian.
        uji.cx.update(|_, cx| {
            for menu in cx.get_menus().unwrap().iter().filter(|m| m.name != "Edit") {
                for item in &menu.items {
                    if let OwnedMenuItem::Action { name, action, .. } = item {
                        assert!(cx.is_action_available(action.as_ref()), "{name}");
                    }
                }
            }
            let cmd_q = cx.all_bindings_for_input(&[Keystroke::parse("cmd-q").unwrap()]);
            assert!(cmd_q[0].action().partial_eq(&super::menu::Keluar));
        });
        uji.cx.update(|window, _| window.activate_window());
        uji.cx.simulate_keystrokes("cmd-w");
        assert!(cx.windows().is_empty());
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

    #[gpui_kit::test]
    fn berkas_yang_dibuang_kembali_beserta_suntingannya(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("suntingan", cx);
        let foto = uji.foto("a.bmp", 8);
        uji.tambah(&foto);
        assert_eq!(uji.nilai(), [None]);
        assert!(uji.baca("BUDl"));
        uji.ubah(|app, window, cx| {
            let Status::Selesai { isian, .. } = &app.berkas[0].status else {
                panic!("belum selesai");
            };
            isian[0]
                .input
                .update(cx, |input, cx| input.set_value("BUDI", window, cx));
        });
        uji.buang(0);
        assert!(uji.nilai().is_empty());
        uji.tambah(&foto);
        assert_eq!(uji.nilai(), [isi("BUDI")]);
        assert!(uji.ubah(|app, _, cx| app.perlu_dicek(0, cx)));
        assert!(!uji.baca("dibaca ulang"));
    }

    #[gpui_kit::test]
    fn bersihkan_juga_diingat_dan_file_yang_berubah_dibaca_ulang(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("bersihkan", cx);
        let (a, b) = (uji.foto("a.bmp", 8), uji.foto("b.bmp", 8));
        for (foto, nilai) in [(&a, "A"), (&b, "B")] {
            uji.tambah(foto);
            assert!(uji.baca(nilai));
        }
        uji.ubah(|app, _, cx| app.bersihkan(cx));
        uji.foto("b.bmp", 16);
        uji.tambah(&a);
        uji.tambah(&b);
        assert_eq!(uji.nilai(), [isi("A"), None]);
        assert!(uji.baca("B baru"));
        assert_eq!(uji.nilai(), [isi("A"), isi("B baru")]);
    }

    #[gpui_kit::test]
    fn file_yang_sama_cukup_dibaca_sekali(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("sama", cx);
        let foto = uji.foto("a.bmp", 8);
        uji.tambah(&foto);
        uji.tambah(&foto);
        assert!(uji.baca("A"));
        assert_eq!(uji.nilai(), [isi("A"), isi("A")]);
        assert!(!uji.baca("dibaca ulang"));
    }

    #[gpui_kit::test]
    fn halaman_pdf_kembali_beserta_gambarnya(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("pdf", cx);
        let pdf = uji.foto("a.pdf", 8);
        let buka = |uji: &mut Uji| {
            uji.tambah(&pdf);
            uji.ubah(|app, window, cx| {
                let kerja = app.ambil_tugas().unwrap();
                assert!(matches!(kerja.tugas, Tugas::BukaPdf(_)));
                let halaman = vec![Sumber::Foto(PathBuf::new()); 3];
                app.terima_halaman(kerja.id, Ok(halaman), window, cx);
            });
        };
        buka(&mut uji);
        for n in [1u8, 2] {
            let mut hasil = hasil(&format!("hal. {n}"));
            hasil.halaman = Some([n].into());
            uji.ubah(|app, window, cx| {
                let kerja = app.ambil_tugas().unwrap();
                app.terima(kerja.id, kerja.kunci, Ok(hasil), window, cx);
            });
        }
        uji.ubah(|app, _, cx| app.bersihkan(cx));
        buka(&mut uji);
        // Halaman ketiga belum sempat dibaca.
        assert_eq!(uji.nilai(), [isi("hal. 1"), isi("hal. 2"), None]);
        uji.ubah(|app, _, _| {
            for (n, b) in app.berkas[..2].iter().enumerate() {
                assert!(matches!(&b.gambar, Some(Gambar::Halaman(g)) if g[..] == [n as u8 + 1]));
            }
        });
    }

    #[gpui_kit::test]
    fn dibuang_selagi_diproses_lalu_ditambah_lagi(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("diproses", cx);
        let foto = uji.foto("a.bmp", 8);
        uji.tambah(&foto);
        let kerja = uji.ubah(|app, _, _| app.ambil_tugas()).unwrap();
        uji.buang(0);
        uji.tambah(&foto);
        assert_eq!(uji.nilai(), [None]);
        uji.ubah(|app, window, cx| {
            app.terima(kerja.id, kerja.kunci, Ok(hasil("A")), window, cx);
        });
        assert_eq!(uji.nilai(), [isi("A")]);
        assert!(!uji.baca("dibaca ulang"));
    }

    #[gpui_kit::test]
    fn hanya_gambar_yang_dilihat_disimpan(cx: &mut TestAppContext) {
        let mut uji = Uji::baru("gambar", cx);
        let (a, b) = (uji.foto("a.bmp", 8), uji.foto("b.bmp", 16));
        // Pembongkarannya berjalan di thread latar.
        let tampil = |uji: &mut Uji, i: usize| {
            uji.ubah(|app, _, cx| {
                app.terpilih = i;
                cx.notify();
            });
            uji.ubah(|app, _, _| {
                let t = app.tampil.as_ref().unwrap();
                assert_eq!(t.id, app.berkas[i].id);
                t.gambar.clone().unwrap()
            })
        };
        uji.tambah(&a);
        uji.tambah(&b);
        let gambar_a = tampil(&mut uji, 0);
        assert_eq!(gambar_a.size(0).width.0, 8);
        let lemah = Arc::downgrade(&gambar_a);
        drop(gambar_a);
        assert_eq!(tampil(&mut uji, 1).size(0).width.0, 16);
        uji.ubah(|_, _, cx| cx.notify());
        assert!(lemah.upgrade().is_none());
        uji.ubah(|app, _, cx| app.bersihkan(cx));
        assert!(uji.ubah(|app, _, _| app.tampil.is_none()));
    }
}
