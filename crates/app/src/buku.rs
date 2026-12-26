//! Mengenali foto-foto yang berasal dari satu BPKB.
//!
//! Antarhalaman BPKB hampir tidak ada nomor yang sama, jadi isinya tidak bisa membuktikan
//! dua foto berasal dari buku yang sama. Yang dipakai adalah nama filenya. Isinya hanya
//! dipakai untuk menolak, supaya data dua kendaraan tidak tercampur.

use std::path::Path;

use parseindo_ocr::dokumen::Field;

/// Kata yang tidak menunjukkan milik siapa filenya. "bpkb_1" dan "bpkb_2" bisa saja dua
/// buku yang berbeda, begitu juga dua foto WhatsApp dari menit yang sama.
const UMUM: [&str; 25] = [
    "bpkb",
    "stnk",
    "foto",
    "photo",
    "gambar",
    "image",
    "img",
    "pic",
    "picture",
    "dsc",
    "dcim",
    "pxl",
    "scan",
    "scanned",
    "camscanner",
    "document",
    "dokumen",
    "file",
    "berkas",
    "whatsapp",
    "telegram",
    "screenshot",
    "copy",
    "salinan",
    "new",
];
/// Kata di sebelah nomor halaman.
const HALAMAN: [&str; 4] = ["hal", "halaman", "page", "lembar"];

/// Nama buku dan nomor halaman dari nama file: "01_bpkb_budi.jpg" atau "bpkb budi (2).jpg".
pub fn nama_halaman(nama: &str) -> Option<(String, u32)> {
    let batang = Path::new(nama).file_stem()?.to_str()?.to_lowercase();
    let mut kata: Vec<&str> = batang
        .split(|c: char| !c.is_alphanumeric())
        .filter(|k| !k.is_empty())
        .collect();
    let nomor = |k: &str| (k.len() <= 2).then(|| k.parse::<u32>().ok()).flatten();
    let halaman = if let Some(n) = nomor(kata.first()?) {
        kata.remove(0);
        n
    } else {
        let n = nomor(kata.last()?)?;
        kata.pop();
        n
    };
    kata.retain(|k| !HALAMAN.contains(k));
    let bernama = kata
        .iter()
        .any(|k| !UMUM.contains(k) && k.chars().filter(|c| c.is_alphabetic()).count() >= 3);
    bernama.then(|| (kata.join(" "), halaman))
}

/// Dua halaman yang memuat nomor yang berbeda pasti bukan dari buku yang sama, atau salah
/// satunya salah baca.
pub fn bertentangan(a: &[Field], b: &[Field]) -> bool {
    const NOMOR: [&str; 5] = [
        "Nomor Polisi",
        "Nomor Rangka",
        "Nomor Mesin",
        "Nomor BPKB",
        "Nomor Faktur",
    ];
    NOMOR.iter().any(|n| {
        let isi = |f: &[Field]| {
            f.iter()
                .find(|f| f.nama == *n && !f.nilai.is_empty())
                .map(|f| f.nilai.clone())
        };
        matches!((isi(a), isi(b)), (Some(a), Some(b)) if a != b)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nomor_halaman_dari_nama_file() {
        let budi = |n| Some(("bpkb budi".to_owned(), n));
        assert_eq!(nama_halaman("01_bpkb_budi.jpg"), budi(1));
        assert_eq!(nama_halaman("02-BPKB-Budi.JPG"), budi(2));
        assert_eq!(nama_halaman("bpkb budi (3).png"), budi(3));
        assert_eq!(nama_halaman("bpkb_budi_hal_2.jpg"), budi(2));
        assert_eq!(
            nama_halaman("BPKB D1846QZB 1.jpg"),
            Some(("bpkb d1846qzb".into(), 1))
        );
    }

    #[test]
    fn nama_dari_kamera_tidak_ditebak() {
        for nama in [
            "bpkb_1.jpg",
            "foto 2.jpg",
            "IMG_0001.jpg",
            "IMG_20260102_101112.jpg",
            "IMG-20260102-WA0003.jpg",
            "WhatsApp Image 2026-01-02 at 10.11.12.jpg",
            "WhatsApp Image 2026-01-02 at 10.11.12 (1).jpg",
            "1234567890123456789.jpg",
            "bpkb_budi.jpg",
            "01.jpg",
            "",
        ] {
            assert_eq!(nama_halaman(nama), None, "{nama}");
        }
    }

    #[test]
    fn nomor_yang_berbeda_menolak_digabung() {
        let f = |nama, nilai: &str| Field {
            nama,
            nilai: nilai.into(),
            catatan: None,
        };
        let a = [f("Nomor Polisi", "D 1846 QZB"), f("Nomor Rangka", "")];
        let b = [
            f("Nomor Polisi", ""),
            f("Nomor Rangka", "MHKM5EA3JJK081562"),
        ];
        let c = [f("Nomor Polisi", "B 2719 KXR"), f("Nomor Rangka", "")];
        assert!(!bertentangan(&a, &b));
        assert!(bertentangan(&a, &c));
        // Warna yang berbeda bisa karena halaman perubahan.
        assert!(!bertentangan(
            &[f("Warna", "HITAM")],
            &[f("Warna", "PUTIH")]
        ));
    }
}
