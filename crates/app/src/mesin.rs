//! Satu mesin OCR untuk seluruh aplikasi, dipakai dari thread latar.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, anyhow};
use parseindo_ocr::dokumen::{self, Dokumen};
use parseindo_ocr::mutu;
use parseindo_ocr::sumber::{Sumber, jpeg};
use parseindo_ocr::{Mesin, Model, Opsi, RUNTIME, tanpa_panik};

pub struct Hasil {
    pub dokumen: Dokumen,
    pub teks: String,
    /// Terisi bila gambarnya terlalu buruk untuk dipercaya.
    pub peringatan: Option<&'static str>,
    /// Gambar halaman PDF untuk ditampilkan (JPEG). Foto ditampilkan dari filenya.
    pub halaman: Option<Vec<u8>>,
}

static MESIN: OnceLock<Result<Mutex<Mesin>, String>> = OnceLock::new();

/// Mencari folder `models` di sebelah program, lalu di folder-folder induknya
/// (saat pengembangan, program ada di target/release). Di macOS letaknya di
/// Contents/Resources.
fn folder_model() -> Result<PathBuf> {
    let program = std::env::current_exe()?;
    program
        .ancestors()
        .skip(1)
        .flat_map(|f| [f.join("models"), f.join("Resources/models")])
        .find(|f| f.join(RUNTIME).exists())
        .context("folder models tidak ditemukan di dekat program")
}

fn mesin() -> Result<&'static Mutex<Mesin>> {
    MESIN
        .get_or_init(|| {
            let opsi = Opsi {
                orientasi: true,
                ratakan: false,
                spasi: true,
            };
            folder_model()
                .and_then(|f| Mesin::baru(&f, Model::V6Small, opsi))
                .map(Mutex::new)
                .map_err(|e| format!("{e:#}"))
        })
        .as_ref()
        .map_err(|e| anyhow!("{e}"))
}

pub fn siapkan() {
    // Kegagalan ditampilkan saat berkas pertama diproses.
    let _ = mesin();
}

pub fn proses(sumber: &Sumber) -> Result<Hasil> {
    tanpa_panik("Berkas ini gagal diproses.", || kerjakan(sumber))?
}

fn kerjakan(sumber: &Sumber) -> Result<Hasil> {
    let gambar = sumber.muat()?;
    let teks = {
        let mesin = mesin()?.lock().unwrap_or_else(|e| e.into_inner());
        mesin.baca(&gambar)?
    };
    let halaman = match sumber {
        Sumber::Foto(_) => None,
        Sumber::Halaman(..) => Some(jpeg(&gambar)?),
    };
    Ok(Hasil {
        dokumen: dokumen::urai(&teks),
        teks: dokumen::teks_per_baris(&teks),
        peringatan: mutu::peringatan(&gambar, &teks),
        halaman,
    })
}
