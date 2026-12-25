//! Asal gambar yang dibaca: file foto, atau satu halaman PDF.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;

use crate::{muat_gambar, tanpa_panik};

pub const EKSTENSI_GAMBAR: [&str; 5] = ["jpg", "jpeg", "png", "webp", "bmp"];

/// Sisi terpanjang hasil render, sekitar 260 DPI untuk A4. Huruf kecil di KK masih
/// terbaca, dan masih di bawah batas ukuran deteksi teks (4000).
const SISI_PANJANG: f32 = 3000.0;

const RUSAK: &str = "PDF ini tidak bisa dibaca.";

fn ekstensi(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

pub fn gambar(path: &Path) -> bool {
    EKSTENSI_GAMBAR.contains(&ekstensi(path).as_str())
}

pub fn pdf(path: &Path) -> bool {
    ekstensi(path) == "pdf"
}

#[derive(Clone)]
pub enum Sumber {
    Foto(PathBuf),
    /// Nomor halaman mulai dari 0.
    Halaman(Arc<BerkasPdf>, usize),
}

impl Sumber {
    /// Satu sumber per foto, atau satu per halaman PDF.
    pub fn buka(path: &Path) -> Result<Vec<Sumber>> {
        if !pdf(path) {
            return Ok(vec![Sumber::Foto(path.to_owned())]);
        }
        let pdf = Arc::new(BerkasPdf::buka(path)?);
        Ok((0..pdf.jumlah())
            .map(|i| Sumber::Halaman(pdf.clone(), i))
            .collect())
    }

    pub fn muat(&self) -> Result<RgbImage> {
        match self {
            Sumber::Foto(path) => muat_gambar(path).context("gambar tidak bisa dibuka"),
            Sumber::Halaman(pdf, i) => pdf.gambar(*i),
        }
    }
}

/// Gambar halaman untuk ditampilkan; jauh lebih kecil daripada piksel mentahnya.
pub fn jpeg(gambar: &RgbImage) -> Result<Vec<u8>> {
    let mut hasil = vec![];
    JpegEncoder::new_with_quality(&mut hasil, 85).encode_image(gambar)?;
    Ok(hasil)
}

pub struct BerkasPdf(Pdf);

impl BerkasPdf {
    pub fn buka(path: &Path) -> Result<Self> {
        let isi = std::fs::read(path).context("PDF tidak bisa dibuka")?;
        let pdf = match tanpa_panik(RUSAK, || Pdf::new(isi))? {
            Ok(pdf) => pdf,
            Err(LoadPdfError::Decryption(_)) => {
                bail!("PDF ini dikunci kata sandi. Simpan ulang tanpa kata sandi, lalu coba lagi.")
            }
            Err(LoadPdfError::Invalid) => bail!("PDF ini rusak atau bukan PDF."),
        };
        ensure!(
            tanpa_panik(RUSAK, || pdf.pages().len())? > 0,
            "PDF ini tidak punya halaman."
        );
        Ok(Self(pdf))
    }

    pub fn jumlah(&self) -> usize {
        self.0.pages().len()
    }

    pub fn gambar(&self, nomor: usize) -> Result<RgbImage> {
        let halaman = self.0.pages().get(nomor).context("halaman tidak ada")?;
        let (lebar, tinggi) = halaman.render_dimensions();
        ensure!(lebar >= 1.0 && tinggi >= 1.0, "ukuran halaman tidak wajar");
        let skala = SISI_PANJANG / lebar.max(tinggi);
        let ukuran = PixmapSettings {
            x_scale: skala,
            y_scale: skala,
            bg_color: WHITE,
        };
        let hasil = tanpa_panik(RUSAK, || {
            render(
                halaman,
                &RenderCache::new(),
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &ukuran,
            )
        })?;
        let (w, h) = (u32::from(hasil.width()), u32::from(hasil.height()));
        // Latarnya putih penuh, jadi alfa selalu 255 dan boleh dibuang.
        let rgb = hasil
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        RgbImage::from_raw(w, h, rgb).context("ukuran hasil render tidak cocok")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PDF satu halaman 200x100 pt dengan satu kotak hitam di kiri bawah.
    fn contoh() -> Vec<u8> {
        let isi = "0 0 100 50 re f";
        let objek = [
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents 4 0 R>>".to_owned(),
            format!("<</Length {}>>stream\n{isi}\nendstream", isi.len()),
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut posisi = vec![];
        for (i, o) in objek.iter().enumerate() {
            posisi.push(pdf.len());
            pdf += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let xref = pdf.len();
        pdf += "xref\n0 5\n0000000000 65535 f \n";
        for p in posisi {
            pdf += &format!("{p:010} 00000 n \n");
        }
        pdf += &format!("trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF");
        pdf.into_bytes()
    }

    fn simpan(nama: &str, isi: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("parseindo-{}-{nama}", std::process::id()));
        std::fs::write(&path, isi).unwrap();
        path
    }

    #[test]
    fn halaman_pdf_menjadi_gambar() {
        let path = simpan("contoh.PDF", &contoh());
        let sumber = Sumber::buka(&path);
        std::fs::remove_file(&path).unwrap();
        let sumber = sumber.unwrap();
        assert_eq!(sumber.len(), 1);
        let g = sumber[0].muat().unwrap();
        assert_eq!(g.dimensions(), (3000, 1500));
        assert_eq!(g.get_pixel(100, 1400).0, [0, 0, 0]);
        assert_eq!(g.get_pixel(2900, 100).0, [255, 255, 255]);
    }

    #[test]
    fn pdf_berkata_sandi_ditolak_dengan_pesan() {
        // Satu halaman kosong, dikunci AES-256.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/terkunci.pdf");
        let pesan = Sumber::buka(&path).err().unwrap().to_string();
        assert!(pesan.contains("kata sandi"), "{pesan}");
    }

    #[test]
    fn panik_menjadi_pesan() {
        let hasil: Result<()> = tanpa_panik(RUSAK, || panic!("sengaja"));
        assert_eq!(hasil.unwrap_err().to_string(), RUSAK);
    }

    #[test]
    fn pdf_rusak_ditolak_dengan_pesan() {
        let path = simpan("rusak.pdf", b"bukan pdf");
        let hasil = Sumber::buka(&path);
        std::fs::remove_file(&path).unwrap();
        let pesan = hasil.err().unwrap().to_string();
        assert!(pesan.contains("rusak"), "{pesan}");
    }
}
