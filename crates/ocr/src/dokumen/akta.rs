//! Kutipan Akta Kelahiran. Isinya kalimat, bukan pasangan label dan nilai, jadi yang
//! dicari adalah frasa bakunya (formulir F-2.20, Permendagri 109/2019):
//!
//! "Berdasarkan Akta Kelahiran Nomor .. bahwa di .. pada tanggal .. tahun .. telah
//! lahir: .. anak ke .. dari .. dan .. Kutipan ini dikeluarkan .. Pada tanggal .."
//!
//! Format lama memakai kalimat yang hampir sama, dengan rujukan staatsblad.

use std::ops::Range;

use super::*;

const EJAAN_TANGGAL: &str = "ejaan tanggal tidak jelas";

pub(super) fn kenali(kata: &[Kata]) -> bool {
    let memuat = |isi: &str| kata.iter().any(|k| inti(&k.isi).contains(isi));
    let judul = kata
        .iter()
        .any(|k| normalized_levenshtein(&inti(&k.isi), "KUTIPANAKTAKELAHIRAN") >= 0.8);
    judul || (memuat("AKTAKELAHIRANNOMOR") && memuat("TELAHLAHIR"))
}

/// Terjemahan Inggris di bawah tiap baris, yang memotong kalimat Indonesianya.
fn terjemahan(isi: &str) -> bool {
    // Kutipan dwibahasa juga menerjemahkan isinya: "THE SIXTEENTH OF DECEMBER", atau
    // "FIRST, FEMALE FROM FATHER .. AND MOTHER ..".
    static ISIAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:^|from|and)(?:a)?(?:father|mother).*(?:and(?:a)?mother|$)|^(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth)(?:child)?(?:female|male|son|daughter|boy|girl)").unwrap()
    });
    static KOSAKATA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            "^(?:virtue|birth|certificate|number|population|identity|that|date|year|born|child|",
            "excerpt|issued|registry|registration|civil|office|nationality|father|mother|from|",
            "female|male|personal|personnel|married|couple|bom|head|the|was|and|by|of|in|on|is|no|to|",
            "accordance|with|state|gazette|thousand|hundred|",
            "(?:six|seven|eigh|nine|four|thir|fif)teen(?:th)?|(?:twen|thir|for|fif|six|seven|eigh|nine)t(?:y|ieth)|",
            "first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|eleventh|twelfth|",
            "one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|",
            "january|february|march|april|may|june|july|august|september|october|november|december)+$"
        ))
        .unwrap()
    });
    // Kata pendek saja bisa berupa nama orang ("ISNO"), jadi harus ada kata panjangnya.
    static PENANDA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            "virtue|birth|certificate|number|that|date|year|born|bom|child|excerpt|issued|registry|",
            "registration|office|nationality|father|mother|female|personal|personnel|accordance|gazette|",
            "thousand|hundred|teen|twent|thirt|first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|",
            "tenth|eleventh|twelfth|january|february|october|december"
        ))
        .unwrap()
    });
    const FRASA: [&str; 7] = [
        "wasborn",
        "byvirtueofbirthcertificatenumber",
        "excerptofbirthcertificate",
        "theexcerptisissuedin",
        "personalregistrationnumber",
        "numberofpopulationidentity",
        "thatinondate",
    ];
    if matches!(isi.trim(), "and" | "in" | "of" | "on" | "from") {
        return true;
    }
    let rapat = inti(isi).to_lowercase();
    (KOSAKATA.is_match(&rapat) && PENANDA.is_match(&rapat))
        || ISIAN.is_match(&rapat)
        || FRASA
            .iter()
            .any(|f| normalized_levenshtein(&rapat, f) >= 0.75)
}

/// Huruf yang bentuknya mirip disamakan, supaya "tanggaI" tetap cocok.
fn samakan(c: char) -> char {
    match c.to_ascii_uppercase() {
        '1' | 'L' | '|' => 'I',
        '0' => 'O',
        c => c,
    }
}

/// Seluruh kalimat sebagai satu teks, dengan keyakinan OCR tiap potongannya.
struct Kalimat {
    isi: String,
    bagian: Vec<(Range<usize>, f32)>,
    /// Huruf dan angka saja, beserta letaknya (byte) di `isi`. Frasa dicari di sini
    /// karena OCR bisa menghilangkan atau menambah spasi ("dar i").
    rapat: Vec<(char, usize)>,
}

impl Kalimat {
    fn baru(kata: &[Kata]) -> Self {
        // Nama bulan saja bisa juga nama orang, jadi hanya dibuang bila sebaris dengan
        // terjemahan lain.
        let bulan = |k: &Kata| {
            matches!(
                inti(&k.isi).as_str(),
                "MARCH" | "MAY" | "JUNE" | "JULY" | "AUGUST"
            ) && kata
                .iter()
                .any(|l| (l.v() - k.v()).abs() < 0.5 * k.tinggi && terjemahan(&l.isi))
        };
        let indonesia = kata
            .iter()
            .filter(|k| !terjemahan(&k.isi) && !bulan(k))
            .cloned();
        let mut isi = String::new();
        let mut bagian = vec![];
        for k in baris(indonesia.collect()).into_iter().flatten() {
            if !isi.is_empty() {
                isi.push(' ');
            }
            let awal = isi.len();
            isi.push_str(k.isi.trim());
            bagian.push((awal..isi.len(), k.yakin));
        }
        let rapat = isi
            .char_indices()
            .filter(|(_, c)| c.is_alphanumeric() || *c == '|')
            .map(|(i, c)| (samakan(c), i))
            .collect();
        Self { isi, bagian, rapat }
    }

    /// Letak frasa pertama di `rapat` mulai dari `dari`. Frasa panjang boleh salah
    /// baca satu atau dua huruf.
    fn frasa(&self, frasa: &str, dari: usize) -> Option<Range<usize>> {
        let frasa: String = inti(frasa).chars().map(samakan).collect();
        let n = frasa.len();
        let batas = if n >= 7 { 0.8 } else { 1.0 };
        let skor = |awal: usize| {
            (n - 1..=n + 1)
                .filter_map(|p| {
                    let potong: String = self
                        .rapat
                        .get(awal..awal + p)?
                        .iter()
                        .map(|r| r.0)
                        .collect();
                    Some((normalized_levenshtein(&potong, &frasa), awal..awal + p))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
        };
        let pertama =
            (dari..self.rapat.len()).find(|&i| skor(i).is_some_and(|(s, _)| s >= batas))?;
        // Jendela yang mulai terlalu awal juga bisa lolos; ambil yang paling pas.
        (pertama..pertama + n)
            .filter_map(skor)
            .rev()
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, r)| r)
    }

    /// Teks sesudah `awal` sampai frasa penutup yang paling dulu ditemui.
    fn sampai(&self, awal: &Option<Range<usize>>, penutup: &[&str]) -> Option<Nilai> {
        let awal = awal.as_ref()?;
        let akhir = penutup
            .iter()
            .filter_map(|p| self.frasa(p, awal.end))
            .map(|r| r.start)
            .min()?;
        self.potong(awal.end, akhir)
    }

    fn potong(&self, awal: usize, akhir: usize) -> Option<Nilai> {
        if awal >= akhir {
            return None;
        }
        // Mulai tepat sesudah huruf terakhir frasa pembuka.
        let (_, sebelum) = *self.rapat.get(awal.checked_sub(1)?)?;
        let mulai = sebelum + self.isi[sebelum..].chars().next()?.len_utf8();
        let selesai = self.rapat.get(akhir).map_or(self.isi.len(), |r| r.1);
        let yakin = self
            .bagian
            .iter()
            .filter(|(r, _)| r.start < selesai && mulai < r.end)
            .map(|(_, y)| *y)
            .fold(1.0, f32::min);
        let isi = self.isi[mulai..selesai]
            .trim_matches(|c: char| c.is_whitespace() || ":;.,-".contains(c))
            .to_owned();
        (!isi.is_empty()).then_some(Nilai { isi, yakin })
    }
}
macro_rules! pola {
    ($isi:expr) => {{
        static POLA: LazyLock<Regex> = LazyLock::new(|| Regex::new($isi).unwrap());
        &*POLA
    }};
}

pub(super) fn urai(kata: &[Kata]) -> Vec<Field> {
    const KUTIPAN: &str = "kutipan ini dikeluarkan";
    const TANGGAL: &str = "pada tanggal";
    let k = Kalimat::baru(kata);
    let sesudah = |frasa: &str, dari: &Option<Range<usize>>| {
        k.frasa(frasa, dari.as_ref().map_or(0, |r| r.end))
    };

    let warga = sesudah("warga negara", &None);
    let nomor = sesudah("akta kelahiran nomor", &None);
    let bahwa = sesudah("bahwa di", &nomor);
    let tanggal = sesudah(TANGGAL, &bahwa);
    let telah = sesudah("telah lahir", &tanggal);
    let anak = telah.as_ref().and_then(|_| sesudah("anak ke", &telah));
    let dari = anak.as_ref().and_then(|_| sesudah("dari", &anak));
    let kutipan = sesudah(KUTIPAN, &telah);
    let terbit = kutipan.as_ref().and_then(|_| sesudah(TANGGAL, &kutipan));

    let mut nomor = field(
        "Nomor Akta",
        k.sampai(&nomor, &["menurut", "bahwa di", TANGGAL]),
    );
    nomor.nilai.retain(|c| !c.is_whitespace());
    // Sisa huruf dari kata "Nomor" yang ikut terpotong.
    nomor.nilai = nomor
        .nilai
        .trim_start_matches(|c: char| c.is_lowercase() || c == '.' || c == ':')
        .to_owned();

    let tempat = k.sampai(&bahwa, &[TANGGAL]).map(|mut n| {
        // Sisa kata "di" yang terpotong di antara dua kotak: "li BANDUNG".
        n.isi = pola!(r"^[a-z1|]{1,2}\s+([A-Z])")
            .replace(&n.isi, "$1")
            .into_owned();
        n
    });
    let lahir = k.sampai(&tanggal, &["telah lahir"]);
    let nama = k.sampai(&telah, &["anak ke", KUTIPAN]);
    let urutan = k.sampai(&anak, &["dari"]);
    let orang_tua = k.sampai(&dari, &["yang perkawinannya", KUTIPAN]);
    let warga = k.sampai(&warga, &["kutipan akta kelahiran"]);
    let tempat_terbit = k.sampai(&kutipan, &[TANGGAL]).and_then(|mut n| {
        // Spasinya kadang hilang saat OCR: "DIKOTA BANDUNG".
        n.isi = pola!(r"(?i)^d[i1l](?:\s+|(kota|kabupaten|kab\b))")
            .replace(&n.isi, "$1")
            .into_owned();
        (!n.isi.is_empty()).then_some(n)
    });
    let tanggal_terbit = k
        .sampai(&terbit, &["pejabat pencatatan", "kepala", "dinas"])
        .or_else(|| k.potong(terbit.as_ref()?.end, k.rapat.len()));
    // Nomornya kadang sekotak dengan labelnya.
    let calon_nik = kata.iter().map(|k| {
        let mut n = nilai_dari(k);
        if inti(&n.isi).contains("KEPENDUDUKAN")
            && let Some(i) = n.isi.find(|c: char| c.is_ascii_digit())
        {
            n.isi.drain(..i);
        }
        n
    });
    let mut nik = field_nomor("NIK", calon_nik, 16..=16);
    let mut lahir = field_tanggal_ejaan("Tanggal Lahir", lahir);
    let mut kelamin = jenis_kelamin(urutan.as_ref(), &nik.nilai);
    cek_silang(&mut nik, &mut lahir, &mut kelamin);

    // Akta anak seorang ibu memang tidak mencantumkan ayah. Tanpa kata "ibu", yang
    // hilang bisa jadi kata "dan" di antara nama kedua orang tua.
    let hanya_ibu = orang_tua.as_ref().is_some_and(|n| {
        pola!(r"(?i)^\W*(?:seorang\s*(?:ibu|perempuan|wanita)|ibu\b)").is_match(&n.isi)
    });
    let (ayah, ibu) = pisah_orang_tua(orang_tua);
    let ayah = field("Nama Ayah", ayah);

    let label_nik = k.frasa("nomor induk kependudukan", 0).is_some();
    let mut hasil = vec![
        nik,
        field("Nama", nama),
        field("Tempat Lahir", tempat),
        lahir,
        kelamin,
        anak_ke(urutan),
        if hanya_ibu { opsional(ayah) } else { ayah },
        field("Nama Ibu", ibu),
        nomor,
        kewarganegaraan(warga),
        field("Tempat Terbit", tempat_terbit),
        field_tanggal_ejaan("Tanggal Terbit", tanggal_terbit),
    ];
    periksa_yang_kosong(&mut hasil, label_nik);
    hasil
}

/// Akta lama bisa tidak memuat NIK dan kewarganegaraan. Kosongnya baru dianggap wajar
/// bila isian lain terbaca semua dan nomor aktanya bukan format baru ("3273-LU-..").
fn periksa_yang_kosong(hasil: &mut [Field], label_nik: bool) {
    let boleh = [("NIK", label_nik), ("Kewarganegaraan", false)];
    let format_baru = hasil
        .iter()
        .any(|f| f.nama == "Nomor Akta" && pola!(r"^\d{4}-L[A-Z]-").is_match(&f.nilai));
    // Formulirnya tidak mewajibkan jenis kelamin.
    let kecuali = [boleh[0], boleh[1], ("Jenis Kelamin", false)];
    let curiga = format_baru || ada_yang_hilang(hasil, &kecuali);
    tandai_kosong(hasil, &boleh, curiga);
}

/// Judul "WARGA NEGARA INDONESIA" diikuti terjemahannya, yang bila salah baca lolos
/// dari `terjemahan` dan menempel di belakang nilainya. Sebagian kutipan mengulang kata
/// "INDONESIA" di baris terjemahannya.
fn kewarganegaraan(nilai: Option<Nilai>) -> Field {
    const INDONESIA: &str = "INDONESIA";
    let mut f = field("Kewarganegaraan", nilai);
    if f.nilai.is_empty() {
        return f;
    }
    let isi: Vec<char> = inti(&f.nilai).chars().collect();
    let n = INDONESIA.len();
    let (skor, panjang) = (n - 1..=n + 1)
        .map(|p| p.min(isi.len()))
        .map(|p| {
            let kepala: String = isi[..p].iter().collect();
            (normalized_levenshtein(&kepala, INDONESIA), p)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or_default();
    if skor < 0.75 {
        f.catatan = Some(TAK_DIKENAL);
        return f;
    }
    let sisa: String = isi[panjang..].iter().collect();
    let sisa = sisa.strip_prefix(INDONESIA).unwrap_or(&sisa);
    let wajar = sisa.is_empty() || normalized_levenshtein(sisa, "NATIONALITY") >= 0.6;
    f.nilai = INDONESIA.to_owned();
    f.catatan = (!wajar).then_some("ada tulisan lain di sebelahnya");
    f
}

fn jenis_kelamin(urutan: Option<&Nilai>, nik: &str) -> Field {
    let tertulis = urutan.and_then(|n| {
        let isi = inti(&n.isi);
        let cocok = [("LAKILAKI", "LAKI-LAKI"), ("PEREMPUAN", "PEREMPUAN")]
            .into_iter()
            .find(|(cari, _)| isi.contains(cari));
        cocok.map(|(_, isi)| Nilai {
            isi: isi.to_owned(),
            yakin: 1.0,
        })
    });
    let mut f = field("Jenis Kelamin", tertulis);
    // Formulir resminya tidak mewajibkan jenis kelamin, tetapi NIK memuatnya.
    if f.nilai.is_empty()
        && let Some((_, perempuan)) = isi_nik(nik)
    {
        f.nilai = if perempuan { "PEREMPUAN" } else { "LAKI-LAKI" }.to_owned();
        f.catatan = Some("tidak tertulis, diambil dari NIK");
    }
    f
}

fn anak_ke(urutan: Option<Nilai>) -> Field {
    let mut f = field("Anak Ke", urutan);
    // "SATU, LAKI-LAKI" atau "1 (SATU)": yang dipakai bagian pertamanya.
    let depan = f.nilai.split([',', '(']).next().unwrap_or("").to_owned();
    let angka = depan
        .trim()
        .parse()
        .ok()
        .or_else(|| (inti(&depan) == "PERTAMA").then_some(1))
        .or_else(|| bilangan(&token(&depan).0));
    match angka {
        Some(n @ 1..=30) => f.nilai = n.to_string(),
        _ if f.nilai.is_empty() => {}
        _ => f.catatan = Some("urutan tidak dikenali"),
    }
    f
}

/// "AYAH dan IBU", atau hanya nama ibu.
fn pisah_orang_tua(nilai: Option<Nilai>) -> (Option<Nilai>, Option<Nilai>) {
    let awalan = pola!(
        r"(?i)^(?:(?:pasangan\s*)?suami\s*[-/]?\s*ist[e]?ri\b|seorang\s*(?:ibu|perempuan|wanita)\b|ayah\b|ibu\b|bernama\b|[\s:,.-])+"
    );
    let rapikan = |n: &Nilai, isi: &str| {
        let isi = awalan.replace(isi, "");
        let isi = isi.trim_matches(|c: char| c.is_whitespace() || ":;.,-".contains(c));
        (!isi.is_empty()).then(|| Nilai {
            isi: isi.to_owned(),
            yakin: n.yakin,
        })
    };
    let Some(n) = nilai else {
        return (None, None);
    };
    // Tanpa spasi, "dan" huruf kecil masih terlihat di antara nama berhuruf besar.
    let pemisah = [pola!(r"(?i)\s+dan\s+"), pola!(r"\s*dan\s*")];
    match pemisah.iter().find_map(|p| p.find(&n.isi)) {
        Some(m) => (
            rapikan(&n, &n.isi[..m.start()]),
            rapikan(&n, &n.isi[m.end()..]),
        ),
        None => (None, rapikan(&n, &n.isi)),
    }
}

// ---------------------------------------------------------------- tanggal terbilang

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Satuan(u32),
    Belas,
    Puluh,
    Ratus,
    Ribu,
    /// Nilai utuh yang ditambahkan apa adanya: SEPULUH, SERATUS, atau angka.
    Tetap(u32),
    Bulan(u32),
    Abaikan,
}

const KATA: &[(&str, Token)] = {
    use Token::*;
    &[
        ("SATU", Satuan(1)),
        ("DUA", Satuan(2)),
        ("TIGA", Satuan(3)),
        ("EMPAT", Satuan(4)),
        ("LIMA", Satuan(5)),
        ("ENAM", Satuan(6)),
        ("TUJUH", Satuan(7)),
        ("DELAPAN", Satuan(8)),
        ("SEMBILAN", Satuan(9)),
        ("SEPULUH", Tetap(10)),
        ("SEBELAS", Tetap(11)),
        ("SERATUS", Tetap(100)),
        ("SERIBU", Tetap(1000)),
        ("BELAS", Belas),
        ("PULUH", Puluh),
        ("RATUS", Ratus),
        ("RIBU", Ribu),
        ("JANUARI", Bulan(1)),
        ("FEBRUARI", Bulan(2)),
        ("PEBRUARI", Bulan(2)),
        ("MARET", Bulan(3)),
        ("APRIL", Bulan(4)),
        ("MEI", Bulan(5)),
        ("JUNI", Bulan(6)),
        ("JULI", Bulan(7)),
        ("AGUSTUS", Bulan(8)),
        ("SEPTEMBER", Bulan(9)),
        ("OKTOBER", Bulan(10)),
        ("NOVEMBER", Bulan(11)),
        ("NOPEMBER", Bulan(11)),
        ("DESEMBER", Bulan(12)),
        ("TANGGAL", Abaikan),
        ("BULAN", Abaikan),
        ("TAHUN", Abaikan),
    ]
};

/// Memecah ejaan menjadi token tanpa mengandalkan spasi ("DUARIBUTIGABELAS"), dan
/// apakah semuanya terbaca persis.
fn token(teks: &str) -> (Vec<Token>, bool) {
    let huruf: Vec<char> = inti(teks).chars().collect();
    let (mut hasil, mut persis, mut i) = (vec![], true, 0);
    while i < huruf.len() {
        let sisa = &huruf[i..];
        let angka = sisa.iter().take_while(|c| c.is_ascii_digit()).count();
        if angka > 0 {
            let n: String = sisa[..angka].iter().collect();
            hasil.push(n.parse().map_or(Token::Abaikan, Token::Tetap));
            i += angka;
            continue;
        }
        let awal: String = sisa.iter().take(9).collect();
        if let Some((k, t)) = KATA
            .iter()
            .filter(|(k, _)| awal.starts_with(k))
            .max_by_key(|(k, _)| k.len())
        {
            hasil.push(*t);
            i += k.len();
            continue;
        }
        persis = false;
        // Salah baca satu huruf ("SEMBI1AN").
        let mirip = KATA
            .iter()
            .filter(|(k, _)| k.len() >= 5)
            .flat_map(|(k, t)| (k.len() - 1..=k.len() + 1).map(move |n| (k, t, n)))
            .filter(|(_, _, n)| *n <= sisa.len())
            .map(|(k, t, n)| {
                let potong: String = sisa[..n].iter().collect();
                (normalized_levenshtein(&potong, k), *t, n)
            })
            .filter(|(skor, _, _)| *skor >= 0.75)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match mirip {
            Some((_, t, n)) => {
                hasil.push(t);
                i += n;
            }
            None => i += 1,
        }
    }
    (hasil, persis)
}

fn bilangan(token: &[Token]) -> Option<u32> {
    let (mut jumlah, mut satuan) = (0, None);
    let mut ada = false;
    for t in token {
        match *t {
            Token::Satuan(n) => {
                if satuan.replace(n).is_some() {
                    return None;
                }
            }
            Token::Tetap(n) => jumlah += n,
            Token::Belas => jumlah += satuan.take()? + 10,
            Token::Puluh => jumlah += satuan.take()? * 10,
            Token::Ratus => jumlah += satuan.take()? * 100,
            Token::Ribu => jumlah += satuan.take()? * 1000,
            Token::Bulan(_) => return None,
            Token::Abaikan => continue,
        }
        ada = true;
    }
    ada.then(|| jumlah + satuan.unwrap_or(0))
}

/// "DUA BELAS MARET tahun DUA RIBU TIGA BELAS" atau "12 Maret 2013" menjadi
/// 12-03-2013, dan apakah semua katanya terbaca persis.
fn tanggal_ejaan(teks: &str) -> Option<(String, bool)> {
    let (token, persis) = token(teks);
    let i = token.iter().position(|t| matches!(t, Token::Bulan(_)))?;
    let Token::Bulan(bulan) = token[i] else {
        return None;
    };
    let (hari, tahun) = (bilangan(&token[..i])?, bilangan(&token[i + 1..])?);
    ((1..=31).contains(&hari) && (1900..=2100).contains(&tahun))
        .then(|| (format!("{hari:02}-{bulan:02}-{tahun}"), persis))
}

fn field_tanggal_ejaan(nama: &'static str, nilai: Option<Nilai>) -> Field {
    if let Some(n) = &nilai
        && let Some((isi, persis)) = tanggal_ejaan(&n.isi)
    {
        let mut f = field(
            nama,
            Some(Nilai {
                isi,
                yakin: n.yakin,
            }),
        );
        if !persis {
            f.catatan = Some(EJAAN_TANGGAL);
        }
        return f;
    }
    field_tanggal(nama, nilai)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanggal_terbilang() {
        for (ejaan, harap) in [
            ("DUA BELAS MARET tahun DUA RIBU TIGA BELAS", "12-03-2013"),
            (
                "tiga puluh satu Desember tahun seribu sembilan ratus sembilan puluh sembilan",
                "31-12-1999",
            ),
            ("SEPULUHNOPEMBERTAHUNDUARIBU", "10-11-2000"),
            (
                "SEBELAS bulan MEI tahun SERIBU SEMBILAN RATUS DELAPAN PULUH",
                "11-05-1980",
            ),
            ("7 Juli 2021", "07-07-2021"),
        ] {
            assert_eq!(tanggal_ejaan(ejaan), Some((harap.into(), true)), "{ejaan}");
        }
        // Salah baca satu huruf tetap terbaca, tetapi ditandai.
        assert_eq!(
            tanggal_ejaan("DUA BELAS MARFT DUA RIBU TIGA BEIAS"),
            Some(("12-03-2013".into(), false))
        );
        for salah in [
            "",
            "MARET",
            "EMPAT PULUH MARET DUA RIBU",
            "DUA TIGA MARET 2013",
        ] {
            assert_eq!(tanggal_ejaan(salah), None, "{salah}");
        }
    }

    #[test]
    fn baris_inggris_dikenali() {
        for isi in [
            "By virtue of Birth Certificate Number",
            "that in",
            "was born",
            "and",
            "EXCERPTOFBIRTH CERTIFICA TE",
            "NATIONALITY",
            "Byvirtueof Birth Certificale Number",
        ] {
            assert!(terjemahan(isi), "{isi}");
        }
        for isi in [
            "ISNO",
            "ANDI",
            "INDONESIA",
            "BANDUNG",
            "dan",
            "DIAN THERESIA",
        ] {
            assert!(!terjemahan(isi), "{isi}");
        }
    }

    /// Akta fiktif, satu baris per kalimat.
    fn akta(baris: &[&str]) -> Vec<Field> {
        let teks: Vec<Teks> = baris
            .iter()
            .enumerate()
            .map(|(i, isi)| {
                let (w, y) = (isi.len() as f32 * 10.0, i as f32 * 30.0);
                Teks {
                    isi: (*isi).into(),
                    keyakinan: 0.99,
                    sudut: [(0.0, y), (w, y), (w, y + 20.0), (0.0, y + 20.0)],
                }
            })
            .collect();
        super::urai(&luruskan(&teks))
    }

    fn isian<'a>(hasil: &'a [Field], nama: &str) -> (&'a str, Option<&'static str>) {
        let f = hasil.iter().find(|f| f.nama == nama).unwrap();
        (&f.nilai, f.catatan)
    }

    const LAMA: [&str; 9] = [
        "WARGA NEGARA INDONESIA",
        "KUTIPAN AKTA KELAHIRAN",
        "Berdasarkan Akta Kelahiran Nomor 1284/2004",
        "bahwa di Garut pada tanggal dua puluh tujuh Agustus",
        "tahun dua ribu empat telah lahir",
        "NABILA PUTRI",
        "anak ke dua, perempuan dari seorang ibu IIS AISYAH",
        "Kutipan ini dikeluarkan di Garut",
        "pada tanggal 3 September 2004",
    ];

    #[test]
    fn yang_kosong_ditandai_kecuali_memang_tidak_ada() {
        let hasil = akta(&LAMA);
        assert!(hasil.iter().all(|f| f.catatan.is_none()), "{hasil:?}");
        assert_eq!(isian(&hasil, "NIK").0, "");
        assert_eq!(isian(&hasil, "Nama Ayah").0, "");

        // Tanpa judul kewarganegaraan pun akta lama yang terbaca utuh tidak dicurigai.
        assert_eq!(isian(&akta(&LAMA[1..]), "Kewarganegaraan"), ("", None));

        let mut label = LAMA.to_vec();
        label.insert(0, "NOMOR INDUK KEPENDUDUKAN: 32730112");
        assert_eq!(isian(&akta(&label), "NIK"), ("", Some(TIDAK_TERBACA)));

        let mut baru = LAMA;
        baru[2] = "Berdasarkan Akta Kelahiran Nomor 3273-LU-12042013-0045";
        assert_eq!(isian(&akta(&baru), "NIK"), ("", Some(TIDAK_DITEMUKAN)));

        // Sebagian besar kalimat hilang karena buram.
        let hasil = akta(&LAMA[1..6]);
        for f in &hasil {
            assert!(!f.nilai.is_empty() || f.catatan.is_some(), "{}", f.nama);
        }

        // Kata "dan" tidak terbaca: nama ayah tidak boleh hilang diam-diam.
        let mut tanpa_dan = LAMA;
        tanpa_dan[6] = "anak ke dua, perempuan dari HENDRA GUNAWAN";
        assert_eq!(
            isian(&akta(&tanpa_dan), "Nama Ayah"),
            ("", Some(TIDAK_TERBACA))
        );
    }

    #[test]
    fn kewarganegaraan_tanpa_terjemahan() {
        let isi = |s: &str| {
            let f = kewarganegaraan(Some(Nilai {
                isi: s.into(),
                yakin: 0.99,
            }));
            (f.nilai, f.catatan)
        };
        for s in [
            "INDONESIA",
            "INDONES IA",
            "INDONESlA",
            "INDONESIA MTONALITY",
        ] {
            assert_eq!(isi(s), ("INDONESIA".into(), None), "{s}");
        }
        let (nilai, catatan) = isi("INDONESIA KETURUNAN");
        assert!(nilai == "INDONESIA" && catatan.is_some());
        assert_eq!(isi("JEPANG"), ("JEPANG".into(), Some(TAK_DIKENAL)));
    }

    #[test]
    fn orang_tua() {
        let isi = |s: &str| {
            let (a, i) = pisah_orang_tua(Some(Nilai {
                isi: s.into(),
                yakin: 1.0,
            }));
            (a.map(|n| n.isi), i.map(|n| n.isi))
        };
        let pasangan = (Some("DANDAN WARDAN".into()), Some("IIS".into()));
        assert_eq!(isi("suami-istri DANDAN WARDAN dan IIS"), pasangan);
        assert_eq!(isi("ayah DANDAN WARDANdan ibu IIS"), pasangan);
        // "IBU" hanya dibuang sebagai kata utuh.
        assert_eq!(
            isi("seorang ibu bernama IBUNDA SARI"),
            (None, Some("IBUNDA SARI".into()))
        );
    }
}
