//! Menilai apakah foto cukup jelas untuk dipercaya hasil bacanya.

use image::RgbImage;

use crate::dokumen::paspor_sah;
use crate::{Teks, keyakinan};

// Dipilih dari 121 gambar fiktif: 17 dari 22 yang nilainya terbaca benar di bawah 90%
// tertangkap, dan tidak satu pun sampel wajar (kabur paling tinggi 0,12) ikut ditandai.
const KABUR_MAKSIMUM: f32 = 0.15;
const KEYAKINAN_MINIMUM: f32 = 0.95;
/// Tinggi tulisan dalam piksel. Pada dokumen asli yang dikecilkan, isian mulai hilang atau salah
/// di bawah ini; foto aslinya paling kecil 17.
const TINGGI_MINIMUM: f32 = 11.0;

/// Peringatan untuk pengguna bila hasil baca gambar ini tidak bisa diandalkan.
pub fn peringatan(gambar: &RgbImage, teks: &[Teks]) -> Option<&'static str> {
    if teks.is_empty() {
        return Some("Tidak ada tulisan yang terbaca. Coba foto atau pindai ulang.");
    }
    if tinggi_tengah(teks) < TINGGI_MINIMUM {
        return Some(
            "Tulisan di gambar ini terlalu kecil, jadi hasilnya rawan salah. Pakai file aslinya, atau perbesar dulu sebelum di-screenshot.",
        );
    }
    let mutu = Mutu::ukur(gambar, teks)?;
    if mutu.kabur > KABUR_MAKSIMUM {
        Some("Gambar ini buram atau goyang, jadi hasilnya rawan salah. Sebaiknya foto ulang.")
    } else if mutu.keyakinan < KEYAKINAN_MINIMUM && !paspor_sah(teks) {
        // Foto paspor sering memuat halaman lain yang samar; angka pemeriksa lebih pasti.
        Some("Banyak tulisan yang sulit dibaca, jadi hasilnya rawan salah. Sebaiknya foto ulang.")
    } else {
        None
    }
}

fn tinggi(teks: &Teks) -> f32 {
    let [a, b, c, d] = teks.sudut;
    let sisi = |p: (f32, f32), q: (f32, f32)| f32::hypot(p.0 - q.0, p.1 - q.1);
    ((sisi(a, d) + sisi(b, c)) / 2.0).min((sisi(a, b) + sisi(c, d)) / 2.0)
}

/// Nol bila tidak ada teks.
pub(crate) fn tinggi_tengah(teks: &[Teks]) -> f32 {
    let mut semua: Vec<f32> = teks.iter().map(tinggi).collect();
    semua.sort_by(f32::total_cmp);
    semua.get(semua.len() / 2).copied().unwrap_or(0.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mutu {
    /// Lebar tepi huruf yang kabur dibanding tinggi teksnya; makin besar makin buram.
    /// Dibuat relatif supaya foto kecil yang tajam tidak dianggap buram.
    pub kabur: f32,
    /// Rata-rata keyakinan OCR, dibobot panjang teks.
    pub keyakinan: f32,
}

impl Mutu {
    /// `None` bila tidak ada teks yang bisa diukur.
    pub fn ukur(gambar: &RgbImage, teks: &[Teks]) -> Option<Self> {
        let mut kabur: Vec<f32> = teks.iter().filter_map(|t| lebar_tepi(gambar, t)).collect();
        if kabur.is_empty() {
            return None;
        }
        kabur.sort_by(f32::total_cmp);
        Some(Self {
            kabur: kabur[kabur.len() / 2],
            keyakinan: keyakinan(teks),
        })
    }
}

/// Kontras dibagi kemiringan tepi paling curam = lebar tepi dalam piksel. Diukur
/// mendatar dan menurun, lalu diambil yang terburuk karena foto goyang hanya kabur
/// ke satu arah.
fn lebar_tepi(gambar: &RgbImage, teks: &Teks) -> Option<f32> {
    let [a, b, c, d] = teks.sudut;
    let tinggi = tinggi(teks);

    let batas = |nilai: [f32; 4], maks: u32| {
        let awal = nilai.into_iter().fold(f32::INFINITY, f32::min).max(0.0) as u32;
        let akhir = nilai.into_iter().fold(0.0, f32::max).ceil() as u32;
        (awal.min(maks), akhir.min(maks))
    };
    let (x0, x1) = batas([a.0, b.0, c.0, d.0], gambar.width());
    let (y0, y1) = batas([a.1, b.1, c.1, d.1], gambar.height());
    if x1 < x0 + 8 || y1 < y0 + 8 {
        return None;
    }

    let terang = |x: u32, y: u32| {
        let [r, g, b] = gambar.get_pixel(x, y).0.map(i32::from);
        (r * 77 + g * 150 + b * 29) >> 8
    };
    // Histogram: cukup cepat untuk ratusan potongan teks tanpa mengurutkan piksel.
    let (mut isi, mut datar, mut tegak) = ([0u32; 256], [0u32; 256], [0u32; 256]);
    for y in y0..y1 - 1 {
        for x in x0..x1 - 1 {
            let t = terang(x, y);
            isi[t as usize] += 1;
            datar[(terang(x + 1, y) - t).unsigned_abs() as usize] += 1;
            tegak[(terang(x, y + 1) - t).unsigned_abs() as usize] += 1;
        }
    }
    let kontras = persentil(&isi, 0.98) - persentil(&isi, 0.02);
    if kontras < 12.0 {
        return None;
    }
    let curam = persentil(&datar, 0.98)
        .min(persentil(&tegak, 0.98))
        .max(1.0);
    Some(kontras / curam / tinggi)
}

fn persentil(histogram: &[u32; 256], p: f32) -> f32 {
    let batas = (histogram.iter().sum::<u32>() as f32 * p) as u32;
    let mut jumlah = 0;
    histogram
        .iter()
        .position(|n| {
            jumlah += n;
            jumlah > batas
        })
        .unwrap_or(255) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, imageops};

    /// Garis-garis tegak dan mendatar setebal 3 piksel sebagai pengganti huruf.
    fn contoh(keyakinan: f32) -> (RgbImage, Vec<Teks>) {
        let gambar = RgbImage::from_fn(300, 60, |x, y| {
            let tinta = (15..45).contains(&y) && (x % 12 < 3 || y % 12 < 3);
            Rgb([if tinta { 30 } else { 220 }; 3])
        });
        let teks = Teks {
            isi: "CONTOH TULISAN".into(),
            keyakinan,
            sudut: [(10.0, 12.0), (290.0, 12.0), (290.0, 48.0), (10.0, 48.0)],
        };
        (gambar, vec![teks])
    }

    #[test]
    fn hanya_yang_buram_atau_meragukan_ditandai() {
        let (tajam, teks) = contoh(0.99);
        assert_eq!(peringatan(&tajam, &teks), None);
        let buram = imageops::blur(&tajam, 4.0);
        assert!(peringatan(&buram, &teks).unwrap().contains("buram"));
        assert!(
            peringatan(&tajam, &contoh(0.8).1)
                .unwrap()
                .contains("sulit dibaca")
        );
        assert!(
            peringatan(&tajam, &[])
                .unwrap()
                .contains("Tidak ada tulisan")
        );
    }

    #[test]
    fn tulisan_yang_terlalu_kecil_ditandai() {
        let (gambar, mut teks) = contoh(0.99);
        teks[0].sudut = [(10.0, 12.0), (290.0, 12.0), (290.0, 21.0), (10.0, 21.0)];
        assert!(
            peringatan(&gambar, &teks)
                .unwrap()
                .contains("terlalu kecil")
        );
    }

    #[test]
    fn kotak_di_luar_gambar_tidak_panik() {
        let (gambar, mut teks) = contoh(0.99);
        teks[0].sudut = [
            (-50.0, -20.0),
            (900.0, -20.0),
            (900.0, 400.0),
            (-50.0, 400.0),
        ];
        peringatan(&gambar, &teks);
        teks[0].sudut = [(900.0, 900.0); 4];
        assert_eq!(Mutu::ukur(&gambar, &teks), None);
    }
}
