# Menyusun situs ke dist/situs, dengan tautan dan ukuran paket dari rilis terbaru di GitHub.
# Butuh gh yang sudah login. Pakai: ./scripts/buat-situs.ps1
param([string]$Repo = 'aprakasa/parseindo')
$ErrorActionPreference = 'Stop'

$akar = Split-Path $PSScriptRoot
$tujuan = Join-Path $akar 'dist/situs'

$json = gh api "repos/$Repo/releases/latest"
if ($LASTEXITCODE) { throw 'rilis terbaru tidak bisa dibaca' }
$rilis = $json | ConvertFrom-Json
$versi = $rilis.tag_name.TrimStart('v')

# Paket yang belum diunggah menggagalkan skrip, supaya situs tidak memuat tautan mati.
$paket = {
    param($akhiran)
    $aset = $rilis.assets | Where-Object name -EQ "Parseindo-$versi-$akhiran"
    if (-not $aset) { throw "rilis $versi belum punya paket $akhiran" }
    $aset
}
$html = Get-Content (Join-Path $akar 'situs/index.html') -Raw
$html = $html.Replace('{{versi}}', $versi)
$html = [regex]::Replace($html, '\{\{url:(.+?)\}\}', { (& $paket $args[0].Groups[1].Value).browser_download_url })
$html = [regex]::Replace($html, '\{\{ukuran:(.+?)\}\}', { '{0:0} MB' -f ((& $paket $args[0].Groups[1].Value).size / 1MB) })
if ($html.Contains('{{')) { throw 'masih ada isian yang belum diganti di index.html' }

if (Test-Path $tujuan) { Remove-Item $tujuan -Recurse }
New-Item -ItemType Directory $tujuan | Out-Null
Copy-Item (Join-Path $akar 'situs/*') $tujuan
Copy-Item (Join-Path $akar 'docs/tangkapan-layar.png') $tujuan
Copy-Item (Join-Path $akar 'packaging/parseindo.png') (Join-Path $tujuan 'ikon.png')
Set-Content (Join-Path $tujuan 'index.html') $html -NoNewline
"Situs untuk versi $versi ada di $tujuan"
