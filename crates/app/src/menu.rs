//! Menu di bilah atas macOS. Tanpa menu ini, Cmd+Q dan pintasan bawaan lain tidak berfungsi.
//!
//! Dikompilasi di semua sistem supaya kesalahannya ketahuan tanpa Mac, tetapi hanya dipasang
//! di macOS.

use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::{App, KeyBinding, Menu, MenuItem, OsAction, Window, actions};

actions!(
    parseindo,
    [
        Keluar,
        Sembunyikan,
        SembunyikanLainnya,
        TampilkanSemua,
        Minimalkan,
        TutupJendela
    ]
);

/// Dipanggil setelah `init`, karena pintasan di menu Edit diambil dari kotak isian.
pub fn pasang(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Keluar, None),
        KeyBinding::new("cmd-h", Sembunyikan, None),
        KeyBinding::new("alt-cmd-h", SembunyikanLainnya, None),
        KeyBinding::new("cmd-m", Minimalkan, None),
        KeyBinding::new("cmd-w", TutupJendela, None),
    ]);
    cx.on_action(|_: &Keluar, cx| cx.quit());
    cx.on_action(|_: &Sembunyikan, cx| cx.hide());
    cx.on_action(|_: &SembunyikanLainnya, cx| cx.hide_other_apps());
    cx.on_action(|_: &TampilkanSemua, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimalkan, cx| jendela_aktif(cx, |window| window.minimize_window()));
    cx.on_action(|_: &TutupJendela, cx| jendela_aktif(cx, Window::remove_window));
    cx.set_menus([
        Menu::new("Parseindo").items([
            MenuItem::action("Sembunyikan Parseindo", Sembunyikan),
            MenuItem::action("Sembunyikan Lainnya", SembunyikanLainnya),
            MenuItem::action("Tampilkan Semua", TampilkanSemua),
            MenuItem::separator(),
            MenuItem::action("Keluar dari Parseindo", Keluar),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Urungkan", Undo, OsAction::Undo),
            MenuItem::os_action("Ulangi", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Potong", Cut, OsAction::Cut),
            MenuItem::os_action("Salin", Copy, OsAction::Copy),
            MenuItem::os_action("Tempel", Paste, OsAction::Paste),
            MenuItem::os_action("Pilih Semua", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Jendela").items([
            MenuItem::action("Minimalkan", Minimalkan),
            MenuItem::action("Tutup", TutupJendela),
        ]),
    ]);
}

/// Ditunda, karena jendelanya masih dipinjam selama pintasan diproses.
fn jendela_aktif(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    cx.defer(|cx| {
        if let Some(window) = cx.active_window() {
            window.update(cx, |_, window, _| f(window)).ok();
        }
    });
}
