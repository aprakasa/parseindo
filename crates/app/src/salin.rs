//! Bentuk teks untuk papan klip.

use parseindo_ocr::dokumen::KOLOM_ANGGOTA;

/// Hanya kata biasa yang ditulis apa adanya; selebihnya menjadi rumus teks. Tanpa ini Excel
/// membulatkan NIK (hanya 15 digit yang disimpan), mengubah RT/RW menjadi tanggal, dan
/// menjalankan isi dokumen yang berbentuk rumus. Tanda kutip termasuk berbahaya, karena
/// `"=A1"` dibaca Excel sebagai `=A1`.
pub fn sel_excel(nilai: &str) -> String {
    let nilai = nilai.trim_start_matches([':', ' ']);
    let nilai = nilai.replace(char::is_control, " ");
    let biasa = nilai.starts_with(char::is_alphabetic)
        && !nilai.contains(|c: char| c.is_ascii_digit() || c == '"');
    if biasa || nilai.is_empty() {
        return nilai;
    }
    // Excel menolak teks lebih dari 255 karakter di dalam rumus, dan tempelannya gagal semua.
    // Tanda kutip menjadi dua karakter, jadi potongannya dibuat separuhnya.
    const POTONGAN: usize = 125;
    let huruf: Vec<char> = nilai.chars().collect();
    let potongan: Vec<String> = huruf
        .chunks(POTONGAN)
        .map(|p| format!("\"{}\"", String::from_iter(p).replace('"', "\"\"")))
        .collect();
    format!("={}", potongan.join("&"))
}

pub fn tabel_excel(teks: &str) -> String {
    teks.lines()
        .map(|b| b.split('\t').map(sel_excel).collect::<Vec<_>>().join("\t"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// KK untuk Excel, disusun seperti kartunya: data kartu sekali di atas (nama isian dan
/// nilainya), satu baris kosong, lalu tabel anggota. Kolom anggota selalu sama walau
/// isiannya berbeda antarterbitan KK.
pub fn tabel_kk(
    kartu: &[(&'static str, String)],
    anggota: &[Vec<(&'static str, String)>],
) -> String {
    let mut baris: Vec<String> = kartu
        .iter()
        .map(|(n, v)| format!("{n}\t{}", sel_excel(v)))
        .collect();
    baris.push(String::new());
    baris.push(KOLOM_ANGGOTA.join("\t"));
    for a in anggota {
        let sel: Vec<String> = KOLOM_ANGGOTA
            .iter()
            .map(|k| {
                a.iter()
                    .find(|(n, _)| n == k)
                    .map_or(String::new(), |(_, v)| sel_excel(v))
            })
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
    fn kk_data_kartu_sekali_lalu_tabel_anggota() {
        let kartu = [
            ("Nomor KK", "3273012304120007".to_owned()),
            ("Kepala Keluarga", "HENDRA".to_owned()),
        ];
        let anggota = [
            vec![("Nama", "HENDRA".to_owned())],
            vec![
                ("Nama", "DEWI".to_owned()),
                ("Golongan Darah", "AB".to_owned()),
            ],
        ];
        let tabel = tabel_kk(&kartu, &anggota);
        assert_eq!(tabel.matches("3273012304120007").count(), 1);
        let baris: Vec<Vec<&str>> = tabel.lines().map(|b| b.split('\t').collect()).collect();
        assert_eq!(baris[0], ["Nomor KK", "=\"3273012304120007\""]);
        assert_eq!(baris[1], ["Kepala Keluarga", "HENDRA"]);
        assert_eq!(baris[2], [""]);
        assert_eq!(baris[3], KOLOM_ANGGOTA);
        assert_eq!(baris.len(), 6);
        // Kolom yang isiannya tidak ada tetap disediakan.
        assert!(baris[4..].iter().all(|b| b.len() == KOLOM_ANGGOTA.len()));
        let kolom = |nama: &str| KOLOM_ANGGOTA.iter().position(|k| *k == nama).unwrap();
        assert_eq!(baris[5][kolom("Nama")], "DEWI");
        assert_eq!(baris[4][kolom("Golongan Darah")], "");
        assert_eq!(baris[5][kolom("Golongan Darah")], "AB");
        assert_eq!(baris[5][kolom("Tanggal Perkawinan")], "");
    }

    #[test]
    fn sel_panjang_dipecah() {
        let sel = sel_excel(&"1\"".repeat(200));
        let potongan: Vec<&str> = sel[1..].split("\"&\"").collect();
        assert_eq!(potongan.len(), 4);
        assert!(potongan.iter().all(|p| p.chars().count() <= 255));
        assert_eq!(sel.matches('1').count(), 200);
        assert_eq!(sel_excel(&"1".repeat(125)).matches('&').count(), 0);
    }

    #[test]
    fn isi_dokumen_tidak_bisa_menjadi_rumus() {
        assert_eq!(sel_excel("=A1&\"x\""), "=\"=A1&\"\"x\"\"\"");
        // Tanda kutip di awal sel dibuang Excel, jadi rumusnya tidak boleh lolos.
        assert_eq!(sel_excel("\"=PI()\""), "=\"\"\"=PI()\"\"\"");
        assert_eq!(sel_excel(": \u{a0}=PI()"), "=\"\u{a0}=PI()\"");
        assert_eq!(sel_excel("BUDI\n=PI()"), "BUDI =PI()");
        assert_eq!(sel_excel(""), "");
        assert_eq!(tabel_excel("No\tNama\n1\tDEWI"), "No\tNama\n=\"1\"\tDEWI");
    }
}
