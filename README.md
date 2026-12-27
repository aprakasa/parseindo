# Parseindo

Aplikasi Windows dan macOS untuk pekerjaan administrasi yang sering menyalin data dari
dokumen Indonesia. Tarik foto atau PDF ke jendelanya, lalu salin datanya per field atau
langsung ke Excel. Semua diproses di komputer Anda.

**Situs dan unduhan: [aprakasa.github.io/parseindo](https://aprakasa.github.io/parseindo/)**

*Offline OCR for Indonesian identity and vehicle documents. Drop a photo or PDF, get
structured fields ready to copy. Nothing leaves your computer.*

![Kartu Keluarga contoh yang sudah diurai, dalam tema terang dan gelap](docs/tangkapan-layar.png)

## Dokumen yang diurai

| Dokumen | Pemeriksaan otomatis |
|---|---|
| KTP | NIK dicocokkan dengan tanggal lahir dan jenis kelamin |
| Kartu Keluarga | Sama seperti KTP, untuk tiap anggota |
| Akta kelahiran | Tanggal terbilang diubah ke angka dan dicocokkan dengan NIK |
| SIM | Format tanggal |
| STNK dan BPKB | Format nomor polisi, nomor BPKB, dan panjang nomor rangka |
| NPWP | Panjang nomor; di kartu badan terbitan baru, nomor 15 dan 16 digit dicocokkan |
| BPJS Kesehatan | NIK dicocokkan dengan tanggal lahir |
| Paspor | Angka pemeriksa di dua baris kode bawah (MRZ) |

Dokumen lain tetap dibaca dan ditampilkan sebagai teks per baris.

Format masukan: JPG (termasuk `.jfif`), PNG, WEBP, BMP, dan PDF (tiap halaman dibaca terpisah).
Folder juga bisa ditarik ke jendelanya; isi subfoldernya tidak ikut dibuka.

Gambar di clipboard bisa langsung ditempel dengan **Ctrl+V** (Mac: **Cmd+V**), misalnya screenshot
atau foto yang disalin dari WhatsApp Web.

### Banyak dokumen ke Excel

Tombol **Semua ke Excel** di atas daftar menyalin semua dokumen sejenis menjadi satu tabel: nama
kolom di baris pertama, lalu satu baris per dokumen. Kolom **Perlu Dicek** menyebut isian yang
masih diragukan. Untuk Kartu Keluarga, tabel anggotanya ada di bawah tabel kartu dan dihubungkan
dengan Nomor KK.

### BPKB dengan beberapa foto

Foto-foto dari satu BPKB bisa digabung menjadi satu hasil dan satu baris Excel:

- Otomatis, bila nama filenya memuat nama yang sama dan hanya berbeda nomor halaman, misalnya
  `01_bpkb_budi.jpg` dan `02_bpkb_budi.jpg`.
- Dengan tombol **Gabungkan**, untuk nama file lain seperti foto dari WhatsApp. Tombol
  **Pisahkan** mengeluarkan satu foto dari gabungannya.

Foto dengan nomor polisi, rangka, mesin, BPKB, atau faktur yang berbeda tidak digabung sendiri.
Bila tetap Anda gabungkan, isian yang berbeda ditandai.

## Memasang

Unduh paket untuk sistem Anda dari [situsnya](https://aprakasa.github.io/parseindo/#unduh)
atau dari [halaman rilis](https://github.com/aprakasa/parseindo/releases):

**Windows 10 atau 11**: `windows-x64.zip`, atau `windows-arm64.zip` untuk prosesor ARM

1. Klik kanan file `.zip`, pilih **Extract All**, dan taruh hasilnya di folder Anda sendiri.
2. Buka `Parseindo.exe` dari folder itu. Folder `models` harus tetap di sebelahnya.
3. Kalau muncul peringatan biru, klik **More info**, lalu **Run anyway**.

**macOS 14 ke atas (Apple Silicon)**: `macos-arm64.zip`

1. Klik dua kali file `.zip` untuk mengekstraknya.
2. Pindahkan `Parseindo.app` ke Applications, lalu buka dari sana.
3. Saat pertama dibuka, macOS akan memblokirnya. Klik **Done**, buka **System Settings > Privacy &
   Security**, gulir ke bawah, lalu klik **Open Anyway** di sebelah nama Parseindo.

Peringatan itu muncul karena programnya belum ditandatangani secara digital. Unduh hanya dari
situs atau halaman rilisnya, dan cocokkan checksum-nya dengan file `.sha256` bila ragu.

Butuh RAM 4 GB ke atas (8 GB disarankan). Mac dengan prosesor Intel tidak didukung, karena
ONNX Runtime tidak lagi menyediakannya. Paket Linux terakhir ada di versi 0.1.4 dan tidak
diperbarui lagi.

Versi yang terpasang dan tautan ke versi terbaru ada di tombol ⓘ di kanan atas (mulai 0.2.0).
Aplikasinya tidak memeriksa versi baru sendiri.

Aplikasinya sudah dicoba langsung di Windows x64 dan di Mac Apple Silicon. Versi Windows ARM64
belum pernah dijalankan di perangkat aslinya.

## Privasi

- Tidak ada akses internet, telemetri, atau akun. Tautan di dialog Tentang dibuka oleh browser
  Anda, dan hanya bila diklik.
- Isi dokumen hanya ada di memori selama aplikasi terbuka dan tidak ditulis ke disk.
- Hasil berkas yang dibuang dari daftar tetap diingat sampai aplikasi ditutup, supaya tidak
  dibaca ulang bila ditambahkan lagi.
- Yang disimpan hanya pilihan tampilan terang atau gelap, di file `Parseindo/tema.txt` dalam
  `%LOCALAPPDATA%` (Windows) atau `~/Library/Application Support` (macOS).
- Clipboard hanya dibaca saat Anda menempel, dan gambarnya tidak ditulis ke disk.
- Teks yang Anda salin masuk ke clipboard sistem. Bila riwayat clipboard (di Windows:
  Win+V) atau sinkronisasinya aktif, data itu ikut tersimpan di sana.

## Batasan

OCR bisa salah. Gambar yang buram atau sulit dibaca diberi peringatan, dan field yang
meragukan ditandai "Perlu dicek", tetapi salah baca pada nama dan alamat tidak selalu
ketahuan. **Cocokkan selalu dengan gambarnya sebelum dipakai.**

- Parser KK dan paspor baru diuji dengan masing-masing satu dokumen asli terbitan lama.
- Parser NPWP terbitan baru diuji dengan tiga dokumen asli, STNK dengan dua, BPJS dan akta
  dengan satu, dan BPKB dengan foto dari dua buku. Halaman pemilik BPKB dan NPWP lama sejauh
  ini baru diuji dengan dokumen fiktif. Laporan dari dokumen asli sangat membantu (lihat
  [CONTRIBUTING.md](CONTRIBUTING.md), jangan kirim dokumennya).
- Screenshot yang tulisannya kecil rawan salah atau tidak lengkap, dan peringatannya tidak selalu
  muncul. Perbesar dulu dokumennya di layar, lalu potong pas di dokumennya, atau pakai file aslinya.
- Angka Romawi di alamat kadang salah baca ("III" menjadi "II").
- Tulisan tangan dan foto HEIC belum didukung.

Aplikasi ini hanya membaca tulisan. Ia tidak memeriksa keaslian dokumen dan tidak
terhubung dengan Dukcapil, Polri, atau instansi lain. Pemrosesan data pribadi orang lain
tunduk pada UU No. 27 Tahun 2022 tentang Pelindungan Data Pribadi.

## Membangun dari sumber

Butuh [Rust](https://rustup.rs), CMake, dan
[PowerShell 7](https://learn.microsoft.com/powershell/scripting/install/installing-powershell),
ditambah:

- Windows: Visual Studio Build Tools (C++)
- macOS: Xcode Command Line Tools

```powershell
./scripts/unduh-model.ps1             # model OCR dan ONNX Runtime, sekitar 55 MB
cargo run --release -p parseindo
./scripts/buat-paket.ps1              # paket di dist/, untuk sistem yang sedang dipakai
```

Ada juga alat baris perintah untuk menguji OCR:

```powershell
cargo run --release -p parseindo-ocr --bin uji-ocr -- foto.jpg --data
```

## Lisensi

[MIT](LICENSE). Model OCR berasal dari [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR)
(Apache-2.0) yang dikonversi oleh [oar-ocr](https://github.com/GreatV/oar-ocr). Daftar
lengkapnya ada di `LISENSI-PIHAK-KETIGA.txt` di dalam paket rilis.
