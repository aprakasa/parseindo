//! Bentuk teks untuk papan klip.

use parseindo_ocr::dokumen::KOLOM_ANGGOTA;

/// Sel berangka ditulis sebagai rumus teks. Tanpa ini Excel membulatkan NIK
/// (hanya 15 digit yang disimpan) dan mengubah RT/RW menjadi tanggal.
pub fn sel_excel(nilai: &str) -> String {
    let nilai = nilai.trim_start_matches([':', ' ']);
    if nilai.contains(|c: char| c.is_ascii_digit()) || nilai.starts_with(['=', '+', '-', '@']) {
        format!("=\"{}\"", nilai.replace('"', "\"\""))
    } else {
        nilai.to_owned()
    }
}

pub fn tabel_excel(teks: &str) -> String {
    teks.lines()
        .map(|b| b.split('\t').map(sel_excel).collect::<Vec<_>>().join("\t"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// KK untuk Excel: satu baris per anggota, data kartu diulang di tiap baris supaya
/// tabelnya bisa disaring dan diurutkan. Kolomnya selalu sama walau isiannya berbeda
/// antarterbitan KK, supaya beberapa KK bisa ditempel berurutan.
pub fn tabel_anggota(
    kartu: &[(&'static str, String)],
    anggota: &[Vec<(&'static str, String)>],
) -> String {
    let judul: Vec<&str> = kartu
        .iter()
        .map(|(n, _)| *n)
        .chain(KOLOM_ANGGOTA.iter().copied())
        .collect();
    let mut baris = vec![judul.join("\t")];
    for a in anggota {
        let sel: Vec<String> = kartu
            .iter()
            .map(|(_, v)| sel_excel(v))
            .chain(KOLOM_ANGGOTA.iter().map(|k| {
                a.iter()
                    .find(|(n, _)| n == k)
                    .map_or(String::new(), |(_, v)| sel_excel(v))
            }))
            .collect();
        baris.push(sel.join("\t"));
    }
    baris.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angka_panjang_dan_rtrw_tetap_teks_di_excel() {
        assert_eq!(sel_excel("3273015508900003"), "=\"3273015508900003\"");
        assert_eq!(sel_excel(": 005/009"), "=\"005/009\"");
        assert_eq!(sel_excel("SITI RAHAYU"), "SITI RAHAYU");
    }

    #[test]
    fn kk_satu_baris_per_anggota() {
        let kartu = [("Nomor KK", "3273012304120007".to_owned())];
        let anggota = [
            vec![("Nama", "HENDRA".to_owned())],
            vec![
                ("Nama", "DEWI".to_owned()),
                ("Golongan Darah", "AB".to_owned()),
            ],
        ];
        let tabel = tabel_anggota(&kartu, &anggota);
        let baris: Vec<Vec<&str>> = tabel.lines().map(|b| b.split('\t').collect()).collect();
        assert_eq!(baris.len(), 3);
        // Kolom yang isiannya tidak ada tetap disediakan.
        assert!(baris.iter().all(|b| b.len() == 1 + KOLOM_ANGGOTA.len()));
        let kolom = |nama: &str| baris[0].iter().position(|k| *k == nama).unwrap();
        assert_eq!(baris[1][0], "=\"3273012304120007\"");
        assert_eq!(baris[2][kolom("Nama")], "DEWI");
        assert_eq!(baris[1][kolom("Golongan Darah")], "");
        assert_eq!(baris[2][kolom("Golongan Darah")], "AB");
        assert_eq!(baris[2][kolom("Tanggal Perkawinan")], "");
    }

    #[test]
    fn isi_dokumen_tidak_bisa_menjadi_rumus() {
        assert_eq!(sel_excel("=A1&\"x\""), "=\"=A1&\"\"x\"\"\"");
        assert_eq!(tabel_excel("No\tNama\n1\tDEWI"), "No\tNama\n=\"1\"\tDEWI");
    }
}
