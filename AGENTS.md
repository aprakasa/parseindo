# Panduan untuk agen

Parseindo adalah aplikasi desktop (Rust, CPUI) yang membaca KTP, KK, dan dokumen Indonesia
lain dari foto atau PDF, sepenuhnya di komputer pengguna. Penggunanya terutama staf
administrasi, jadi yang dirilis hanya Windows dan macOS. Repo ini publik.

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
./scripts/buat-paket.ps1                        # paket ke dist/, untuk sistem yang sedang dipakai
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
| `crates/app` | Jendela aplikasi: antrean dan tampilan (`main.rs`), OCR di latar belakang (`mesin.rs`), tema terang dan gelap (`tema.rs`), gambar (`gambar.rs`), hasil berkas yang sudah dibuang (`ingatan.rs`), foto-foto dari satu BPKB (`buku.rs`), salinan ke Excel (`salin.rs`), gambar yang ditempel (`clipboard.rs`), versi dan kredit (`tentang.rs`) |
| `scripts` | Mengunduh model, membuat paket, sampel, ikon, dan situs |
| `situs` | Situs GitHub Pages, tanpa framework dan tanpa sumber dari luar |

Tampilan dites tanpa membuka jendela lewat `Harness` dari `cpui-test`, di akhir `main.rs`. Tes itu
tidak membuktikan tampilannya benar di layar, jadi jalankan juga aplikasinya dengan sampel fiktif.

Gaya situs ditulis untuk ponsel dulu; layar lebar ditambahkan lewat `min-width`. Yang bisa disentuh
tingginya minimal 44 piksel.

Cara menambah jenis dokumen ada di [CONTRIBUTING.md](CONTRIBUTING.md). Sampel fiktif baru ditaruh
di akhir daftar dalam `buat-sampel.py`, karena benih acaknya mengikuti urutan. Susunannya meniru
dokumen asli; lulus tes fiktif saja belum membuktikan dokumen aslinya terbaca.

Halaman-halaman BPKB hampir tidak punya nomor yang sama. Karena itu fotonya digabung menurut nama
file, dan isinya hanya dipakai untuk menolak supaya data dua kendaraan tidak tercampur.

Gambar yang tulisannya kecil, biasanya screenshot, dibaca dua kali: apa adanya, lalu diperbesar
(`Mesin::baca`). Patokannya tinggi tulisan, bukan ukuran gambar, karena memperbesar tulisan yang
sudah cukup besar malah bisa menurunkan ketepatan. Label kecil sering salah baca walau nilainya benar,
jadi bila bisa, kenali nilai juga dari letak atau isinya, bukan dari labelnya saja.

## Aturan keamanan

Foto dan PDF dianggap file yang tidak dipercaya.

- Foto dan gambar tempelan dibuka lewat `Sumber::muat`, yang memeriksa isinya, juga untuk ditampilkan. Jangan
  menebak jenis file dari namanya.
- PDF dibuka lewat `Sumber`, yang membatasi ukuran, waktu, dan panik.
- Semua sel untuk Excel lewat `sel_excel`.
- Folder `models` hanya dicari di sebelah program, karena isinya termasuk pustaka yang dijalankan.
- Aplikasi tidak boleh mengakses jaringan atau menulis isi dokumen ke disk, termasuk ke log.
  Tautan dibuka di browser lewat `tentang.rs`, dan hanya untuk alamat yang tertulis di sana.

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

- `oar-ocr`, `ort`, `hayro`, dan `cpui` dikunci ke satu versi. Versi `ort` harus sama dengan
  yang dipakai `oar-ocr`.
- `cpui` masih 0.x, jadi API-nya bisa berubah di tiap versi. Naikkan bersama `cpui-test`, dengan
  versi yang sama.
- Manifest Windows dipasang di `crates/app/build.rs`, karena cpui tidak menyertakannya. Menu macOS
  beserta Cmd+Q datang dari `winit`, yang dipakai cpui, jadi tidak ada kodenya di sini.
- Mac Intel tidak didukung, karena ONNX Runtime tidak menyediakannya.
- GitHub Actions dikunci ke hash commit, dan unduhan di `scripts/unduh-model.ps1` ke checksum.

## Rilis

Push ke `main` tidak menjalankan tes aplikasi, tetapi menerbitkan situs bila isinya berubah. Tes di
Windows dan macOS berjalan saat ada tag atau pull request, atau secara manual dari tab Actions.

1. Naikkan `version` di `Cargo.toml`, perbarui `Cargo.lock`, lalu commit.
2. Buat tag `vX.Y.Z` yang sama dengan versinya, lalu push. `rilis.yml` menjalankan tes, membuat
   paket untuk Windows x64, Windows ARM64, dan macOS ARM64, dan menyiapkan **draf** rilis.
3. Periksa checksum, coba paketnya, tulis catatan rilisnya, lalu terbitkan. Cara memasang di
   catatannya berasal dari `.github/cara-memasang.md`; samakan dengan situs dan README. Situsnya
   mengikuti rilis terbaru.
4. Bila tampilan atau fiturnya berubah, perbarui `docs/tangkapan-layar.png`, kedua versi WEBP-nya
   di `situs` (lebar 1650 dan 828), dan isi situs. Push perubahan itu setelah rilisnya terbit,
   karena situsnya langsung ikut berubah.

Tag dan rilis hanya dibuat atau diterbitkan kalau pemilik repo memintanya.
