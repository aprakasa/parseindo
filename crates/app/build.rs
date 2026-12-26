fn main() {
    println!("cargo:rerun-if-changed=ikon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // cpui tidak menyertakan manifest. Segment Heap lebih cocok untuk OCR yang terus memesan
    // dan melepas memori dari banyak thread.
    winresource::WindowsResource::new()
        .set_manifest(MANIFES)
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

const MANIFES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;
