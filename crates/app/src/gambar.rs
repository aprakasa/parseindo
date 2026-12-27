//! Gambar dokumen yang ditampilkan di panel kiri.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use cpui::Bitmap;
use parseindo_ocr::sumber::Sumber;
use parseindo_ocr::tanpa_panik;

#[derive(Clone)]
pub enum Gambar {
    Foto(PathBuf),
    /// Ditempel dari clipboard.
    Tempelan(Arc<[u8]>),
    /// Halaman PDF yang sudah dirender (JPEG).
    Halaman(Arc<[u8]>),
}

impl Gambar {
    /// Dipanggil dari thread latar, karena membuka foto besar butuh waktu.
    pub fn buka(&self) -> Result<Bitmap> {
        tanpa_panik("Gambar ini gagal dibuka.", || match self {
            Self::Foto(path) => bitmap(Sumber::Foto(path.clone())),
            Self::Tempelan(isi) => bitmap(Sumber::Tempelan(isi.clone())),
            Self::Halaman(jpeg) => Ok(Bitmap::from_jpeg(jpeg)?),
        })?
    }
}

/// `Sumber` memeriksa isinya, jadi yang bukan foto ditolak.
fn bitmap(sumber: Sumber) -> Result<Bitmap> {
    let foto = sumber.muat()?;
    let (lebar, tinggi) = foto.dimensions();
    let rgba: Vec<u8> = foto
        .as_raw()
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[r, g, b]| [r, g, b, 255])
        .collect();
    Bitmap::from_rgba(lebar, tinggi, rgba).context("ukuran gambar tidak wajar")
}
