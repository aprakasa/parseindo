# Berkontribusi

## Jangan pernah mengirim dokumen asli

Jangan melampirkan foto, PDF, tangkapan layar, atau teks dari dokumen asli di issue, pull
request, maupun commit, termasuk milik sendiri. Yang sudah terunggah sulit ditarik kembali.

Untuk melaporkan salah baca, jalankan:

```powershell
cargo run --release -p parseindo-ocr --bin uji-ocr -- foto.jpg --data --sensor
```

Semua huruf diganti `X` dan angka diganti `9`, sehingga susunannya terlihat tanpa isinya.
Ganti dulu nama file yang memuat nama orang, dan baca ulang hasilnya sebelum dikirim.

Simpan dokumen asli untuk uji pribadi di `sampel/asli`. Folder `sampel` diabaikan git.

## Menjalankan tes

```powershell
./scripts/unduh-model.ps1
pip install pillow
python scripts/buat-sampel.py sampel/fiktif
cargo fmt --check
cargo clippy --release --all-targets
cargo test --release
```

Sampelnya fiktif dan bertanda CONTOH. Pembuatnya memakai font Windows; di sistem lain,
unduh artefak `sampel-fiktif` dari CI ke folder `sampel/fiktif`. Tanpa model atau sampel, tes OCR dilewati.

## Pesan commit

Pakai [Conventional Commits](https://www.conventionalcommits.org/), misalnya
`feat: baca kartu pelajar` atau `fix: tanggal lahir KK yang terpotong`. Jenis yang dipakai:
`feat`, `fix`, `perf`, `docs`, `test`, `build`, `ci`, `refactor`, dan `chore`.

## Menambah jenis dokumen

1. Tambahkan pembuat sampel fiktif di `scripts/buat-sampel.py`.
2. Tambahkan varian `Jenis` dan parsernya di `crates/ocr/src/dokumen/`.
3. Tambahkan nilai yang diharapkan di `crates/ocr/tests/sampel.rs`.

Beri `catatan` pada field yang meragukan. Lebih baik kosong dan ditandai daripada terisi
dengan nilai yang salah.
