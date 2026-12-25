#Requires -Version 7
<#
Membuat paket siap pakai di dist/: program, model, dan runtime yang dibutuhkan, sehingga
bisa dijalankan tanpa memasang apa pun.

  ./scripts/buat-paket.ps1                                   untuk komputer ini
  ./scripts/buat-paket.ps1 -Target aarch64-pc-windows-msvc   untuk sistem lain

Windows ARM64 bisa dibuat dari Windows x64. Paket macOS dan Linux dibuat di sistemnya
masing-masing, seperti di .github/workflows/rilis.yml.
#>
param([string]$Target)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$akar = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $akar

$komputer = (rustc -vV | Select-String '^host: (.+)$').Matches[0].Groups[1].Value
if (-not $Target) { $Target = $komputer }
$sistem = @{
    'x86_64-pc-windows-msvc'    = 'windows-x64'
    'aarch64-pc-windows-msvc'   = 'windows-arm64'
    'aarch64-apple-darwin'      = 'macos-arm64'
    'x86_64-unknown-linux-gnu'  = 'linux-x64'
    'aarch64-unknown-linux-gnu' = 'linux-arm64'
}[$Target]
if (-not $sistem) { throw "Target tidak didukung: $Target" }
$windows = $sistem -like 'windows-*'

$versi = ((cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).packages |
    Where-Object name -EQ 'parseindo').version
$nama = "Parseindo-$versi-$sistem"
$dist = Join-Path $akar 'dist'
$kerja = Join-Path $akar 'target' 'paket'
$folder = Join-Path $dist $nama

$runtime = Join-Path $kerja "runtime-$sistem"
& (Join-Path $PSScriptRoot 'unduh-model.ps1') -Target $Target -FolderRuntime $runtime

# Tanpa ini, path sumber di komputer pembuat (termasuk nama akunnya) tertanam di program.
$rumah = $HOME
$cargo = $env:CARGO_HOME ?? (Join-Path $rumah '.cargo')
$ganti = @("$rumah=~", "$(rustc --print sysroot)=rust", "$cargo=cargo", "$akar=parseindo")
$env:CARGO_ENCODED_RUSTFLAGS = @(
    $ganti | ForEach-Object { "--remap-path-prefix=$_" }
    if ($windows) { '-Clink-arg=/PDBALTPATH:%_PDB%' }
) -join [char]0x1f
# Folder terpisah supaya build sehari-hari tidak ikut diulang dari awal.
$env:CARGO_TARGET_DIR = $kerja
try { cargo build --locked --release -p parseindo --target $Target }
finally { $env:CARGO_ENCODED_RUSTFLAGS = $env:CARGO_TARGET_DIR = $null }

$program = Join-Path $kerja $Target 'release' ($windows ? 'parseindo.exe' : 'parseindo')
$isi = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($program))
foreach ($jejak in $rumah, $rumah.Replace('\', '/'), $akar) {
    if ($isi.Contains($jejak, [StringComparison]::OrdinalIgnoreCase)) { throw "Program memuat path lokal: $jejak" }
}

if (Test-Path $folder) { Remove-Item $folder -Recurse }
New-Item -ItemType Directory -Force $folder | Out-Null

# Hanya yang dipakai aplikasi; folder models/ bisa juga berisi model pembanding.
function Copy-Model($tujuan) {
    New-Item -ItemType Directory -Force $tujuan | Out-Null
    foreach ($m in 'pp-ocrv6_small_det.onnx', 'pp-ocrv6_small_rec.onnx', 'ppocrv6_dict.txt', 'pp-lcnet_x1_0_doc_ori.onnx') {
        Copy-Item (Join-Path 'models' $m) $tujuan
    }
    Copy-Item (Join-Path $runtime '*') $tujuan
}

function Copy-Dokumen($tujuan) {
    Copy-Item LICENSE (Join-Path $tujuan 'LICENSE.txt')
    Copy-Item README.md $tujuan
    & (Join-Path $PSScriptRoot 'lisensi-pihak-ketiga.ps1') -Target $Target -Keluar (Join-Path $tujuan 'LISENSI-PIHAK-KETIGA.txt')
}

function New-PaketWindows {
    Copy-Item $program (Join-Path $folder 'Parseindo.exe')
    Copy-Model (Join-Path $folder 'models')
    Copy-Dokumen $folder

    # Runtime Visual C++ ikut di sebelah program, karena tidak semua komputer punya.
    # onnxruntime.dll dibuat dengan toolset 14.44; runtime yang lebih lama bisa crash.
    $arsitektur = $sistem -replace '^windows-'
    $minimal = [version]'14.44'
    $dll = 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll'
    $calon = @(Get-ChildItem "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\$arsitektur\Microsoft.VC*.CRT",
            "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\$arsitektur\Microsoft.VC*.CRT" -Directory -ErrorAction Ignore |
            ForEach-Object FullName)
    if ($Target -eq $komputer) { $calon += "$env:SystemRoot\System32" }
    $vc = $calon | Where-Object {
        $d = $_
        -not ($dll | Where-Object {
                $f = Join-Path $d $_
                -not (Test-Path $f) -or [version](Get-Item $f).VersionInfo.FileVersionRaw -lt $minimal
            })
    } | Select-Object -First 1
    if (-not $vc) { throw "Runtime Visual C++ $minimal ke atas ($arsitektur) tidak ditemukan" }
    $dll | ForEach-Object { Copy-Item (Join-Path $vc $_) $folder }

    Compress-Archive $folder (Join-Path $dist "$nama.zip") -Force
    "runtime  $vc"
    "$nama.zip"
}

function New-PaketMac {
    $aplikasi = Join-Path $folder 'Parseindo.app'
    $biner = Join-Path $aplikasi 'Contents' 'MacOS'
    $sumber = Join-Path $aplikasi 'Contents' 'Resources'
    New-Item -ItemType Directory -Force $biner, $sumber | Out-Null
    Copy-Item $program (Join-Path $biner 'parseindo')
    Copy-Item packaging/parseindo.icns $sumber
    Copy-Model (Join-Path $sumber 'models')
    Copy-Dokumen $sumber
    # Versi macOS terendah mengikuti ONNX Runtime.
    $dylib = Join-Path $sumber 'models' 'libonnxruntime.dylib'
    $minimal = (otool -l $dylib | Select-String '^\s*minos (\S+)').Matches[0].Groups[1].Value
    (Get-Content packaging/Info.plist -Raw).Replace('@VERSI@', $versi).Replace('@MACOS@', $minimal) |
        Set-Content (Join-Path $aplikasi 'Contents' 'Info.plist') -NoNewline
    # Tanpa notarisasi: tanda tangan ini hanya supaya bisa jalan di Apple Silicon.
    codesign --force --sign - $dylib
    codesign --force --sign - $aplikasi
    codesign --verify --deep --strict $aplikasi
    ditto -c -k --keepParent $aplikasi (Join-Path $dist "$nama.zip")
    "macOS minimal  $minimal"
    "$nama.zip"
}

function New-PaketLinux {
    Copy-Item $program (Join-Path $folder 'parseindo')
    Copy-Model (Join-Path $folder 'models')
    Copy-Dokumen $folder
    chmod -R 'u=rwX,go=rX' $folder
    tar -C $dist -czf (Join-Path $dist "$nama.tar.gz") $nama

    $deb = Join-Path $kerja "deb-$sistem"
    if (Test-Path $deb) { Remove-Item $deb -Recurse }
    $dokumen = "$deb/usr/share/doc/parseindo"
    $ikon = "$deb/usr/share/icons/hicolor/512x512/apps"
    New-Item -ItemType Directory -Force "$deb/DEBIAN", "$deb/usr/lib", "$deb/usr/bin",
        "$deb/usr/share/applications", $ikon, $dokumen, "$deb/periksa/debian" | Out-Null
    Copy-Item $folder "$deb/usr/lib/parseindo" -Recurse
    Move-Item "$deb/usr/lib/parseindo/LICENSE.txt" "$dokumen/copyright"
    Move-Item "$deb/usr/lib/parseindo/README.md", "$deb/usr/lib/parseindo/LISENSI-PIHAK-KETIGA.txt" $dokumen
    ln -s ../lib/parseindo/parseindo "$deb/usr/bin/parseindo"
    Copy-Item packaging/parseindo.desktop "$deb/usr/share/applications"
    Copy-Item packaging/parseindo.png $ikon

    # dpkg-shlibdeps mencari pustaka sistem yang dipakai program.
    New-Item "$deb/periksa/debian/control" | Out-Null
    Push-Location "$deb/periksa"
    try {
        $butuh = (dpkg-shlibdeps -O "$deb/usr/lib/parseindo/parseindo" "$deb/usr/lib/parseindo/models/libonnxruntime.so" |
            Select-String '^shlibs:Depends=(.+)$').Matches[0].Groups[1].Value
    } finally { Pop-Location }
    Remove-Item "$deb/periksa" -Recurse
    @"
Package: parseindo
Version: $versi
Architecture: $(dpkg --print-architecture)
Maintainer: Kontributor Parseindo <https://github.com/aprakasa/parseindo>
Homepage: https://github.com/aprakasa/parseindo
Section: graphics
Priority: optional
Depends: $butuh, libvulkan1
Description: OCR dokumen Indonesia tanpa internet
 Membaca KTP, KK, SIM, STNK, dan dokumen lain dari foto atau PDF, lalu
 menampilkan datanya per isian untuk disalin.
"@ | Set-Content "$deb/DEBIAN/control"
    chmod -R 'u=rwX,go=rX' $deb
    dpkg-deb --build --root-owner-group $deb (Join-Path $dist "$nama.deb") | Out-Null
    "$nama.tar.gz"
    "$nama.deb"
}

$hasil = if ($windows) { New-PaketWindows } elseif ($sistem -like 'macos-*') { New-PaketMac } else { New-PaketLinux }
foreach ($h in $hasil) {
    if ($h -notlike "$nama.*") { $h; continue }
    $file = Join-Path $dist $h
    $hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLower()
    [IO.File]::WriteAllText("$file.sha256", "$hash  $h`n")
    '{0}  {1:N1} MB' -f $file, ((Get-Item $file).Length / 1MB)
}
