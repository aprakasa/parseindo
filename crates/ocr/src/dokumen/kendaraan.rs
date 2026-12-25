//! STNK dan BPKB. Labelnya hampir sama, jadi parsernya satu.

use super::*;

const LABEL: DaftarLabel = &[
    (
        "nopol",
        &[
            "NOMOR REGISTRASI",
            "NO. REGISTRASI",
            "NOMOR POLISI",
            "NO. POLISI",
        ],
    ),
    ("nama", &["NAMA PEMILIK", "NAMA"]),
    ("alamat", &["ALAMAT"]),
    ("merk", &["MERK", "MEREK"]),
    ("tipe", &["TYPE", "TIPE"]),
    ("jenis", &["JENIS"]),
    ("model", &["MODEL"]),
    ("tahun", &["TAHUN PEMBUATAN", "THN PEMBUATAN"]),
    (
        "silinder",
        &[
            "ISI SILINDER",
            "ISI SILINDER/DAYA LISTRIK",
            "ISI SILINDER/HP",
        ],
    ),
    (
        "rangka",
        &["NOMOR RANGKA", "NOMOR RANGKA/NIK/VIN", "NO. RANGKA"],
    ),
    ("mesin", &["NOMOR MESIN", "NO. MESIN"]),
    ("warna", &["WARNA"]),
    (
        "bbm",
        &[
            "BAHAN BAKAR",
            "BAHAN BAKAR/SUMBER ENERGI",
            "BAHAN BAKAR/ENERGI",
        ],
    ),
    ("tnkb", &["WARNA TNKB"]),
    ("registrasi", &["TAHUN REGISTRASI"]),
    ("bpkb", &["NOMOR BPKB", "NO. BPKB"]),
    ("lokasi", &["KODE LOKASI"]),
    ("urut", &["NO URUT PENDAFTARAN", "NO URUT"]),
    ("berlaku", &["BERLAKU SAMPAI", "BERLAKU S/D"]),
];

/// Label yang hanya ada di dokumen kendaraan.
const CIRI: [&str; 6] = ["nopol", "merk", "tahun", "silinder", "rangka", "mesin"];

pub(super) fn kenali(kata: &[Kata]) -> Option<Jenis> {
    let memuat = |isi: &str| kata.iter().any(|k| inti(&k.isi).contains(isi));
    if memuat("BUKUPEMILIKKENDARAAN") {
        return Some(Jenis::Bpkb);
    }
    if memuat("TANDANOMORKENDARAAN") || memuat("NOMORKENDARAANBERMOTOR") {
        return Some(Jenis::Stnk);
    }
    // Halaman dalam BPKB atau foto STNK yang judulnya terpotong.
    let tabel = Tabel::bebas(kata, LABEL);
    let ada = |kunci: &str| tabel.label.iter().any(|(k, _, _)| *k == kunci);
    (CIRI.iter().filter(|c| ada(c)).count() >= 4).then(|| {
        if ada("berlaku") || ada("tnkb") {
            Jenis::Stnk
        } else {
            Jenis::Bpkb
        }
    })
}

pub(super) fn urai(kata: &[Kata], jenis: Jenis) -> Vec<Field> {
    static BPKB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]{1,2}\d{7,8}$").unwrap());

    let tabel = Tabel::bebas(kata, LABEL);
    let biasa = |nama, kunci| field(nama, tabel.ambil(kunci));

    let mut bpkb = biasa("Nomor BPKB", "bpkb");
    if bpkb.nilai.is_empty() {
        // Di BPKB nomornya tercetak sendiri tanpa label.
        let sendiri = kata.iter().find(|k| BPKB.is_match(&rapat(&k.isi)));
        bpkb = field("Nomor BPKB", sendiri.map(nilai_dari));
    }
    bpkb.nilai = rapat(&bpkb.nilai);
    if !bpkb.nilai.is_empty() && !BPKB.is_match(&bpkb.nilai) {
        bpkb.catatan = Some("format nomor BPKB tidak wajar");
    }

    let mut hasil = vec![
        nomor_polisi(tabel.ambil("nopol")),
        biasa("Nama Pemilik", "nama"),
        field("Alamat", tabel.ambil_berbaris("alamat", "merk")),
        biasa("Merk", "merk"),
        biasa("Tipe", "tipe"),
        biasa("Jenis", "jenis"),
        biasa("Model", "model"),
        tahun(tabel.ambil("tahun")),
        biasa("Isi Silinder", "silinder"),
        nomor_rangka(tabel.ambil("rangka"), kata),
        nomor_mesin(tabel.ambil("mesin")),
        biasa("Warna", "warna"),
        biasa("Bahan Bakar", "bbm"),
        bpkb,
    ];
    if jenis == Jenis::Stnk {
        hasil.push(biasa("Warna TNKB", "tnkb"));
        hasil.push(field_tanggal("Berlaku Sampai", tabel.ambil("berlaku")));
        let boleh = [("Warna TNKB", tabel.ada("tnkb"))];
        let curiga = ada_yang_hilang(&hasil, &boleh);
        tandai_kosong(&mut hasil, &boleh, curiga);
    }
    hasil
}

/// Tanpa spasi dan tanda baca, huruf besar.
fn rapat(teks: &str) -> String {
    inti(teks)
}

/// "D1846QZB" menjadi "D 1846 QZB".
fn nomor_polisi(nilai: Option<Nilai>) -> Field {
    static POLA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^([A-Z]{1,2})(\d{1,4})([A-Z]{0,3})$").unwrap());
    let mut f = field("Nomor Polisi", nilai);
    if !f.nilai.is_empty() {
        match POLA.captures(&rapat(&f.nilai)) {
            Some(c) => {
                f.nilai = format!("{} {} {}", &c[1], &c[2], &c[3])
                    .trim_end()
                    .to_owned()
            }
            None => f.catatan = Some("format nomor polisi tidak wajar"),
        }
    }
    f
}

fn tahun(nilai: Option<Nilai>) -> Field {
    let mut f = field("Tahun Pembuatan", nilai);
    if !f.nilai.is_empty() {
        match cari_nomor(&f.nilai, 4..=4).filter(|(n, _)| ("1900".."2100").contains(&n.as_str())) {
            Some((n, dikoreksi)) => {
                f.nilai = n;
                if dikoreksi {
                    f.catatan = Some(DIKOREKSI);
                }
            }
            None => f.catatan = Some("tahun tidak wajar"),
        }
    }
    f
}

/// Nomor rangka 17 karakter (VIN) tidak pernah memakai huruf I, O, dan Q.
fn nomor_rangka(nilai: Option<Nilai>, kata: &[Kata]) -> Field {
    let tampak_vin = |isi: &str| {
        let isi = rapat(isi);
        isi.len() == 17
            && isi.chars().filter(char::is_ascii_digit).count() >= 5
            && isi.chars().filter(char::is_ascii_alphabetic).count() >= 3
    };
    let nilai = nilai.or_else(|| kata.iter().find(|k| tampak_vin(&k.isi)).map(nilai_dari));
    let mut f = field("Nomor Rangka", nilai);
    f.nilai = rapat(&f.nilai);
    if f.nilai.is_empty() {
        return f;
    }
    if f.nilai.len() != 17 {
        // Kendaraan lama memang bisa lebih pendek, jadi hanya diminta periksa.
        f.catatan = Some("bukan 17 karakter");
    } else if f.nilai.contains(['I', 'O', 'Q']) {
        f.nilai = f.nilai.replace('I', "1").replace(['O', 'Q'], "0");
        f.catatan = Some(DIKOREKSI);
    }
    f
}

fn nomor_mesin(nilai: Option<Nilai>) -> Field {
    let mut f = field("Nomor Mesin", nilai);
    f.nilai = f.nilai.split_whitespace().collect();
    f
}
