# Panduan untuk agen

Parseindo adalah aplikasi desktop (Rust, GPUI) yang membaca KTP, KK, dan dokumen Indonesia
lain dari foto atau PDF, sepenuhnya di komputer pengguna. Repo ini publik.

## Data pribadi

- `sampel/asli` berisi dokumen asli milik orang. Jangan tampilkan, kutip, atau salin isinya
  ke kode, tes, commit, issue, atau layanan luar. Kalau perlu memeriksanya, pakai
  `uji-ocr` dengan `--data --sensor`.
- Data di tes, sampel, dan situs harus fiktif. Jangan menyamarkan data asli; karang yang baru.
- `.gitignore` menolak semua gambar dan PDF kecuali di tempat yang disebut di sana. Jangan
  memakai `git add -f`.

## Perintah

```powershell
./scripts/unduh-model.ps1                       # sekali saja: model dan ONNX Runtime ke models/
python scripts/buat-sampel.py sampel/fiktif     # sampel fiktif, butuh Windows dan Pillow
cargo run --release -p parseindo
cargo run --release -p parseindo-ocr --bin uji-ocr -- foto.jpg --data --sensor
./scripts/buat-situs.ps1                        # situs ke dist/situs, butuh gh yang sudah login
```

Sebelum commit yang mengubah kode Rust:

```powershell
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
```

Selalu pakai `--release`; OCR terlalu lambat tanpanya. Tes `sampel` butuh sekitar lima menit,
dan **dilewati tanpa gagal** bila `models/` atau `sampel/fiktif` tidak ada, jadi pastikan
keduanya ada sebelum menyimpulkan bahwa OCR-nya lolos. Di Windows, CMake harus ada di `PATH`.

## Susunan

| Tempat | Isi |
|---|---|
| `crates/ocr` | Pustaka: membuka file (`sumber.rs`), OCR (`lib.rs`), mengurai dokumen (`dokumen.rs`, `dokumen/`), menilai mutu gambar (`mutu.rs`) |
| `crates/app` | Jendela aplikasi: antrean dan tampilan (`main.rs`), OCR di latar belakang (`mesin.rs`), tema terang dan gelap (`tema.rs`), gambar (`gambar.rs`), hasil berkas yang sudah dibuang (`ingatan.rs`), foto-foto dari satu BPKB (`buku.rs`), menu macOS (`menu.rs`), salinan ke Excel (`salin.rs`) |
| `scripts` | Mengunduh model, membuat paket, sampel, ikon, dan situs |
| `situs` | Situs GitHub Pages, tanpa framework dan tanpa sumber dari luar |

Cara menambah jenis dokumen ada di [CONTRIBUTING.md](CONTRIBUTING.md). Sampel fiktif baru ditaruh
di akhir daftar dalam `buat-sampel.py`, karena benih acaknya mengikuti urutan. Susunannya meniru
dokumen asli; lulus tes fiktif saja belum membuktikan dokumen aslinya terbaca.

Halaman-halaman BPKB hampir tidak punya nomor yang sama. Karena itu fotonya digabung menurut nama
file, dan isinya hanya dipakai untuk menolak supaya data dua kendaraan tidak tercampur.

## Aturan keamanan

Foto dan PDF dianggap file yang tidak dipercaya.

- Foto dibuka lewat `sumber::baca_foto`, yang memeriksa isinya. Jangan memberikan path langsung
  ke `img()` GPUI: file yang bukan gambar dirender sebagai SVG, dan SVG bisa membuka file lain
  atau alamat jaringan.
- PDF dibuka lewat `Sumber`, yang membatasi ukuran, waktu, dan panik.
- Semua sel untuk Excel lewat `sel_excel`.
- Folder `models` hanya dicari di sebelah program, karena isinya termasuk pustaka yang dijalankan.
- Aplikasi tidak boleh mengakses jaringan atau menulis isi dokumen ke disk, termasuk ke log.

## Kebiasaan

- Nama, komentar, teks tampilan, dan dokumentasi berbahasa Indonesia. Komentar menjelaskan
  alasan, bukan mengulang kodenya.
- Teks untuk pengguna singkat dan apa adanya. Jangan menjanjikan akurasi atau menyebut sistem
  yang belum pernah dicoba sebagai sudah didukung penuh.
- Nilai yang meragukan diberi `catatan` supaya ditandai "perlu dicek". Lebih baik kosong
  daripada salah tanpa tanda.
- Commit memakai Conventional Commits berbahasa Indonesia, misalnya
  `fix(app): cari folder models hanya di sebelah program`.

## Pustaka yang dikunci

- `oar-ocr`, `ort`, `hayro`, dan `gpui-kit` dikunci ke satu versi. Versi `ort` harus sama dengan
  yang dipakai `oar-ocr`.
- Fitur `x11` milik `gpui-kit` tidak bisa dipakai, karena bentrok lewat `unicode-properties`. Di
  Linux, fitur itu dinyalakan lewat `gpui-fast-platform`. Begitu juga `test-support`, yang
  dinyalakan lewat `gpui-fast`.
- Mac Intel tidak didukung, karena ONNX Runtime tidak menyediakannya.
- GitHub Actions dikunci ke hash commit, dan unduhan di `scripts/unduh-model.ps1` ke checksum.

## Rilis

Push ke `main` tidak menjalankan tes aplikasi. Tes di tiga sistem berjalan saat ada tag atau
pull request, atau secara manual dari tab Actions.

1. Naikkan `version` di `Cargo.toml`, perbarui `Cargo.lock`, lalu commit.
2. Buat tag `vX.Y.Z` yang sama dengan versinya, lalu push. `rilis.yml` menjalankan tes, membuat
   paket untuk lima sistem, dan menyiapkan **draf** rilis.
3. Periksa checksum, coba paketnya, tulis catatan rilisnya, lalu terbitkan. Situsnya mengikuti
   rilis terbaru.

Tag dan rilis hanya dibuat atau diterbitkan kalau pemilik repo memintanya.
