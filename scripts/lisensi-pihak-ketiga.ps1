#Requires -Version 7
<#
Mengumpulkan teks lisensi semua pustaka yang ikut di dalam program, model OCR, dan
ONNX Runtime. Gagal bila ada lisensi yang belum disetujui di bawah ini.
#>
param([Parameter(Mandatory)][string]$Keluar, [string]$Target = 'x86_64-pc-windows-msvc')
$ErrorActionPreference = 'Stop'
$akar = Join-Path $PSScriptRoot '..'

# MPL-2.0 hanya berlaku per file; pustakanya dipakai tanpa diubah.
$boleh = 'MIT', 'MIT-0', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', '0BSD', 'ISC', 'Zlib',
    'BSL-1.0', 'CC0-1.0', 'Unlicense', 'Unicode-3.0', 'MPL-2.0'

Push-Location $akar
try {
    $terpakai = cargo tree --locked -p parseindo -e normal --target $target --prefix none --format '{p}' |
        ForEach-Object { ($_ -split ' ')[0..1] -join ' ' } | Sort-Object -Unique
    if ($LASTEXITCODE) { throw 'cargo tree gagal' }
    $semua = (cargo metadata --locked --format-version 1 --filter-platform $target | ConvertFrom-Json).packages
    if ($LASTEXITCODE) { throw 'cargo metadata gagal' }
} finally { Pop-Location }
$paket = $semua | Where-Object { $_.source -and "$($_.name) v$($_.version)" -in $terpakai } | Sort-Object name, version

$ditolak = foreach ($p in $paket) {
    # Cukup satu pilihan "OR" yang diizinkan; semua bagian "AND" harus diizinkan.
    $bagian = ($p.license -replace '[()]', '' -replace '/', ' OR ' -replace 'WITH LLVM-exception', '') -split '\s+AND\s+'
    $lolos = $bagian | ForEach-Object { [bool](($_ -split '\s+OR\s+').Trim() | Where-Object { $_ -in $boleh }) }
    if (-not $p.license -or $lolos -contains $false) { "$($p.name) $($p.version): $($p.license)" }
}
if ($ditolak) { throw "Lisensi perlu ditinjau:`n$($ditolak -join "`n")" }

# Teks yang sama persis cukup dicantumkan sekali.
$teks = [ordered]@{}
foreach ($p in $paket) {
    Get-ChildItem (Split-Path $p.manifest_path) -File |
        Where-Object Name -Match '^(LICEN[SC]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)' |
        ForEach-Object {
            $isi = [IO.File]::ReadAllText($_.FullName).Replace("`r`n", "`n").Trim()
            if (-not $teks.Contains($isi)) { $teks[$isi] = [Collections.Generic.SortedSet[string]]::new() }
            [void]$teks[$isi].Add("$($p.name) $($p.version)")
        }
}

$vc = if ($Target -like '*-windows-*') {
    "Microsoft Visual C++ Runtime, hak cipta Microsoft Corporation`n" +
    "  Disertakan sebagai kode yang boleh didistribusikan ulang menurut lisensi Visual Studio.`n`n"
}
$garis = '=' * 80
$hasil = [Text.StringBuilder]::new()
[void]$hasil.AppendLine(@"
LISENSI PIHAK KETIGA

Parseindo memuat perangkat lunak dan model berikut.

Model OCR (Apache-2.0)
  PP-OCRv6 dan PP-LCNet, hak cipta PaddlePaddle Authors
  https://github.com/PaddlePaddle/PaddleOCR
  Dikonversi ke ONNX oleh proyek oar-ocr: https://github.com/GreatV/oar-ocr
  Teks lisensi Apache-2.0 ada di bagian oar-ocr di bawah.

ONNX Runtime (MIT), hak cipta Microsoft Corporation
  Lihat models/onnxruntime-LICENSE.txt dan models/onnxruntime-ThirdPartyNotices.txt

${vc}Pustaka Rust ($($paket.Count)). Kode sumber tiap pustaka: https://crates.io/crates/<nama>/<versi>
"@)
foreach ($p in $paket) { [void]$hasil.AppendLine("  $($p.name) $($p.version) - $($p.license)") }
foreach ($t in $teks.GetEnumerator()) {
    [void]$hasil.AppendLine("`n$garis`n$($t.Value -join ', ')`n$garis`n$($t.Key)")
}
[IO.File]::WriteAllText($Keluar, $hasil.ToString().Replace("`r`n", "`n").Replace("`n", "`r`n"))
"$($paket.Count) pustaka, $($teks.Count) teks lisensi"
