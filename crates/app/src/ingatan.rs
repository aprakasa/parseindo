//! Hasil baca berkas yang sudah dibuang dari daftar, supaya tidak perlu dibaca ulang bila
//! ditambahkan lagi. Hanya ada di memori, dan hilang saat aplikasi ditutup.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::mesin::Hasil;

/// Batas isi ingatan; yang paling lama dibuang duluan. Yang besar hanya gambar halaman PDF.
const MAKS: usize = 64 * 1024 * 1024;

/// Penanda satu foto atau satu halaman PDF. File yang diubah mendapat penanda lain, jadi
/// hasil lamanya tidak dipakai lagi.
// Urutannya disengaja: perbandingan path paling mahal, jadi dilakukan terakhir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kunci {
    halaman: usize,
    ukuran: u64,
    diubah: SystemTime,
    path: PathBuf,
}

impl Kunci {
    /// Dibuat sebelum filenya dibaca: bila file berubah di antaranya, hasilnya tidak akan
    /// dikira milik file yang baru.
    pub fn baru(path: &Path) -> Option<Self> {
        let info = std::fs::metadata(path).ok()?;
        Some(Self {
            halaman: 0,
            ukuran: info.len(),
            diubah: info.modified().ok()?,
            path: path.to_owned(),
        })
    }

    /// Gambar yang ditempel tidak punya file, jadi dikenali dari isinya.
    pub fn tempelan(isi: &[u8]) -> Self {
        let mut sidik = DefaultHasher::new();
        isi.hash(&mut sidik);
        Self {
            halaman: 0,
            ukuran: isi.len() as u64,
            diubah: SystemTime::UNIX_EPOCH,
            path: format!("tempelan:{:016x}", sidik.finish()).into(),
        }
    }

    pub fn halaman(&self, halaman: usize) -> Self {
        Self {
            halaman,
            ..self.clone()
        }
    }
}

#[derive(Default)]
pub struct Ingatan(Vec<(Kunci, Hasil)>);

impl Ingatan {
    pub fn simpan(&mut self, kunci: Kunci, hasil: Hasil) {
        self.ambil(&kunci);
        self.0.push((kunci, hasil));
        let mut total: usize = self.0.iter().map(|(_, h)| h.ukuran()).sum();
        while total > MAKS {
            total -= self.0.remove(0).1.ukuran();
        }
    }

    /// Mengeluarkan hasilnya, karena sesudah ini disimpan oleh daftar berkas.
    pub fn ambil(&mut self, kunci: &Kunci) -> Option<Hasil> {
        let i = self.0.iter().position(|(k, _)| k == kunci)?;
        Some(self.0.remove(i).1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use parseindo_ocr::dokumen::{Dokumen, Jenis};

    fn kunci(nama: &str) -> Kunci {
        Kunci {
            halaman: 0,
            ukuran: 1,
            diubah: SystemTime::UNIX_EPOCH,
            path: nama.into(),
        }
    }

    fn hasil(teks: &str, gambar: usize) -> Hasil {
        Hasil {
            dokumen: Dokumen {
                jenis: Jenis::Lain,
                field: vec![],
                anggota: vec![],
            },
            teks: teks.into(),
            peringatan: None,
            halaman: Some(vec![0; gambar].into()),
        }
    }

    #[test]
    fn yang_paling_lama_dibuang_bila_penuh() {
        let mut ingatan = Ingatan::default();
        for nama in ["a", "b", "c"] {
            ingatan.simpan(kunci(nama), hasil(nama, MAKS / 5 * 2));
        }
        assert!(ingatan.ambil(&kunci("a")).is_none());
        assert_eq!(ingatan.ambil(&kunci("b")).unwrap().teks, "b");
        assert_eq!(ingatan.ambil(&kunci("c")).unwrap().teks, "c");
    }

    #[test]
    fn simpanan_baru_menggantikan_yang_lama() {
        let mut ingatan = Ingatan::default();
        ingatan.simpan(kunci("a"), hasil("lama", 0));
        ingatan.simpan(kunci("a"), hasil("baru", 0));
        assert_eq!(ingatan.ambil(&kunci("a")).unwrap().teks, "baru");
        assert!(ingatan.ambil(&kunci("a")).is_none());
    }

    #[test]
    fn halaman_dan_isi_file_membedakan_kunci() {
        let path = std::env::temp_dir().join(format!("parseindo-kunci-{}", std::process::id()));
        std::fs::write(&path, "satu").unwrap();
        let awal = Kunci::baru(&path).unwrap();
        assert_eq!(Kunci::baru(&path).unwrap(), awal);
        assert_ne!(awal.halaman(1), awal.halaman(2));
        std::fs::write(&path, "berubah").unwrap();
        assert_ne!(Kunci::baru(&path).unwrap(), awal);
        std::fs::remove_file(&path).unwrap();
        assert!(Kunci::baru(&path).is_none());
    }
}
