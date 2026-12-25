#Requires -Version 7
<#
Mengunduh model OCR dan ONNX Runtime ke folder models/. Aman dijalankan ulang: file
yang sudah ada hanya diperiksa checksum-nya.

  ./scripts/unduh-model.ps1          yang dipakai aplikasi
  ./scripts/unduh-model.ps1 -Semua   ditambah model pembanding untuk uji-ocr

-Target dan -FolderRuntime dipakai buat-paket.ps1 untuk membuat paket sistem lain.
#>
param([switch]$Semua, [string]$Target, [string]$FolderRuntime)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$tujuan = Join-Path $PSScriptRoot '..' 'models'
New-Item -ItemType Directory -Force $tujuan | Out-Null
$tujuan = (Resolve-Path $tujuan).Path
if (-not $FolderRuntime) { $FolderRuntime = $tujuan }
New-Item -ItemType Directory -Force $FolderRuntime | Out-Null
if (-not $Target) { $Target = (rustc -vV | Select-String '^host: (.+)$').Matches[0].Groups[1].Value }

function Test-Checksum($file, $sha256) {
    (Get-FileHash $file -Algorithm SHA256).Hash -eq $sha256
}

# Checksum dicocokkan dengan yang tercantum di halaman rilis GitHub oar-ocr.
$rilis = 'https://github.com/GreatV/oar-ocr/releases/download'
$daftar = [ordered]@{
    "$rilis/v0.7.0/pp-ocrv6_small_det.onnx" = 'd73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e'
    "$rilis/v0.7.0/pp-ocrv6_small_rec.onnx" = '5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634'
    "$rilis/v0.7.0/ppocrv6_dict.txt" = 'b5f2bfe2bdd9448429e3e82b51c789775d9b42f2403d082b00662eb77e401c5d'
    "$rilis/v0.3.0/pp-lcnet_x1_0_doc_ori.onnx" = 'bbcd6c2b43ab15d2e605455aef2cd280ab87b570824522d24a69e9298875a1ac'
}
if ($Semua) {
    $daftar += [ordered]@{
        "$rilis/v0.7.0/pp-ocrv6_medium_det.onnx" = 'eb13b44b25bb36f89528b68720af8a61d9cf381176107f465db1757b65d086e1'
        "$rilis/v0.7.0/pp-ocrv6_medium_rec.onnx" = '9c09abf0957f7968c7586464b7397b84ad2387a0497a351af40e9acc71b673ba'
        "$rilis/v0.3.0/latin_pp-ocrv5_mobile_rec.onnx" = 'e3a6bfeea1c8a01d6fccfd480a0bd363fd907f8c65931e228bb2736f5c3e142f'
        "$rilis/v0.3.0/ppocrv5_latin_dict.txt" = 'ccbcc45730b3fbbd9050c5bc74db6a99067141ef1035e3d14889a84a6b9b1aff'
        "$rilis/v0.3.0/pp-ocrv5_mobile_det.onnx" = '1eb7b4f7ab657ebd1c66d5f79bca7497f29768a2e3c15e52daecbba1a8e4a039'
        "$rilis/v0.3.0/uvdoc.onnx" = '1092557894d49644e7858b293df6cb9c873d53e51319b91a8614ca9c71686dc0'
    }
}

# Unduh ke nama sementara supaya unduhan yang terputus atau rusak tidak dianggap selesai.
$ambil = {
    param($url, $file, $sha256)
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest $url -OutFile "$file.part" -MaximumRetryCount 3 -RetryIntervalSec 5
    if ((Get-FileHash "$file.part" -Algorithm SHA256).Hash -ne $sha256) {
        Remove-Item "$file.part"
        throw "Checksum tidak cocok: $url"
    }
    Move-Item "$file.part" $file -Force
}

$kurang = @(foreach ($d in $daftar.GetEnumerator()) {
    $file = Join-Path $tujuan (Split-Path $d.Key -Leaf)
    if ((Test-Path $file) -and (Test-Checksum $file $d.Value)) { continue }
    [pscustomobject]@{ Url = $d.Key; File = $file; Sha = $d.Value }
})
$skrip = $ambil.ToString()
$kurang | ForEach-Object -ThrottleLimit 4 -Parallel {
    & ([scriptblock]::Create($using:skrip)) $_.Url $_.File $_.Sha
    "unduh   $(Split-Path $_.File -Leaf)"
}

# ONNX Runtime resmi Microsoft, dimuat sebagai pustaka terpisah. Checksum dicocokkan
# dengan yang tercantum di halaman rilisnya. Tidak ada versi untuk macOS Intel.
$versi = '1.31.1'
$pilihan = @{
    'x86_64-pc-windows-msvc'    = 'win-x64', 'zip', 'onnxruntime.dll', 'onnxruntime.dll', '5869e26bb25314375f2d5ef1877e3ea06b1543d6c710e6e4a1ec2f7177ab4b2c'
    'aarch64-pc-windows-msvc'   = 'win-arm64', 'zip', 'onnxruntime.dll', 'onnxruntime.dll', '817f4129073f84f81cde3ff92b1a4e06d007691e7208deed08a8b6d6df143f7f'
    'aarch64-apple-darwin'      = 'osx-arm64', 'tgz', "libonnxruntime.$versi.dylib", 'libonnxruntime.dylib', '2e1344a1926ee50eb25b38153cb6992c3567515aef0e677a1a520a1798896d6f'
    'x86_64-unknown-linux-gnu'  = 'linux-x64', 'tgz', "libonnxruntime.so.$versi", 'libonnxruntime.so', 'c849e36a1ef3e22d4ff217b9d1ce4a3cf5b9467b975610913ae959ad5b16bdc9'
    'aarch64-unknown-linux-gnu' = 'linux-aarch64', 'tgz', "libonnxruntime.so.$versi", 'libonnxruntime.so', '5317505e2da99be65f8e2775ba3c2afd6d2961fd78aba1bd8f56159f48820c78'
}[$Target]
if (-not $pilihan) { throw "ONNX Runtime tidak tersedia untuk $Target" }
$paket, $jenis, $asal, $nama, $sha256 = $pilihan
$isi = [ordered]@{
    "lib/$asal"             = $nama
    'LICENSE'               = 'onnxruntime-LICENSE.txt'
    'ThirdPartyNotices.txt' = 'onnxruntime-ThirdPartyNotices.txt'
}
if ($isi.Values | Where-Object { -not (Test-Path (Join-Path $FolderRuntime $_)) }) {
    $sementara = Join-Path $FolderRuntime 'unduhan'
    if (Test-Path $sementara) { Remove-Item $sementara -Recurse }
    New-Item -ItemType Directory $sementara | Out-Null
    $arsip = Join-Path $sementara "runtime.$jenis"
    & $ambil "https://github.com/microsoft/onnxruntime/releases/download/v$versi/onnxruntime-$paket-$versi.$jenis" $arsip $sha256
    if ($jenis -eq 'zip') { Expand-Archive $arsip $sementara }
    else {
        tar -xzf $arsip -C $sementara
        if ($LASTEXITCODE) { throw 'Arsip ONNX Runtime gagal dibuka' }
    }
    foreach ($a in $isi.Keys) {
        Copy-Item (Join-Path $sementara "onnxruntime-$paket-$versi" $a) (Join-Path $FolderRuntime $isi[$a]) -Force
    }
    Remove-Item $sementara -Recurse
    "unduh   onnxruntime $versi ($paket)"
}
"models/ siap"
