//! Mengubah potongan teks OCR menjadi field dokumen.
//!
//! Pencocokan label dan nilai memakai posisi, bukan urutan baca: pada foto yang
//! sedikit miring, nilai sering keluar lebih dulu daripada labelnya.

mod akta;
mod kartu;
mod kendaraan;
mod kk;

pub use kk::KOLOM_ANGGOTA;

use std::sync::LazyLock;

use regex::Regex;
use strsim::normalized_levenshtein;

use crate::Teks;

/// Di bawah ini hasil baca dianggap meragukan.
const YAKIN_MINIMUM: f32 = 0.85;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jenis {
    Ktp,
    Sim,
    Kk,
    Stnk,
    Bpkb,
    Npwp,
    Bpjs,
    Paspor,
    Akta,
    /// Belum punya parser; tampilkan teks mentahnya.
    Lain,
}

impl Jenis {
    pub fn nama(self) -> &'static str {
        match self {
            Jenis::Ktp => "KTP",
            Jenis::Sim => "SIM",
            Jenis::Kk => "Kartu Keluarga",
            Jenis::Stnk => "STNK",
            Jenis::Bpkb => "BPKB",
            Jenis::Npwp => "NPWP",
            Jenis::Bpjs => "BPJS Kesehatan",
            Jenis::Paspor => "Paspor",
            Jenis::Akta => "Akta Kelahiran",
            Jenis::Lain => "Teks",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub nama: &'static str,
    /// Kosong bila tidak terbaca.
    pub nilai: String,
    /// Alasan field perlu diperiksa pengguna. Tidak pernah memuat isi dokumen.
    pub catatan: Option<&'static str>,
}

impl Field {
    /// Golongan darah yang kosong hanya diberi keterangan: di banyak kartu isinya memang
    /// "-", dan tanda sekecil itu sering tidak terbaca. Begitu juga isian BPKB yang ada di
    /// halaman lain.
    pub fn perlu_dicek(&self) -> bool {
        self.catatan
            .is_some_and(|c| c != KOSONG_WAJAR && c != TIDAK_DI_FOTO)
    }
}

#[derive(Debug, Clone)]
pub struct Dokumen {
    pub jenis: Jenis,
    pub field: Vec<Field>,
    /// Anggota keluarga; hanya terisi untuk KK.
    pub anggota: Vec<Vec<Field>>,
}

impl Dokumen {
    pub fn nilai(&self, nama: &str) -> Option<&str> {
        self.field
            .iter()
            .find(|f| f.nama == nama)
            .map(|f| f.nilai.as_str())
    }
}

pub fn urai(teks: &[Teks]) -> Dokumen {
    let kata = luruskan(teks);
    let jenis = kenali(&kata);
    let mut anggota = vec![];
    let field = match jenis {
        Jenis::Ktp => urai_ktp(&kata),
        Jenis::Sim => urai_sim(&kata),
        Jenis::Kk => {
            let (field, isi) = kk::urai(&kata);
            anggota = isi;
            field
        }
        Jenis::Stnk | Jenis::Bpkb => kendaraan::urai(&kata, jenis),
        Jenis::Npwp => kartu::urai_npwp(&kata),
        Jenis::Bpjs => kartu::urai_bpjs(&kata),
        Jenis::Paspor => kartu::urai_paspor(&kata),
        Jenis::Akta => akta::urai(&kata),
        Jenis::Lain => vec![],
    };
    Dokumen {
        jenis,
        field,
        anggota,
    }
}

/// Menyatukan isian beberapa halaman dari satu BPKB. Hasilnya, untuk tiap isian, nomor
/// urut halaman yang dipakai dan isinya.
pub fn gabung_bpkb(halaman: &[Vec<Field>]) -> Vec<(usize, Field)> {
    kendaraan::gabung(halaman)
}

/// Paspor yang semua angka pemeriksanya cocok.
pub(crate) fn paspor_sah(teks: &[Teks]) -> bool {
    kartu::paspor_sah(&luruskan(teks))
}

/// Teks mentah menurut baris pada gambar. Potongan yang sebaris dipisah tab,
/// sehingga tabel bisa ditempel ke Excel.
pub fn teks_per_baris(teks: &[Teks]) -> String {
    baris(luruskan(teks))
        .into_iter()
        .map(|b| {
            let isi: Vec<String> = b.into_iter().map(|k| k.isi).collect();
            isi.join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
// ---------------------------------------------------------------- posisi

/// Teks dengan posisi yang sudah diluruskan: `u` searah baca, `v` ke bawah.
#[derive(Debug, Clone)]
struct Kata {
    isi: String,
    yakin: f32,
    kiri: f32,
    kanan: f32,
    v_kiri: f32,
    v_kanan: f32,
    tinggi: f32,
}

impl Kata {
    fn v(&self) -> f32 {
        (self.v_kiri + self.v_kanan) / 2.0
    }
}

fn luruskan(teks: &[Teks]) -> Vec<Kata> {
    // Arah baca halaman = jumlah vektor sisi atas; teks panjang otomatis lebih berbobot.
    let (dx, dy) = teks.iter().fold((0.0, 0.0), |(x, y), t| {
        let [a, b, ..] = t.sudut;
        (x + b.0 - a.0, y + b.1 - a.1)
    });
    let panjang = f32::hypot(dx, dy);
    let (ux, uy) = if panjang > 0.0 {
        (dx / panjang, dy / panjang)
    } else {
        (1.0, 0.0)
    };
    let putar = |(x, y): (f32, f32)| (x * ux + y * uy, y * ux - x * uy);

    let mut kata: Vec<Kata> = teks
        .iter()
        .map(|t| {
            let [p0, p1, p2, p3] = t.sudut.map(putar);
            Kata {
                isi: t.isi.clone(),
                yakin: t.keyakinan,
                kiri: (p0.0 + p3.0) / 2.0,
                kanan: (p1.0 + p2.0) / 2.0,
                v_kiri: (p0.1 + p3.1) / 2.0,
                v_kanan: (p1.1 + p2.1) / 2.0,
                tinggi: ((p3.1 - p0.1).abs() + (p2.1 - p1.1).abs()) / 2.0,
            }
        })
        .collect();
    kata.sort_by(|a, b| a.v().total_cmp(&b.v()));
    kata
}

/// Mengelompokkan teks yang sebaris, masing-masing urut dari kiri.
fn baris(kata: Vec<Kata>) -> Vec<Vec<Kata>> {
    let mut hasil: Vec<Vec<Kata>> = vec![];
    for k in kata {
        let sebaris = hasil.iter_mut().rev().take(3).find(|b| {
            // Bandingkan dengan tetangga terdekat, karena foto miring membuat
            // ujung kiri dan kanan baris yang sama berbeda tinggi.
            b.iter()
                .min_by(|x, y| (x.kiri - k.kiri).abs().total_cmp(&(y.kiri - k.kiri).abs()))
                .is_some_and(|t| (t.v() - k.v()).abs() < 0.5 * t.tinggi.min(k.tinggi))
        });
        match sebaris {
            Some(b) => b.push(k),
            None => hasil.push(vec![k]),
        }
    }
    for b in &mut hasil {
        b.sort_by(|x, y| x.kiri.total_cmp(&y.kiri));
    }
    hasil
}

// ---------------------------------------------------------------- label

type DaftarLabel = &'static [(&'static str, &'static [&'static str])];

const LABEL_KTP: DaftarLabel = &[
    ("nik", &["NIK"]),
    ("nama", &["Nama"]),
    ("ttl", &["Tempat/Tgl Lahir"]),
    ("kelamin", &["Jenis Kelamin"]),
    ("darah", &["Gol. Darah"]),
    ("alamat", &["Alamat"]),
    ("rtrw", &["RT/RW"]),
    ("desa", &["Kel/Desa"]),
    ("kecamatan", &["Kecamatan"]),
    ("agama", &["Agama"]),
    ("status", &["Status Perkawinan"]),
    ("pekerjaan", &["Pekerjaan"]),
    ("warga", &["Kewarganegaraan"]),
    ("berlaku", &["Berlaku Hingga"]),
];

const LABEL_SIM: DaftarLabel = &[
    ("nomor", &["No. SIM", "Nomor SIM"]),
    ("nama", &["Nama"]),
    ("ttl", &["Tempat, Tgl Lahir", "Tempat & Tgl. Lahir"]),
    ("kelamin", &["Gol. Darah / Kelamin", "Jenis Kelamin"]),
    ("alamat", &["Alamat"]),
    ("pekerjaan", &["Pekerjaan"]),
    ("provinsi", &["Provinsi"]),
    ("berlaku", &["Berlaku s/d", "Berlaku Hingga"]),
];

/// Hanya huruf dan angka, huruf besar.
fn inti(teks: &str) -> String {
    teks.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

/// Awalan boleh salah satu atau dua huruf ("PROVNSI"), asal cukup panjang.
fn berawalan(teks: &str, awalan: &str) -> bool {
    let teks = inti(teks);
    let n = awalan.chars().count();
    teks.starts_with(awalan)
        || (n >= 6
            && (n - 1..=n + 1).any(|p| {
                let kepala: String = teks.chars().take(p).collect();
                normalized_levenshtein(&kepala, awalan) >= 0.75
            }))
}

fn bersih(teks: &str) -> &str {
    teks.trim_matches(|c: char| c.is_whitespace() || ":;.,".contains(c))
}

/// Skor kemiripan teks dengan label, beserta sisa teks bila nilainya menempel
/// ("Status Perkawinan:KAWIN").
fn cocok_label(teks: &str, label: &str) -> Option<(f64, String)> {
    static NOMOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,2}\s*[.,]\s*").unwrap());
    let teks = NOMOR.replace(teks, "");
    let label = inti(label);
    let mirip = |s: &str| normalized_levenshtein(&inti(s), &label);
    // Label pendek mudah mirip dengan nilai, jadi syaratnya lebih ketat.
    let batas = if label.len() > 5 { 0.7 } else { 0.75 };

    let mut calon = vec![(mirip(&teks), String::new())];
    if let Some((kepala, ekor)) = teks.split_once(':') {
        calon.push((mirip(kepala), bersih(ekor).to_owned()));
    }
    for (i, _) in teks.match_indices(' ') {
        let skor = mirip(&teks[..i]);
        if skor >= 0.85 {
            // Sedikit di bawah kecocokan utuh, supaya "WARNA TNKB" tidak dikira
            // label "WARNA" dengan nilai "TNKB".
            calon.push((skor - 0.02, bersih(&teks[i..]).to_owned()));
        }
    }
    calon
        .into_iter()
        .filter(|(skor, _)| *skor >= batas)
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

#[derive(Debug, Clone)]
struct Nilai {
    isi: String,
    yakin: f32,
}

fn nilai_dari(k: &Kata) -> Nilai {
    Nilai {
        isi: bersih(&k.isi).to_owned(),
        yakin: k.yakin,
    }
}

/// Menyambung beberapa potongan menjadi satu nilai.
fn gabung(bagian: impl IntoIterator<Item = Nilai>) -> Option<Nilai> {
    bagian
        .into_iter()
        .filter(|n| !n.isi.is_empty())
        .reduce(|a, b| Nilai {
            isi: format!("{} {}", a.isi, b.isi),
            yakin: a.yakin.min(b.yakin),
        })
}

struct Tabel<'a> {
    kata: &'a [Kata],
    /// (kunci, indeks label, nilai menempel)
    label: Vec<(&'static str, usize, String)>,
    /// (kunci, indeks nilai)
    pasangan: Vec<(&'static str, usize)>,
}

impl<'a> Tabel<'a> {
    /// Untuk dokumen dengan satu kolom nilai (KTP, SIM).
    fn baru(kata: &'a [Kata], daftar: DaftarLabel) -> Self {
        let mut tabel = Self::bebas(kata, daftar);
        // Tulisan di bawah pasfoto (kota dan tanggal terbit) sebaris dengan label
        // tertentu. Buang bila letaknya jauh dari kolom nilai.
        if tabel.pasangan.len() >= 4 {
            let mut kiri: Vec<f32> = tabel.pasangan.iter().map(|(_, i)| kata[*i].kiri).collect();
            kiri.sort_by(f32::total_cmp);
            let kolom = kiri[kiri.len() / 2];
            tabel
                .pasangan
                .retain(|(_, i)| (kata[*i].kiri - kolom).abs() < 8.0 * kata[*i].tinggi);
        }
        tabel
    }

    /// Label dan nilai boleh tersusun dalam beberapa kolom.
    fn bebas(kata: &'a [Kata], daftar: DaftarLabel) -> Self {
        let mut ketemu: Vec<(&'static str, usize, String, f64)> = vec![];
        for (kunci, variasi) in daftar {
            let terbaik = kata
                .iter()
                .enumerate()
                .flat_map(|(i, k)| {
                    variasi
                        .iter()
                        .filter_map(move |v| cocok_label(&k.isi, v).map(|(s, sisa)| (s, i, sisa)))
                })
                // Skor sama: pilih yang paling kiri, karena label ada di kiri nilai.
                .max_by(|a, b| {
                    a.0.total_cmp(&b.0)
                        .then(kata[b.1].kiri.total_cmp(&kata[a.1].kiri))
                });
            if let Some((skor, i, sisa)) = terbaik {
                ketemu.push((kunci, i, sisa, skor));
            }
        }
        // Satu teks hanya boleh menjadi satu label: yang paling mirip.
        let label: Vec<(&'static str, usize, String)> = ketemu
            .iter()
            .filter(|(k, i, _, skor)| {
                !ketemu
                    .iter()
                    .any(|(k2, i2, _, s2)| k2 != k && i2 == i && s2 > skor)
            })
            .map(|(k, i, sisa, _)| (*k, *i, sisa.clone()))
            .collect();

        let bukan_label = |i: usize| !label.iter().any(|(_, l, _)| *l == i);
        let mut pasangan: Vec<(&'static str, usize)> = vec![];
        for (kunci, l, sisa) in &label {
            if !sisa.is_empty() {
                continue;
            }
            let lab = &kata[*l];
            let mut calon: Vec<usize> = (0..kata.len())
                .filter(|&i| i != *l && !bersih(&kata[i].isi).is_empty())
                .filter(|&i| {
                    let k = &kata[i];
                    k.kiri > lab.kanan - lab.tinggi
                        && (k.v_kiri - lab.v_kanan).abs() < 0.6 * lab.tinggi.max(k.tinggi)
                })
                .collect();
            calon.sort_by(|&a, &b| kata[a].kiri.total_cmp(&kata[b].kiri));
            // Titik dua kadang terpisah dari nilainya dan terbaca sebagai satu huruf
            // atau angka asal dengan keyakinan sangat rendah.
            if let [a, b, ..] = calon[..] {
                let (titik, k) = (&kata[a], &kata[b]);
                if titik.yakin < 0.5
                    && bersih(&titik.isi).chars().count() == 1
                    && k.kiri - titik.kanan < 2.0 * k.tinggi
                {
                    calon.remove(0);
                }
            }
            // Tetangga terdekat ternyata label lain: nilainya memang tidak terbaca.
            if let Some(i) = calon.first().copied().filter(|&i| bukan_label(i)) {
                pasangan.push((kunci, i));
            }
        }

        Self {
            kata,
            label,
            pasangan,
        }
    }

    fn ambil(&self, kunci: &str) -> Option<Nilai> {
        if let Some((_, i)) = self.pasangan.iter().find(|(k, _)| *k == kunci) {
            let k = &self.kata[*i];
            return Some(Nilai {
                isi: bersih(&k.isi).to_owned(),
                yakin: k.yakin,
            });
        }
        let (_, i, sisa) = self.label.iter().find(|(k, _, _)| *k == kunci)?;
        (!sisa.is_empty()).then(|| Nilai {
            isi: sisa.clone(),
            yakin: self.kata[*i].yakin,
        })
    }

    /// Seperti `ambil`, ditambah potongan yang bersambung di kanannya ("25 Sep" "2029").
    fn ambil_sebaris(&self, kunci: &str) -> Option<Nilai> {
        let nilai = self.ambil(kunci)?;
        let Some((_, awal)) = self.pasangan.iter().find(|(k, _)| *k == kunci) else {
            return Some(nilai);
        };
        self.sambung_kanan(*awal)
    }

    fn sambung_kanan(&self, awal: usize) -> Option<Nilai> {
        let mut rangkai = vec![nilai_dari(&self.kata[awal])];
        let mut akhir = awal;
        while let Some(i) = (0..self.kata.len()).find(|&i| {
            let (a, k) = (&self.kata[akhir], &self.kata[i]);
            let jarak = (k.kiri - a.kanan) / a.tinggi.min(k.tinggi);
            i != akhir
                && k.kiri > a.kiri
                && (-0.5..1.2).contains(&jarak)
                && (k.v_kiri - a.v_kanan).abs() < 0.5 * a.tinggi.min(k.tinggi)
                && !self.label.iter().any(|(_, l, _)| *l == i)
        }) {
            rangkai.push(nilai_dari(&self.kata[i]));
            akhir = i;
        }
        gabung(rangkai)
    }

    /// Seperti `ambil_berbaris`, tetapi tiap barisnya juga disambung ke kanan.
    fn ambil_berbaris_utuh(&self, kunci: &str, label_berikut: &str) -> Option<Nilai> {
        let nilai = self.ambil_sebaris(kunci)?;
        let (Some((_, awal)), Some((_, akhir, _))) = (
            self.pasangan.iter().find(|(k, _)| *k == kunci),
            self.label.iter().find(|(k, _, _)| *k == label_berikut),
        ) else {
            return Some(nilai);
        };
        let (a, z) = (&self.kata[*awal], &self.kata[*akhir]);
        let bawah = (0..self.kata.len()).filter(|&i| {
            let k = &self.kata[i];
            k.v_kiri > a.v_kiri + 0.5 * a.tinggi
                && k.v_kiri < z.v_kanan - 0.5 * z.tinggi
                && (k.kiri - a.kiri).abs() < 3.0 * a.tinggi
                && !self.pasangan.iter().any(|(_, p)| *p == i)
                && !self.label.iter().any(|(_, l, _)| *l == i)
        });
        gabung(std::iter::once(nilai).chain(bawah.filter_map(|i| self.sambung_kanan(i))))
    }

    fn ada(&self, kunci: &str) -> bool {
        self.label.iter().any(|(k, _, _)| *k == kunci)
    }

    /// Nilai yang bisa lebih dari satu baris, dibatasi label berikutnya.
    fn ambil_berbaris(&self, kunci: &str, label_berikut: &str) -> Option<Nilai> {
        let mut nilai = self.ambil(kunci)?;
        let (Some((_, awal)), Some((_, akhir, _))) = (
            self.pasangan.iter().find(|(k, _)| *k == kunci),
            self.label.iter().find(|(k, _, _)| *k == label_berikut),
        ) else {
            return Some(nilai);
        };
        let (awal, akhir) = (&self.kata[*awal], &self.kata[*akhir]);
        for (i, k) in self.kata.iter().enumerate() {
            let di_antara = k.v_kiri > awal.v_kiri + 0.5 * awal.tinggi
                && k.v_kiri < akhir.v_kanan - 0.5 * akhir.tinggi;
            let sekolom = (k.kiri - awal.kiri).abs() < 3.0 * awal.tinggi;
            let terpakai = self.pasangan.iter().any(|(_, p)| *p == i)
                || self.label.iter().any(|(_, l, _)| *l == i);
            if di_antara && sekolom && !terpakai && !bersih(&k.isi).is_empty() {
                nilai.isi.push(' ');
                nilai.isi.push_str(bersih(&k.isi));
                nilai.yakin = nilai.yakin.min(k.yakin);
            }
        }
        Some(nilai)
    }
}

// ---------------------------------------------------------------- jenis

fn kenali(kata: &[Kata]) -> Jenis {
    let ada = |judul: &str| {
        let judul = inti(judul);
        kata.iter()
            .any(|k| normalized_levenshtein(&inti(&k.isi), &judul) >= 0.8)
    };
    if ada("SURAT IZIN MENGEMUDI") || ada("DRIVING LICENSE") {
        return Jenis::Sim;
    }
    // Dokumen berikut memakai sebagian label KTP, jadi diperiksa lebih dulu.
    let baris_nik = baris(kata.to_vec())
        .iter()
        .filter(|b| b.len() >= 5 && b.iter().any(|k| cari_nomor(&k.isi, 16..=16).is_some()))
        .count();
    if ada("KARTU KELUARGA") || baris_nik >= 2 {
        return Jenis::Kk;
    }
    if akta::kenali(kata) {
        return Jenis::Akta;
    }
    if let Some(jenis) = kendaraan::kenali(kata) {
        return jenis;
    }
    if kartu::kenali_npwp(kata) {
        return Jenis::Npwp;
    }
    if kartu::kenali_bpjs(kata) {
        return Jenis::Bpjs;
    }
    if kartu::kenali_paspor(kata) {
        return Jenis::Paspor;
    }
    if Tabel::baru(kata, LABEL_KTP).label.len() >= 6 {
        return Jenis::Ktp;
    }
    Jenis::Lain
}

// ---------------------------------------------------------------- nilai

/// Huruf yang sering tertukar dengan angka.
fn angka_dari(c: char) -> Option<char> {
    Some(match c {
        '0'..='9' => c,
        'O' | 'o' | 'Q' | 'D' => '0',
        'I' | 'l' | '|' => '1',
        'Z' => '2',
        'S' => '5',
        'G' => '6',
        'B' => '8',
        _ => return None,
    })
}

/// Deretan angka sepanjang `panjang`, dan apakah ada huruf yang dikoreksi.
fn cari_nomor(teks: &str, panjang: std::ops::RangeInclusive<usize>) -> Option<(String, bool)> {
    cari_nomor_rinci(teks, panjang).map(|(nomor, koreksi)| (nomor, !koreksi.is_empty()))
}

/// Seperti `cari_nomor`, tetapi dengan posisi tiap huruf yang dikoreksi.
fn cari_nomor_rinci(
    teks: &str,
    panjang: std::ops::RangeInclusive<usize>,
) -> Option<(String, Vec<usize>)> {
    let isi: String = teks
        .rsplit(':')
        .next()?
        .chars()
        .filter(|c| !c.is_whitespace() && !".-".contains(*c))
        .collect();
    let asli = isi.chars().filter(char::is_ascii_digit).count();
    let nomor: String = isi.chars().map(angka_dari).collect::<Option<_>>()?;
    // Minimal tiga perempatnya memang angka, supaya kata biasa tidak ikut.
    (panjang.contains(&nomor.len()) && asli * 4 >= nomor.len() * 3).then(|| {
        let koreksi = isi.chars().zip(nomor.chars()).enumerate();
        let koreksi = koreksi.filter(|(_, (a, b))| a != b).map(|(i, _)| i);
        (nomor.clone(), koreksi.collect())
    })
}

struct Tanggal {
    /// Format DD-MM-YYYY.
    isi: String,
    dikoreksi: bool,
    /// Posisi tanggal pada teks asal.
    mulai: usize,
    akhir: usize,
}

fn cari_tanggal(teks: &str) -> Option<Tanggal> {
    static POLA: LazyLock<Regex> = LazyLock::new(|| {
        let a = "[0-9OoQDIl|ZSGB]";
        Regex::new(&format!(
            r"({a}{{2}})\s*[-./]\s*({a}{{2}})\s*[-./]\s*({a}{{4}})"
        ))
        .unwrap()
    });
    let c = POLA.captures(teks)?;
    let bagian: Vec<String> = (1..=3)
        .map(|i| c[i].chars().filter_map(angka_dari).collect())
        .collect();
    let (h, b, t): (u32, u32, u32) = (
        bagian[0].parse().ok()?,
        bagian[1].parse().ok()?,
        bagian[2].parse().ok()?,
    );
    ((1..=31).contains(&h) && (1..=12).contains(&b) && (1900..=2100).contains(&t)).then(|| {
        Tanggal {
            isi: bagian.join("-"),
            dikoreksi: (1..=3).any(|i| c[i] != bagian[i - 1]),
            mulai: c.get(0).map_or(0, |m| m.start()),
            akhir: c.get(0).map_or(0, |m| m.end()),
        }
    })
}

/// Mengganti nilai dengan kosakata baku terdekat, atau `None` bila tak ada yang mirip.
fn baku(nilai: &str, daftar: &[&'static str]) -> Option<&'static str> {
    let n = inti(nilai);
    daftar
        .iter()
        .map(|d| (normalized_levenshtein(&n, &inti(d)), *d))
        .filter(|(s, _)| *s >= 0.7)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, d)| d)
}

const TIDAK_TERBACA: &str = "tidak terbaca";
const KOSONG_WAJAR: &str = "kosong atau tidak terbaca";
const TIDAK_DI_FOTO: &str = "tidak ada di halaman yang difoto";
const TIDAK_DITEMUKAN: &str = "tidak ditemukan";
const RAGU: &str = "keyakinan rendah";
const DIKOREKSI: &str = "ada huruf yang dikoreksi menjadi angka";
/// Koreksinya hanya di bagian NIK yang bisa dibuktikan `cek_silang`.
const LAHIR_DIKOREKSI: &str = "ada huruf di bagian tanggal lahir yang dikoreksi menjadi angka";
const TAK_DIKENAL: &str = "nilai tidak dikenal";

fn field(nama: &'static str, nilai: Option<Nilai>) -> Field {
    match nilai {
        Some(n) if !n.isi.is_empty() => Field {
            nama,
            catatan: (n.yakin < YAKIN_MINIMUM).then_some(RAGU),
            nilai: n.isi,
        },
        _ => Field {
            nama,
            nilai: String::new(),
            catatan: Some(TIDAK_TERBACA),
        },
    }
}

fn field_baku(nama: &'static str, nilai: Option<Nilai>, daftar: &[&'static str]) -> Field {
    let mut f = field(nama, nilai);
    if !f.nilai.is_empty() {
        match baku(&f.nilai, daftar) {
            // Cocok dengan kosakata baku lebih meyakinkan daripada skor OCR.
            Some(b) => (f.nilai, f.catatan) = (b.to_owned(), None),
            None => f.catatan = Some(TAK_DIKENAL),
        }
    }
    f
}

fn field_tanggal(nama: &'static str, nilai: Option<Nilai>) -> Field {
    let mut f = field(nama, nilai);
    if !f.nilai.is_empty() {
        match cari_tanggal(&f.nilai) {
            Some(t) => {
                f.nilai = t.isi;
                if t.dikoreksi {
                    f.catatan = Some(DIKOREKSI);
                }
            }
            None => f.catatan = Some("format tanggal tidak wajar"),
        }
    }
    f
}

/// Memecah "BANDUNG, 15-08-1990" menjadi tempat dan tanggal.
fn field_ttl(nilai: Option<Nilai>) -> [Field; 2] {
    let tempat = nilai.clone().map(|mut n| {
        if let Some(t) = cari_tanggal(&n.isi) {
            n.isi.truncate(t.mulai);
        }
        n.isi = bersih(&n.isi).to_owned();
        n
    });
    [
        field("Tempat Lahir", tempat),
        field_tanggal("Tanggal Lahir", nilai),
    ]
}

/// Letak tanggal lahir di dalam NIK.
const LAHIR_DI_NIK: std::ops::Range<usize> = 6..12;

/// Tanggal lahir (DDMMYY) dan jenis kelamin yang tertanam di NIK.
fn isi_nik(nik: &str) -> Option<(String, bool)> {
    if nik.len() != 16 {
        return None;
    }
    let hari: u32 = nik.get(6..8)?.parse().ok()?;
    let perempuan = hari > 40;
    let hari = if perempuan { hari - 40 } else { hari };
    Some((format!("{hari:02}{}", nik.get(8..12)?), perempuan))
}

/// Mencocokkan NIK dengan tanggal lahir dan jenis kelamin. Bila cocok, catatan tanggalnya
/// dihapus. Catatan NIK hanya dihapus kalau yang diragukan memang bagian tanggal lahirnya:
/// kode wilayah dan nomor urut tidak punya pembanding, jadi tetap harus diperiksa.
fn cek_silang(nomor: &mut Field, tanggal: &mut Field, kelamin: &mut Field) {
    let Some((lahir, perempuan)) = isi_nik(&nomor.nilai) else {
        return;
    };
    let tertulis = match kelamin.nilai.as_str() {
        // Yang diisi dari NIK tidak bisa dipakai untuk membuktikan NIK.
        _ if kelamin.catatan.is_some() => None,
        "PEREMPUAN" | "WANITA" => Some(true),
        "LAKI-LAKI" | "PRIA" => Some(false),
        _ => None,
    };
    let t = &tanggal.nilai;
    if t.len() == 10 {
        if lahir == format!("{}{}{}", &t[..2], &t[3..5], &t[8..]) {
            tanggal.catatan = None;
            // Digit pertama tanggal lahir ditambah 4 untuk perempuan, jadi baru terbukti
            // bila jenis kelaminnya juga cocok.
            if nomor.catatan == Some(LAHIR_DIKOREKSI) && tertulis == Some(perempuan) {
                nomor.catatan = None;
            }
        } else {
            nomor.catatan = Some("tidak cocok dengan tanggal lahir");
            tanggal.catatan = Some("tidak cocok dengan NIK");
        }
    }
    if tertulis.is_some_and(|p| p != perempuan) {
        kelamin.catatan = Some("tidak cocok dengan NIK");
        nomor.catatan = nomor.catatan.or(Some("tidak cocok dengan jenis kelamin"));
    }
}

/// Nomor dengan panjang tertentu dari calon pertama yang cocok.
fn field_nomor(
    nama: &'static str,
    calon: impl IntoIterator<Item = Nilai>,
    panjang: std::ops::RangeInclusive<usize>,
) -> Field {
    let ketemu = calon.into_iter().find_map(|n| {
        cari_nomor_rinci(&n.isi, panjang.clone()).map(|(isi, koreksi)| (isi, koreksi, n.yakin))
    });
    let Some((isi, koreksi, yakin)) = ketemu else {
        return field(nama, None);
    };
    let hanya_lahir = nama == "NIK" && koreksi.iter().all(|i| LAHIR_DI_NIK.contains(i));
    let mut f = field(nama, Some(Nilai { isi, yakin }));
    if !koreksi.is_empty() {
        f.catatan = match f.catatan {
            // Keyakinan rendah bisa berasal dari digit lain, jadi tidak boleh tertutup
            // catatan yang bisa dihapus `cek_silang`.
            Some(ragu) if hanya_lahir => Some(ragu),
            _ if hanya_lahir => Some(LAHIR_DIKOREKSI),
            _ => Some(DIKOREKSI),
        };
    }
    f
}

fn field_rtrw(nilai: Option<Nilai>) -> Field {
    static RTRW: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\d{3})\s*\D?\s*(\d{3})$").unwrap());
    let mut f = field("RT/RW", nilai);
    if !f.nilai.is_empty() {
        match RTRW.captures(&f.nilai) {
            Some(c) => f.nilai = format!("{}/{}", &c[1], &c[2]),
            None => f.catatan = Some("format RT/RW tidak wajar"),
        }
    }
    f
}

/// Field yang wajar bila kosong, jadi tidak perlu diminta periksa.
fn opsional(mut f: Field) -> Field {
    if f.nilai.is_empty() {
        f.catatan = None;
    }
    f
}

fn field_darah(nilai: Option<Nilai>) -> Field {
    let mut f = field("Golongan Darah", nilai);
    f.nilai = f.nilai.to_uppercase().replace('0', "O");
    match f.nilai.as_str() {
        "" => f.catatan = Some(KOSONG_WAJAR),
        "A" | "B" | "AB" | "O" | "-" => {}
        _ => f.catatan = Some(TAK_DIKENAL),
    }
    f
}

fn field_alamat(nilai: Option<Nilai>) -> Field {
    // Singkatan gang sering menempel pada kata sebelumnya ("MAWARGG. KENANGA").
    static GANG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\p{L}{3,})GG\.").unwrap());
    let mut f = field("Alamat", nilai);
    f.nilai = GANG.replace_all(&f.nilai, "$1 GG.").into_owned();
    f
}

/// Isian yang tidak selalu tercetak: (nama, labelnya terbaca). Kosongnya hanya wajar bila
/// labelnya memang tidak ada dan `curiga` tidak menunjukkan ada bagian yang gagal dibaca.
fn tandai_kosong(hasil: &mut [Field], tidak_selalu_ada: &[(&str, bool)], curiga: bool) {
    for f in hasil.iter_mut().filter(|f| f.nilai.is_empty()) {
        if let Some((_, label)) = tidak_selalu_ada.iter().find(|(n, _)| *n == f.nama) {
            f.catatan = if *label {
                Some(TIDAK_TERBACA)
            } else {
                curiga.then_some(TIDAK_DITEMUKAN)
            };
        }
    }
}

/// Ada isian wajib yang kosong, di luar yang disebut di `kecuali`.
fn ada_yang_hilang(hasil: &[Field], kecuali: &[(&str, bool)]) -> bool {
    hasil.iter().any(|f| {
        f.nilai.is_empty() && f.catatan.is_some() && !kecuali.iter().any(|(n, _)| *n == f.nama)
    })
}

const AGAMA: &[&str] = &[
    "ISLAM",
    "KRISTEN",
    "KATHOLIK",
    "KATOLIK",
    "HINDU",
    "BUDDHA",
    "BUDHA",
    "KHONGHUCU",
    "KEPERCAYAAN TERHADAP TUHAN YME",
];
const STATUS_KAWIN: &[&str] = &[
    "BELUM KAWIN",
    "KAWIN",
    "CERAI HIDUP",
    "CERAI MATI",
    "KAWIN TERCATAT",
    "KAWIN BELUM TERCATAT",
    "KAWIN TIDAK TERCATAT",
    "CERAI HIDUP TERCATAT",
];
const KELAMIN: &[&str] = &["LAKI-LAKI", "PEREMPUAN", "PRIA", "WANITA"];

// ---------------------------------------------------------------- KTP

fn urai_ktp(kata: &[Kata]) -> Vec<Field> {
    static DARAH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s*gol[.,]?\s*darah\s*[:.;]?\s*(AB|A|B|O|0|-)?\s*[+-]?\s*$").unwrap()
    });
    let tabel = Tabel::baru(kata, LABEL_KTP);

    let v_nik = tabel
        .label
        .iter()
        .find(|(k, _, _)| *k == "nik")
        .map_or(f32::INFINITY, |(_, i, _)| kata[*i].v());
    let kepala = |awalan: &[&str]| {
        kata.iter()
            .filter(|k| k.v() < v_nik)
            .find(|k| awalan.iter().any(|a| berawalan(&k.isi, a)))
            .map(|k| Nilai {
                isi: bersih(&k.isi).to_owned(),
                yakin: k.yakin,
            })
    };
    static KATA_PROVINSI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^PROV[A-Z]{0,3}SI\s*").unwrap());
    static KATA_KOTA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(KOTA|KABUPATEN)\s*").unwrap());
    let mut provinsi = field("Provinsi", kepala(&["PROVINSI"]));
    provinsi.nilai = KATA_PROVINSI.replace(&provinsi.nilai, "").into_owned();
    let mut kota = field("Kota/Kabupaten", kepala(&["KOTA", "KABUPATEN", "JAKARTA"]));
    kota.nilai = KATA_KOTA.replace(&kota.nilai, "$1 ").into_owned();

    let calon = tabel.ambil("nik").into_iter();
    let mut nik = field_nomor("NIK", calon.chain(kata.iter().map(nilai_dari)), 16..=16);
    if nik.nilai.is_empty() {
        // Tetap tampilkan apa yang terbaca supaya pengguna tinggal membetulkan.
        nik = field("NIK", tabel.ambil("nik"));
        if !nik.nilai.is_empty() {
            nik.catatan = Some("bukan 16 digit");
        }
    }
    let [tempat, mut tanggal] = field_ttl(tabel.ambil("ttl"));
    let kelamin = tabel.ambil("kelamin").map(|mut n| {
        n.isi = DARAH.replace(&n.isi, "").into_owned();
        n
    });
    let mut kelamin = field_baku("Jenis Kelamin", kelamin, KELAMIN);
    cek_silang(&mut nik, &mut tanggal, &mut kelamin);

    let darah = tabel.ambil("darah").or_else(|| {
        kata.iter().find_map(|k| {
            let isi = DARAH.captures(&k.isi)?.get(1)?.as_str().to_owned();
            Some(Nilai {
                isi,
                yakin: k.yakin,
            })
        })
    });
    let darah = field_darah(darah);

    let mut nama = field("Nama", tabel.ambil("nama"));
    if nama.nilai.chars().any(|c| c.is_ascii_digit()) {
        nama.catatan = Some("ada angka di dalam nama");
    }

    let berlaku = tabel.ambil("berlaku");
    let berlaku = match berlaku
        .as_ref()
        .and_then(|n| baku(&n.isi, &["SEUMUR HIDUP"]))
    {
        Some(_) => field_baku("Berlaku Hingga", berlaku, &["SEUMUR HIDUP"]),
        None => field_tanggal("Berlaku Hingga", berlaku),
    };

    vec![
        nik,
        nama,
        tempat,
        tanggal,
        kelamin,
        darah,
        field_alamat(tabel.ambil_berbaris("alamat", "rtrw")),
        field_rtrw(tabel.ambil("rtrw")),
        field("Kel/Desa", tabel.ambil("desa")),
        field("Kecamatan", tabel.ambil("kecamatan")),
        kota,
        provinsi,
        field_baku("Agama", tabel.ambil("agama"), AGAMA),
        field_baku("Status Perkawinan", tabel.ambil("status"), STATUS_KAWIN),
        field("Pekerjaan", tabel.ambil("pekerjaan")),
        field_baku("Kewarganegaraan", tabel.ambil("warga"), &["WNI", "WNA"]),
        berlaku,
    ]
}

// ---------------------------------------------------------------- SIM

/// Label kecil dwibahasa di SIM hampir selalu terbaca acak dan bercampur huruf
/// kecil, sedangkan nilainya dicetak huruf besar.
fn tampak_nilai(k: &Kata) -> bool {
    let huruf = k.isi.chars().filter(|c| c.is_alphabetic()).count();
    let kecil = k.isi.chars().filter(|c| c.is_lowercase()).count();
    k.yakin >= 0.8 && huruf >= 2 && kecil * 5 <= huruf
}

fn urai_sim(kata: &[Kata]) -> Vec<Field> {
    static KELAMIN_DARAH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(AB|A|B|O|0)\s*[+-]?\s*[-/,. ]\s*)?(PRIA|WANITA|LAKI-LAKI|PEREMPUAN)$")
            .unwrap()
    });
    static GOLONGAN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(A|B1|B2|BI|BII|C|C1|C2|CI|CII|D|D1|DI)( UMUM)?$").unwrap());
    static PENERBIT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(POLRE|POLDA|POLTABES|SATPAS)").unwrap());

    let tabel = Tabel::baru(kata, LABEL_SIM);
    let satu = |k: &Kata| Nilai {
        isi: bersih(&k.isi).to_owned(),
        yakin: k.yakin,
    };

    // Jangkar: tempat/tanggal lahir adalah teks dengan huruf di depan tanggal.
    let ttl = kata.iter().find(|k| {
        cari_tanggal(&k.isi).is_some_and(|t| k.isi[..t.mulai].chars().any(char::is_alphabetic))
    });
    let sekolom =
        |k: &Kata| ttl.is_some_and(|t| (k.kiri - t.kiri).abs() < 4.0 * t.tinggi.max(k.tinggi));
    let kelamin_kata = kata.iter().find(|k| KELAMIN_DARAH.is_match(bersih(&k.isi)));
    let penerbit = kata.iter().find(|k| PENERBIT.is_match(bersih(&k.isi)));

    let nomor = kata
        .iter()
        .find_map(|k| cari_nomor(&k.isi, 12..=16).map(|(isi, ubah)| (isi, ubah, k.yakin)));
    let mut nomor_field = field("Nomor SIM", None);
    if let Some((isi, ubah, yakin)) = nomor {
        nomor_field = field("Nomor SIM", Some(Nilai { isi, yakin }));
        if ubah {
            nomor_field.catatan = Some(DIKOREKSI);
        }
    }

    let nama = tabel.ambil("nama").or_else(|| {
        let t = ttl?;
        kata.iter()
            .filter(|k| k.v() < t.v() - 0.5 * t.tinggi && sekolom(k) && tampak_nilai(k))
            .rfind(|k| inti(&k.isi) != "SURATIZINMENGEMUDI")
            .map(satu)
    });

    // Baris antara jenis kelamin dan penerbit: alamat, lalu pekerjaan paling akhir.
    let mut isi_tengah: Vec<&Kata> = vec![];
    if let (Some(a), Some(b)) = (kelamin_kata, penerbit) {
        isi_tengah = kata
            .iter()
            .filter(|k| k.v() > a.v() + 0.5 * a.tinggi && k.v() < b.v() - 0.5 * b.tinggi)
            .filter(|k| sekolom(k) && tampak_nilai(k))
            .collect();
    }
    let pekerjaan = tabel.ambil("pekerjaan").or_else(|| {
        (isi_tengah.len() >= 2)
            .then(|| isi_tengah.pop().map(satu))
            .flatten()
    });
    let alamat = tabel.ambil_berbaris("alamat", "pekerjaan").or_else(|| {
        let bagian: Vec<Nilai> = isi_tengah.iter().map(|k| satu(k)).collect();
        Some(Nilai {
            yakin: bagian.iter().map(|n| n.yakin).fold(1.0, f32::min),
            isi: bagian
                .into_iter()
                .map(|n| n.isi)
                .collect::<Vec<_>>()
                .join(" "),
        })
    });

    let berlaku = tabel.ambil("berlaku").or_else(|| {
        kata.iter()
            .rfind(|k| cari_tanggal(&k.isi).is_some() && ttl.is_none_or(|t| k.v() > t.v()))
            .map(satu)
    });

    let [tempat, mut tanggal] = field_ttl(ttl.map(satu));
    let cap = kelamin_kata.and_then(|k| KELAMIN_DARAH.captures(bersih(&k.isi)));
    let dari_cap = |i: usize| {
        let isi = cap.as_ref()?.get(i)?.as_str().replace('0', "O");
        Some(Nilai {
            isi,
            yakin: kelamin_kata?.yakin,
        })
    };
    let mut darah = field_darah(dari_cap(1));
    let mut kelamin = field_baku("Jenis Kelamin", dari_cap(2), KELAMIN);
    cek_silang(&mut nomor_field, &mut tanggal, &mut kelamin);

    // Huruf tunggal sebaris jenis kelamin adalah golongan darah, bukan golongan SIM.
    let sebaris_kelamin = |k: &Kata| {
        kelamin_kata.is_some_and(|j| (k.v() - j.v()).abs() < 0.6 * j.tinggi.max(k.tinggi))
    };
    if darah.nilai.is_empty() {
        darah = field_darah(
            kata.iter()
                .find(|k| sebaris_kelamin(k) && matches!(bersih(&k.isi), "A" | "B" | "AB" | "O"))
                .map(satu),
        );
    }
    let golongan = kata
        .iter()
        .filter(|k| !sebaris_kelamin(k) && GOLONGAN.is_match(bersih(&k.isi)))
        .max_by(|a, b| a.tinggi.total_cmp(&b.tinggi))
        .map(satu);
    vec![
        nomor_field,
        field("Golongan SIM", golongan),
        field("Nama", nama),
        tempat,
        tanggal,
        kelamin,
        darah,
        field_alamat(alamat),
        field("Pekerjaan", pekerjaan),
        field(
            "Penerbit",
            penerbit.map(satu).or_else(|| tabel.ambil("provinsi")),
        ),
        field_tanggal("Berlaku Hingga", berlaku),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Teks pada posisi tertentu, tinggi 20, lebar 10 per huruf.
    fn t(isi: &str, x: f32, y: f32) -> Teks {
        let w = isi.len() as f32 * 10.0;
        Teks {
            isi: isi.into(),
            keyakinan: 0.99,
            sudut: [(x, y), (x + w, y), (x + w, y + 20.0), (x, y + 20.0)],
        }
    }

    /// Susunan KTP fiktif: label menempel, alamat dua baris, dan teks di bawah pasfoto.
    fn ktp() -> Vec<Teks> {
        vec![
            t("PROVINSI JAWA BARAT", 300.0, 0.0),
            t("KOTA BANDUNG", 340.0, 30.0),
            t(":3273015508900003", 200.0, 69.0),
            t("NIK", 0.0, 70.0),
            t("SITI RAHAYU", 200.0, 99.0),
            t("Nama", 0.0, 100.0),
            t("Tempat/Tgl Lahir", 0.0, 130.0),
            t("BANDUNG, 1S-08-1990", 200.0, 130.0),
            t("Jenis Kelamin", 0.0, 160.0),
            t("PEREMPUAN", 200.0, 160.0),
            t("Gol Darah: O", 400.0, 160.0),
            t("Alamat", 0.0, 190.0),
            t("JL. MAWAR NO.9 KOMP", 200.0, 190.0),
            t("ASRI", 200.0, 220.0),
            t("RT/RW", 0.0, 250.0),
            t("005/009", 200.0, 250.0),
            t("Kel/Desa", 0.0, 280.0),
            t("CIPAGANTI", 200.0, 280.0),
            t("Kecamatan", 0.0, 310.0),
            t("COBLONG", 200.0, 310.0),
            t("Agama", 0.0, 340.0),
            t("ISLAM", 200.0, 340.0),
            t("Status Perkawinan:KAWIN", 0.0, 370.0),
            t("KOTA BANDUNG", 700.0, 370.0),
            t("Pekerjaan", 0.0, 400.0),
            t("11-02-2019", 710.0, 400.0),
            t("Kewarganegaraan:WNI", 0.0, 430.0),
            t("Berlaku Hingga", 0.0, 460.0),
            t(":SEUMUR HIDUP", 200.0, 460.0),
        ]
    }

    #[test]
    fn golongan_darah_kosong_hanya_diberi_keterangan() {
        let isi_darah = |isi: &str| {
            let mut teks = ktp();
            teks.iter_mut()
                .find(|k| k.isi.starts_with("Gol"))
                .unwrap()
                .isi = isi.into();
            let d = urai(&teks);
            d.field
                .into_iter()
                .find(|f| f.nama == "Golongan Darah")
                .unwrap()
        };
        let kosong = isi_darah("Gol. Darah");
        assert_eq!(
            (kosong.nilai.as_str(), kosong.catatan),
            ("", Some(KOSONG_WAJAR))
        );
        assert!(!kosong.perlu_dicek());
        let strip = isi_darah("Gol. Darah :-");
        assert_eq!((strip.nilai.as_str(), strip.catatan), ("-", None));
        // Isian lain yang kosong tetap perlu dicek.
        assert!(field("Nama", None).perlu_dicek());
        assert!(
            field_darah(Some(Nilai {
                isi: "X".into(),
                yakin: 1.0
            }))
            .perlu_dicek()
        );
    }

    #[test]
    fn singkatan_gang_dipisah() {
        let alamat = |s: &str| {
            field_alamat(Some(Nilai {
                isi: s.into(),
                yakin: 1.0,
            }))
            .nilai
        };
        assert_eq!(alamat("JL. MAWARGG.KENANGA"), "JL. MAWAR GG.KENANGA");
        for tetap in ["JL. MAWAR GG. KENANGA", "GG. MELATI", "JL. TANGGUL 4"] {
            assert_eq!(alamat(tetap), tetap);
        }
    }

    #[test]
    fn ktp_lengkap() {
        let d = urai(&ktp());
        assert_eq!(d.jenis, Jenis::Ktp);
        for (nama, harap) in [
            ("NIK", "3273015508900003"),
            ("Nama", "SITI RAHAYU"),
            ("Tempat Lahir", "BANDUNG"),
            ("Tanggal Lahir", "15-08-1990"),
            ("Jenis Kelamin", "PEREMPUAN"),
            ("Golongan Darah", "O"),
            ("Alamat", "JL. MAWAR NO.9 KOMP ASRI"),
            ("RT/RW", "005/009"),
            ("Kota/Kabupaten", "KOTA BANDUNG"),
            ("Status Perkawinan", "KAWIN"),
            ("Kewarganegaraan", "WNI"),
            ("Berlaku Hingga", "SEUMUR HIDUP"),
        ] {
            assert_eq!(d.nilai(nama), Some(harap), "{nama}");
        }
        // Pekerjaan tak terbaca: tanggal terbit di bawah pasfoto tidak boleh menggantikannya.
        assert_eq!(d.nilai("Pekerjaan"), Some(""));
        // Koreksi "1S" menjadi "15" dikuatkan NIK, jadi tidak perlu diperiksa.
        let tanggal = d.field.iter().find(|f| f.nama == "Tanggal Lahir").unwrap();
        assert_eq!(tanggal.catatan, None);
    }

    #[test]
    fn awalan_provinsi_salah_huruf_tetap_dikenali() {
        let mut teks = ktp();
        teks[0] = t("PROVNSIJAWA BARAT", 300.0, 0.0);
        teks[1] = t("KOTABANDUNG", 340.0, 30.0);
        let d = urai(&teks);
        assert_eq!(d.nilai("Provinsi"), Some("JAWA BARAT"));
        assert_eq!(d.nilai("Kota/Kabupaten"), Some("KOTA BANDUNG"));
    }

    #[test]
    fn nik_salah_digit_ditandai() {
        let mut teks = ktp();
        teks[2] = t(":3273015608900003", 200.0, 69.0);
        let d = urai(&teks);
        let nik = d.field.iter().find(|f| f.nama == "NIK").unwrap();
        assert_eq!(nik.catatan, Some("tidak cocok dengan tanggal lahir"));
    }

    /// NIK pada KTP contoh yang terbaca sebagai `isi`, dengan jenis kelamin `kelamin`.
    fn nik_terbaca(isi: &str, keyakinan: f32, kelamin: &str) -> Field {
        let mut teks = ktp();
        teks[2] = t(isi, 200.0, 69.0);
        teks[2].keyakinan = keyakinan;
        teks.iter_mut().find(|k| k.isi == "PEREMPUAN").unwrap().isi = kelamin.into();
        let d = urai(&teks);
        d.field.into_iter().find(|f| f.nama == "NIK").unwrap()
    }

    #[test]
    fn tanggal_lahir_tidak_membuktikan_seluruh_nik() {
        for (isi, keyakinan, catatan) in [
            ("3273015508900003", 0.99, None),
            // Tanggal lahirnya cocok, tetapi keyakinan rendah bisa berasal dari digit lain.
            ("3273015508900008", 0.4, Some(RAGU)),
            ("9973015508900003", 0.4, Some(RAGU)),
            // Koreksi di nomor urut dan kode wilayah.
            ("327301550890000S", 0.99, Some(DIKOREKSI)),
            ("32730I5508900003", 0.99, Some(DIKOREKSI)),
            ("32730155O890000S", 0.99, Some(DIKOREKSI)),
            // Koreksi di digit tanggal lahir terbukti benar, kecuali bila yakinnya rendah.
            ("32730155O8900003", 0.99, None),
            ("327301S508900003", 0.99, None),
            ("32730155O8900003", 0.4, Some(RAGU)),
        ] {
            let nik = nik_terbaca(isi, keyakinan, "PEREMPUAN");
            assert_eq!(nik.catatan, catatan, "{isi} {keyakinan}");
        }
    }

    /// Digit ketujuh memuat jenis kelamin, jadi tanggal lahir saja tidak membuktikannya.
    #[test]
    fn nik_beda_kelamin_ditandai() {
        let nik = nik_terbaca("3273011508900003", 0.99, "PEREMPUAN");
        assert_eq!(nik.catatan, Some("tidak cocok dengan jenis kelamin"));
        // Jenis kelamin tidak terbaca, sehingga "S" belum tentu 5.
        let nik = nik_terbaca("327301S508900003", 0.99, "XQXQ");
        assert!(nik.perlu_dicek());
    }

    #[test]
    fn posisi_tidak_terpengaruh_putaran() {
        let putar: Vec<Teks> = ktp()
            .into_iter()
            .map(|mut t| {
                t.sudut = t.sudut.map(|(x, y)| (1000.0 - y, x));
                t
            })
            .collect();
        assert_eq!(urai(&putar).field, urai(&ktp()).field);
    }

    #[test]
    fn sim_tanpa_label_terbaca() {
        let mut label = t("Tyl Lahr, Des ar", 200.0, 118.0);
        label.keyakinan = 0.6;
        let d = urai(&[
            t("INDONESIA", 200.0, 0.0),
            t("SURAT IZIN MENGEMUDI", 200.0, 30.0),
            t("3578010711850002", 200.0, 60.0),
            t("BUDI SANTOSO", 200.0, 90.0),
            label,
            t("SURABAYA, 07-11-19B5", 200.0, 140.0),
            t("PRIA", 200.0, 170.0),
            t("JL. DARMO PERMAI 28", 200.0, 200.0),
            t("KOTA SURABAYA", 200.0, 230.0),
            t("WIRASWASTA", 200.0, 260.0),
            t("POLRESTABES SURABAYA", 200.0, 300.0),
            t("07-11-2029", 200.0, 330.0),
        ]);
        assert_eq!(d.jenis, Jenis::Sim);
        for (nama, harap) in [
            ("Nomor SIM", "3578010711850002"),
            ("Nama", "BUDI SANTOSO"),
            ("Tempat Lahir", "SURABAYA"),
            ("Tanggal Lahir", "07-11-1985"),
            ("Jenis Kelamin", "PRIA"),
            ("Alamat", "JL. DARMO PERMAI 28 KOTA SURABAYA"),
            ("Pekerjaan", "WIRASWASTA"),
            ("Penerbit", "POLRESTABES SURABAYA"),
            ("Berlaku Hingga", "07-11-2029"),
        ] {
            assert_eq!(d.nilai(nama), Some(harap), "{nama}");
        }
    }

    #[test]
    fn teks_disusun_per_baris() {
        let teks = [
            t("DEWI", 100.0, 52.0),
            t("No", 0.0, 0.0),
            t("2", 0.0, 50.0),
            t("Nama", 100.0, 1.0),
        ];
        assert_eq!(teks_per_baris(&teks), "No\tNama\n2\tDEWI");
    }

    #[test]
    fn gambar_tanpa_dokumen_dikenal() {
        assert_eq!(urai(&[]).jenis, Jenis::Lain);
        assert_eq!(urai(&[t("NOTA TOKO", 0.0, 0.0)]).jenis, Jenis::Lain);
    }

    fn cek(field: &[Field], harapan: &[(&str, &str)]) {
        for (nama, harap) in harapan {
            let f = field.iter().find(|f| f.nama == *nama);
            assert_eq!(f.map(|f| f.nilai.as_str()), Some(*harap), "{nama}");
        }
    }

    /// Baris tabel: sel berjarak tetap 260 piksel; sel kosong dilewati.
    fn sel(isi: &[&str], y: f32) -> Vec<Teks> {
        isi.iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .map(|(i, s)| t(s, i as f32 * 260.0, y))
            .collect()
    }

    #[test]
    fn kk_dua_tabel_digabung_per_anggota() {
        let mut teks = vec![
            t("KARTU KELUARGA", 900.0, 0.0),
            t("No. 3273012304120007", 900.0, 30.0),
            t("Nama Kepala Keluarga", 0.0, 60.0),
            t(": HENDRA GUNAWAN", 300.0, 60.0),
            t("Kecamatan", 1300.0, 60.0),
            t(": CIDADAP", 1600.0, 60.0),
            t("RT/RW", 0.0, 90.0),
            // Nilai RT/RW hilang: tidak boleh diisi dari kolom kanan.
            t("Kabupaten/Kota", 1300.0, 90.0),
            t(": KOTA BANDUNG", 1600.0, 90.0),
        ];
        teks.extend(sel(
            &[
                "1",
                "HENDRA GUNAWAN",
                "3273012506780002",
                "LAKI-LAKI",
                "BANDUNG",
                "25-06-1978",
                "ISLAM",
                "STRATA I",
                "PNS",
            ],
            200.0,
        ));
        // Kelamin dan tempat lahir terbaca sebagai satu teks.
        teks.extend(sel(
            &[
                "2",
                "DEWI KARTIKA",
                "3273016201810005",
                "PEREMPUAN GARUT",
                "",
                "22-01-1981",
                "ISLAM",
                "SLTA",
                "GURU",
                "AB",
            ],
            240.0,
        ));
        // Tabel bawah: urutan baris terbalik, nomor urut yang menentukan.
        teks.extend(sel(
            &[
                "2",
                "KAWIN TERCATAT",
                "10-10-2005",
                "ISTRI",
                "WNI",
                "-",
                "-",
                "UJANG",
                "IIS",
            ],
            400.0,
        ));
        teks.extend(sel(
            &[
                "1",
                "KAWIN TERCATAT",
                "10-10-2005",
                "KEPALA KELUARGA",
                "WNI",
                "-",
                "-",
                "",
                "ENTIN",
            ],
            440.0,
        ));

        let d = urai(&teks);
        assert_eq!(d.jenis, Jenis::Kk);
        cek(
            &d.field,
            &[
                ("Nomor KK", "3273012304120007"),
                ("Kepala Keluarga", "HENDRA GUNAWAN"),
                ("Kecamatan", "CIDADAP"),
                ("Kabupaten/Kota", "KOTA BANDUNG"),
                ("RT/RW", ""),
            ],
        );
        assert_eq!(d.anggota.len(), 2);
        cek(
            &d.anggota[0],
            &[
                ("Nama", "HENDRA GUNAWAN"),
                ("Pekerjaan", "PNS"),
                ("Hubungan Keluarga", "KEPALA KELUARGA"),
                ("Nama Ayah", ""),
                ("Nama Ibu", "ENTIN"),
            ],
        );
        cek(
            &d.anggota[1],
            &[
                ("Jenis Kelamin", "PEREMPUAN"),
                ("Tempat Lahir", "GARUT"),
                ("Tanggal Lahir", "22-01-1981"),
                ("Pendidikan", "SLTA"),
                ("Golongan Darah", "AB"),
                ("Hubungan Keluarga", "ISTRI"),
                ("Tanggal Perkawinan", "10-10-2005"),
                ("Nama Ayah", "UJANG"),
                ("Nama Ibu", "IIS"),
            ],
        );
    }

    /// KK terbitan lama: nomor urut "1" tidak terbaca, titik dua RT/RW terbaca sebagai
    /// angka, dan kaki kartu memuat "Kepala Keluarga" dua kali.
    #[test]
    fn kk_lama_nomor_urut_hilang() {
        let mut titik = t("2", 280.0, 90.0);
        titik.keyakinan = 0.3;
        let mut teks = vec![
            t("KARTU KELUARGA", 900.0, 0.0),
            t("RT/RW", 0.0, 90.0),
            titik,
            t("002/006", 300.0, 90.0),
        ];
        let orang = [
            (
                "",
                "HENDRA GUNAWAN",
                "3273012506780002",
                "LAKI-LAKI",
                "25-06-1978",
            ),
            (
                "2",
                "DEWI KARTIKA",
                "3273016201810005",
                "PEREMPUAN",
                "22-01-1981",
            ),
        ];
        for (i, (no, nama, nik, kelamin, lahir)) in orang.into_iter().enumerate() {
            let isi = [
                no, nama, nik, kelamin, "BANDUNG", lahir, "ISLAM", "SLTA", "GURU",
            ];
            teks.extend(sel(&isi, 200.0 + 40.0 * i as f32));
        }
        teks.extend(sel(
            &[
                "",
                "KAWIN",
                "KEPALA KELUARGA",
                "WNI",
                "",
                "",
                "DADANG",
                "ENTIN",
            ],
            400.0,
        ));
        teks.extend(sel(
            &["2", "KAWIN", "ISTRI", "WNI", "", "", "UJANG", "IIS"],
            440.0,
        ));
        teks.extend(sel(&["3"], 480.0));
        teks.extend(sel(
            &[
                "LEMBAR",
                "I.",
                "Kepala Keluarga",
                "KEPALA KELUARGA",
                "DINAS",
            ],
            600.0,
        ));

        let d = urai(&teks);
        cek(&d.field, &[("RT/RW", "002/006")]);
        assert_eq!(d.anggota.len(), 2);
        for (a, hubungan, ayah, ibu) in [
            (&d.anggota[0], "KEPALA KELUARGA", "DADANG", "ENTIN"),
            (&d.anggota[1], "ISTRI", "UJANG", "IIS"),
        ] {
            cek(
                a,
                &[
                    ("Status Perkawinan", "KAWIN"),
                    ("Hubungan Keluarga", hubungan),
                    ("Kewarganegaraan", "WNI"),
                    ("Nama Ayah", ayah),
                    ("Nama Ibu", ibu),
                ],
            );
        }

        // KK lama tidak punya kolom Tanggal Perkawinan, KK baru punya.
        let tanggal = |teks: &[Teks]| {
            let d = urai(teks);
            let f = d.anggota[0].iter().find(|f| f.nama == "Tanggal Perkawinan");
            f.map(|f| (f.nilai.clone(), f.catatan))
        };
        teks.push(t("Status Perkawinan", 260.0, 350.0));
        assert_eq!(tanggal(&teks), None);
        let mut baru = teks.clone();
        baru.push(t("Tanggal Perkawinan", 460.0, 350.0));
        assert_eq!(tanggal(&baru), Some((String::new(), None)));
        for k in baru.iter_mut().filter(|k| k.isi == "KAWIN") {
            k.isi = "KAWIN TERCATAT".into();
        }
        let ditandai = Some((String::new(), Some(TIDAK_TERBACA)));
        assert_eq!(tanggal(&baru), ditandai);
        baru.retain(|k| !k.isi.contains("Perkawinan"));
        assert_eq!(tanggal(&baru), ditandai);

        // Excel: semua isian anggota punya kolom, dan urutannya sama.
        for d in [urai(&teks), urai(&baru)] {
            for a in &d.anggota {
                let nama: Vec<&str> = a.iter().map(|f| f.nama).collect();
                let mut urut = KOLOM_ANGGOTA.to_vec();
                urut.retain(|k| nama.contains(k));
                assert_eq!(nama, urut);
            }
        }

        // Baris anggota kedua hilang sama sekali: baris tanpa nomor tidak ditebak.
        teks.retain(|k| k.sudut[0].1 != 440.0);
        teks.extend(sel(
            &["", "KAWIN", "ANAK", "WNI", "", "", "HENDRA", "DEWI"],
            520.0,
        ));
        teks.extend(sel(
            &["9", "KAWIN", "ANAK", "WNI", "", "", "HENDRA", "DEWI"],
            560.0,
        ));
        let d = urai(&teks);
        cek(&d.anggota[0], &[("Hubungan Keluarga", "")]);
        cek(&d.anggota[1], &[("Hubungan Keluarga", "")]);
    }

    /// Dua tabel KK fiktif dengan sel terlipat. `geser` adalah letak baris kedua sel
    /// terhadap jangkarnya: 24 bila isi sel rata atas, dan separuhnya bila di tengah.
    fn kk_terlipat(rata_atas: bool) -> Vec<Teks> {
        let lipat = |isi: &str, x: f32, y: f32| -> Vec<Teks> {
            let baris: Vec<&str> = isi.split('\n').collect();
            let awal = if rata_atas {
                0.0
            } else {
                -12.0 * (baris.len() - 1) as f32
            };
            let isi = baris.iter().enumerate();
            isi.map(|(i, b)| t(b, x, y + awal + 24.0 * i as f32))
                .collect()
        };
        let tabel = |isi: [[&str; 9]; 3], y: f32| -> Vec<Teks> {
            let mut teks: Vec<Teks> = (1..9)
                .map(|i| t(&format!("({i})"), 260.0 * i as f32 + 80.0, y - 42.0))
                .collect();
            for (r, b) in isi.iter().enumerate() {
                for (c, s) in b.iter().enumerate() {
                    teks.extend(lipat(s, 260.0 * c as f32, y + 60.0 * r as f32));
                }
            }
            teks
        };
        let mut teks = vec![
            t("KARTU KELUARGA", 900.0, 0.0),
            t("No. 3374050806030011", 900.0, 30.0),
        ];
        teks.extend(tabel(
            [
                [
                    "1",
                    "BAMBANG WICAKSONO\nHADI",
                    "3374051703750003",
                    "LAKI-LAKI",
                    "KENDAL",
                    "17-03-1975",
                    "ISLAM",
                    "DIPLOMA IV/\nSTRATA I",
                    "KARYAWAN\nSWASTA",
                ],
                [
                    "2",
                    "SRI LESTARI",
                    "3374054908790001",
                    "PEREMPUAN",
                    "KAB.\nSEMARANG",
                    "09-08-1979",
                    "ISLAM",
                    "SLTA/\nSEDERAJAT",
                    "GURU",
                ],
                [
                    "3",
                    "GALIH\nPRASETYO",
                    "3374050402130004",
                    "LAKI-LAKI",
                    "KENDAL",
                    "04-02-2013",
                    "ISLAM",
                    "TAMAT SD",
                    "PELAJAR/\nMAHASISWA",
                ],
            ],
            200.0,
        ));
        teks.extend(tabel(
            [
                [
                    "1",
                    "KAWIN\nTERCATAT",
                    "14-05-2003",
                    "KEPALA\nKELUARGA",
                    "WNI",
                    "-",
                    "-",
                    "SOEDARMO\nHADI",
                    "ENDANG\nSULASTRI",
                ],
                [
                    "2",
                    "KAWIN\nTERCATAT",
                    "14-05-2003",
                    "ISTRI",
                    "WNI",
                    "-",
                    "-",
                    "MULYONO",
                    "SITI\nMUNAWAROH",
                ],
                [
                    "3",
                    "BELUM KAWIN",
                    "-",
                    "ANAK",
                    "WNI",
                    "-",
                    "-",
                    "BAMBANG WICAKSONO\nHADI",
                    "SRI LESTARI",
                ],
            ],
            500.0,
        ));
        teks
    }

    fn catatan(field: &[Field], nama: &str) -> Option<&'static str> {
        field.iter().find(|f| f.nama == nama).unwrap().catatan
    }

    #[test]
    fn kk_sel_terlipat_disatukan() {
        for rata_atas in [false, true] {
            let teks = kk_terlipat(rata_atas);
            // Foto miring: tiap baris turun ke kanan, makin ke bawah makin curam.
            let miring: Vec<Teks> = teks
                .iter()
                .cloned()
                .map(|mut k| {
                    k.sudut = k
                        .sudut
                        .map(|(x, y)| (x, y + (0.02 + y * 0.00004) * (x - 1000.0)));
                    k
                })
                .collect();
            for teks in [teks, miring] {
                let d = urai(&teks);
                assert_eq!(d.nilai("Nomor KK"), Some("3374050806030011"));
                assert_eq!(d.anggota.len(), 3);
                cek(
                    &d.anggota[0],
                    &[
                        ("Nama", "BAMBANG WICAKSONO HADI"),
                        ("Pendidikan", "DIPLOMA IV/STRATA I"),
                        ("Pekerjaan", "KARYAWAN SWASTA"),
                        ("Status Perkawinan", "KAWIN TERCATAT"),
                        ("Hubungan Keluarga", "KEPALA KELUARGA"),
                        ("Nama Ayah", "SOEDARMO HADI"),
                        ("Nama Ibu", "ENDANG SULASTRI"),
                    ],
                );
                cek(
                    &d.anggota[1],
                    &[
                        ("Nama", "SRI LESTARI"),
                        ("Tempat Lahir", "KAB. SEMARANG"),
                        ("Pendidikan", "SLTA/SEDERAJAT"),
                        ("Pekerjaan", "GURU"),
                        ("Nama Ayah", "MULYONO"),
                        ("Nama Ibu", "SITI MUNAWAROH"),
                    ],
                );
                cek(
                    &d.anggota[2],
                    &[
                        ("Nama", "GALIH PRASETYO"),
                        ("Pendidikan", "TAMAT SD"),
                        ("Pekerjaan", "PELAJAR/MAHASISWA"),
                        ("Nama Ayah", "BAMBANG WICAKSONO HADI"),
                        ("Nama Ibu", "SRI LESTARI"),
                    ],
                );
                // Lipatan yang jelas miliknya tidak perlu diperiksa.
                for f in d.anggota.iter().flatten() {
                    assert!(!f.perlu_dicek(), "{}: {:?}", f.nama, f.catatan);
                }
            }
        }
    }

    /// NIK anggota kedua tidak terbaca: isinya tidak boleh terbawa ke anggota lain, dan
    /// hilangnya harus terlihat.
    #[test]
    fn kk_baris_tanpa_nik_ditandai() {
        let mut teks = kk_terlipat(false);
        for k in teks.iter_mut().filter(|k| k.isi == "3374054908790001") {
            k.isi = "33740549".into();
        }
        let d = urai(&teks);
        assert_eq!(d.anggota.len(), 2);
        cek(
            &d.anggota[0],
            &[
                ("Nama", "BAMBANG WICAKSONO HADI"),
                ("Pekerjaan", "KARYAWAN SWASTA"),
                ("Hubungan Keluarga", "KEPALA KELUARGA"),
            ],
        );
        // Baris nomor 2 di tabel bawah milik anggota yang hilang, bukan milik berikutnya.
        cek(
            &d.anggota[1],
            &[
                ("Nama", "GALIH PRASETYO"),
                ("Pekerjaan", "PELAJAR/MAHASISWA"),
                ("Hubungan Keluarga", "ANAK"),
                ("Nama Ibu", "SRI LESTARI"),
            ],
        );
        let ditandai = |nama| d.anggota.iter().any(|a| catatan(a, nama).is_some());
        assert!(ditandai("Nama"));
        assert!(ditandai("Hubungan Keluarga"));
    }

    /// Teks di sela dua baris yang terlalu jauh dari keduanya.
    #[test]
    fn kk_teks_di_sela_baris_ditandai() {
        let mut teks = kk_terlipat(false);
        // Baris ketiga kedua tabel turun, sehingga ada celah di atasnya.
        for k in teks.iter_mut() {
            let y = k.sudut[0].1;
            let turun = match y {
                300.0..400.0 => 60.0,
                400.0..600.0 => 100.0,
                600.0.. => 160.0,
                _ => 0.0,
            };
            k.sudut = k.sudut.map(|(x, y)| (x, y + turun));
        }
        let bersih = urai(&teks);
        assert!(bersih.anggota.iter().flatten().all(|f| !f.perlu_dicek()));

        teks.push(t("TERSESAT", 260.0, 315.0));
        teks.push(t("TERSESAT", 1820.0, 726.0));
        let d = urai(&teks);
        assert_eq!(catatan(&d.anggota[0], "Nama"), None);
        assert!(catatan(&d.anggota[1], "Nama").is_some());
        assert!(catatan(&d.anggota[2], "Hubungan Keluarga").is_some());
        for (a, b) in d.anggota.iter().zip(&bersih.anggota) {
            assert!(a.iter().zip(b).all(|(a, b)| a.nilai == b.nilai));
        }
    }

    /// Dua kolom terbaca sebagai satu teks: tidak bisa dipisah dengan yakin.
    #[test]
    fn kk_kolom_tersambung_ditandai() {
        let mut teks = kk_terlipat(false);
        teks.retain(|k| k.isi != "KARYAWAN");
        let k = teks.iter_mut().find(|k| k.isi == "DIPLOMA IV/").unwrap();
        k.isi = "DIPLOMA IV/ KARYAWAN".into();
        k.sudut[1].0 = 2170.0;
        k.sudut[2].0 = 2170.0;
        let d = urai(&teks);
        assert!(catatan(&d.anggota[0], "Pendidikan").is_some());
    }
    #[test]
    fn stnk_dua_kolom() {
        let d = urai(&[
            t("SURAT TANDA NOMOR KENDARAAN BERMOTOR", 200.0, 0.0),
            t("NOMOR REGISTRASI", 0.0, 50.0),
            t(": D1846QZB", 300.0, 50.0),
            t("ISI SILINDER/DAYA LISTRIK", 700.0, 50.0),
            t(": 1329 CC", 1000.0, 50.0),
            t("NAMA PEMILIK", 0.0, 80.0),
            t(": AGUS", 300.0, 80.0),
            t("WARNA TNKB", 700.0, 80.0),
            t(": PUTIH", 1000.0, 80.0),
            t("NOMOR RANGKA/NIK/VIN", 0.0, 110.0),
            t(": MHKM5EA3JJKO8I562", 300.0, 110.0),
            t("WARNA", 700.0, 110.0),
            t(": HITAM", 1000.0, 110.0),
            t("BERLAKU SAMPAI", 0.0, 140.0),
            t(": 21-03-2028", 300.0, 140.0),
        ]);
        assert_eq!(d.jenis, Jenis::Stnk);
        cek(
            &d.field,
            &[
                ("Nomor Polisi", "D 1846 QZB"),
                ("Nama Pemilik", "AGUS"),
                ("Isi Silinder", "1329 CC"),
                ("Warna", "HITAM"),
                ("Warna TNKB", "PUTIH"),
                ("Nomor Rangka", "MHKM5EA3JJK081562"),
                ("Berlaku Sampai", "21-03-2028"),
            ],
        );
        let rangka = d.field.iter().find(|f| f.nama == "Nomor Rangka").unwrap();
        assert_eq!(rangka.catatan, Some(DIKOREKSI));
    }

    /// Susunan STNK terbitan baru: label digabung, dan tanggal terpotong dua.
    #[test]
    fn stnk_label_gabungan() {
        let stnk = |jenis_model: &str| {
            urai(&[
                t("NOMOR REGISTRASI", 0.0, 0.0),
                t("D", 240.0, 0.0),
                t("1846 QZB", 260.0, 0.0),
                t("NAMA PEMILIK", 0.0, 40.0),
                t("AGUS HERMAWAN", 240.0, 40.0),
                t("NIK/NO. HP", 700.0, 40.0),
                t("ALAMAT", 0.0, 80.0),
                t("KP SUKAMAJU", 240.0, 80.0),
                t("RT 002 RW", 360.0, 80.0),
                t("005 CIMAHI", 240.0, 110.0),
                t("MERK/TYPE", 0.0, 150.0),
                t("TOYOTA/AVANZA 1.3 G M/T", 240.0, 150.0),
                t("JENIS/MODEL", 0.0, 190.0),
                t(jenis_model, 240.0, 190.0),
                t("BAHAN BAKAR", 500.0, 190.0),
                t("BENSIN", 700.0, 190.0),
                t("TAHUN PEMBUATAN/PERAKITAN:", 0.0, 230.0),
                t("2018/2019", 280.0, 230.0),
                t("WARNA TNKB", 500.0, 230.0),
                t("PUTIH", 700.0, 230.0),
                t("WARNA KB", 0.0, 270.0),
                t("HITAM METALIK", 240.0, 270.0),
                t("NO REGISTRASI LAMA:", 500.0, 270.0),
                t("ISI SILINDER/HP", 0.0, 310.0),
                t("1329 CC", 240.0, 310.0),
                t("NOMOR RANGKA/NIK", 0.0, 350.0),
                t("MHKM5EA3JJK081562", 240.0, 350.0),
                t("NOMOR MESIN", 0.0, 390.0),
                t("1NRF408815", 240.0, 390.0),
                t("NO. BPKB", 0.0, 430.0),
                t("N08152647", 240.0, 430.0),
                t("BERLAKU S/D", 0.0, 470.0),
                t("25 Sep", 240.0, 470.0),
                t("2029", 305.0, 470.0),
            ])
        };
        let d = stnk("MINIBUS");
        assert_eq!(d.jenis, Jenis::Stnk);
        cek(
            &d.field,
            &[
                ("Nomor Polisi", "D 1846 QZB"),
                ("Nama Pemilik", "AGUS HERMAWAN"),
                ("Alamat", "KP SUKAMAJU RT 002 RW 005 CIMAHI"),
                ("Merk", "TOYOTA"),
                ("Tipe", "AVANZA 1.3 G M/T"),
                ("Jenis", ""),
                ("Model", "MINIBUS"),
                ("Tahun Pembuatan", "2018"),
                ("Isi Silinder", "1329 CC"),
                ("Nomor Rangka", "MHKM5EA3JJK081562"),
                ("Nomor Mesin", "1NRF408815"),
                ("Warna", "HITAM METALIK"),
                ("Bahan Bakar", "BENSIN"),
                ("Nomor BPKB", "N08152647"),
                ("Warna TNKB", "PUTIH"),
                ("Berlaku Sampai", "25-09-2029"),
            ],
        );
        // Jenisnya memang tidak tercetak.
        for f in &d.field {
            assert!(!f.perlu_dicek(), "{}: {:?}", f.nama, f.catatan);
        }
        let motor = stnk("SEPEDA MOTOR");
        cek(&motor.field, &[("Jenis", "SEPEDA MOTOR"), ("Model", "")]);
        let lengkap = stnk("MB. PENUMPANG/MINIBUS");
        cek(
            &lengkap.field,
            &[("Jenis", "MB. PENUMPANG"), ("Model", "MINIBUS")],
        );
    }

    /// Terjemahan Inggris di bawah label BPKB, dengan huruf yang lebih kecil.
    fn kecil(isi: &str, x: f32, y: f32) -> Teks {
        let mut teks = t(isi, 0.0, 0.0);
        teks.sudut = teks.sudut.map(|(a, b)| (x + 0.7 * a, y + 0.7 * b));
        teks
    }

    /// Tiga foto dari satu BPKB: identitas kendaraan terbagi dua halaman, lalu faktur.
    fn halaman_bpkb() -> [Vec<Teks>; 3] {
        [
            vec![
                t("II. IDENTITAS KENDARAAN", 200.0, 0.0),
                kecil("VEHICLE IDENTITY", 250.0, 24.0),
                t("Nomor Registrasi", 0.0, 60.0),
                kecil("Vehicle Registration Number", 0.0, 84.0),
                t(": B 2719 KXR", 300.0, 60.0),
                t("Warna TNKB", 0.0, 110.0),
                kecil("Color of Vehicle Registration Number", 0.0, 134.0),
                t(": PUTIH", 300.0, 110.0),
                t("Merek", 0.0, 160.0),
                kecil("Brand", 0.0, 184.0),
                t("HONDA", 310.0, 160.0),
                t("Tipe", 0.0, 210.0),
                kecil("Type", 0.0, 234.0),
                t("D1B02N26L2 A/T", 310.0, 210.0),
                t("Jenis", 0.0, 260.0),
                t("SEPEDA MOTOR", 310.0, 260.0),
                t("Model", 0.0, 310.0),
                kecil("Model", 0.0, 334.0),
                t("SOLO", 310.0, 310.0),
                t("Tahun Pembuatan", 0.0, 360.0),
                t("2019", 310.0, 360.0),
                t("Isi Silinder/Daya Listrik : 108,20 CC", 0.0, 410.0),
            ],
            vec![
                t("No", 600.0, 0.0),
                t("P-05318846", 630.0, 0.0),
                t("II. IDENTITAS KENDARAAN", 200.0, 0.0),
                t("Warna", 0.0, 60.0),
                kecil("Color", 0.0, 84.0),
                t("PUTIH", 400.0, 60.0),
                t("10. Nomor Rangka/NIK/VIN:", 0.0, 110.0),
                kecil("Vehicle Identification Number", 40.0, 134.0),
                t("MH1JM8113KK284075", 400.0, 110.0),
                t("11. Nomor Mesin", 0.0, 160.0),
                kecil("Engine Number", 40.0, 184.0),
                // Tercetak di bawah labelnya.
                t("JM81E1285163", 90.0, 204.0),
                t("12. Bahan Bakar/Sumber Energi :", 0.0, 260.0),
                t("BENSIN", 400.0, 260.0),
                t("13. Jumlah Sumbu", 0.0, 310.0),
                t("2(DUA)", 400.0, 310.0),
            ],
            vec![
                t("III. DOKUMEN PERSYARATAN REGISTRASI PERTAMA", 0.0, 0.0),
                t("5. Nama APM/Importir :", 0.0, 60.0),
                t("PT. CONTOH MOTOR", 400.0, 60.0),
                t("7. Nomor Faktur", 0.0, 110.0),
                t("FH/AB/123456/K", 400.0, 110.0),
                t("dan Tanggal", 30.0, 140.0),
                t("12 OKTOBER 2019", 400.0, 140.0),
                t("8. Jenis dan Nomor", 0.0, 190.0),
                t("Jenis Perubahan", 900.0, 60.0),
                t("Pada Tanggal", 1200.0, 60.0),
            ],
        ]
    }

    #[test]
    fn bpkb_halaman_terpisah() {
        let d = halaman_bpkb().map(|teks| urai(&teks));
        assert!(d.iter().all(|d| d.jenis == Jenis::Bpkb));
        cek(
            &d[0].field,
            &[
                ("Nomor Polisi", "B 2719 KXR"),
                ("Merk", "HONDA"),
                ("Tipe", "D1B02N26L2 A/T"),
                ("Jenis", "SEPEDA MOTOR"),
                ("Model", "SOLO"),
                ("Tahun Pembuatan", "2019"),
                ("Isi Silinder", "108,20 CC"),
                ("Warna", ""),
                ("Nomor Rangka", ""),
            ],
        );
        cek(
            &d[1].field,
            &[
                ("Warna", "PUTIH"),
                ("Nomor Rangka", "MH1JM8113KK284075"),
                ("Nomor Mesin", "JM81E1285163"),
                ("Bahan Bakar", "BENSIN"),
                ("Nomor BPKB", "P05318846"),
                ("Jenis", ""),
            ],
        );
        cek(
            &d[2].field,
            &[
                ("Nomor Faktur", "FH/AB/123456/K"),
                ("Tanggal Faktur", "12-10-2019"),
                ("Nama Pemilik", ""),
                ("Jenis", ""),
            ],
        );
        // Yang tidak ikut terfoto bukan gagal baca.
        for f in d.iter().flat_map(|d| &d.field) {
            assert!(!f.perlu_dicek(), "{}: {:?}", f.nama, f.catatan);
        }

        let gabungan = gabung_bpkb(&d.map(|d| d.field));
        let asal = |nama| gabungan.iter().find(|(_, f)| f.nama == nama).unwrap();
        for (nama, halaman, nilai) in [
            ("Nomor Polisi", 0, "B 2719 KXR"),
            ("Nomor Rangka", 1, "MH1JM8113KK284075"),
            ("Tanggal Faktur", 2, "12-10-2019"),
        ] {
            assert_eq!(asal(nama).0, halaman);
            assert_eq!(asal(nama).1.nilai, nilai);
        }
        assert_eq!(asal("Alamat").1.nilai, "");
        assert!(gabungan.iter().all(|(_, f)| !f.perlu_dicek()));
    }

    #[test]
    fn bpkb_huruf_tidak_rata_bukan_terjemahan() {
        let d = urai(&[
            t("BUKU PEMILIK KENDARAAN BERMOTOR", 0.0, 0.0),
            t("NOMOR REGISTRASI", 0.0, 40.0),
            t("D 1846 QZB", 300.0, 40.0),
            kecil("NAMA PEMILIK", 0.0, 64.0),
            kecil("AGUS HERMAWAN", 300.0, 64.0),
            t("MEREK", 0.0, 100.0),
            t("TOYOTA", 300.0, 100.0),
            t("TIPE", 0.0, 140.0),
            t("AVANZA 1.3 G M/T", 300.0, 140.0),
            t("MODEL", 0.0, 180.0),
            kecil("Model", 0.0, 204.0),
            t("MINIBUS", 300.0, 180.0),
        ]);
        cek(
            &d.field,
            &[
                ("Nama Pemilik", "AGUS HERMAWAN"),
                ("Merk", "TOYOTA"),
                ("Model", "MINIBUS"),
            ],
        );
    }
    #[test]
    fn bpkb_gagal_baca_dan_bertentangan_ditandai() {
        let [mut depan, belakang, _] = halaman_bpkb();
        depan.retain(|k| k.isi != "HONDA");
        depan.push(t("P-05318848", 900.0, 0.0));
        let halaman = [depan, belakang].map(|teks| urai(&teks).field);
        assert!(catatan(&halaman[0], "Merk").is_some());
        let gabungan: Vec<Field> = gabung_bpkb(&halaman).into_iter().map(|(_, f)| f).collect();
        let dicek: Vec<&str> = gabungan
            .iter()
            .filter(|f| f.perlu_dicek())
            .map(|f| f.nama)
            .collect();
        assert_eq!(dicek, ["Merk", "Nomor BPKB"]);
    }

    /// Kutipan yang isinya ikut diterjemahkan ke bahasa Inggris.
    #[test]
    fn akta_isi_dwibahasa() {
        let d = urai(&[
            t("Nomor Induk Kependudukan", 0.0, 0.0),
            t("3273015907120004", 300.0, 0.0),
            t("WARGA NEGARA INDONESIA", 200.0, 60.0),
            t("NATIONALITY", 200.0, 90.0),
            t("INDONESIA", 400.0, 88.0),
            t("KUTIPAN AKTA KELAHIRAN", 200.0, 120.0),
            t(
                "Berdasarkan Akta Kelahiran Nomor 3273-LT-02082012-0011",
                0.0,
                200.0,
            ),
            t("By virtue of Birth Certificate Number", 0.0, 230.0),
            t("menurut stbld", 0.0, 260.0),
            t("in accordance with state gazette", 0.0, 290.0),
            t("bahwa di", 0.0, 320.0),
            t("li BANDUNG", 100.0, 320.0),
            t("pada tanggal", 400.0, 320.0),
            t("SEMBILAN BELAS", 550.0, 320.0),
            t("that in", 0.0, 350.0),
            t("on date", 400.0, 350.0),
            t("THE NINETEENTH OF", 550.0, 350.0),
            t("JULI", 0.0, 380.0),
            t("tahun", 100.0, 380.0),
            t("DUA RIBU DUA BELAS", 200.0, 380.0),
            t("telah lahir", 700.0, 380.0),
            t("on year", 100.0, 410.0),
            t("TWO THOUSAND AND TWELVE", 200.0, 410.0),
            t("was born", 700.0, 410.0),
            t("NABILA PUTRI GUNAWAN", 300.0, 440.0),
            t("anak ke", 0.0, 480.0),
            t(
                "DUA, PEREMPUAN DARI AYAH HENDRA GUNAWAN DAN IBU DEWI SARI",
                100.0,
                480.0,
            ),
            t("child no", 0.0, 510.0),
            t(
                "SECOND, FEMALE FROM FATHER HENDRA GUNAWAN AND MOTHER DEWI SARI",
                100.0,
                510.0,
            ),
            t("Kutipan ini dikeluarkan DIKOTA BANDUNG", 300.0, 560.0),
            t("The excerpt is issued", 300.0, 590.0),
            t("pada tanggal DUA AGUSTUS", 300.0, 620.0),
            t("on date", 300.0, 650.0),
            t("THE SECOND OF AUGUST", 400.0, 650.0),
            t("DUA RIBU DUA BELAS", 300.0, 680.0),
            t("TWO THOUSAND'AND TWELVE", 300.0, 710.0),
            t("Kepala DINAS KEPENDUDUKAN DAN", 300.0, 740.0),
        ]);
        assert_eq!(d.jenis, Jenis::Akta);
        cek(
            &d.field,
            &[
                ("Nama", "NABILA PUTRI GUNAWAN"),
                ("Tempat Lahir", "BANDUNG"),
                ("Tanggal Lahir", "19-07-2012"),
                ("Anak Ke", "2"),
                ("Nama Ayah", "HENDRA GUNAWAN"),
                ("Nama Ibu", "DEWI SARI"),
                ("Nomor Akta", "3273-LT-02082012-0011"),
                ("Kewarganegaraan", "INDONESIA"),
                ("Tempat Terbit", "KOTA BANDUNG"),
                ("Tanggal Terbit", "02-08-2012"),
            ],
        );
        for f in &d.field {
            assert!(!f.perlu_dicek(), "{}: {:?}", f.nama, f.catatan);
        }
    }

    #[test]
    fn paspor_contoh_icao() {
        // Contoh resmi ICAO 9303 (negara fiktif Utopia).
        let baris2 = "L898902C36UTO7408122F1204159ZE184226B<<<<<10";
        let mrz = |b: &str| {
            urai(&[
                t("P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<", 0.0, 0.0),
                t(b, 0.0, 30.0),
            ])
        };
        let d = mrz(baris2);
        assert_eq!(d.jenis, Jenis::Paspor);
        cek(
            &d.field,
            &[
                ("Nomor Paspor", "L898902C3"),
                ("Nama", "ANNA MARIA ERIKSSON"),
                ("Kewarganegaraan", "UTO"),
                ("Tanggal Lahir", "12-08-1974"),
                ("Jenis Kelamin", "PEREMPUAN"),
                ("Berlaku Hingga", "15-04-2012"),
                (
                    "MRZ Baris 1",
                    "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<",
                ),
                ("MRZ Baris 2", baris2),
            ],
        );
        assert!(d.field.iter().all(|f| f.catatan.is_none()));

        let salah = mrz(&baris2.replace("L898902C3", "L898982C3"));
        assert_eq!(salah.field[0].catatan, Some("angka pemeriksa tidak cocok"));
    }

    #[test]
    fn mrz_dirapikan_hanya_bila_pasti() {
        let asli1 = "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<";
        // Tanpa nomor pribadi, seperti paspor Indonesia pada umumnya.
        let asli2 = "L898902C36UTO7408122F1204159<<<<<<<<<<<<<<08";
        let baca = |a: &str, b: &str, nama: Option<&str>| {
            let mut teks = vec![t(a, 0.0, 300.0), t(b, 0.0, 330.0)];
            if let Some(n) = nama {
                teks.extend([t("NAMA LENGKAP/FULL NAME", 400.0, 0.0), t(n, 400.0, 30.0)]);
            }
            let d = urai(&teks);
            let ambil = |n: &str| {
                let f = d.field.iter().find(|f| f.nama == n).unwrap();
                (f.nilai.clone(), f.catatan.is_some())
            };
            (ambil("MRZ Baris 1"), ambil("MRZ Baris 2"))
        };
        let pasti = |s: &str| (s.to_owned(), false);
        assert_eq!(baca(asli1, asli2, None), (pasti(asli1), pasti(asli2)));

        // "<" di ujung kurang atau lebih, dan O terbaca 0.
        let kurang2 = asli2.replace("<<<<", "<<<").replace("UTO", "UT0");
        let lebih2 = asli2.replace("9<<", "9<<<<");
        let kurang1 = asli1.trim_end_matches('<').to_owned() + "<<<";
        let nama = Some("ANNA MARIA ERIKSSON");
        assert_eq!(baca(&kurang1, &kurang2, nama), (pasti(asli1), pasti(asli2)));
        assert_eq!(baca(asli1, &lebih2, None).1, pasti(asli2));
        // Tanpa nama tercetak, "<" yang hilang bisa saja di antara nama.
        assert_eq!(baca(&kurang1, asli2, None).0, (asli1.to_owned(), true));
        let menyatu = asli1.replace("ANNA<MARIA", "ANNAMARIA");
        assert!(baca(&menyatu, asli2, nama).0.1);
        // Pengisi yang terbaca sebagai huruf.
        let sampah = format!("{}K<<", &asli1[..41]);
        assert_eq!(baca(&sampah, asli2, nama).0, pasti(asli1));
        // Nomor pribadi yang salah baca, dan angka pemeriksa yang hilang.
        let pribadi = "L898902C36UTO7408122F1204159ZE184226B<<<<<10";
        assert!(baca(asli1, &pribadi.replace("ZE18", "ZE13"), None).1.1);
        assert!(baca(asli1, asli2.trim_end_matches("08"), None).1.1);
        assert!(baca(asli1, &pribadi.replace("<<<<<", "<<<<"), None).1.1);
    }

    /// Halaman data paspor Indonesia (data fiktif): label dwibahasa di atas nilainya.
    #[test]
    fn paspor_halaman_data() {
        // Nomor X4820915, lahir 15-08-1990, berlaku sampai 22-03-2031.
        let angka = |s: &str| {
            let n = s.chars().zip([7, 3, 1].into_iter().cycle()).map(|(c, b)| {
                b * match c {
                    '<' => 0,
                    c => c.to_digit(36).unwrap(),
                }
            });
            n.sum::<u32>() % 10
        };
        let (a, b, c) = ("X4820915<", "900815", "310322");
        // Huruf I pada IDN terbaca sebagai angka 1.
        let (pa, pb, pc) = (angka(a), angka(b), angka(c));
        let kosong = "<".repeat(14);
        let akhir = angka(&format!("{a}{pa}{b}{pb}{c}{pc}{kosong}0"));
        let baris2 = format!("{a}{pa}1DN{b}{pb}F{c}{pc}{kosong}0{akhir}");
        let teks = [
            t("NAMA LENGKAP/FULL NAME", 400.0, 100.0),
            t("SITI RAHAYU WULANDARI", 370.0, 145.0),
            t("TCLLAHIR/DATE OF BIRTH", 400.0, 200.0),
            t("TEMPAT LAHIRI PLACE OFBIRTH", 900.0, 200.0),
            t("15 AUG 1990", 370.0, 245.0),
            t("BANDUNG", 1000.0, 245.0),
            t("TGLPENGELUARAN/ DATE OF ISSUE", 400.0, 300.0),
            t("TGL.HABIS BERLAKU/DATEOFEXPIRY", 900.0, 300.0),
            t("22 MAR 2021", 370.0, 345.0),
            t("22 MAR 2031", 1000.0, 345.0),
            t("REG.NO", 400.0, 400.0),
            t("KANTOR YANG MENGELUARKAN/", 900.0, 400.0),
            t("ISSUING OFFICE", 1100.0, 425.0),
            t("1A11AB1234ABCD", 370.0, 460.0),
            t("JAKARTA", 1000.0, 460.0),
            t("NIKIM 100012345678", 0.0, 500.0),
            t("P<IDNWULANDARI<<SITI<RAHAYU<<<<<<<<<<<<<<<<<", 0.0, 600.0),
            t(&baris2, 0.0, 640.0),
        ];
        let d = urai(&teks);
        cek(
            &d.field,
            &[
                ("Nomor Paspor", "X4820915"),
                ("Nama", "SITI RAHAYU WULANDARI"),
                ("Kewarganegaraan", "INDONESIA"),
                ("Tempat Lahir", "BANDUNG"),
                ("Tanggal Lahir", "15-08-1990"),
                ("Tanggal Terbit", "22-03-2021"),
                ("Berlaku Hingga", "22-03-2031"),
                ("Kantor Penerbit", "JAKARTA"),
                ("Nomor Registrasi", "1A11AB1234ABCD"),
                ("NIKIM", "100012345678"),
                ("MRZ Baris 2", &baris2.replace("1DN", "IDN")),
            ],
        );
        assert!(d.field.iter().all(|f| f.catatan.is_none()), "{:?}", d.field);
        assert!(paspor_sah(&teks));

        let catatan = |teks: &[Teks], nama: &str| {
            let d = urai(teks);
            d.field.iter().find(|f| f.nama == nama).unwrap().catatan
        };
        // Tempat lahir dan kantor hilang: nilai di sekitarnya tidak boleh terambil.
        let mut hilang = teks.to_vec();
        hilang.retain(|k| !matches!(k.isi.as_str(), "BANDUNG" | "JAKARTA"));
        assert_eq!(catatan(&hilang, "Tempat Lahir"), Some(TIDAK_TERBACA));
        assert_eq!(catatan(&hilang, "Kantor Penerbit"), Some(TIDAK_TERBACA));
        // Label tanggal terbit terpotong atau hilang, seperti pada screenshot kecil.
        let terbit = |label: Option<Teks>, buang: &str| {
            let mut teks = teks.to_vec();
            teks.retain(|k| !k.isi.starts_with("TGLPENGELUARAN") && k.isi != buang);
            teks.extend(label);
            let f = urai(&teks).field;
            let f = f.iter().find(|f| f.nama == "Tanggal Terbit").unwrap();
            (f.nilai.clone(), f.catatan)
        };
        let benar = ("22-03-2021".to_owned(), None);
        let potongan = t("RAN/DATEOFISSUE", 560.0, 300.0);
        assert_eq!(terbit(Some(potongan), ""), benar);
        assert_eq!(terbit(Some(t("DATE OFISSUE", 560.0, 300.0)), ""), benar);
        assert_eq!(terbit(None, ""), benar);
        let kosong = (String::new(), Some(TIDAK_TERBACA));
        assert_eq!(terbit(None, "22 MAR 2021"), kosong);
        // Nomor yang terpisah dari labelnya, yang salah baca, dan yang labelnya tidak ada.
        let nikim = |ganti: &[Teks]| {
            let mut teks = teks.to_vec();
            teks.retain(|k| !k.isi.starts_with("NIKIM"));
            teks.extend_from_slice(ganti);
            let f = urai(&teks).field;
            let f = f.iter().find(|f| f.nama == "NIKIM").unwrap().clone();
            (f.nilai, f.catatan)
        };
        let label = t("NIKIM", 0.0, 500.0);
        let pisah = [label.clone(), t("100012345678", 80.0, 500.0)];
        assert_eq!(nikim(&pisah), ("100012345678".into(), None));
        let huruf = nikim(&[t("N1KIM 1OOO12345678", 0.0, 500.0)]);
        assert_eq!(huruf, ("100012345678".into(), Some(DIKOREKSI)));
        assert!(nikim(&[t("NIKIM 10001234567", 0.0, 500.0)]).1.is_some());
        assert_eq!(nikim(&[label]), (String::new(), Some(TIDAK_TERBACA)));
        assert_eq!(nikim(&[]), (String::new(), None));
        // Nama di kode bawah berbeda dari yang tercetak, dan tanggal terbit mustahil.
        let mut beda = teks.to_vec();
        beda[1] = t("SITI RAHAYU WULANDARY", 370.0, 145.0);
        beda[8] = t("22 MAR 2041", 370.0, 345.0);
        assert!(catatan(&beda, "Nama").is_some());
        assert!(catatan(&beda, "Tanggal Terbit").is_some());
    }

    /// Dua varian resmi F-2.20: perkawinan belum tercatat, dan asal-usul tidak diketahui.
    #[test]
    fn akta_varian_resmi() {
        let akta = |akhir: &[&str]| {
            let awal = [
                "NOMOR INDUK KEPENDUDUKAN: 3273015907120004",
                "KUTIPAN AKTA KELAHIRAN",
                "Berdasarkan Akta Kelahiran Nomor 3273-LT-02082012-0011",
                "bahwa di BANDUNG pada tanggaI SEMBILAN BELAS JULI",
                "tahun DUA RIBU DUA BELAS telah lahir:",
                "NABILA PUTRI",
            ];
            let penutup = [
                "Kutipan ini dikeluarkan di BANDUNG",
                "Pada tanggal 2 AGUSTUS 2012",
            ];
            let baris = awal.iter().chain(akhir).chain(&penutup);
            let teks: Vec<Teks> = baris
                .enumerate()
                .map(|(i, b)| t(b, 0.0, i as f32 * 40.0))
                .collect();
            urai(&teks)
        };
        let d = akta(&[
            "anak ke DUA dar i HENDRA GUNAWAN dan DEWI",
            "yang perkawinannya belum tercatat sesuai dengan peraturan perundang-",
            "undangan.",
        ]);
        assert_eq!(d.jenis, Jenis::Akta);
        cek(
            &d.field,
            &[
                ("Nama", "NABILA PUTRI"),
                ("Tanggal Lahir", "19-07-2012"),
                ("Anak Ke", "2"),
                ("Jenis Kelamin", "PEREMPUAN"),
                ("Nama Ayah", "HENDRA GUNAWAN"),
                ("Nama Ibu", "DEWI"),
                ("Nomor Akta", "3273-LT-02082012-0011"),
                ("Tempat Terbit", "BANDUNG"),
                ("Tanggal Terbit", "02-08-2012"),
            ],
        );

        let d = akta(&[]);
        cek(
            &d.field,
            &[
                ("Nama", "NABILA PUTRI"),
                ("Anak Ke", ""),
                ("Nama Ayah", ""),
                ("Nama Ibu", ""),
            ],
        );
    }

    #[test]
    fn yang_tidak_selalu_ada_ditandai_bila_gagal_terbaca() {
        let catatan = |teks: &[Teks], nama: &str| {
            let d = urai(teks);
            let f = d.field.iter().find(|f| f.nama == nama).unwrap();
            assert_eq!(f.nilai, "", "{nama}");
            f.catatan
        };
        let npwp = [
            t("DIREKTORAT JENDERAL PAJAK", 0.0, 0.0),
            t("NPWP : 09.254.294.3-407.000", 0.0, 60.0),
            t("SITI RAHAYU", 0.0, 90.0),
            t("JL. CIHAMPELAS NO. 160B", 0.0, 150.0),
        ];
        let tambah = |dasar: &[Teks], lain: &[Teks]| [dasar, lain].concat();
        assert_eq!(catatan(&npwp, "NIK"), None);
        assert_eq!(catatan(&npwp, "KPP"), None);
        // Labelnya ada, nomornya kurang satu angka.
        let kurang = tambah(&npwp, &[t("NIK : 327301550890000", 0.0, 120.0)]);
        assert_eq!(catatan(&kurang, "NIK"), Some(TIDAK_TERBACA));
        // Alamat hilang, jadi yang lain mungkin ikut hilang.
        assert_eq!(catatan(&npwp[..3], "KPP"), Some(TIDAK_DITEMUKAN));
        // Label NIK salah baca, tetapi nomornya utuh.
        let salah = tambah(&npwp, &[t("N1X : 3273015508900003", 0.0, 120.0)]);
        cek(&urai(&salah).field, &[("NIK", "3273015508900003")]);

        let bpjs = [
            t("BPJS Kesehatan", 0.0, 0.0),
            t("Nomor Kartu", 0.0, 60.0),
            t(": 0001234567890", 300.0, 60.0),
            t("Nama", 0.0, 90.0),
            t(": SITI RAHAYU", 300.0, 90.0),
            t("Tanggal Lahir", 0.0, 150.0),
            t(": 15-08-1990", 300.0, 150.0),
            t("NIK", 0.0, 180.0),
            t(": 3273015508900003", 300.0, 180.0),
        ];
        assert_eq!(catatan(&bpjs, "Alamat"), None);
        assert_eq!(catatan(&bpjs, "Faskes Tingkat I"), None);
        let label = tambah(
            &bpjs,
            &[t("Alamat", 0.0, 120.0), t("Faskes Tingkat I", 0.0, 210.0)],
        );
        assert_eq!(catatan(&label, "Alamat"), Some(TIDAK_TERBACA));
        assert_eq!(catatan(&label, "Faskes Tingkat I"), Some(TIDAK_TERBACA));

        let stnk = [
            t("SURAT TANDA NOMOR KENDARAAN BERMOTOR", 0.0, 0.0),
            t("WARNA TNKB", 0.0, 60.0),
        ];
        assert_eq!(catatan(&stnk, "Warna TNKB"), Some(TIDAK_TERBACA));
        let kk = [t("KARTU KELUARGA", 0.0, 0.0), t("Kode Pos", 0.0, 60.0)];
        assert_eq!(catatan(&kk, "Kode Pos"), Some(TIDAK_TERBACA));
    }

    #[test]
    fn npwp_tanpa_label() {
        let d = urai(&[
            t("KEMENTERIAN KEUANGAN REPUBLIK INDONESIA", 0.0, 0.0),
            t("DIREKTORAT JENDERAL PAJAK", 0.0, 30.0),
            t("NPWP : 09.254.294.3-407.000", 0.0, 70.0),
            t("SITI RAHAYU", 0.0, 100.0),
            t("NIK : 3273015508900003", 0.0, 130.0),
            t("JL. CIHAMPELAS NO. 160B", 0.0, 160.0),
            t("KOTA BANDUNG JAWA BARAT", 0.0, 190.0),
            t("KPP PRATAMA BANDUNG", 0.0, 230.0),
        ]);
        assert_eq!(d.jenis, Jenis::Npwp);
        cek(
            &d.field,
            &[
                ("Nomor NPWP", "09.254.294.3-407.000"),
                ("Nama", "SITI RAHAYU"),
                ("NIK", "3273015508900003"),
                ("KPP", "KPP PRATAMA BANDUNG"),
                ("Alamat", "JL. CIHAMPELAS NO. 160B KOTA BANDUNG JAWA BARAT"),
            ],
        );
    }

    /// Seperti `t`, tetapi empat kali lebih besar: nomor di kartu NPWP baru.
    fn besar(isi: &str, x: f32, y: f32) -> Teks {
        let mut teks = t(isi, 0.0, 0.0);
        teks.sudut = teks.sudut.map(|(a, b)| (x + 4.0 * a, y + 4.0 * b));
        teks
    }

    /// Kartu terbitan baru: KPP di kanan atas, dan nomor 16 digit di bawah nama.
    fn npwp_baru(nomor: &str, nama: &[&str], nomor16: &str) -> Vec<Teks> {
        let mut teks = vec![
            t("KPP PRATAMA BANDUNG CIBEUNYING", 500.0, 0.0),
            besar(nomor, 20.0, 40.0),
        ];
        let mut y = 130.0;
        for n in nama {
            teks.push(t(n, 22.0, y));
            y += 30.0;
        }
        teks.push(t(nomor16, 22.0, y + 10.0));
        teks.push(t("JL. CIHAMPELAS NO. 160B", 120.0, y + 60.0));
        teks.push(t("CIPAGANTI, COBLONG", 120.0, y + 90.0));
        teks.push(t("KOTA BANDUNG JAWA BARAT", 120.0, y + 120.0));
        teks.push(t("Kita", 700.0, y + 125.0));
        teks.push(t("Tanggal Terdaftar 14/03/2016", 120.0, y + 150.0));
        teks
    }

    #[test]
    fn npwp_baru_perorangan() {
        let d = urai(&npwp_baru(
            "09.254.294.3-407.000",
            &["SITI RAHAYU"],
            "NPWP16: 3273 0155 0890 0003",
        ));
        assert_eq!(d.jenis, Jenis::Npwp);
        cek(
            &d.field,
            &[
                ("Nomor NPWP", "09.254.294.3-407.000"),
                ("Nama", "SITI RAHAYU"),
                (
                    "Alamat",
                    "JL. CIHAMPELAS NO. 160B CIPAGANTI, COBLONG KOTA BANDUNG JAWA BARAT",
                ),
                ("KPP", "KPP PRATAMA BANDUNG CIBEUNYING"),
                ("NPWP 16 Digit", "3273015508900003"),
                ("Tanggal Terdaftar", "14-03-2016"),
            ],
        );
        assert!(d.field.iter().all(|f| f.catatan.is_none()));
        assert_eq!(d.nilai("NIK"), None);
    }

    #[test]
    fn npwp_baru_badan() {
        let nama = ["PT. SINAR CONTOH ABADI", "SEJAHTERA"];
        let mut teks = npwp_baru("01.234.567.8-407.000", &nama, "NPWP16: 0012 3456 7840 7000");
        // Labelnya kadang tidak tercetak, dan kantornya bukan selalu KPP Pratama.
        teks.last_mut().unwrap().isi = "14/03/2016".into();
        teks[0].isi = "KPP MADYA BANDUNG".into();
        // Kedua nomor sama, jadi keyakinan rendah pun sudah terbukti.
        teks[1].keyakinan = 0.6;
        let d = urai(&teks);
        assert_eq!(d.jenis, Jenis::Npwp);
        cek(
            &d.field,
            &[
                ("Nomor NPWP", "01.234.567.8-407.000"),
                ("Nama", "PT. SINAR CONTOH ABADI SEJAHTERA"),
                ("NPWP 16 Digit", "0012345678407000"),
                ("Tanggal Terdaftar", "14-03-2016"),
            ],
        );
        assert!(d.field.iter().all(|f| f.catatan.is_none()));
        assert_eq!(d.nilai("NIK"), None);
    }

    #[test]
    fn npwp_baru_salah_digit_ditandai() {
        let badan =
            |nomor16: &str| urai(&npwp_baru("01.234.567.8-407.000", &["PT. SINAR"], nomor16)).field;
        let beda = badan("NPWP16: 0012 3456 7340 7000");
        assert!(catatan(&beda, "Nomor NPWP").is_some());
        assert!(catatan(&beda, "NPWP 16 Digit").is_some());
        // Bulan lahir 23 tidak mungkin ada di NIK.
        let janggal = badan("NPWP16: 3273 0155 2390 0003");
        assert!(catatan(&janggal, "NPWP 16 Digit").is_some());
        // Labelnya salah baca, tetapi nomornya utuh.
        let label = badan("NFWP1B: 0012 3456 7840 7000");
        cek(&label, &[("NPWP 16 Digit", "0012345678407000")]);
        // Kurang satu angka.
        let kurang = badan("NPWP16: 0012 3456 7840 700");
        cek(&kurang, &[("NPWP 16 Digit", ""), ("Nama", "PT. SINAR")]);
        assert_eq!(catatan(&kurang, "NPWP 16 Digit"), Some(TIDAK_TERBACA));
    }

    #[test]
    fn npwp_baru_nomor_terbelah() {
        let urai_terbelah = |ekor: &str| {
            let mut teks = npwp_baru("01.234.567.", &["PT. SINAR CONTOH ABADI", "SEJAHTERA"], "");
            // Kartu ini tidak punya baris NPWP16, dan tulisan "NPWP" di logonya tidak terbaca.
            teks.retain(|k| !k.isi.is_empty());
            // Kotak kedua mulai satu setengah huruf sebelum kotak pertama berakhir.
            teks.push(besar(ekor, 400.0, 40.0));
            let jalan = teks.iter().position(|k| k.isi.starts_with("JL.")).unwrap();
            let y = teks[jalan].sudut[0].1;
            teks.push(t("B RT. 003", 340.0, y));
            urai(&teks)
        };
        let d = urai_terbelah("7.8-407.000");
        assert_eq!(d.jenis, Jenis::Npwp);
        cek(
            &d.field,
            &[
                ("Nomor NPWP", "01.234.567.8-407.000"),
                ("Nama", "PT. SINAR CONTOH ABADI SEJAHTERA"),
                (
                    "Alamat",
                    "JL. CIHAMPELAS NO. 160B RT. 003 CIPAGANTI, COBLONG KOTA BANDUNG JAWA BARAT",
                ),
                ("Tanggal Terdaftar", "14-03-2016"),
            ],
        );
        assert!(d.field.iter().all(|f| f.catatan.is_none()));
        assert_eq!(d.nilai("NIK"), None);
        // Angka di batasnya terbaca lain, jadi kelebihan satu angka.
        let ragu = urai_terbelah("1.8-407.000");
        assert_eq!(catatan(&ragu.field, "Nomor NPWP"), Some("bukan 15 digit"));
    }

    #[test]
    fn sisi_belakang_npwp_tidak_diurai() {
        let d = urai(&[
            t("www.pajak.go.id", 0.0, 0.0),
            t(
                "NPWP dicantumkan dalam hal yang terkait dengan dokumen perpajakan",
                200.0,
                300.0,
            ),
            t("KEMENTERIAN KEUANGAN", 0.0, 330.0),
            t(
                "Seluruh layanan perpajakan tidak dipungut biaya.",
                200.0,
                360.0,
            ),
            t("DIREKTORAT JENDERAL PAJAK", 0.0, 390.0),
        ]);
        assert_eq!(d.jenis, Jenis::Lain);
        assert!(d.field.is_empty());
    }

    #[test]
    fn bpjs_label_faskes_pendek() {
        let faskes = |baris: &[Teks]| {
            let mut teks = vec![
                t("Kartu Indonesia Sehat", 0.0, 0.0),
                t("Nomor Kartu", 0.0, 60.0),
                t(": 0001234567890", 300.0, 60.0),
                t("Nama", 0.0, 90.0),
                t(": SITI RAHAYU", 300.0, 90.0),
                t("Tanggal Lahir", 0.0, 150.0),
                t(": 15-08-1990", 300.0, 150.0),
                t("NIK", 0.0, 180.0),
                t(": 3273015508900003", 300.0, 180.0),
            ];
            teks.extend_from_slice(baris);
            let d = urai(&teks);
            assert_eq!(d.jenis, Jenis::Bpjs);
            let f = d.field.iter().find(|f| f.nama == "Faskes Tingkat I");
            f.unwrap().clone()
        };
        let nilai = |baris: &[Teks]| faskes(baris).nilai;
        let klinik = t("Klinik Melati Sehat", 300.0, 210.0);
        for label in [
            "Faskes",
            "Faskes :",
            "Faskcs",
            "Faskes Tingkat l",
            "Faskes Tk. 1",
        ] {
            let baris = [t(label, 0.0, 210.0), klinik.clone()];
            assert_eq!(nilai(&baris), "Klinik Melati Sehat", "{label}");
        }
        for menempel in ["Faskes : Klinik Melati Sehat", "Faskes Klinik Melati Sehat"] {
            assert_eq!(nilai(&[t(menempel, 0.0, 210.0)]), "Klinik Melati Sehat");
        }
        let gigi = [
            t("Faskes", 0.0, 210.0),
            klinik.clone(),
            t("Faskes Gigi", 0.0, 240.0),
            t("Klinik Gigi Mawar", 300.0, 240.0),
        ];
        assert_eq!(nilai(&gigi), "Klinik Melati Sehat");
        // Labelnya terbaca, tetapi isinya tidak.
        let kosong = faskes(&[t("Faskes", 0.0, 210.0)]);
        assert_eq!(kosong.nilai, "");
        assert_eq!(kosong.catatan, Some(TIDAK_TERBACA));
    }
}
