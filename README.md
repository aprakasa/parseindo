# Parseindo

Aplikasi Windows, macOS, dan Linux untuk membaca dokumen Indonesia. Tarik foto atau PDF
ke jendelanya, lalu salin datanya per field atau langsung ke Excel. Semua diproses di
komputer Anda.

**Situs dan unduhan: [aprakasa.github.io/parseindo](https://aprakasa.github.io/parseindo/)**

*Offline OCR for Indonesian identity and vehicle documents. Drop a photo or PDF, get
structured fields ready to copy. Nothing leaves your computer.*

![Kartu Keluarga contoh yang sudah diurai](docs/tangkapan-layar.png)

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

Format masukan: JPG, PNG, WEBP, BMP, dan PDF (tiap halaman dibaca terpisah).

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

| Sistem | File | Cara menjalankan |
|---|---|---|
| Windows 10/11 | `windows-x64.zip`, atau `windows-arm64.zip` untuk prosesor ARM | Ekstrak semuanya, lalu buka `Parseindo.exe` |
| macOS 14 ke atas (Apple Silicon) | `macos-arm64.zip` | Ekstrak, lalu pindahkan `Parseindo.app` ke Applications |
| Ubuntu 22.04, Debian 12, atau yang lebih baru | `linux-x64.deb` atau `linux-arm64.deb` | `sudo apt install ./<nama file>` |
| Linux lain | `linux-x64.tar.gz` atau `linux-arm64.tar.gz` | Ekstrak, lalu jalankan `./parseindo` |

Paket `.tar.gz` membutuhkan `libxkbcommon-x11` dan `libvulkan`, yang biasanya sudah ada di
Linux dengan desktop. Folder `models` harus tetap di sebelah programnya. Butuh RAM 4 GB ke atas (8 GB
disarankan). Mac dengan prosesor Intel tidak didukung, karena ONNX Runtime tidak lagi
menyediakannya.

Sejauh ini aplikasinya baru dicoba langsung di Windows x64 dan Ubuntu x64 (lewat WSL). Di
macOS, aplikasinya sudah bisa dibuka di Mac asli, tetapi belum dicoba menyeluruh. Versi ARM64
untuk Windows dan Linux belum pernah dijalankan.

Programnya belum ditandatangani secara digital, jadi Windows SmartScreen atau macOS
Gatekeeper bisa menampilkan peringatan. Cocokkan dulu checksum-nya dengan file `.sha256`
di halaman rilis. Di macOS, izinkan lewat System Settings > Privacy & Security.

## Privasi

- Tidak ada akses internet, telemetri, atau akun.
- Isi dokumen hanya ada di memori selama aplikasi terbuka dan tidak ditulis ke disk.
- Hasil berkas yang dibuang dari daftar tetap diingat sampai aplikasi ditutup, supaya tidak
  dibaca ulang bila ditambahkan lagi.
- Yang disimpan hanya pilihan tampilan terang atau gelap, di file `Parseindo/tema.txt` dalam
  `%LOCALAPPDATA%` (Windows), `~/Library/Application Support` (macOS), atau `~/.config`
  (Linux).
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
- Debian dan Ubuntu: `bash scripts/pasang-pustaka-linux.sh`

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
