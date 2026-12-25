//! NPWP, kartu BPJS Kesehatan/KIS, dan paspor.

use super::*;

// ---------------------------------------------------------------- NPWP

pub(super) fn kenali_npwp(kata: &[Kata]) -> bool {
    let memuat = |isi: &str| kata.iter().any(|k| inti(&k.isi).contains(isi));
    // Kata "NPWP" saja juga ada di faktur dan surat lain.
    memuat("NPWP") && (memuat("JENDERALPAJAK") || memuat("KPPPRATAMA"))
}

pub(super) fn urai_npwp(kata: &[Kata]) -> Vec<Field> {
    static AWALAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^NPWP\s*:?\s*").unwrap());
    const LABEL: DaftarLabel = &[
        ("nama", &["Nama"]),
        ("nik", &["NIK"]),
        ("alamat", &["Alamat"]),
    ];
    let tabel = Tabel::bebas(kata, LABEL);

    let tanpa_awalan = |k: &Kata| Nilai {
        isi: AWALAN.replace(&k.isi, "").into_owned(),
        yakin: k.yakin,
    };
    // Nomor NPWP memakai titik; NIK di kartu yang sama tidak.
    let jangkar = kata.iter().find(|k| {
        let isi = tanpa_awalan(k).isi;
        cari_nomor(&isi, 15..=16).is_some() && (isi.contains('.') || isi.len() < k.isi.len())
    });
    let mut nomor = field_nomor("Nomor NPWP", jangkar.map(tanpa_awalan), 15..=16);
    if nomor.nilai.len() == 15 {
        let n = &nomor.nilai;
        nomor.nilai = format!(
            "{}.{}.{}.{}-{}.{}",
            &n[..2],
            &n[2..5],
            &n[5..8],
            &n[8..9],
            &n[9..12],
            &n[12..]
        );
    }

    let kpp = kata
        .iter()
        .find(|k| inti(&k.isi).starts_with("KPP") || berawalan(&k.isi, "KPPPRATAMA"));
    // Tanpa label yang terbaca pun, nomor 16 digit selain nomor NPWP adalah NIK.
    let lain = kata
        .iter()
        .filter(|k| jangkar.is_none_or(|j| !std::ptr::eq(*k, j)))
        .map(nilai_dari);
    let nik = tabel.ambil("nik").into_iter().chain(lain);
    let baris_nik = kata.iter().find(|k| berawalan(&k.isi, "NIK"));
    // Nama dan alamat tercetak tanpa label, berurutan di bawah nomor.
    let polos: Vec<&Kata> = kata
        .iter()
        .filter(|k| jangkar.is_some_and(|j| k.v() > j.v() + 0.5 * j.tinggi))
        .filter(|k| kpp.is_none_or(|p| k.v() < p.v() - 0.5 * p.tinggi))
        .filter(|k| jangkar.is_some_and(|j| (k.kiri - j.kiri).abs() < 4.0 * j.tinggi))
        .filter(|k| !berawalan(&k.isi, "NIK") && cari_nomor(&k.isi, 15..=16).is_none())
        .collect();
    let nama = tabel
        .ambil("nama")
        .or_else(|| polos.first().map(|k| nilai_dari(k)));
    let alamat = tabel.ambil("alamat").or_else(|| {
        let batas = baris_nik.map_or(f32::NEG_INFINITY, Kata::v);
        gabung(
            polos
                .iter()
                .skip(1)
                .filter(|k| k.v() > batas)
                .map(|k| nilai_dari(k)),
        )
    });
    let mut hasil = vec![
        nomor,
        field("Nama", nama),
        field_nomor("NIK", nik, 16..=16),
        field("Alamat", alamat),
        field("KPP", kpp.map(nilai_dari)),
    ];
    let boleh = [("NIK", baris_nik.is_some()), ("KPP", false)];
    let curiga = ada_yang_hilang(&hasil, &boleh);
    tandai_kosong(&mut hasil, &boleh, curiga);
    hasil
}

// ---------------------------------------------------------------- BPJS

pub(super) fn kenali_bpjs(kata: &[Kata]) -> bool {
    kata.iter().any(|k| {
        let isi = inti(&k.isi);
        isi.contains("BPJSKESEHATAN") || isi.contains("KARTUINDONESIASEHAT")
    })
}

pub(super) fn urai_bpjs(kata: &[Kata]) -> Vec<Field> {
    const LABEL: DaftarLabel = &[
        ("nomor", &["Nomor Kartu", "No. Kartu"]),
        ("nama", &["Nama"]),
        ("alamat", &["Alamat"]),
        ("lahir", &["Tanggal Lahir", "Tgl. Lahir"]),
        ("nik", &["NIK"]),
        (
            "faskes",
            &["Faskes Tingkat I", "Faskes Tingkat 1", "Faskes Tk. I"],
        ),
    ];
    let tabel = Tabel::bebas(kata, LABEL);
    let semua = || kata.iter().map(nilai_dari);
    let mut nik = field_nomor(
        "NIK",
        tabel.ambil("nik").into_iter().chain(semua()),
        16..=16,
    );
    let mut lahir = field_tanggal("Tanggal Lahir", tabel.ambil("lahir"));
    let mut tanpa_kelamin = field("", None);
    cek_silang(&mut nik, &mut lahir, &mut tanpa_kelamin);
    let mut hasil = vec![
        field_nomor(
            "Nomor Kartu",
            tabel.ambil("nomor").into_iter().chain(semua()),
            13..=13,
        ),
        field("Nama", tabel.ambil("nama")),
        nik,
        lahir,
        field("Alamat", tabel.ambil_berbaris("alamat", "lahir")),
        field("Faskes Tingkat I", tabel.ambil("faskes")),
    ];
    let boleh = [
        ("Alamat", tabel.ada("alamat")),
        ("Faskes Tingkat I", tabel.ada("faskes")),
    ];
    let curiga = ada_yang_hilang(&hasil, &boleh);
    tandai_kosong(&mut hasil, &boleh, curiga);
    hasil
}

// ---------------------------------------------------------------- Paspor

/// Dua baris kode di bawah halaman data paspor (MRZ, ICAO 9303). Tiap nomor punya
/// angka pemeriksa, jadi salah baca bisa dipastikan.
struct Mrz {
    nama: Option<String>,
    baris2: Vec<char>,
    yakin: f32,
}

const PEMERIKSA: &str = "angka pemeriksa tidak cocok";

fn angka_periksa(isi: &[char]) -> u32 {
    isi.iter()
        .zip([7, 3, 1].into_iter().cycle())
        .map(|(c, bobot)| {
            bobot
                * match c {
                    '0'..='9' => *c as u32 - '0' as u32,
                    'A'..='Z' => *c as u32 - 'A' as u32 + 10,
                    _ => 0,
                }
        })
        .sum::<u32>()
        % 10
}

fn cocok(isi: &[char], periksa: char) -> bool {
    periksa.to_digit(10) == Some(angka_periksa(isi))
}

/// Nomor paspor, tanggal lahir, dan masa berlaku cocok dengan angka pemeriksanya.
fn lolos(c: &[char]) -> [bool; 3] {
    [
        cocok(&c[..9], c[9]),
        cocok(&c[13..19], c[19]),
        cocok(&c[21..27], c[27]),
    ]
}

/// Semua angka pemeriksa cocok, jadi isi utamanya pasti walau tulisan lain sulit dibaca.
pub(super) fn paspor_sah(kata: &[Kata]) -> bool {
    cari_mrz(kata).is_some_and(|m| lolos(&m.baris2) == [true; 3])
}

fn cari_mrz(kata: &[Kata]) -> Option<Mrz> {
    let baris: Vec<(String, f32)> = baris(kata.to_vec())
        .into_iter()
        .map(|b| {
            let isi: String = b
                .iter()
                .flat_map(|k| k.isi.chars())
                .filter(|c| !c.is_whitespace())
                .collect();
            let yakin = b.iter().map(|k| k.yakin).fold(1.0, f32::min);
            (
                isi.to_uppercase()
                    .replace('«', "<<")
                    .replace(['‹', '〈'], "<"),
                yakin,
            )
        })
        .collect();
    baris.iter().enumerate().find_map(|(i, (isi, yakin))| {
        let mut c: Vec<char> = isi.chars().collect();
        if c.len() < 28 {
            return None;
        }
        // Posisi yang pasti berisi angka.
        for p in [9, 13, 14, 15, 16, 17, 18, 19, 21, 22, 23, 24, 25, 26, 27] {
            c[p] = angka_dari(c[p])?;
        }
        // Kode negara selalu huruf ("1DN" adalah IDN).
        for h in &mut c[10..13] {
            *h = match *h {
                '1' => 'I',
                '0' => 'O',
                '2' => 'Z',
                '5' => 'S',
                '6' => 'G',
                '8' => 'B',
                h => h,
            };
        }
        if lolos(&c).iter().filter(|l| **l).count() < 2 {
            return None;
        }
        let nama = baris[..i]
            .iter()
            .rev()
            .find(|(n, _)| n.starts_with('P') && n.contains("<<") && n.chars().count() > 10)
            .map(|(n, _)| nama_mrz(&n.chars().skip(5).collect::<String>()));
        Some(Mrz {
            nama,
            baris2: c,
            yakin: *yakin,
        })
    })
}

/// "RAHAYU<<SITI<WULAN<<<" menjadi "SITI WULAN RAHAYU".
fn nama_mrz(isi: &str) -> String {
    let (belakang, depan) = isi.split_once("<<").unwrap_or((isi, ""));
    let rapikan = |s: &str| {
        s.split('<')
            .filter(|b| !b.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    // Pengisi "<" di ujung kadang terbaca sebagai huruf; buang apa pun setelah "<<".
    let depan = depan.split("<<").next().unwrap_or("");
    format!("{} {}", rapikan(depan), rapikan(belakang))
        .trim()
        .to_owned()
}

pub(super) fn kenali_paspor(kata: &[Kata]) -> bool {
    cari_mrz(kata).is_some()
}

/// Awal tulisan label di halaman data paspor, tanpa spasi dan tanda baca.
const LABEL_PASPOR: &[&str] = &[
    "JENISTYPE",
    "KODENEGARA",
    "NOPASPOR",
    "NAMALENGKAP",
    "KELAMIN",
    "KEWARGANEGARAAN",
    "TANGGALLAHIR",
    "TGLLAHIR",
    "TEMPATLAHIR",
    "PLACEOFBIRTH",
    "TANGGALPENGELUARAN",
    "TGLPENGELUARAN",
    "DATEOFISSUE",
    "TANGGALHABISBERLAKU",
    "TGLHABISBERLAKU",
    "NOREG",
    "REGNO",
    "KANTORYANGMENGELUARKAN",
    ISSUING_OFFICE,
];
const ISSUING_OFFICE: &str = "ISSUINGOFFICE";

/// Nilai yang tercetak di bawah labelnya, dan apakah labelnya terbaca.
fn di_bawah(kata: &[Kata], label: &[&str]) -> (bool, Option<Nilai>) {
    let berlabel = |k: &Kata, daftar: &[&str]| daftar.iter().any(|l| berawalan(&k.isi, l));
    let Some(lab) = kata.iter().find(|k| berlabel(k, label)) else {
        return (false, None);
    };
    let nilai = kata
        .iter()
        .filter(|k| {
            let turun = (k.v() - lab.v()) / lab.tinggi;
            (0.5..5.0).contains(&turun)
                && k.kiri > lab.kiri - 3.0 * lab.tinggi
                && k.kiri < lab.kanan
                // Baris kedua dari label kantor.
                && !berlabel(k, &[ISSUING_OFFICE])
        })
        .min_by(|a, b| a.v().total_cmp(&b.v()))
        // Yang terdekat ternyata label berikutnya: nilainya tidak terbaca.
        .filter(|k| !berlabel(k, LABEL_PASPOR));
    (true, nilai.map(nilai_dari))
}

/// "05 MEI 2010" atau "05 MAY 2010" menjadi "05-05-2010".
fn tanggal_bulan(teks: &str) -> Option<String> {
    static POLA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([0-9OIL]{1,2})([A-Z]{3})[A-Z]*?([12][0-9OIL]{3})$").unwrap()
    });
    let isi = inti(teks);
    let c = POLA.captures(&isi)?;
    let angka = |i: usize| -> Option<u32> {
        let rapi: Option<String> = c[i]
            .chars()
            .map(|h| if h == 'L' { Some('1') } else { angka_dari(h) })
            .collect();
        rapi?.parse().ok()
    };
    let bulan = match &c[2] {
        "JAN" => 1,
        "FEB" => 2,
        "MAR" => 3,
        "APR" => 4,
        "MEI" | "MAY" => 5,
        "JUN" => 6,
        "JUL" => 7,
        "AGU" | "AGT" | "AGS" | "AUG" => 8,
        "SEP" => 9,
        "OKT" | "OCT" => 10,
        "NOV" | "NOP" => 11,
        "DES" | "DEC" => 12,
        _ => return None,
    };
    let (hari, tahun) = (angka(1)?, angka(3)?);
    (1..=31)
        .contains(&hari)
        .then(|| format!("{hari:02}-{bulan:02}-{tahun}"))
}

/// Tanggal penerbitan tidak ada di kode bawah, jadi dicocokkan dengan masa berlakunya.
fn tanggal_terbit(nilai: Option<Nilai>, berlaku: &str) -> Field {
    let mut f = field("Tanggal Terbit", nilai);
    if f.nilai.is_empty() {
        return f;
    }
    match tanggal_bulan(&f.nilai).or_else(|| cari_tanggal(&f.nilai).map(|t| t.isi)) {
        Some(t) => {
            let urut = |t: &str| t.split('-').rev().collect::<String>();
            if urut(&t) >= urut(berlaku) {
                f.catatan = Some("tidak cocok dengan masa berlaku");
            }
            f.nilai = t;
        }
        None => f.catatan = Some("format tanggal tidak wajar"),
    }
    f
}

pub(super) fn urai_paspor(kata: &[Kata]) -> Vec<Field> {
    let Some(m) = cari_mrz(kata) else {
        return vec![];
    };
    let c = &m.baris2;
    let ambil = |r: std::ops::Range<usize>| c[r].iter().collect::<String>().replace('<', "");
    let nilai = |isi: String| {
        Some(Nilai {
            isi,
            yakin: m.yakin,
        })
    };
    let periksa = |mut f: Field, sah: bool| {
        // Angka pemeriksa lebih pasti daripada skor OCR.
        f.catatan = (!sah).then_some(PEMERIKSA);
        f
    };
    let tanggal = |r: std::ops::Range<usize>, lahir: bool| {
        let t = ambil(r);
        let tahun: u32 = t[..2].parse().unwrap_or(0);
        // Tahun lahir dua digit yang belum terjadi berarti abad lalu.
        let abad = if lahir && tahun > tahun_ini() % 100 {
            19
        } else {
            20
        };
        format!("{}-{}-{abad}{}", &t[4..6], &t[2..4], &t[..2])
    };
    let kelamin = match c[20] {
        'M' => "LAKI-LAKI",
        'F' => "PEREMPUAN",
        _ => "",
    };
    let [nomor_sah, lahir_sah, berlaku_sah] = lolos(c);

    // Nama di kode bawah tidak punya angka pemeriksa, jadi dibandingkan dengan yang
    // tercetak di atasnya.
    let mut nama = field("Nama", m.nama.as_ref().and_then(|n| nilai(n.clone())));
    if let (_, Some(tercetak)) = di_bawah(kata, &["NAMALENGKAP"])
        && !nama.nilai.is_empty()
        && inti(&tercetak.isi) != inti(&nama.nilai)
    {
        nama.catatan = Some("tidak sama dengan nama yang tercetak");
    }
    let warga = match ambil(10..13).as_str() {
        "IDN" => "INDONESIA".to_owned(),
        lain => lain.to_owned(),
    };
    let berlaku = tanggal(21..27, false);
    let (label_tempat, tempat) = di_bawah(kata, &["TEMPATLAHIR", "PLACEOFBIRTH"]);
    let (label_terbit, terbit) = di_bawah(
        kata,
        &["TGLPENGELUARAN", "TANGGALPENGELUARAN", "DATEOFISSUE"],
    );
    let (label_kantor, kantor) = di_bawah(kata, &["KANTORYANGMENGELUARKAN", ISSUING_OFFICE]);

    let mut hasil = vec![
        periksa(field("Nomor Paspor", nilai(ambil(0..9))), nomor_sah),
        nama,
        field("Kewarganegaraan", nilai(warga)),
        field("Tempat Lahir", tempat),
        periksa(
            field("Tanggal Lahir", nilai(tanggal(13..19, true))),
            lahir_sah,
        ),
        field("Jenis Kelamin", nilai(kelamin.to_owned())),
        tanggal_terbit(terbit, &berlaku),
        periksa(field("Berlaku Hingga", nilai(berlaku)), berlaku_sah),
        field("Kantor Penerbit", kantor),
    ];
    let boleh = [
        ("Tempat Lahir", label_tempat),
        ("Tanggal Terbit", label_terbit),
        ("Kantor Penerbit", label_kantor),
    ];
    let curiga = ada_yang_hilang(&hasil, &boleh);
    tandai_kosong(&mut hasil, &boleh, curiga);
    hasil
}

fn tahun_ini() -> u32 {
    let detik = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    1970 + (detik / 31_556_952) as u32
}
