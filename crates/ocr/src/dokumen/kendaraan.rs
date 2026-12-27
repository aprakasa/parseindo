//! STNK dan BPKB. Labelnya hampir sama, jadi parsernya satu.
//!
//! Data BPKB tersebar di beberapa halaman, dan tiap halaman difoto sendiri. Isian yang
//! tidak ada di halaman itu bukan gagal baca; `gabung_bpkb` menyatukan semuanya.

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
    ("merk_tipe", &["MERK/TYPE", "MERK/TIPE", "MEREK/TIPE"]),
    ("jenis", &["JENIS"]),
    ("model", &["MODEL"]),
    ("jenis_model", &["JENIS/MODEL"]),
    (
        "tahun",
        &[
            "TAHUN PEMBUATAN",
            "THN PEMBUATAN",
            "TAHUN PEMBUATAN/PERAKITAN",
        ],
    ),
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
    ("warna", &["WARNA", "WARNA KB"]),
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
    ("faktur", &["NOMOR FAKTUR", "NO. FAKTUR"]),
    ("tgl_faktur", &["TANGGAL FAKTUR", "DAN TANGGAL"]),
    // Tidak diambil isinya. Tanpa ini, kata depannya dikira label di atas ("Jenis
    // Perubahan" menjadi JENIS berisi "Perubahan"), atau isinya dikira sambungan nilai.
    ("", &["NO REGISTRASI LAMA"]),
    ("", &["NIK/NO. HP"]),
    ("", &["NO. KOHIR"]),
    ("", &["KEPEMILIKAN KE"]),
    ("", &["KODE NJKB"]),
    ("", &["NAMA APM/IMPORTIR", "NAMA APM"]),
    ("", &["JENIS PERUBAHAN"]),
    ("", &["JENIS DAN NOMOR"]),
    ("", &["PADA TANGGAL"]),
];

/// Label yang hanya ada di dokumen kendaraan.
const CIRI: [&str; 8] = [
    "nopol",
    "merk",
    "merk_tipe",
    "jenis_model",
    "tahun",
    "silinder",
    "rangka",
    "mesin",
];

/// Judul di halaman dalam BPKB, yang tidak ada di STNK.
const JUDUL_BPKB: [&str; 5] = [
    "BUKUPEMILIKKENDARAAN",
    "IDENTITASKENDARAAN",
    "IDENTITASPEMILIK",
    "PERSYARATANREGISTRASI",
    "PERUBAHANIDENTITAS",
];

/// Isian yang tercetak berdekatan di BPKB: (label, isian). Bila sebagian besar labelnya
/// tidak ada, bagian itu memang tidak ikut terfoto.
const BAGIAN_BPKB: [&[(&str, &str)]; 4] = [
    &[
        ("nopol", "Nomor Polisi"),
        ("merk", "Merk"),
        ("tipe", "Tipe"),
        ("jenis", "Jenis"),
        ("model", "Model"),
        ("tahun", "Tahun Pembuatan"),
        ("silinder", "Isi Silinder"),
    ],
    &[
        ("rangka", "Nomor Rangka"),
        ("mesin", "Nomor Mesin"),
        ("warna", "Warna"),
        ("bbm", "Bahan Bakar"),
    ],
    &[("nama", "Nama Pemilik"), ("alamat", "Alamat")],
    &[("faktur", "Nomor Faktur"), ("tgl_faktur", "Tanggal Faktur")],
];

fn judul_bpkb(kata: &[Kata]) -> bool {
    kata.iter().any(|k| {
        // "II. IDENTITAS KENDARAAN"
        static ROMAWI: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[IVX1l|]{1,4}\s*[.,]\s*").unwrap());
        let isi = inti(&ROMAWI.replace(&k.isi, ""));
        JUDUL_BPKB
            .iter()
            .any(|j| isi.contains(j) || normalized_levenshtein(&isi, j) >= 0.85)
    })
}

pub(super) fn kenali(kata: &[Kata]) -> Option<Jenis> {
    let memuat = |isi: &str| kata.iter().any(|k| inti(&k.isi).contains(isi));
    if memuat("BUKUPEMILIKKENDARAAN") {
        return Some(Jenis::Bpkb);
    }
    if memuat("TANDANOMORKENDARAAN") || memuat("NOMORKENDARAANBERMOTOR") {
        return Some(Jenis::Stnk);
    }
    if judul_bpkb(kata) {
        return Some(Jenis::Bpkb);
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

/// BPKB menerjemahkan tiap label dengan huruf lebih kecil tepat di bawahnya. "Type" dan
/// "Model" di sana sama persis dengan label aslinya.
fn tanpa_terjemahan(kata: &[Kata]) -> Vec<Kata> {
    let kunci = |k: &Kata| {
        LABEL
            .iter()
            .find(|(_, v)| v.iter().any(|v| cocok_label(&k.isi, v).is_some()))
            .map(|(kunci, _)| *kunci)
    };
    let label: Vec<(&Kata, &str)> = kata.iter().filter_map(|k| Some((k, kunci(k)?))).collect();
    let terjemahan = |k: &Kata| {
        // Foto kecil membuat tinggi huruf tidak rata, jadi label dan nilai asli bisa ikut
        // terlihat lebih kecil. Terjemahan selalu di bawah label, dan kalau mirip label,
        // aslinya juga ada.
        let satu_satunya = kunci(k).is_some_and(|sama| {
            sama.is_empty() || !label.iter().any(|(l, n)| *n == sama && l.tinggi > k.tinggi)
        });
        !satu_satunya
            && !k.isi.contains(|c: char| c.is_ascii_digit() || c == ':')
            && label.iter().any(|(a, _)| {
                let turun = k.v_kiri - a.v_kiri;
                k.tinggi < 0.85 * a.tinggi
                    && (0.4..1.8).contains(&(turun / a.tinggi))
                    && (k.kiri - a.kiri).abs() < 2.0 * a.tinggi
            })
    };
    kata.iter().filter(|k| !terjemahan(k)).cloned().collect()
}

pub(super) fn urai(kata: &[Kata], jenis: Jenis) -> Vec<Field> {
    static BPKB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]{1,2}\d{7,8}$").unwrap());

    let disaring;
    let kata = if jenis == Jenis::Bpkb {
        disaring = tanpa_terjemahan(kata);
        &disaring[..]
    } else {
        kata
    };
    let tabel = Tabel::bebas(kata, LABEL);
    // Nilai yang panjang kadang terbaca sebagai beberapa potongan sebaris.
    let ambil = |kunci| tabel.ambil_sebaris(kunci);
    let biasa = |nama, kunci| field(nama, ambil(kunci));

    let mut bpkb = biasa("Nomor BPKB", "bpkb");
    if bpkb.nilai.is_empty() {
        // Di BPKB nomornya tercetak sendiri, kadang menempel pada kata "No".
        let sendiri = kata.iter().find_map(|k| {
            let isi = rapat(&k.isi);
            let isi = isi.strip_prefix("NO").unwrap_or(&isi);
            BPKB.is_match(isi).then(|| Nilai {
                isi: isi.to_owned(),
                yakin: k.yakin,
            })
        });
        bpkb = field("Nomor BPKB", sendiri);
    }
    bpkb.nilai = rapat(&bpkb.nilai);
    if !bpkb.nilai.is_empty() && !BPKB.is_match(&bpkb.nilai) {
        bpkb.catatan = Some("format nomor BPKB tidak wajar");
    }

    let (merk, tipe) = match ambil("merk_tipe") {
        Some(n) => belah(n),
        None if jenis == Jenis::Bpkb => (ambil("merk"), tabel.ambil_berbaris("tipe", "jenis")),
        None => (ambil("merk"), ambil("tipe")),
    };
    let jenis_model = ambil("jenis_model");
    // STNK terbitan baru sering hanya mencetak salah satunya.
    let satu_saja = jenis_model.as_ref().is_some_and(|n| !n.isi.contains('/'));
    let (jenis_kb, model) = match jenis_model {
        Some(n) if !satu_saja => belah(n),
        Some(n) if jenis_kendaraan(&n.isi) => (Some(n), None),
        Some(n) => (None, Some(n)),
        None => (ambil("jenis"), ambil("model")),
    };
    let label_alamat = if tabel.ada("merk_tipe") {
        "merk_tipe"
    } else {
        "merk"
    };

    let mut hasil = vec![
        nomor_polisi(ambil("nopol")),
        biasa("Nama Pemilik", "nama"),
        field("Alamat", tabel.ambil_berbaris_utuh("alamat", label_alamat)),
        field("Merk", merk),
        tipe_kendaraan(tipe),
        field("Jenis", jenis_kb),
        field("Model", model),
        tahun(ambil("tahun")),
        isi_silinder(ambil("silinder")),
        nomor_rangka(tabel.ambil("rangka"), kata),
        nomor_mesin(tabel.ambil("mesin").or_else(|| di_bawah(&tabel, "mesin"))),
        biasa("Warna", "warna"),
        biasa("Bahan Bakar", "bbm"),
        bpkb,
    ];
    if satu_saja {
        for f in hasil.iter_mut().filter(|f| f.nilai.is_empty()) {
            if matches!(f.nama, "Jenis" | "Model") {
                f.catatan = None;
            }
        }
    }
    if jenis == Jenis::Stnk {
        hasil.push(biasa("Warna TNKB", "tnkb"));
        hasil.push(field_tanggal_bulan("Berlaku Sampai", ambil("berlaku")));
        let boleh = [("Warna TNKB", tabel.ada("tnkb"))];
        let curiga = ada_yang_hilang(&hasil, &boleh);
        tandai_kosong(&mut hasil, &boleh, curiga);
    } else {
        hasil.push(biasa("Nomor Faktur", "faktur"));
        hasil.push(field_tanggal_bulan("Tanggal Faktur", ambil("tgl_faktur")));
        for bagian in BAGIAN_BPKB {
            let ada = bagian.iter().filter(|(k, _)| tabel.ada(k)).count();
            if ada * 2 >= bagian.len() {
                continue;
            }
            // Label yang kebetulan mirip di halaman lain tidak boleh ikut terisi.
            for f in &mut hasil {
                if bagian.iter().any(|(_, n)| *n == f.nama) {
                    (f.nilai, f.catatan) = (String::new(), Some(TIDAK_DI_FOTO));
                }
            }
        }
        if let Some(f) = hasil.iter_mut().find(|f| f.nama == "Nomor BPKB")
            && f.nilai.is_empty()
        {
            f.catatan = Some(TIDAK_DI_FOTO);
        }
    }
    hasil
}

/// Untuk tiap isian: halaman mana yang dipakai, dan isinya.
pub(super) fn gabung(halaman: &[Vec<Field>]) -> Vec<(usize, Field)> {
    let Some(pertama) = halaman.first() else {
        return vec![];
    };
    pertama
        .iter()
        .map(|awal| {
            let calon: Vec<(usize, &Field)> = halaman
                .iter()
                .enumerate()
                .filter_map(|(i, h)| Some((i, h.iter().find(|f| f.nama == awal.nama)?)))
                .collect();
            let terisi = || calon.iter().filter(|(_, f)| !f.nilai.is_empty());
            let Some((i, pilihan)) = terisi()
                .find(|(_, f)| !f.perlu_dicek())
                .or_else(|| terisi().next())
            else {
                // Labelnya ada di salah satu halaman tetapi isinya gagal dibaca.
                let kosong = calon.iter().find(|(_, f)| f.perlu_dicek());
                return kosong.map_or((0, awal.clone()), |(i, f)| (*i, (*f).clone()));
            };
            let mut hasil = (*pilihan).clone();
            if terisi().any(|(_, f)| inti(&f.nilai) != inti(&hasil.nilai)) {
                hasil.catatan = Some("isinya berbeda di halaman lain");
            }
            (*i, hasil)
        })
        .collect()
}

/// "TOYOTA/AVANZA 1.3 G M/T" dibelah di garis miring pertama.
fn belah(n: Nilai) -> (Option<Nilai>, Option<Nilai>) {
    let bagian = |isi: &str| {
        let isi = bersih(isi).to_owned();
        (!isi.is_empty()).then_some(Nilai {
            isi,
            yakin: n.yakin,
        })
    };
    match n.isi.split_once('/') {
        Some((a, b)) => (bagian(a), bagian(b)),
        None => (bagian(&n.isi), None),
    }
}

/// Akhiran transmisi "M/T" dan "A/T" sering terbaca "MIT", "MST", dan "AIT".
fn tipe_kendaraan(nilai: Option<Nilai>) -> Field {
    static TRANSMISI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(^|\s)([MA])\s?[I1l|S]\s?T$").unwrap());
    let mut f = field("Tipe", nilai);
    if TRANSMISI.is_match(&f.nilai) {
        f.nilai = TRANSMISI.replace(&f.nilai, "$1$2/T").into_owned();
        f.catatan = f
            .catatan
            .or(Some("ada huruf yang dikoreksi menjadi garis miring"));
    }
    f
}

/// Jenis kendaraan menurut Perkap 7/2021; selain itu berarti modelnya.
fn jenis_kendaraan(isi: &str) -> bool {
    const JENIS: [&str; 11] = [
        "SEPEDA MOTOR",
        "SPD MOTOR",
        "MB PENUMPANG",
        "MOBIL PENUMPANG",
        "MB BARANG",
        "MOBIL BARANG",
        "MB BUS",
        "MOBIL BUS",
        "BUS",
        "KENDARAAN KHUSUS",
        "RANSUS",
    ];
    let isi = inti(isi);
    JENIS
        .iter()
        .any(|j| normalized_levenshtein(&isi, &inti(j)) >= 0.85)
}

/// Kode di bawah labelnya, bukan di sebelahnya.
fn di_bawah(tabel: &Tabel, kunci: &str) -> Option<Nilai> {
    let (_, i, _) = tabel.label.iter().find(|(k, _, _)| *k == kunci)?;
    let label = &tabel.kata[*i];
    tabel
        .kata
        .iter()
        .filter(|k| {
            let turun = (k.v_kiri - label.v_kiri) / label.tinggi;
            let isi = rapat(&k.isi);
            (0.8..3.5).contains(&turun)
                && (k.kiri - label.kiri).abs() < 5.0 * label.tinggi
                && (7..=17).contains(&isi.len())
                && isi.chars().filter(char::is_ascii_digit).count() >= 4
        })
        .min_by(|a, b| a.v_kiri.total_cmp(&b.v_kiri))
        .map(nilai_dari)
}

/// "1329 CC", "149,16 CC"
fn isi_silinder(nilai: Option<Nilai>) -> Field {
    static POLA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^([0-9OQDIl|ZSGB][0-9OQDIl|ZSGB.,]*)\s*(CC|KW|HP)$").unwrap()
    });
    let mut f = field("Isi Silinder", nilai);
    let Some(c) = POLA.captures(&f.nilai) else {
        return f;
    };
    let angka: String = c[1].chars().map(|h| angka_dari(h).unwrap_or(h)).collect();
    let dikoreksi = angka != c[1];
    let hasil = format!("{angka} {}", c[2].to_uppercase());
    f.nilai = hasil;
    if dikoreksi {
        f.catatan = Some(DIKOREKSI);
    }
    f
}

/// Tanggal dengan nama bulan ("25 Sep 2029", "12 OKTOBER 2018"), selain bentuk angka.
fn field_tanggal_bulan(nama: &'static str, nilai: Option<Nilai>) -> Field {
    static POLA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(\d{1,2})\s*[-./]?\s*([a-z]{3,9})\s*[-./]?\s*(\d{4})$").unwrap()
    });
    const BULAN: [&[&str]; 12] = [
        &["JANUARI", "JANUARY"],
        &["FEBRUARI", "PEBRUARI", "FEBRUARY"],
        &["MARET", "MARCH"],
        &["APRIL"],
        &["MEI", "MAY"],
        &["JUNI", "JUNE"],
        &["JULI", "JULY"],
        &["AGUSTUS", "AGS", "AUGUST"],
        &["SEPTEMBER"],
        &["OKTOBER", "OCTOBER"],
        &["NOVEMBER", "NOPEMBER"],
        &["DESEMBER", "DECEMBER"],
    ];
    let baku = nilai.as_ref().and_then(|n| {
        let c = POLA.captures(n.isi.trim())?;
        let tulisan = c[2].to_uppercase();
        let bulan = BULAN.iter().position(|b| {
            b.iter().any(|b| {
                b.starts_with(&tulisan)
                    || (tulisan.len() >= 5 && normalized_levenshtein(b, &tulisan) >= 0.8)
            })
        })?;
        let hari: u32 = c[1].parse().ok()?;
        let tahun: u32 = c[3].parse().ok()?;
        ((1..=31).contains(&hari) && (1900..=2100).contains(&tahun)).then(|| Nilai {
            isi: format!("{hari:02}-{:02}-{tahun}", bulan + 1),
            yakin: n.yakin,
        })
    });
    field_tanggal(nama, baku.or(nilai))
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
    // STNK baru menulis tahun pembuatan dan perakitan: "2018/2018".
    if let Some((pembuatan, _)) = f.nilai.split_once('/') {
        f.nilai = pembuatan.trim().to_owned();
    }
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
