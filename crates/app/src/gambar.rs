//! Gambar dokumen yang ditampilkan di panel kiri.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use gpui_kit::{Image, ImageFormat, RenderImage, SvgRenderer};
use parseindo_ocr::sumber::{FormatFoto, baca_foto};
use parseindo_ocr::tanpa_panik;

/// Asal gambarnya. Gambar yang sudah dibongkar bisa puluhan MB, jadi hanya disimpan
/// untuk berkas yang sedang dilihat.
#[derive(Clone)]
pub enum Gambar {
    Foto(PathBuf),
    /// Halaman PDF yang sudah dirender (JPEG).
    Halaman(Arc<[u8]>),
}

impl Gambar {
    /// Membongkar gambar untuk ditampilkan. Dijalankan di thread latar.
    pub fn buka(&self, svg: SvgRenderer) -> Result<Arc<RenderImage>> {
        // Path tidak boleh diserahkan langsung ke gpui: file yang bukan gambar akan
        // dirender sebagai SVG, dan SVG bisa membuka file lain atau alamat jaringan.
        let (format, isi) = match self {
            Self::Foto(path) => baca_foto(path)?,
            Self::Halaman(jpeg) => (FormatFoto::Jpeg, jpeg.to_vec()),
        };
        // SVG sengaja tidak ada di sini.
        let format = match format {
            FormatFoto::Jpeg => ImageFormat::Jpeg,
            FormatFoto::Png => ImageFormat::Png,
            FormatFoto::Webp => ImageFormat::Webp,
            FormatFoto::Bmp => ImageFormat::Bmp,
        };
        tanpa_panik("Gambar tidak bisa ditampilkan.", || {
            Image::from_bytes(format, isi).to_image_data(svg)
        })?
    }
}
