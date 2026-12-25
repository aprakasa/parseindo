//! Mengembalikan spasi yang dilewatkan model OCR ("BUDISANTOSO" -> "BUDI SANTOSO").
//!
//! Model sering menghapus spasi sempit walau semua hurufnya benar. Jarak kosong
//! antarhuruf di gambar lebih bisa dipercaya untuk ini.

use image::RgbImage;

/// Lebar celah yang dianggap spasi: (bagian dari tinggi huruf, kelipatan celah umum
/// di baris itu). Angkanya dipilih dari pengukuran sekitar 2.800 celah pada sampel
/// fiktif; salah menyisipkan spasi lebih merugikan daripada melewatkannya.
const CELAH_BIASA: (f32, f32) = (0.21, 2.0);
/// Huruf tipis dan tanda baca diapit ruang kosong bawaan, terutama di font mesin ketik.
const CELAH_TIPIS: (f32, f32) = (0.30, 1.9);
/// Tinggi baris saat celahnya diukur, dalam piksel.
const TINGGI_UKUR: f32 = 96.0;

/// `pusat`: posisi tengah tiap karakter `teks` sepanjang arah baca, 0.0 sampai 1.0.
pub fn pulihkan(gambar: &RgbImage, sudut: &[(f32, f32); 4], teks: &str, pusat: &[f32]) -> String {
    let huruf: Vec<char> = teks.chars().collect();
    if huruf.len() != pusat.len() || huruf.len() < 3 {
        return teks.to_owned();
    }
    let Some(garis) = Garis::baca(gambar, sudut) else {
        return teks.to_owned();
    };

    let mut lebar: Vec<f32> = garis.celah.iter().map(|(a, b)| (b - a) as f32).collect();
    lebar.sort_by(f32::total_cmp);
    let umum = lebar.get(lebar.len() / 2).copied().unwrap_or(0.0);

    let mut sisip = vec![false; huruf.len()];
    for &(a, b) in &garis.celah {
        let tengah = (a + b) as f32 / 2.0 / garis.lebar as f32;
        // Celah harus jatuh di antara dua karakter yang berurutan.
        let kanan = pusat.partition_point(|p| *p < tengah);
        if kanan == 0 || kanan == huruf.len() {
            continue;
        }
        let (k, n) = (huruf[kanan - 1], huruf[kanan]);
        // Angka "1" punya ruang kosong lebar, dan deretan angka tidak berspasi.
        let boleh = (k.is_alphanumeric() || ".,)".contains(k))
            && (n.is_alphanumeric() || n == '(')
            && !(k.is_ascii_digit() && n.is_ascii_digit());
        let tipis = |c: char| "I1lJ.,()".contains(c);
        let (bagian, kelipatan) = if tipis(k) || tipis(n) {
            CELAH_TIPIS
        } else {
            CELAH_BIASA
        };
        let jarak = (b - a) as f32;
        if boleh && jarak > bagian * garis.tinggi_huruf && jarak > kelipatan * umum {
            sisip[kanan] = true;
        }
    }

    let mut hasil = String::with_capacity(teks.len() + 4);
    for (c, spasi) in huruf.into_iter().zip(sisip) {
        if spasi {
            hasil.push(' ');
        }
        hasil.push(c);
    }
    hasil
}

struct Garis {
    lebar: usize,
    tinggi_huruf: f32,
    /// Rentang kolom kosong di antara tinta.
    celah: Vec<(usize, usize)>,
}

impl Garis {
    fn baca(gambar: &RgbImage, sudut: &[(f32, f32); 4]) -> Option<Self> {
        let [p0, p1, p2, p3] = *sudut;
        let jarak = |a: (f32, f32), b: (f32, f32)| f32::hypot(b.0 - a.0, b.1 - a.1);
        let lebar = jarak(p0, p1).max(jarak(p3, p2)).round() as usize;
        let tinggi = jarak(p0, p3).max(jarak(p1, p2)).round() as usize;
        if tinggi < 8 || lebar < tinggi || lebar > 10_000 {
            return None;
        }
        // Pada foto kecil spasi hanya 3-4 piksel; perbesar supaya jaraknya terukur halus.
        let skala = (TINGGI_UKUR / tinggi as f32).max(1.0);
        let lebar = (lebar as f32 * skala) as usize;
        let tinggi = (tinggi as f32 * skala) as usize;

        let mut terang = Vec::with_capacity(lebar * tinggi);
        for y in 0..tinggi {
            let v = (y as f32 + 0.5) / tinggi as f32;
            for x in 0..lebar {
                let u = (x as f32 + 0.5) / lebar as f32;
                let campur = |a: f32, b: f32, c: f32, d: f32| {
                    (a * (1.0 - u) + b * u) * (1.0 - v) + (d * (1.0 - u) + c * u) * v
                };
                terang.push(luma(
                    gambar,
                    campur(p0.0, p1.0, p2.0, p3.0),
                    campur(p0.1, p1.1, p2.1, p3.1),
                ));
            }
        }

        let mut urut = terang.clone();
        urut.sort_by(f32::total_cmp);
        let gelap = urut[urut.len() / 20];
        let latar = urut[urut.len() * 7 / 10];
        if latar - gelap < 25.0 {
            return None;
        }
        let batas = latar - 0.45 * (latar - gelap);
        let tinta = |x: usize, y: usize| terang[y * lebar + x] < batas;

        let baris: Vec<usize> = (0..tinggi)
            .filter(|&y| (0..lebar).filter(|&x| tinta(x, y)).count() * 25 > lebar)
            .collect();
        let (atas, bawah) = (*baris.first()?, *baris.last()?);
        let tinggi_huruf = bawah - atas + 1;

        let berisi: Vec<bool> = (0..lebar)
            .map(|x| (atas..=bawah).filter(|&y| tinta(x, y)).count() * 14 > tinggi_huruf)
            .collect();
        let mut celah = vec![];
        let mut akhir_tinta = None;
        for (x, _) in berisi.iter().enumerate().filter(|(_, b)| **b) {
            if let Some(akhir) = akhir_tinta.filter(|a| x > a + 1) {
                celah.push((akhir + 1, x));
            }
            akhir_tinta = Some(x);
        }
        Some(Self {
            lebar,
            tinggi_huruf: tinggi_huruf as f32,
            celah,
        })
    }
}

/// Kecerahan pada posisi pecahan (interpolasi bilinear).
fn luma(gambar: &RgbImage, x: f32, y: f32) -> f32 {
    let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
    let (x0, y0) = (x as u32, y as u32);
    let (fx, fy) = (x.fract(), y.fract());
    let di = |x: u32, y: u32| {
        let [r, g, b] = gambar
            .get_pixel(x.min(gambar.width() - 1), y.min(gambar.height() - 1))
            .0;
        0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)
    };
    (di(x0, y0) * (1.0 - fx) + di(x0 + 1, y0) * fx) * (1.0 - fy)
        + (di(x0, y0 + 1) * (1.0 - fx) + di(x0 + 1, y0 + 1) * fx) * fy
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// Balok hitam selebar 10 px sebagai huruf, dengan jarak yang ditentukan.
    fn balok(jarak: &[u32]) -> (RgbImage, [(f32, f32); 4], Vec<f32>) {
        let mut x = 5;
        let mut posisi = vec![x];
        for j in jarak {
            x += 10 + j;
            posisi.push(x);
        }
        let (w, h) = (x + 15, 30);
        let gambar = RgbImage::from_fn(w, h, |px, py| {
            let kena = posisi.iter().any(|p| (*p..p + 10).contains(&px));
            Rgb(if kena && (5..25).contains(&py) {
                [20; 3]
            } else {
                [220; 3]
            })
        });
        let (wf, hf) = (w as f32, h as f32);
        let pusat = posisi.iter().map(|p| (*p as f32 + 5.0) / wf).collect();
        (gambar, [(0.0, 0.0), (wf, 0.0), (wf, hf), (0.0, hf)], pusat)
    }

    #[test]
    fn celah_lebar_menjadi_spasi() {
        let (g, s, p) = balok(&[2, 2, 9, 2, 2]);
        assert_eq!(pulihkan(&g, &s, "ABCDEF", &p), "ABC DEF");
    }

    #[test]
    fn jarak_seragam_dan_angka_dibiarkan() {
        let (g, s, p) = balok(&[2, 2, 2, 2, 2]);
        assert_eq!(pulihkan(&g, &s, "ABCDEF", &p), "ABCDEF");
        let (g, s, p) = balok(&[2, 2, 9, 2, 2]);
        assert_eq!(pulihkan(&g, &s, "123456", &p), "123456");
    }

    #[test]
    fn posisi_tidak_lengkap_dibiarkan() {
        let (g, s, _) = balok(&[2, 9, 2]);
        assert_eq!(pulihkan(&g, &s, "ABCD", &[0.5]), "ABCD");
    }
}
