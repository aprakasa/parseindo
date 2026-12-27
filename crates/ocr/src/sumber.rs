//! Asal gambar yang dibaca: file foto, atau satu halaman PDF.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use flate2::read::ZlibDecoder;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};
use oar_ocr::utils::load_image_from_memory;

use crate::tanpa_panik;

/// "jfif" adalah JPG biasa; browser di Windows sering menyimpannya dengan nama itu.
pub const EKSTENSI_GAMBAR: [&str; 6] = ["jpg", "jpeg", "jfif", "png", "webp", "bmp"];

/// Sisi terpanjang hasil render, sekitar 260 DPI untuk A4. Huruf kecil di KK masih
/// terbaca, dan masih di bawah batas ukuran deteksi teks (4000).
const SISI_PANJANG: f32 = 3000.0;

const RUSAK: &str = "PDF ini tidak bisa dibaca.";

const FOTO_MAKS: u64 = 128 * 1024 * 1024;
const PDF_MAKS: u64 = 512 * 1024 * 1024;

/// Batas isi satu aliran data PDF setelah dibongkar. Halaman A4 600 DPI berwarna sekitar
/// 100 MB; PDF 1 MB yang sengaja dibuat jahat bisa membengkak seribu kali lipat.
const BONGKAR_MAKS: usize = 256 * 1024 * 1024;

/// Batas waktu membuka PDF atau merender satu halamannya.
const WAKTU_MAKS: Duration = Duration::from_secs(60);

fn ekstensi(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

pub fn gambar(path: &Path) -> bool {
    EKSTENSI_GAMBAR.contains(&ekstensi(path).as_str())
}

pub fn pdf(path: &Path) -> bool {
    ekstensi(path) == "pdf"
}

/// Foto dan PDF yang langsung ada di dalam folder, menurut nama. Subfolder tidak dibuka, dan
/// file tersembunyi dilewati: macOS menaruh "._foto.jpg" yang bukan foto di flashdisk.
pub fn isi_folder(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut hasil = vec![];
    for isi in std::fs::read_dir(folder)? {
        let path = isi?.path();
        let nama = path.file_name().unwrap_or_default().to_string_lossy();
        if !nama.starts_with('.') && (gambar(&path) || pdf(&path)) && path.is_file() {
            hasil.push((nama.to_lowercase(), path));
        }
    }
    hasil.sort();
    Ok(hasil.into_iter().map(|(_, path)| path).collect())
}

#[derive(Clone)]
pub enum Sumber {
    Foto(PathBuf),
    /// Isi foto yang ditempel dari clipboard.
    Tempelan(Arc<[u8]>),
    /// Nomor halaman mulai dari 0.
    Halaman(Arc<BerkasPdf>, usize),
}

impl Sumber {
    /// Satu sumber per foto, atau satu per halaman PDF.
    pub fn buka(path: &Path) -> Result<Vec<Sumber>> {
        if !pdf(path) {
            return Ok(vec![Sumber::Foto(path.to_owned())]);
        }
        let path = path.to_owned();
        let pdf = Arc::new(dengan_batas(WAKTU_MAKS, move || BerkasPdf::buka(&path))?);
        Ok((0..pdf.jumlah())
            .map(|i| Sumber::Halaman(pdf.clone(), i))
            .collect())
    }

    pub fn muat(&self) -> Result<RgbImage> {
        match self {
            Sumber::Foto(path) => buka_foto(&baca_foto(path)?.1),
            Sumber::Tempelan(isi) => {
                format_foto(isi)?;
                buka_foto(isi)
            }
            Sumber::Halaman(pdf, i) => {
                let (pdf, i) = (pdf.clone(), *i);
                dengan_batas(WAKTU_MAKS, move || pdf.gambar(i))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatFoto {
    Jpeg,
    Png,
    Webp,
    Bmp,
}

/// Membaca file foto. Jenisnya ditentukan dari isi, bukan dari nama file, supaya file lain
/// yang dinamai .jpg ditolak.
pub fn baca_foto(path: &Path) -> Result<(FormatFoto, Vec<u8>)> {
    let isi = baca_file(path, FOTO_MAKS).context("gambar tidak bisa dibuka")?;
    Ok((format_foto(&isi)?, isi))
}

fn format_foto(isi: &[u8]) -> Result<FormatFoto> {
    Ok(match image::guess_format(isi) {
        Ok(ImageFormat::Jpeg) => FormatFoto::Jpeg,
        Ok(ImageFormat::Png) => FormatFoto::Png,
        Ok(ImageFormat::WebP) => FormatFoto::Webp,
        Ok(ImageFormat::Bmp) => FormatFoto::Bmp,
        _ => bail!("Isi file ini bukan foto JPG, PNG, WEBP, atau BMP."),
    })
}

fn buka_foto(isi: &[u8]) -> Result<RgbImage> {
    let foto = load_image_from_memory(isi).context("gambar tidak bisa dibuka")?;
    let mut foto = DynamicImage::ImageRgb8(foto);
    foto.apply_orientation(arah_foto(isi));
    Ok(foto.into_rgb8())
}

/// HP sering menyimpan foto dalam posisi rebah, lalu mencatat cara memutarnya di EXIF. Tanpa
/// ini fotonya tampil berbeda dari di penampil foto.
fn arah_foto(isi: &[u8]) -> Orientation {
    ImageReader::new(Cursor::new(isi))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_decoder().ok()?.orientation().ok())
        .unwrap_or(Orientation::NoTransforms)
}

fn baca_file(path: &Path, maks: u64) -> Result<Vec<u8>> {
    // Pipa bernama bisa membuat pembacaan menunggu selamanya.
    ensure!(std::fs::metadata(path)?.is_file(), "bukan file biasa");
    let mut isi = vec![];
    std::fs::File::open(path)?
        .take(maks + 1)
        .read_to_end(&mut isi)?;
    ensure!(
        isi.len() as u64 <= maks,
        "ukurannya lebih dari {} MB",
        maks / 1024 / 1024
    );
    Ok(isi)
}

/// Menjalankan `kerja` di thread sendiri. Thread yang macet tidak bisa dihentikan, tetapi
/// antreannya tetap bisa lanjut ke berkas berikutnya.
fn dengan_batas<T: Send + 'static>(
    lama: Duration,
    kerja: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let (kirim, terima) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let _ = kirim.send(kerja());
        })?;
    terima.recv_timeout(lama).unwrap_or_else(|e| {
        Err(match e {
            mpsc::RecvTimeoutError::Timeout => {
                anyhow!("PDF ini terlalu lama dibuka, jadi dilewati.")
            }
            mpsc::RecvTimeoutError::Disconnected => anyhow!(RUSAK),
        })
    })
}

/// Ada aliran data terkompresi yang isinya melebihi `maks`. Pustaka PDF membongkar semuanya
/// ke memori tanpa batas, jadi harus diperiksa sebelumnya.
fn membengkak(pdf: &[u8], maks: usize) -> bool {
    const KATA: &[u8] = b"stream";
    let mut penyangga = vec![0; 64 * 1024];
    let mut awal = 0;
    while let Some(i) = pdf[awal..].windows(KATA.len()).position(|w| w == KATA) {
        let posisi = awal + i;
        awal = posisi + KATA.len();
        if pdf[..posisi].ends_with(b"end") {
            continue;
        }
        let isi = pdf[awal..].strip_prefix(b"\r").unwrap_or(&pdf[awal..]);
        let isi = isi.strip_prefix(b"\n").unwrap_or(isi);
        // Kepala zlib: metode 8, dan dua byte pertamanya kelipatan 31.
        let zlib = matches!(isi, [a, b, ..]
            if a & 0x0f == 8 && u16::from_be_bytes([*a, *b]).is_multiple_of(31));
        if !zlib {
            continue;
        }
        let mut pembongkar = ZlibDecoder::new(isi);
        let mut jumlah = 0;
        while let Ok(n @ 1..) = pembongkar.read(&mut penyangga) {
            jumlah += n;
            if jumlah > maks {
                return true;
            }
        }
    }
    false
}

/// Gambar halaman untuk ditampilkan; jauh lebih kecil daripada piksel mentahnya.
pub fn jpeg(gambar: &RgbImage) -> Result<Vec<u8>> {
    let mut hasil = vec![];
    JpegEncoder::new_with_quality(&mut hasil, 85).encode_image(gambar)?;
    Ok(hasil)
}

pub struct BerkasPdf(Pdf);

impl BerkasPdf {
    pub fn buka(path: &Path) -> Result<Self> {
        let isi = baca_file(path, PDF_MAKS).context("PDF tidak bisa dibuka")?;
        ensure!(
            !membengkak(&isi, BONGKAR_MAKS),
            "PDF ini berisi data yang terlalu besar untuk dibuka."
        );
        let pdf = match tanpa_panik(RUSAK, || Pdf::new(isi))? {
            Ok(pdf) => pdf,
            Err(LoadPdfError::Decryption(_)) => {
                bail!("PDF ini dikunci kata sandi. Simpan ulang tanpa kata sandi, lalu coba lagi.")
            }
            Err(LoadPdfError::Invalid) => bail!("PDF ini rusak atau bukan PDF."),
        };
        ensure!(
            tanpa_panik(RUSAK, || pdf.pages().len())? > 0,
            "PDF ini tidak punya halaman."
        );
        Ok(Self(pdf))
    }

    pub fn jumlah(&self) -> usize {
        self.0.pages().len()
    }

    pub fn gambar(&self, nomor: usize) -> Result<RgbImage> {
        let halaman = self.0.pages().get(nomor).context("halaman tidak ada")?;
        let (lebar, tinggi) = halaman.render_dimensions();
        ensure!(lebar >= 1.0 && tinggi >= 1.0, "ukuran halaman tidak wajar");
        let skala = SISI_PANJANG / lebar.max(tinggi);
        let ukuran = PixmapSettings {
            x_scale: skala,
            y_scale: skala,
            bg_color: WHITE,
        };
        let hasil = tanpa_panik(RUSAK, || {
            render(
                halaman,
                &RenderCache::new(),
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &ukuran,
            )
        })?;
        let (w, h) = (u32::from(hasil.width()), u32::from(hasil.height()));
        // Latarnya putih penuh, jadi alfa selalu 255 dan boleh dibuang.
        let rgb = hasil
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        RgbImage::from_raw(w, h, rgb).context("ukuran hasil render tidak cocok")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PDF satu halaman 200x100 pt dengan satu kotak hitam di kiri bawah.
    fn contoh() -> Vec<u8> {
        let isi = "0 0 100 50 re f";
        let objek = [
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents 4 0 R>>".to_owned(),
            format!("<</Length {}>>stream\n{isi}\nendstream", isi.len()),
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut posisi = vec![];
        for (i, o) in objek.iter().enumerate() {
            posisi.push(pdf.len());
            pdf += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let xref = pdf.len();
        pdf += "xref\n0 5\n0000000000 65535 f \n";
        for p in posisi {
            pdf += &format!("{p:010} 00000 n \n");
        }
        pdf += &format!("trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF");
        pdf.into_bytes()
    }

    fn simpan(nama: &str, isi: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("parseindo-{}-{nama}", std::process::id()));
        std::fs::write(&path, isi).unwrap();
        path
    }

    #[test]
    fn halaman_pdf_menjadi_gambar() {
        let path = simpan("contoh.PDF", &contoh());
        let sumber = Sumber::buka(&path);
        std::fs::remove_file(&path).unwrap();
        let sumber = sumber.unwrap();
        assert_eq!(sumber.len(), 1);
        let g = sumber[0].muat().unwrap();
        assert_eq!(g.dimensions(), (3000, 1500));
        assert_eq!(g.get_pixel(100, 1400).0, [0, 0, 0]);
        assert_eq!(g.get_pixel(2900, 100).0, [255, 255, 255]);
    }

    #[test]
    fn pdf_berkata_sandi_ditolak_dengan_pesan() {
        // Satu halaman kosong, dikunci AES-256.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/terkunci.pdf");
        let pesan = Sumber::buka(&path).err().unwrap().to_string();
        assert!(pesan.contains("kata sandi"), "{pesan}");
    }

    #[test]
    fn foto_diputar_menurut_catatan_exif() {
        // Separuh kiri hitam; EXIF 6 berarti putar 90 derajat searah jarum jam.
        let foto = RgbImage::from_fn(64, 32, |x, _| image::Rgb([if x < 32 { 0 } else { 255 }; 3]));
        let mut jpeg = vec![];
        JpegEncoder::new(&mut jpeg).encode_image(&foto).unwrap();
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0".to_vec();
        exif.extend([0; 4]);
        let mut segmen = vec![0xff, 0xe1];
        segmen.extend((exif.len() as u16 + 2).to_be_bytes());
        segmen.extend(exif);
        jpeg.splice(2..2, segmen);

        let path = simpan("exif.jpg", &jpeg);
        let hasil = Sumber::Foto(path.clone()).muat();
        std::fs::remove_file(&path).unwrap();
        let g = hasil.unwrap();
        assert_eq!(g.dimensions(), (32, 64));
        assert!(g.get_pixel(16, 8).0[0] < 50 && g.get_pixel(16, 56).0[0] > 200);
    }

    #[test]
    fn panik_menjadi_pesan() {
        let hasil: Result<()> = tanpa_panik(RUSAK, || panic!("sengaja"));
        assert_eq!(hasil.unwrap_err().to_string(), RUSAK);
    }

    #[test]
    fn pdf_rusak_ditolak_dengan_pesan() {
        let path = simpan("rusak.pdf", b"bukan pdf");
        let hasil = Sumber::buka(&path);
        std::fs::remove_file(&path).unwrap();
        let pesan = hasil.err().unwrap().to_string();
        assert!(pesan.contains("rusak"), "{pesan}");
    }

    fn sementara(nama: &str, isi: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("parseindo-{}-{nama}", std::process::id()));
        std::fs::write(&path, isi).unwrap();
        path
    }

    #[test]
    fn svg_yang_dinamai_jpg_ditolak() {
        // SVG bisa memuat file lain atau alamat jaringan, jadi tidak boleh lolos ke layar.
        let path = sementara(
            "palsu.jpg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="\\server\a.png"/></svg>"#,
        );
        let (foto, muat) = (baca_foto(&path), Sumber::Foto(path.clone()).muat());
        std::fs::remove_file(&path).unwrap();
        assert!(foto.unwrap_err().to_string().contains("bukan foto"));
        assert!(muat.is_err());
    }

    #[test]
    fn jenis_foto_dilihat_dari_isinya() {
        assert!(gambar(Path::new("foto.JFIF")));
        let mut png = std::io::Cursor::new(vec![]);
        RgbImage::new(4, 3)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let path = sementara("sebenarnya-png.jpg", png.get_ref());
        let (foto, muat) = (baca_foto(&path), Sumber::Foto(path.clone()).muat());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(foto.unwrap().0, FormatFoto::Png);
        assert_eq!(muat.unwrap().dimensions(), (4, 3));

        let tempelan = |isi: &[u8]| Sumber::Tempelan(isi.into()).muat();
        assert_eq!(tempelan(png.get_ref()).unwrap().dimensions(), (4, 3));
        assert!(tempelan(b"<svg/>").is_err());
    }

    #[test]
    fn aliran_pdf_yang_membengkak_dikenali() {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
        z.write_all(&vec![b' '; 1_000_000]).unwrap();
        let isi = z.finish().unwrap();
        for baris in [&b"\n"[..], b"\r\n"] {
            let pdf = [b"<</Length 9>>stream", baris, &isi, b"\nendstream"].concat();
            assert!(membengkak(&pdf, 999_999));
            assert!(!membengkak(&pdf, 1_000_000));
        }
        assert!(!membengkak(&contoh(), 10));
    }

    #[test]
    fn pekerjaan_yang_macet_dilewati() {
        let macet = dengan_batas(Duration::from_millis(20), || {
            std::thread::sleep(Duration::from_secs(2));
            Ok(())
        });
        assert!(macet.unwrap_err().to_string().contains("terlalu lama"));
        assert_eq!(dengan_batas(WAKTU_MAKS, || Ok(7)).unwrap(), 7);
    }
}
