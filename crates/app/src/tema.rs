//! Pilihan tampilan: ikut sistem, terang, atau gelap.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::{fs, io};

use gpui_kit::assets::{Assets, IconName, icon_assets};
use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::{App, AssetSource, Hsla, Result, SharedString, Window};

icon_assets!(IkonTambahan, [Monitor]);

/// Ikon bawaan gpui-kit ditambah ikon yang tidak termasuk di dalamnya.
pub struct Aset;

impl AssetSource for Aset {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match IkonTambahan.load(path)? {
            Some(isi) => Ok(Some(isi)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut daftar = Assets.list(path)?;
        daftar.extend(IkonTambahan.list(path)?);
        Ok(daftar)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tema {
    #[default]
    Sistem,
    Terang,
    Gelap,
}

impl Tema {
    pub const SEMUA: [Self; 3] = [Self::Sistem, Self::Terang, Self::Gelap];

    pub fn keterangan(self) -> &'static str {
        match self {
            Self::Sistem => "Tampilan ikut sistem",
            Self::Terang => "Tampilan terang",
            Self::Gelap => "Tampilan gelap",
        }
    }

    pub fn ikon(self) -> IconName {
        match self {
            Self::Sistem => IconName::Monitor,
            Self::Terang => IconName::Sun,
            Self::Gelap => IconName::Moon,
        }
    }

    pub fn terapkan(self, window: &Window, cx: &mut App) {
        let mode = match self {
            Self::Sistem => window.appearance().into(),
            Self::Terang => ThemeMode::Light,
            Self::Gelap => ThemeMode::Dark,
        };
        Theme::change(mode, None, cx);
        #[cfg(windows)]
        warnai_judul(window, mode.is_dark());
    }

    /// Pilihan terakhir pengguna; ikut sistem bila belum ada atau tidak terbaca.
    pub fn muat() -> Self {
        lokasi().map(|p| Self::muat_dari(&p)).unwrap_or_default()
    }

    /// Bila gagal ditulis, pilihannya tetap berlaku sampai aplikasi ditutup.
    pub fn simpan(self) {
        if let Some(Err(e)) = lokasi().map(|p| self.simpan_ke(&p)) {
            eprintln!("pilihan tampilan tidak tersimpan: {e}");
        }
    }

    fn muat_dari(path: &Path) -> Self {
        match fs::read_to_string(path).as_deref().map(str::trim) {
            Ok("terang") => Self::Terang,
            Ok("gelap") => Self::Gelap,
            _ => Self::Sistem,
        }
    }

    fn simpan_ke(self, path: &Path) -> io::Result<()> {
        let isi = match self {
            // Bawaan tidak perlu meninggalkan file.
            Self::Sistem => {
                return match fs::remove_file(path) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                    _ => Ok(()),
                };
            }
            Self::Terang => "terang",
            Self::Gelap => "gelap",
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, isi)
    }
}

/// Warna tulisan peringatan. Kuning bawaan tema terlalu pucat di latar putih.
pub fn warna_peringatan(cx: &App) -> Hsla {
    let mut warna = cx.theme().warning;
    if !cx.theme().mode.is_dark() {
        warna.l *= 0.55;
    }
    warna
}

fn lokasi() -> Option<PathBuf> {
    let env = |nama| {
        std::env::var_os(nama)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let folder = if cfg!(windows) {
        env("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support")
    } else {
        env("XDG_CONFIG_HOME").or_else(|| Some(env("HOME")?.join(".config")))?
    };
    Some(folder.join("Parseindo").join("tema.txt"))
}

/// gpui hanya mewarnai bilah judul mengikuti sistem, bukan mengikuti tema aplikasi.
#[cfg(windows)]
fn warnai_judul(window: &Window, gelap: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    if let RawWindowHandle::Win32(h) = handle.as_raw() {
        let nilai = i32::from(gelap);
        // SAFETY: handle berasal dari jendela yang masih hidup, dan atribut ini
        // meminta BOOL 4 byte. Kegagalan hanya membuat warna bilah judul tidak berubah.
        unsafe {
            DwmSetWindowAttribute(
                h.hwnd.get() as _,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&raw const nilai).cast(),
                size_of_val(&nilai) as u32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pilihan_diingat_dan_bawaan_tidak_meninggalkan_file() {
        let folder = std::env::temp_dir().join(format!("parseindo-tema-{}", std::process::id()));
        let path = folder.join("Parseindo").join("tema.txt");
        assert_eq!(Tema::muat_dari(&path), Tema::Sistem);
        for tema in [Tema::Gelap, Tema::Terang] {
            tema.simpan_ke(&path).unwrap();
            assert_eq!(Tema::muat_dari(&path), tema);
        }
        fs::write(&path, "ngawur").unwrap();
        assert_eq!(Tema::muat_dari(&path), Tema::Sistem);
        for _ in 0..2 {
            Tema::Sistem.simpan_ke(&path).unwrap();
            assert!(!path.exists());
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
