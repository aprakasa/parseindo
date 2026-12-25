fn main() {
    println!("cargo:rerun-if-changed=ikon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Ikon bernomor 1 juga dipakai gpui sebagai ikon jendela.
    winresource::WindowsResource::new()
        .set_icon_with_id("ikon.ico", "1")
        .set("ProductName", "Parseindo")
        .set("FileDescription", "Parseindo: OCR dokumen Indonesia")
        .set(
            "LegalCopyright",
            "Hak cipta (c) 2026 Kontributor Parseindo. Lisensi MIT.",
        )
        .set("OriginalFilename", "Parseindo.exe")
        .compile()
        .expect("gagal menyematkan ikon dan informasi versi");
}
