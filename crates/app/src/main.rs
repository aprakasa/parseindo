// Tanpa jendela konsol di versi rilis.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gambar;
mod mesin;
mod salin;
mod tema;

use std::collections::HashSet;
use std::path::PathBuf;

use gpui_kit::base::StyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, Selectable, Sizable, TitleBar, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use parseindo_ocr::dokumen::{Field, Jenis};
use parseindo_ocr::sumber::{self, Sumber};

use gambar::Gambar;
use mesin::Hasil;
use salin::{sel_excel, tabel_excel, tabel_kk};
use tema::{Tema, warna_peringatan};

#[derive(Clone)]
struct Isian {
    nama: &'static str,
    input: Entity<InputState>,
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
    nama: SharedString,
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

struct Aplikasi {
    berkas: Vec<Berkas>,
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
        // Model dimuat dari sekarang supaya berkas pertama tidak menunggu.
        cx.background_spawn(async { mesin::siapkan() }).detach();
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
            };
            self.berkas.push(berkas);
        }
        if self.berkas.len() > pertama {
            self.terpilih = pertama;
            self.gulir_daftar.scroll_to_item(pertama);
            self.tampil_teks = false;
            self.jalankan(window, cx);
            cx.notify();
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
                let Ok(Some((id, tugas))) = tugas else {
                    break;
                };
                match tugas {
                    Tugas::BukaPdf(path) => {
                        let hasil = cx
                            .background_spawn(async move { Sumber::buka(&path) })
                            .await;
                        this.update(cx, |app, cx| app.terima_halaman(id, hasil, cx))
                            .ok();
                    }
                    Tugas::Baca(sumber) => {
                        let hasil = cx
                            .background_spawn(async move { mesin::proses(&sumber) })
                            .await;
                        this.update_in(cx, |app, window, cx| app.terima(id, hasil, window, cx))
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
        let baru: Vec<Berkas> = halaman
            .into_iter()
            .enumerate()
            .map(|(n, sumber)| Berkas {
                id: self.id_baru(),
                asal: id,
                nama: if jumlah == 1 {
                    nama.clone()
                } else {
                    format!("{nama} (hal. {} dari {jumlah})", n + 1).into()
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
    fn terima(
        &mut self,
        id: usize,
        mut hasil: anyhow::Result<Hasil>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let halaman = hasil.as_mut().ok().and_then(|h| h.halaman.take());
        // Berkas bisa saja sudah dibersihkan selagi diproses.
        let Some(berkas) = self.berkas.iter_mut().find(|b| b.id == id) else {
            return;
        };
        let mut isian = |field: Vec<Field>| -> Vec<Isian> {
            field
                .into_iter()
                .map(|f| Isian {
                    nama: f.nama,
                    perlu_dicek: f.perlu_dicek(),
                    catatan: f.catatan,
                    input: cx.new(|cx| InputState::new(window, cx).default_value(f.nilai)),
                })
                .collect()
        };
        if let Some(isi) = halaman {
            berkas.gambar = Some(Gambar::halaman(isi));
        }
        berkas.status = match hasil {
            Ok(h) => Status::Selesai {
                jenis: h.dokumen.jenis,
                isian: isian(h.dokumen.field),
                anggota: h.dokumen.anggota.into_iter().map(&mut isian).collect(),
                teks: h.teks.into(),
                peringatan: h.peringatan,
            },
            Err(e) => Status::Gagal(format!("{e:#}").into()),
        };
        cx.notify();
    }

    /// Mengeluarkan satu baris dari daftar; file aslinya tidak disentuh. Bila sedang
    /// diproses, hasilnya nanti diabaikan oleh `terima`.
    fn buang(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(i) = self.berkas.iter().position(|b| b.id == id) else {
            return;
        };
        if let Some(g) = self.berkas.remove(i).gambar {
            g.lepas(cx);
        }
        if i == self.terpilih {
            self.tampil_teks = false;
        }
        self.terpilih = terpilih_setelah_buang(self.terpilih, i, self.berkas.len());
        cx.notify();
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
                            .child(self.ringkasan()),
                    )
                    .child(
                        Button::new("bersihkan")
                            .ghost()
                            .small()
                            .label("Bersihkan")
                            .tooltip("Buang semua dari daftar")
                            .on_click(cx.listener(|app, _, _, cx| {
                                // Gambar dokumen ikut dibuang dari memori.
                                for b in app.berkas.drain(..) {
                                    if let Some(g) = b.gambar {
                                        g.lepas(cx);
                                    }
                                }
                                app.terpilih = 0;
                                cx.notify();
                            })),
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
                            let dicek = b.isian_perlu_dicek();
                            if dicek.is_empty() {
                                (jenis.nama().into(), redup, None)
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
                    .child(div().flex_1().min_w_0().truncate().child(b.nama.clone()))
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
                        .when_some(berkas.gambar.as_ref(), |s, g| {
                            s.child(img(g.sumber()).flex_none().w(lebar * self.zoom))
                        })
                        .overflow_scrollbar()
                        // Posisi gulir tersendiri untuk tiap berkas.
                        .id(("gulir-gambar", berkas.id)),
                ),
            )
    }

    fn panel_hasil(&self, berkas: &Berkas, cx: &mut Context<Self>) -> AnyElement {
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
                isian,
                anggota,
                teks,
                peringatan,
            } => {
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
                        .child(self.panel_hasil(b, cx)),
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
