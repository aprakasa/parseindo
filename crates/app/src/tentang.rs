//! Dialog "Tentang Parseindo": versi, tautan, dan kredit.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use cpui::{IconName, Ui};

const DIALOG: &str = "tentang";
const VERSI: &str = env!("CARGO_PKG_VERSION");
const UNDUH: &str = "https://aprakasa.github.io/parseindo/#unduh";
const KODE: &str = "https://github.com/aprakasa/parseindo";

/// Nama, perannya di Parseindo, dan lisensinya.
const KREDIT: [(&str, &str, &str); 5] = [
    ("PaddleOCR", "model pembaca tulisan", "Apache-2.0"),
    ("oar-ocr", "menjalankan modelnya", "Apache-2.0"),
    ("ONNX Runtime", "mesin hitung model", "MIT"),
    ("hayro", "membuka PDF", "Apache-2.0 atau MIT"),
    ("CPUI", "tampilan aplikasi", "Apache-2.0"),
];

/// Tombol di bilah atas, beserta dialognya.
pub fn tombol(ui: &mut Ui<'_>) {
    let tombol = ui.button("Tentang Parseindo").icon(IconName::Info);
    let tombol = tombol.icon_only().ghost().small();
    if tombol.tooltip("Tentang Parseindo").clicked() {
        ui.open_dialog(DIALOG);
    }
    let judul = format!("Parseindo {VERSI}");
    ui.dialog(DIALOG).title(judul).children(isi);
}

fn isi(ui: &mut Ui<'_>) {
    ui.text("Membaca dokumen Indonesia dari foto atau PDF, sepenuhnya di komputer ini.")
        .text_sm()
        .w_fill();
    ui.row().gap(8).children(|ui| {
        tautan(ui, "Lihat versi terbaru", UNDUH);
        tautan(ui, "Kode sumber", KODE);
    });
    ui.text("Aplikasi ini tidak memeriksa versi baru sendiri. Tombol di atas membuka browser.")
        .text_size(12)
        .muted()
        .w_fill();
    ui.separator();
    ui.text("Dibuat dengan").text_sm().font_semibold();
    ui.column().w_fill().gap(4).children(|ui| {
        for (nama, peran, lisensi) in KREDIT {
            ui.row().w_fill().gap(8).children(|ui| {
                ui.text(nama).text_sm().w(110);
                ui.text(peran).text_sm().muted().w_fill();
                ui.text(lisensi).text_size(12).muted();
            });
        }
    });
    ui.text(
        "Hak cipta (c) 2026 Kontributor Parseindo, lisensi MIT. Daftar lengkap pustaka dan \
         lisensinya ada di LISENSI-PIHAK-KETIGA.txt di dalam paketnya.",
    )
    .text_size(12)
    .muted()
    .w_fill();
    ui.row().w_fill().justify_end().children(|ui| {
        if ui.button("Tutup").small().clicked() {
            ui.close_dialog(DIALOG);
        }
    });
}

fn tautan(ui: &mut Ui<'_>, label: &str, alamat: &'static str) {
    let tombol = ui.button(label).icon(IconName::ExternalLink).small();
    if tombol.tooltip(alamat).clicked() && buka(alamat).is_err() {
        ui.copy_text(alamat);
        ui.toast("Browser tidak bisa dibuka. Alamatnya sudah disalin.");
    }
}

/// Membuka alamat tetap di browser. Programnya disebut dengan path lengkap, supaya file
/// bernama sama di sebelah aplikasi tidak ikut dijalankan.
fn buka(alamat: &'static str) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(windows).join("explorer.exe")
    } else {
        "/usr/bin/open".into()
    };
    let mut proses = Command::new(program)
        .arg(alamat)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || proses.wait());
    Ok(())
}
