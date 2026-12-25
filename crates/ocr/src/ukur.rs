//! Mengukur hasil OCR terhadap kunci jawaban, tanpa bergantung urutan baca.

/// Huruf besar dan tanpa spasi: spasi hilang mudah diperbaiki parser,
/// sedangkan salah karakter tidak.
fn normal(teks: &str) -> Vec<char> {
    teks.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect()
}

/// Jumlah karakter non-spasi sebelum tiap spasi di dalam teks.
fn posisi_spasi(teks: &str) -> Vec<usize> {
    let mut n = 0;
    let mut hasil = vec![];
    for c in teks.trim().chars() {
        if c.is_whitespace() {
            hasil.push(n);
        } else {
            n += 1;
        }
    }
    hasil
}

/// Spasi yang hilang dan yang berlebih di dalam `harap` pada teks yang terbaca.
fn beda_spasi(harap: &str, terbaca: &str) -> (usize, usize) {
    let (h, t) = (normal(harap), normal(terbaca));
    let Some(awal) = t.windows(h.len()).position(|w| w == h) else {
        return (0, 0);
    };
    let ada = posisi_spasi(harap);
    let dapat: Vec<usize> = posisi_spasi(terbaca)
        .into_iter()
        .filter(|p| *p > awal && *p < awal + h.len())
        .map(|p| p - awal)
        .collect();
    (
        ada.iter().filter(|p| !dapat.contains(p)).count(),
        dapat.iter().filter(|p| !ada.contains(p)).count(),
    )
}

/// Jarak edit terkecil antara `cari` dan potongan mana pun dari `teks`.
fn jarak_potongan(cari: &[char], teks: &[char]) -> usize {
    // Baris pertama nol: potongan boleh mulai di posisi mana saja.
    let mut lalu = vec![0; teks.len() + 1];
    for (i, a) in cari.iter().enumerate() {
        let mut kini = vec![i + 1];
        for (j, b) in teks.iter().enumerate() {
            let ganti = lalu[j] + usize::from(a != b);
            kini.push(ganti.min(lalu[j + 1] + 1).min(kini[j] + 1));
        }
        lalu = kini;
    }
    lalu.into_iter().min().unwrap_or(cari.len())
}

#[derive(Debug, Clone, Default)]
pub struct Skor {
    pub nilai_benar: usize,
    pub nilai_total: usize,
    pub karakter_salah: usize,
    pub karakter_total: usize,
    /// Spasi dihitung hanya pada nilai yang hurufnya sudah benar semua.
    pub spasi_hilang: usize,
    pub spasi_lebih: usize,
    pub spasi_total: usize,
    /// (diharapkan, potongan teks terdekat yang terbaca)
    pub meleset: Vec<(String, String)>,
}

impl Skor {
    pub fn tambah(&mut self, lain: &Skor) {
        self.nilai_benar += lain.nilai_benar;
        self.nilai_total += lain.nilai_total;
        self.karakter_salah += lain.karakter_salah;
        self.karakter_total += lain.karakter_total;
        self.spasi_hilang += lain.spasi_hilang;
        self.spasi_lebih += lain.spasi_lebih;
        self.spasi_total += lain.spasi_total;
        self.meleset.extend(lain.meleset.iter().cloned());
    }
}

/// Tiap nilai harapan dianggap benar bila muncul persis di salah satu teks.
pub fn nilai(harapan: &[&str], terbaca: &[&str]) -> Skor {
    let teks: Vec<Vec<char>> = terbaca.iter().map(|t| normal(t)).collect();
    let mut skor = Skor::default();
    for h in harapan {
        let cari = normal(h);
        let (jarak, terdekat) = teks
            .iter()
            .enumerate()
            .map(|(i, t)| (jarak_potongan(&cari, t), terbaca[i]))
            .min_by_key(|(j, _)| *j)
            .unwrap_or((cari.len(), ""));
        skor.nilai_total += 1;
        skor.karakter_total += cari.len();
        skor.karakter_salah += jarak;
        if jarak == 0 {
            skor.nilai_benar += 1;
            let (hilang, lebih) = beda_spasi(h, terdekat);
            skor.spasi_total += posisi_spasi(h).len();
            skor.spasi_hilang += hilang;
            skor.spasi_lebih += lebih;
        } else {
            skor.meleset.push((h.to_string(), terdekat.to_owned()));
        }
    }
    skor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cocok_di_tengah_teks_dan_abaikan_spasi() {
        let s = nilai(&["SEUMUR HIDUP"], &["Berlaku Hingga : SEUMURHIDUP"]);
        assert_eq!((s.nilai_benar, s.karakter_salah), (1, 0));
    }

    #[test]
    fn spasi_hilang_dan_lebih() {
        let s = nilai(&["JL. DARMO NO 4"], &[": JL.DARMO N O 4"]);
        assert_eq!((s.nilai_benar, s.spasi_total), (1, 3));
        assert_eq!((s.spasi_hilang, s.spasi_lebih), (1, 1));
    }

    #[test]
    fn satu_karakter_salah() {
        let s = nilai(&["3273015508900003"], &["NIK : 327301550890O003"]);
        assert_eq!((s.nilai_benar, s.karakter_salah), (0, 1));
        assert_eq!(s.meleset.len(), 1);
    }

    #[test]
    fn tidak_ada_teks_berarti_semua_salah() {
        let s = nilai(&["ISLAM"], &[]);
        assert_eq!((s.nilai_benar, s.karakter_salah), (0, 5));
    }
}
