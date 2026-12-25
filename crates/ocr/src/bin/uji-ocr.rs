//! Uji OCR lewat command line.
//!
//! uji-ocr <foto|pdf|folder>... [--model v6-small|v6-medium|v5-latin|semua]
//!         [--tanpa-orientasi] [--ratakan] [--tanpa-spasi] [--teks] [--data] [--sensor]
//!         [--folder-model <path>] [--halaman <awal>-<akhir>]
//!
//! --data menampilkan field hasil parser. --sensor menyamarkan semua isi dokumen
//! (huruf jadi X, angka jadi 9) supaya hasilnya aman dibagikan.
//!
//! Bila `foto.jpg` punya pasangan `foto.txt` (satu nilai per baris), hasilnya dinilai.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use parseindo_ocr::dokumen;
use parseindo_ocr::mutu::{self, Mutu};
use parseindo_ocr::sumber::{self, Sumber};
use parseindo_ocr::ukur::{self, Skor};
use parseindo_ocr::{Mesin, Model, Opsi};

struct Argumen {
    gambar: Vec<PathBuf>,
    model: Vec<Model>,
    opsi: Opsi,
    tampil_teks: bool,
    tampil_data: bool,
    sensor: bool,
    folder_model: PathBuf,
    /// Batas halaman PDF, mulai dari 1.
    halaman: std::ops::RangeInclusive<usize>,
}

fn baca_argumen() -> Result<Argumen> {
    let mut arg = Argumen {
        gambar: vec![],
        model: vec![Model::V6Small],
        opsi: Opsi {
            orientasi: true,
            ratakan: false,
            spasi: true,
        },
        tampil_teks: false,
        tampil_data: false,
        sensor: false,
        folder_model: "models".into(),
        halaman: 1..=usize::MAX,
    };
    let mut sisa = std::env::args().skip(1);
    while let Some(a) = sisa.next() {
        match a.as_str() {
            "--model" => {
                let nama = sisa.next().context("--model butuh nama")?;
                arg.model = if nama == "semua" {
                    Model::SEMUA.to_vec()
                } else {
                    vec![
                        Model::dari_nama(&nama)
                            .with_context(|| format!("model tidak dikenal: {nama}"))?,
                    ]
                };
            }
            "--folder-model" => {
                arg.folder_model = sisa.next().context("--folder-model butuh path")?.into()
            }
            "--halaman" => {
                let isi = sisa.next().context("--halaman butuh nomor")?;
                let (a, b) = isi.split_once('-').unwrap_or((&isi, &isi));
                arg.halaman = a.parse()?..=b.parse()?;
            }
            "--tanpa-orientasi" => arg.opsi.orientasi = false,
            "--ratakan" => arg.opsi.ratakan = true,
            "--tanpa-spasi" => arg.opsi.spasi = false,
            "--teks" => arg.tampil_teks = true,
            "--data" => arg.tampil_data = true,
            "--sensor" => arg.sensor = true,
            _ if a.starts_with("--") => bail!("opsi tidak dikenal: {a}"),
            _ => arg.gambar.extend(cari_gambar(Path::new(&a))?),
        }
    }
    if arg.gambar.is_empty() {
        bail!("tidak ada gambar. Pakai: uji-ocr <file|folder>... [--model semua] [--teks]");
    }
    Ok(arg)
}

fn cari_gambar(path: &Path) -> Result<Vec<PathBuf>> {
    if !path.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let mut hasil = vec![];
    for isi in std::fs::read_dir(path)? {
        let p = isi?.path();
        if sumber::gambar(&p) || sumber::pdf(&p) {
            hasil.push(p);
        }
    }
    hasil.sort();
    Ok(hasil)
}

fn samarkan(teks: &str) -> String {
    teks.chars()
        .map(|c| match c {
            c if c.is_numeric() => '9',
            c if c.is_lowercase() => 'x',
            c if c.is_alphabetic() => 'X',
            c => c,
        })
        .collect()
}

fn persen(a: usize, b: usize) -> f64 {
    100.0 * a as f64 / b.max(1) as f64
}

/// Foto apa adanya, dan tiap halaman PDF sebagai gambar tersendiri.
fn daftar_sumber(arg: &Argumen) -> Result<Vec<(String, PathBuf, Sumber)>> {
    let mut hasil = vec![];
    for path in &arg.gambar {
        let nama = path.file_name().unwrap_or_default().to_string_lossy();
        for s in Sumber::buka(path).with_context(|| format!("{nama}"))? {
            let nama = match &s {
                Sumber::Halaman(_, i) if !arg.halaman.contains(&(i + 1)) => continue,
                Sumber::Halaman(_, i) => format!("{nama} hal. {}", i + 1),
                Sumber::Foto(_) => nama.to_string(),
            };
            hasil.push((nama, path.clone(), s));
        }
    }
    Ok(hasil)
}

fn main() -> Result<()> {
    let arg = baca_argumen()?;
    let semua = daftar_sumber(&arg)?;
    for &model in &arg.model {
        let mulai = Instant::now();
        let mesin = Mesin::baru(&arg.folder_model, model, arg.opsi)?;
        println!("\n=== {} (muat {:.1?})", model.nama(), mulai.elapsed());

        let mut total = Skor::default();
        let mut waktu = Duration::ZERO;
        for (nama, path, sumber) in &semua {
            let gambar = sumber.muat()?;
            let mulai = Instant::now();
            let teks = mesin.baca(&gambar)?;
            let lama = mulai.elapsed();
            waktu += lama;

            print!(
                "{nama:<20} {:>5.2} dtk  {:>3} teks",
                lama.as_secs_f64(),
                teks.len()
            );
            if let Some(m) = Mutu::ukur(&gambar, &teks) {
                print!("  kabur {:.3} yakin {:.3}", m.kabur, m.keyakinan);
            }
            if let Ok(kunci) = std::fs::read_to_string(path.with_extension("txt")) {
                let harapan: Vec<&str> = kunci
                    .lines()
                    .map(str::trim)
                    .filter(|b| !b.is_empty())
                    .collect();
                let terbaca: Vec<&str> = teks.iter().map(|t| t.isi.as_str()).collect();
                let skor = ukur::nilai(&harapan, &terbaca);
                print!("  nilai benar {}/{}", skor.nilai_benar, skor.nilai_total);
                for (h, t) in skor.meleset.iter().filter(|_| !arg.sensor) {
                    print!("\n      harap {h:?}  terbaca {t:?}");
                }
                total.tambah(&skor);
            }
            println!();
            if let Some(p) = mutu::peringatan(&gambar, &teks) {
                println!("      PERINGATAN: {p}");
            }
            let tampil = |s: &str| {
                if arg.sensor {
                    samarkan(s)
                } else {
                    s.to_owned()
                }
            };
            if arg.tampil_teks {
                for t in &teks {
                    println!("      {:.2}  {}", t.keyakinan, tampil(&t.isi));
                }
            }
            if arg.tampil_data {
                let d = dokumen::urai(&teks);
                println!("      jenis: {:?}", d.jenis);
                let anggota = d.anggota.iter().flatten();
                for f in d.field.iter().chain(anggota) {
                    let catatan = f
                        .catatan
                        .map(|c| {
                            let tanda = if f.perlu_dicek() { "perlu dicek: " } else { "" };
                            format!("   <- {tanda}{c}")
                        })
                        .unwrap_or_default();
                    println!("      {:<18} {}{catatan}", f.nama, tampil(&f.nilai));
                }
            }
        }
        let rata = waktu.as_secs_f64() / semua.len().max(1) as f64;
        print!("RINGKASAN {}: rata-rata {rata:.2} dtk/gambar", model.nama());
        if total.nilai_total > 0 {
            print!(
                ", nilai benar {:.1}%, karakter salah {:.2}%, spasi hilang {}/{}, spasi keliru {}",
                persen(total.nilai_benar, total.nilai_total),
                persen(total.karakter_salah, total.karakter_total),
                total.spasi_hilang,
                total.spasi_total,
                total.spasi_lebih
            );
        }
        println!();
    }
    Ok(())
}
