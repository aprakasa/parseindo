//! Gambar dokumen yang ditampilkan di panel kiri.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;
use parseindo_ocr::sumber::{FormatFoto, baca_foto};

#[derive(Clone)]
pub enum Gambar {
    Foto(PathBuf),
    /// Halaman PDF yang sudah dirender.
    Halaman(Arc<Image>),
}

impl Gambar {
    pub fn halaman(jpeg: Vec<u8>) -> Self {
        Self::Halaman(Arc::new(Image::from_bytes(ImageFormat::Jpeg, jpeg)))
    }

    pub fn sumber(&self) -> ImageSource {
        match self {
            // Path tidak boleh diserahkan langsung ke gpui: file yang bukan gambar akan
            // dirender sebagai SVG, dan SVG bisa membuka file lain atau alamat jaringan.
            Self::Foto(path) => {
                let path = path.clone();
                (move |window: &mut Window, cx: &mut App| window.use_asset::<PemuatFoto>(&path, cx))
                    .into()
            }
            Self::Halaman(gambar) => gambar.clone().into(),
        }
    }

    /// Membuang gambar dari memori.
    pub fn lepas(self, cx: &mut App) {
        match self {
            Self::Foto(path) => cx.remove_asset::<PemuatFoto>(&path),
            Self::Halaman(gambar) => gambar.remove_asset(cx),
        }
    }
}

enum PemuatFoto {}

impl Asset for PemuatFoto {
    type Source = PathBuf;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(path: PathBuf, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let svg = cx.svg_renderer();
        async move {
            let (format, isi) = baca_foto(&path)?;
            // SVG sengaja tidak ada di sini.
            let format = match format {
                FormatFoto::Jpeg => ImageFormat::Jpeg,
                FormatFoto::Png => ImageFormat::Png,
                FormatFoto::Webp => ImageFormat::Webp,
                FormatFoto::Bmp => ImageFormat::Bmp,
            };
            Ok(Image::from_bytes(format, isi).to_image_data(svg)?)
        }
    }
}
