//! Membaca clipboard. Hanya dipanggil saat pengguna menempel, tidak pernah dipantau.

use cpui::Ui;

pub const PINTASAN: &str = if cfg!(target_os = "macos") {
    "Cmd+V"
} else {
    "Ctrl+V"
};

#[cfg(not(test))]
pub fn ada_teks(ui: &Ui<'_>) -> bool {
    ui.clipboard_text().is_some_and(|t| !t.is_empty())
}

/// Gambar di clipboard sebagai PNG, misalnya screenshot.
#[cfg(not(test))]
pub fn gambar(ui: &Ui<'_>) -> Option<Vec<u8>> {
    Some(ui.clipboard_image()?.into_png())
}

/// Clipboard karangan, supaya tes tidak membaca milik orang yang menjalankannya.
#[cfg(test)]
pub use karangan::*;

#[cfg(test)]
mod karangan {
    use std::cell::RefCell;

    use super::Ui;

    thread_local! {
        static ISI: RefCell<(bool, Option<Vec<u8>>)> = const { RefCell::new((false, None)) };
    }

    pub fn isi(teks: bool, gambar: Option<&[u8]>) {
        ISI.set((teks, gambar.map(<[u8]>::to_vec)));
    }

    pub fn ada_teks(_: &Ui<'_>) -> bool {
        ISI.with_borrow(|(teks, _)| *teks)
    }

    pub fn gambar(_: &Ui<'_>) -> Option<Vec<u8>> {
        ISI.with_borrow(|(_, gambar)| gambar.clone())
    }
}
