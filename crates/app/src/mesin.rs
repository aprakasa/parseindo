//! Satu mesin OCR untuk seluruh aplikasi, dipakai dari thread latar.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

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
    /// Gambar halaman PDF untuk ditampilkan (JPEG). Foto dan tempelan ditampilkan dari aslinya.
    pub halaman: Option<Arc<[u8]>>,
}

impl Hasil {
    /// Perkiraan memori yang dipakai, dalam byte.
    pub fn ukuran(&self) -> usize {
        self.teks.len() + self.halaman.as_ref().map_or(0, |h| h.len())
    }
}

static MESIN: OnceLock<Result<Mutex<Mesin>, String>> = OnceLock::new();

/// Tempat yang boleh berisi folder `models`. Isinya termasuk pustaka yang ikut dijalankan,
/// jadi folder induk lain tidak dicari: folder seperti `C:\` bisa ditulisi orang lain.
fn calon_folder(program: &Path) -> Vec<PathBuf> {
    let Some(folder) = program.parent() else {
        return vec![];
    };
    let mut calon = vec![folder.join("models")];
    // Parseindo.app/Contents/MacOS/parseindo
    if folder.ends_with("Contents/MacOS") {
        calon.extend(folder.parent().map(|f| f.join("Resources/models")));
    }
    // Saat pengembangan, program ada di target/release atau target/<sistem>/release.
    if folder.ends_with("release") || folder.ends_with("debug") {
        let target = folder.ancestors().skip(1).take(2);
        calon.extend(
            target
                .filter(|f| f.ends_with("target"))
                .filter_map(|f| Some(f.parent()?.join("models"))),
        );
    }
    calon
}

fn folder_model() -> Result<PathBuf> {
    calon_folder(&std::env::current_exe()?)
        .into_iter()
        .find(|f| f.join(RUNTIME).exists())
        .context(
            "folder models tidak ada di sebelah program. Ekstrak semua isi paketnya, lalu coba lagi",
        )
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
        Sumber::Foto(_) | Sumber::Tempelan(_) => None,
        Sumber::Halaman(..) => Some(jpeg(&gambar)?.into()),
    };
    Ok(Hasil {
        dokumen: dokumen::urai(&teks),
        teks: dokumen::teks_per_baris(&teks),
        peringatan: mutu::peringatan(&gambar, &teks),
        halaman,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_hanya_dicari_di_sebelah_program() {
        let calon = |p: &str| calon_folder(Path::new(p));
        assert_eq!(
            calon("/unduhan/Parseindo/parseindo"),
            [Path::new("/unduhan/Parseindo/models")]
        );
        assert_eq!(
            calon("/Applications/Parseindo.app/Contents/MacOS/parseindo"),
            [
                Path::new("/Applications/Parseindo.app/Contents/MacOS/models"),
                Path::new("/Applications/Parseindo.app/Contents/Resources/models"),
            ]
        );
        assert_eq!(
            calon("/kode/target/release/parseindo"),
            [
                Path::new("/kode/target/release/models"),
                Path::new("/kode/models"),
            ]
        );
        assert_eq!(
            calon("/kode/target/aarch64-apple-darwin/release/parseindo").last(),
            Some(&PathBuf::from("/kode/models"))
        );
    }
}
