//! Membaca teks dari foto dokumen, sepenuhnya lokal.

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use image::imageops::FilterType;
use oar_ocr::core::config::{OrtExecutionProvider, OrtSessionConfig};
use oar_ocr::oarocr::PageOrientation;
use oar_ocr::predictors::TextDetectionConfig;
use oar_ocr::prelude::{OAROCR, OAROCRBuilder};
use oar_ocr::processors::{BoundingBox, LimitType};

pub use oar_ocr::utils::load_image as muat_gambar;

pub mod dokumen;
pub mod mutu;
mod spasi;
pub mod sumber;
pub mod ukur;

/// Berkas yang rusak bisa membuat pustaka pembacanya panik; aplikasi tidak boleh ikut
/// tertutup.
pub fn tanpa_panik<T>(pesan: &'static str, kerja: impl FnOnce() -> T) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(kerja)).map_err(|_| anyhow!(pesan))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    V6Small,
    V6Medium,
    V5Latin,
}

impl Model {
    pub const SEMUA: [Model; 3] = [Model::V6Small, Model::V6Medium, Model::V5Latin];

    pub fn nama(self) -> &'static str {
        match self {
            Model::V6Small => "v6-small",
            Model::V6Medium => "v6-medium",
            Model::V5Latin => "v5-latin",
        }
    }

    pub fn dari_nama(nama: &str) -> Option<Self> {
        Self::SEMUA.into_iter().find(|m| m.nama() == nama)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Opsi {
    /// Memutar foto yang masuk miring 90/180/270 derajat.
    pub orientasi: bool,
    /// Meratakan foto yang diambil dari sudut miring (UVDoc).
    pub ratakan: bool,
    /// Mengembalikan spasi yang dilewatkan model, diukur dari gambar.
    pub spasi: bool,
}

/// Nama file ONNX Runtime di folder model.
pub const RUNTIME: &str = if cfg!(windows) {
    "onnxruntime.dll"
} else {
    "libonnxruntime.dylib"
};

/// Satu potongan teks yang terdeteksi pada gambar.
#[derive(Debug, Clone)]
pub struct Teks {
    pub isi: String,
    /// 0.0 sampai 1.0.
    pub keyakinan: f32,
    /// Kiri atas, kanan atas, kanan bawah, kiri bawah menurut arah baca teks,
    /// dalam piksel gambar asli.
    pub sudut: [(f32, f32); 4],
}

pub struct Mesin {
    ocr: OAROCR,
    orientasi: bool,
    spasi: bool,
}

impl Mesin {
    pub fn baru(folder_model: &Path, model: Model, opsi: Opsi) -> Result<Self> {
        let file = |nama: &str| folder_model.join(nama);

        // Path eksplisit: Windows punya onnxruntime.dll sendiri yang versinya lama.
        // Pemanggilan ini hanya memuat pustakanya; environment dibuat oleh oar-ocr.
        let pustaka = std::path::absolute(file(RUNTIME))?;
        let _ = ort::init_from(&pustaka)
            .with_context(|| format!("gagal memuat {}", pustaka.display()))?;

        let (det, rec, kamus) = match model {
            Model::V6Small => (
                "pp-ocrv6_small_det.onnx",
                "pp-ocrv6_small_rec.onnx",
                "ppocrv6_dict.txt",
            ),
            Model::V6Medium => (
                "pp-ocrv6_medium_det.onnx",
                "pp-ocrv6_medium_rec.onnx",
                "ppocrv6_dict.txt",
            ),
            Model::V5Latin => (
                "pp-ocrv5_mobile_det.onnx",
                "latin_pp-ocrv5_mobile_rec.onnx",
                "ppocrv5_latin_dict.txt",
            ),
        };
        // Parameter pipeline resmi PaddleOCR. Dipasang manual karena preset
        // `OAROCRBuilder::pp_ocrv6` tidak menerima folder model sendiri.
        let deteksi = TextDetectionConfig {
            score_threshold: 0.3,
            box_threshold: 0.6,
            unclip_ratio: 1.5,
            max_candidates: 3000,
            limit_side_len: Some(64),
            limit_type: Some(LimitType::Min),
            // Hanya untuk mencari letak teks; hurufnya tetap dibaca dari resolusi penuh.
            // Pada foto 12 MP, 2400 memakai separuh memori dan waktu dari 4000 dengan
            // akurasi yang setara.
            max_side_len: Some(2400),
        };
        // Menyebut CPU secara eksplisit mematikan arena memori ONNX Runtime, yang
        // tidak pernah mengembalikan memori setelah gambar besar.
        let sesi =
            OrtSessionConfig::new().with_execution_providers(vec![OrtExecutionProvider::CPU]);
        let mut builder = OAROCRBuilder::new(file(det), file(rec), file(kamus))
            .text_detection_config(deteksi)
            .ort_session(sesi)
            .return_word_box(opsi.spasi);
        if opsi.orientasi {
            // Sengaja tanpa klasifikasi arah per baris: pada uji sampel, tahap itu
            // membalik kata pendek ("WNI" terbaca "INM") dan menurunkan akurasi.
            //
            // Klasifikasi arah halaman kadang membalik foto tegak yang kartunya kecil di
            // dalam bingkai. Voting membalikkannya lagi bila tulisannya lebih yakin terbaca
            // dari arah sebaliknya. Voting saja tidak cukup untuk foto yang rebah.
            builder = builder
                .with_document_image_orientation_classification(file("pp-lcnet_x1_0_doc_ori.onnx"))
                .page_orientation(PageOrientation::RecognitionVote);
        }
        if opsi.ratakan {
            builder = builder.with_document_image_rectification(file("uvdoc.onnx"));
        }

        let ocr = builder
            .build()
            .with_context(|| format!("gagal memuat model {}", model.nama()))?;
        Ok(Self {
            ocr,
            orientasi: opsi.orientasi,
            spasi: opsi.spasi,
        })
    }

    pub fn baca(&self, gambar: &image::RgbImage) -> Result<Vec<Teks>> {
        let teks = self.baca_dua_arah(gambar)?;
        let (lebar, tinggi) = gambar.dimensions();
        if lebar.max(tinggi) > SISI_DIPERBESAR || mutu::tinggi_tengah(&teks) >= TULISAN_KECIL {
            return Ok(teks);
        }
        let besar = image::imageops::resize(gambar, lebar * 2, tinggi * 2, FilterType::CatmullRom);
        let mut teks = self.baca_dua_arah(&besar)?;
        for t in &mut teks {
            t.sudut = t.sudut.map(|(x, y)| (x / 2.0, y / 2.0));
        }
        Ok(teks)
    }

    fn baca_dua_arah(&self, gambar: &image::RgbImage) -> Result<Vec<Teks>> {
        let teks = self.baca_searah(gambar)?;
        if !self.orientasi || teks.is_empty() || keyakinan(&teks) >= DIKIRA_TERBALIK {
            return Ok(teks);
        }
        // Voting kadang tetap salah pilih, dan tulisan terbalik hampir tidak terbaca.
        // Dari arah sebaliknya, model arah halaman biasanya menebak dengan benar.
        let balik = self.baca_searah(&image::imageops::rotate180(gambar))?;
        if keyakinan(&balik) <= keyakinan(&teks) {
            return Ok(teks);
        }
        let (lebar, tinggi) = (gambar.width() as f32, gambar.height() as f32);
        Ok(balik
            .into_iter()
            .map(|t| Teks {
                sudut: t.sudut.map(|(x, y)| (lebar - x, tinggi - y)),
                ..t
            })
            .collect())
    }

    fn baca_searah(&self, gambar: &image::RgbImage) -> Result<Vec<Teks>> {
        let hasil = self.ocr.predict(std::slice::from_ref(gambar))?;
        let Some(halaman) = hasil.into_iter().next() else {
            return Ok(vec![]);
        };
        // Bila foto diratakan, posisi kotak mengacu ke gambar hasil perataan.
        let acuan = halaman.rectified_img.as_deref().unwrap_or(gambar);
        Ok(halaman
            .text_regions
            .into_iter()
            .filter_map(|r| {
                let mut isi = r.text.as_deref()?.to_owned();
                let titik: Vec<_> = r.bounding_box.points.iter().map(|p| (p.x, p.y)).collect();
                let sudut: [(f32, f32); 4] = titik.try_into().ok()?;
                if self.spasi
                    && let Some(kotak) = &r.word_boxes
                {
                    let pusat: Vec<f32> = kotak.iter().map(|k| sepanjang(&sudut, k)).collect();
                    isi = spasi::pulihkan(acuan, &sudut, &isi, &pusat);
                }
                let isi = setengah_lebar(&isi).trim().to_owned();
                (!isi.is_empty()).then(|| Teks {
                    isi,
                    keyakinan: r.confidence.unwrap_or(0.0),
                    sudut,
                })
            })
            .collect())
    }
}

/// Tinggi tulisan dalam piksel. Di bawah ini, biasanya pada screenshot, gambarnya dibaca ulang
/// setelah diperbesar dua kali. Pada dokumen asli yang dikecilkan, isian yang terbaca benar
/// bertambah; pada tulisan yang lebih besar tidak ada bedanya, atau malah sedikit berkurang.
const TULISAN_KECIL: f32 = 15.5;
/// Gambar yang lebih besar tidak diperbesar lagi, supaya memorinya tidak melebihi foto 12 MP.
const SISI_DIPERBESAR: u32 = 2000;
/// Foto yang terbaca terbalik keyakinannya sekitar 0,7; foto buram pun masih di atas 0,85.
const DIKIRA_TERBALIK: f32 = 0.85;

/// Rata-rata keyakinan OCR, dibobot panjang teks.
pub(crate) fn keyakinan(teks: &[Teks]) -> f32 {
    let (jumlah, bobot) = teks.iter().fold((0.0, 0.0), |(j, b), t| {
        let n = t.isi.chars().count() as f32;
        (j + t.keyakinan * n, b + n)
    });
    jumlah / bobot.max(1.0)
}

/// Model juga mengenal huruf Tionghoa dan kadang memakai tanda baca versi lebarnya
/// (U+FF01 sampai U+FF5E), misalnya titik dua "：".
fn setengah_lebar(teks: &str) -> String {
    teks.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            '、' => ',',
            '。' => '.',
            c => c,
        })
        .collect()
}

/// Posisi tengah kotak karakter sepanjang arah baca, 0.0 sampai 1.0.
fn sepanjang(sudut: &[(f32, f32); 4], kotak: &BoundingBox) -> f32 {
    let [a, b, ..] = *sudut;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = kotak.points.len().max(1) as f32;
    let (x, y) = kotak
        .points
        .iter()
        .fold((0.0, 0.0), |(x, y), p| (x + p.x / n, y + p.y / n));
    ((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(f32::EPSILON)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanda_baca_lebar_dinormalkan() {
        assert_eq!(setengah_lebar("NPWP：09，2（A）"), "NPWP:09,2(A)");
    }
}
