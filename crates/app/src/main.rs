// Tanpa jendela konsol di versi rilis.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gambar;
mod mesin;
mod salin;
mod tema;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use cpui::{
    Align, App, AppControl, Bitmap, Color, CursorIcon, FileDialog, IconName, Options, Scrollbar,
    Sizing, Ui, Waker,
};
use parseindo_ocr::dokumen::{Field, Jenis};
use parseindo_ocr::sumber::{self, Sumber};
use parseindo_ocr::tanpa_panik;

use gambar::Gambar;
use mesin::Hasil;
use salin::{sel_excel, tabel_excel, tabel_kk};
use tema::Tema;

struct Isian {
    nama: &'static str,
    nilai: String,
    catatan: Option<&'static str>,
    perlu_dicek: bool,
}

impl From<Field> for Isian {
    fn from(f: Field) -> Self {
        Self {
            nama: f.nama,
            perlu_dicek: f.perlu_dicek(),
            catatan: f.catatan,
            nilai: f.nilai,
        }
    }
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

enum Tugas {
    /// PDF yang jumlah halamannya belum diketahui.
    BukaPdf(PathBuf),
    Baca(Sumber),
}

struct Berkas {
    id: usize,
    /// Sama untuk semua halaman dari satu PDF.
    asal: usize,
    nama: String,
    /// Kosong untuk halaman PDF yang belum diproses.
    gambar: Option<Gambar>,
    /// Pekerjaan yang belum dimulai.
    tugas: Option<Tugas>,
    status: Status,
}

/// Bagian lebar jendela untuk daftar berkas dan gambar.
const LEBAR_KIRI: f32 = 0.45;
const ZOOM: std::ops::RangeInclusive<f32> = 0.25..=6.0;

impl Berkas {
    fn perlu_dicek(&self) -> bool {
        let gambar_buruk = matches!(
            self.status,
            Status::Selesai {
                peringatan: Some(_),
                ..
            }
        );
        gambar_buruk || !self.isian_perlu_dicek().is_empty()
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
}

/// Hasil pekerjaan dari thread latar, beserta id berkasnya.
enum Kabar {
    Halaman(usize, anyhow::Result<Vec<Sumber>>),
    Hasil(usize, Box<anyhow::Result<Hasil>>),
    /// Kosong bila gambarnya tidak bisa dibuka.
    Gambar(usize, Option<Bitmap>),
}

struct Aplikasi {
    berkas: Vec<Berkas>,
    terpilih: usize,
    id_berikut: usize,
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
            terpilih: 0,
            id_berikut: 0,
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
            self.berkas.push(Berkas {
                id,
                asal: id,
                nama,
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
            });
        }
        if let Some(b) = self.berkas.get(pertama) {
            self.gulir_ke = Some(b.id);
            self.terpilih = pertama;
            self.tampil_teks = false;
        }
    }

    /// Pekerjaan berikutnya: berkas yang sedang dilihat dulu, lalu menurut urutan.
    fn ambil_tugas(&mut self) -> Option<(usize, Tugas)> {
        let dilihat = self.terpilih.min(self.berkas.len());
        let (depan, belakang) = self.berkas.split_at_mut(dilihat);
        belakang
            .iter_mut()
            .take(1)
            .find_map(|b| Some((b.id, b.tugas.take()?)))
            .or_else(|| {
                depan
                    .iter_mut()
                    .chain(belakang)
                    .find_map(|b| Some((b.id, b.tugas.take()?)))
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
            && let Some((id, tugas)) = self.ambil_tugas()
        {
            self.bekerja = true;
            self.di_latar(bangun, move || match tugas {
                Tugas::BukaPdf(path) => {
                    let buka = tanpa_panik("PDF ini gagal dibuka.", || Sumber::buka(&path));
                    Kabar::Halaman(id, buka.flatten())
                }
                Tugas::Baca(sumber) => Kabar::Hasil(id, Box::new(mesin::proses(&sumber))),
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
                Kabar::Hasil(id, hasil) => {
                    self.bekerja = false;
                    self.terima(id, *hasil);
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
        let baru: Vec<Berkas> = halaman
            .into_iter()
            .enumerate()
            .map(|(n, sumber)| Berkas {
                id: self.id_baru(),
                asal: id,
                nama: if jumlah == 1 {
                    nama.clone()
                } else {
                    format!("{nama} (hal. {} dari {jumlah})", n + 1)
                },
                gambar: None,
                tugas: Some(Tugas::Baca(sumber)),
                status: Status::Antre,
            })
            .collect();
        self.berkas.splice(i..=i, baru);
        if self.terpilih > i {
            self.terpilih += jumlah - 1;
        }
    }

    fn terima(&mut self, id: usize, hasil: anyhow::Result<Hasil>) {
        // Berkas bisa saja sudah dibersihkan selagi diproses.
        let Some(berkas) = self.berkas.iter_mut().find(|b| b.id == id) else {
            return;
        };
        let isian = |f: Vec<Field>| f.into_iter().map(Isian::from).collect();
        berkas.status = match hasil {
            Ok(h) => {
                if let Some(isi) = h.halaman {
                    berkas.gambar = Some(Gambar::Halaman(isi.into()));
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
    /// diproses, hasilnya nanti diabaikan oleh `terima`.
    fn buang(&mut self, id: usize) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        self.berkas.remove(i);
        if i == self.terpilih {
            self.tampil_teks = false;
        }
        self.terpilih = terpilih_setelah_buang(self.terpilih, i, self.berkas.len());
    }

    /// Jumlah berkas yang dimasukkan dan keadaannya, misalnya
    /// "3 berkas (5 halaman) · 1 diproses · 2 perlu dicek".
    fn ringkasan(&self) -> String {
        let hitung = |f: &dyn Fn(&Berkas) -> bool| self.berkas.iter().filter(|b| f(b)).count();
        let asal: HashSet<usize> = self.berkas.iter().map(|b| b.asal).collect();
        let mut bagian = vec![if asal.len() == self.berkas.len() {
            format!("{} berkas", asal.len())
        } else {
            format!("{} berkas ({} halaman)", asal.len(), self.berkas.len())
        }];
        for (jumlah, keterangan) in [
            (hitung(&|b| matches!(b.status, Status::Antre)), "diproses"),
            (hitung(&Berkas::perlu_dicek), "perlu dicek"),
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
            let tombol = ui.button("Bersihkan").ghost().small();
            if tombol.tooltip("Buang semua dari daftar").clicked() {
                self.berkas.clear();
                self.terpilih = 0;
            }
        });
        const TINGGI: f32 = 32.0;
        const JARAK: f32 = 4.0;
        let tinggi = self.berkas.len() as f32 * (TINGGI + JARAK) - JARAK + 16.0;
        let (mut pilih, mut buang) = (None, None);
        ui.scroll()
            .w_fill()
            .h(tinggi.clamp(0.0, 180.0))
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
                            ui.text(&b.nama).text_sm().truncate().w_fill();
                            let (label, warna, penjelasan) = label_status(b, ui);
                            ui.text(label)
                                .text_sm()
                                .text_color(warna)
                                .when_some(penjelasan, |s, isi| s.tooltip(isi));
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
        ui.key(("gambar", id), |ui| {
            // Dikurangi jarak tepi 16 px di kedua sisi dan garis pembatas panel.
            let lebar = (ui.window_size().0 * LEBAR_KIRI - 33.0) * self.zoom;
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
        let Some(berkas) = self.berkas.get_mut(self.terpilih) else {
            return;
        };
        let id = berkas.id;
        let tampil_teks = &mut self.tampil_teks;
        let (jenis, isian, anggota, teks, peringatan) = match &mut berkas.status {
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
                jenis,
                isian,
                anggota,
                teks,
                peringatan,
            } => (*jenis, isian, anggota, &*teks, *peringatan),
        };
        let mentah = *tampil_teks || isian.is_empty();
        ui.key(("hasil", id), |ui| {
            ui.row().w_fill().px(16).py(8).gap(8).children(|ui| {
                ui.text(jenis.nama()).font_semibold().w_fill();
                if !isian.is_empty() {
                    let label = if mentah { "Lihat field" } else { "Lihat teks" };
                    if ui.button(label).ghost().small().clicked() {
                        *tampil_teks = !*tampil_teks;
                    }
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
                        salin_excel(isian, anggota)
                    });
                    tombol_salin(ui, "Salin semua", None, || salin_semua(isian, anggota));
                }
            });
            ui.separator();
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
                ui_teks(area, teks);
                return;
            }
            area.gap(8).children(|ui| {
                for f in isian.iter_mut() {
                    baris_isian(ui, f);
                }
                let jumlah = anggota.len();
                for (n, a) in anggota.iter_mut().enumerate() {
                    ui.column().w_fill().pt(16).gap(8).children(|ui| {
                        ui.text(format_args!("Anggota {} dari {jumlah}", n + 1))
                            .font_semibold();
                        ui.separator();
                        for f in a {
                            baris_isian(ui, f);
                        }
                    });
                }
            });
        });
    }
}

fn ui_teks(area: cpui::Container<'_, '_>, teks: &str) {
    area.gap(4).children(|ui| {
        for b in teks.lines() {
            ui.text(b.replace('\t', "    ")).w_fill();
        }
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

        let sorot = ui.theme().accent.alpha(0.08);
        let hampir_dilepas = ui.files_hovering();
        let isi = ui.column().fill().when(hampir_dilepas, |s| s.bg(sorot));
        isi.children(|ui| {
            self.kepala(ui);
            if self.berkas.is_empty() {
                kosong(ui);
                return;
            }
            ui.row().fill().items_stretch().children(|ui| {
                let kiri = ui.column().w(Sizing::Percent(LEBAR_KIRI)).h_fill();
                kiri.children(|ui| {
                    self.daftar(ui);
                    self.panel_gambar(ui);
                });
                ui.vertical_separator();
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
    let area = ui.column().fill().m(24).gap(8).center().rounded_md();
    let area = area.border(2, t.border_strong).border_dashed();
    let ((), area) = area.hover(|s| s.bg(t.muted)).children_with_response(|ui| {
        ui.text("Tarik foto atau PDF dokumen ke sini").text_size(20);
        ui.text(
            "KTP, KK, akta kelahiran, SIM, STNK, BPKB, NPWP, BPJS, dan paspor diurai per field.",
        )
        .muted();
    });
    if area.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    if area.clicked() {
        pilih_file(ui);
    }
}

/// Label pendek di daftar, dan penjelasannya saat kursor di atasnya.
fn label_status(b: &Berkas, ui: &Ui<'_>) -> (String, Color, Option<String>) {
    let t = ui.theme();
    match &b.status {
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
            let dicek = b.isian_perlu_dicek();
            if dicek.is_empty() {
                (jenis.nama().into(), t.muted_foreground, None)
            } else {
                let label = format!("{} perlu dicek", dicek.len());
                (label, t.warning, Some(ringkas_nama(&dicek)))
            }
        }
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

/// Satu baris: label, kotak isian, tombol salin, dan alasan bila perlu dicek.
fn baris_isian(ui: &mut Ui<'_>, f: &mut Isian) {
    ui.column().w_fill().gap(2).children(|ui| {
        ui.row().w_fill().gap(8).children(|ui| {
            ui.text(f.nama).text_sm().muted().w(140);
            ui.text_input(&mut f.nilai)
                .small()
                .w_fill()
                .aria_label(f.nama);
            if ikon_salin(ui, &format!("Salin {}", f.nama), Some("Salin"), true) {
                ui.copy_text(&f.nilai);
            }
        });
        if let Some(catatan) = f.catatan {
            ui.row().pl(148).children(|ui| {
                let t = ui.theme();
                if f.perlu_dicek {
                    ui.text(format_args!("Perlu dicek: {catatan}"))
                        .text_size(12)
                        .text_color(t.warning);
                } else {
                    ui.text(catatan).text_size(12).muted();
                }
            });
        }
    });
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
        .centered()
        // Mencocokkan jendela dengan parseindo.desktop di Linux.
        .app_id("parseindo")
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
            catatan: None,
            perlu_dicek: false,
        }
    }

    fn aplikasi(anggota: usize) -> Harness<Aplikasi> {
        let mut app = Aplikasi::baru(vec![], Tema::Terang);
        for nama in ["satu.jpg", "dua.jpg", "tiga.jpg"] {
            let id = app.id_baru();
            app.berkas.push(Berkas {
                id,
                asal: id,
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
            });
        }
        Harness::with(Setup::new().size(1100, 760), app)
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
