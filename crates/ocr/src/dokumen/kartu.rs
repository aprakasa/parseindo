//! NPWP, kartu BPJS Kesehatan/KIS, dan paspor.

use super::*;

// ---------------------------------------------------------------- NPWP

/// Jenis kantor pajak yang tercetak sesudah "KPP".
const KPP: &[&str] = &[
    "PRATAMA",
    "MADYA",
    "WAJIBPAJAK",
    "BADAN",
    "PERUSAHAAN",
    "PENANAMAN",
    "MINYAK",
];

/// Menyatukan potongan teks yang bersambung dalam satu baris. Nomor di kartu baru dicetak
/// begitu besar sehingga sering terbelah, dengan huruf di batasnya terbaca dua kali.
fn satukan(kata: &[Kata]) -> Vec<Kata> {
    let mut urut = kata.to_vec();
    urut.sort_by(|a, b| a.kiri.total_cmp(&b.kiri));
    let mut hasil: Vec<Kata> = vec![];
    for k in urut {
        let sambungan = hasil.iter_mut().find(|a| {
            let tinggi = a.tinggi.max(k.tinggi);
            a.tinggi.min(k.tinggi) > 0.7 * tinggi
                && (a.v_kanan - k.v_kiri).abs() < 0.3 * tinggi
                && k.kanan > a.kanan
                && (k.kiri - a.kanan).abs() < tinggi
        });
        let Some(a) = sambungan else {
            hasil.push(k);
            continue;
        };
        let huruf: Vec<char> = a.isi.chars().collect();
        let lebar = (a.kanan - a.kiri) / huruf.len().max(1) as f32;
        let tindih = (a.kanan - k.kiri) / lebar;
        // Titik lebih sempit daripada angka, jadi boleh lebih satu huruf.
        let maks = if tindih > 0.5 {
            tindih.round() as usize + 1
        } else {
            0
        };
        let kembar = (1..=maks.min(huruf.len()))
            .rev()
            .map(|n| huruf[huruf.len() - n..].iter().collect::<String>())
            .find(|ekor| k.isi.starts_with(ekor.as_str()));
        match kembar {
            Some(ekor) => a.isi.push_str(&k.isi[ekor.len()..]),
            None => {
                a.isi.push(' ');
                a.isi.push_str(&k.isi);
            }
        }
        a.yakin = a.yakin.min(k.yakin);
        a.tinggi = a.tinggi.max(k.tinggi);
        a.kanan = k.kanan;
        a.v_kanan = k.v_kanan;
    }
    hasil.sort_by(|a, b| a.v().total_cmp(&b.v()));
    hasil
}

pub(super) fn kenali_npwp(kata: &[Kata]) -> bool {
    // Cukup ekornya, supaya nomor yang sebagian salah baca tetap dikenali lalu ditandai.
    static POLA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.\d-\d{3}\.\d{3}").unwrap());
    let kata = &satukan(kata)[..];
    let memuat = |isi: &str| kata.iter().any(|k| inti(&k.isi).contains(isi));
    // Sisi belakang kartu hanya berisi petunjuk, jadi tidak ada yang bisa diurai.
    let belakang = [
        "DICANTUMKANDALAMHAL",
        "PERMOHONANPINDAHALAMAT",
        "TIDAKDIPUNGUTBIAYA",
    ];
    if belakang.into_iter().any(memuat)
        && !kata
            .iter()
            .any(|k| cari_nomor(&tanpa_label(k).isi, 15..=16).is_some())
    {
        return false;
    }
    let kpp = KPP.iter().any(|jenis| memuat(&format!("KPP{jenis}")));
    // Kata "NPWP" saja juga ada di faktur dan surat lain. Di sebagian kartu baru kata itu
    // hanya ada di logonya, yang tidak selalu terbaca.
    (memuat("NPWP") && (memuat("JENDERALPAJAK") || kpp))
        || (kpp && kata.iter().any(|k| POLA.is_match(&k.isi)))
}

/// Tanpa "NPWP :" atau "NPWP16:" di depannya.
fn tanpa_label(k: &Kata) -> Nilai {
    static AWALAN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^NPWP\s*(?:[1Il|][6G]\s*:|:)?\s*").unwrap());
    Nilai {
        isi: AWALAN.replace(&k.isi, "").into_owned(),
        yakin: k.yakin,
    }
}

/// Nomor 16 digit di baris "NPWP16: ...", yang ada di kartu terbitan baru.
fn npwp16(k: &Kata) -> Option<Nilai> {
    static AWALAN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^NPWP\s*[1Il|][6G]\s*[:.;]?\s*").unwrap());
    let awalan = AWALAN.find(&k.isi)?;
    let isi = k.isi[awalan.end()..].to_owned();
    cari_nomor(&isi, 16..=16)?;
    Some(Nilai {
        isi,
        yakin: k.yakin,
    })
}

/// NPWP 16 digit milik penduduk adalah NIK-nya. Milik badan dan orang asing adalah angka 0
/// ditambah nomor 15 digit, jadi kedua nomornya bisa saling membuktikan.
fn cek_npwp16(nomor: &mut Field, panjang: &mut Field) {
    if panjang.nilai.is_empty() {
        return;
    }
    if let Some(sisa) = panjang.nilai.strip_prefix('0') {
        if nomor.nilai.len() == 15 {
            let cocok = sisa == nomor.nilai;
            nomor.catatan = (!cocok).then_some("tidak cocok dengan NPWP 16 digit");
            panjang.catatan = (!cocok).then_some("tidak cocok dengan nomor 15 digit");
        }
        return;
    }
    let lahir_wajar = isi_nik(&panjang.nilai).is_some_and(|(lahir, _)| {
        let bagian = |r: std::ops::Range<usize>| lahir[r].parse::<u32>().unwrap_or(0);
        (1..=31).contains(&bagian(0..2)) && (1..=12).contains(&bagian(2..4))
    });
    if !lahir_wajar {
        panjang.catatan = Some("pola nomor tidak wajar");
    }
}

pub(super) fn urai_npwp(kata: &[Kata]) -> Vec<Field> {
    let kata = &satukan(kata)[..];
    const LABEL: DaftarLabel = &[
        ("nama", &["Nama"]),
        ("nik", &["NIK"]),
        ("alamat", &["Alamat"]),
    ];
    let tabel = Tabel::bebas(kata, LABEL);

    let sama = |a: &Kata, b: Option<&Kata>| b.is_some_and(|b| std::ptr::eq(a, b));
    // Nomor NPWP memakai titik; NIK di kartu yang sama tidak.
    let jangkar = kata.iter().filter(|k| npwp16(k).is_none()).find(|k| {
        let isi = tanpa_label(k).isi;
        cari_nomor(&isi, 15..=16).is_some() && (isi.contains('.') || isi.len() < k.isi.len())
    });
    let mut nomor = field_nomor("Nomor NPWP", jangkar.map(tanpa_label), 15..=16);

    let kpp = kata
        .iter()
        .find(|k| inti(&k.isi).starts_with("KPP") || berawalan(&k.isi, "KPPPRATAMA"));
    let baris_nik = kata.iter().find(|k| berawalan(&k.isi, "NIK"));
    let label16 = kata
        .iter()
        .any(|k| inti(&k.isi).starts_with("NPWP16") && !sama(k, jangkar));
    // Kartu baru tidak mencantumkan NIK. KPP-nya ada di atas nomor.
    let kpp_di_atas = kpp
        .zip(jangkar)
        .is_some_and(|(kpp, jangkar)| kpp.v() < jangkar.v());
    let baru = baris_nik.is_none() && (label16 || kpp_di_atas);
    let lain = |k: &&Kata| !sama(k, jangkar) && cari_nomor(&k.isi, 16..=16).is_some();
    // Label "NPWP16" bisa saja salah baca, tetapi nomornya tetap yang itu.
    let baris16 = kata
        .iter()
        .find(|k| npwp16(k).is_some())
        .or_else(|| kata.iter().filter(|_| baru).find(lain));
    let nilai16 = baris16.map(|k| npwp16(k).unwrap_or_else(|| nilai_dari(k)));
    let mut panjang = field_nomor("NPWP 16 Digit", nilai16, 16..=16);
    if nomor.nilai.len() == 16 && jangkar.is_some_and(|k| k.isi.contains('.')) {
        // Nomor bertitik selalu 15 digit.
        nomor.catatan = Some("bukan 15 digit");
    }
    cek_npwp16(&mut nomor, &mut panjang);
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

    // Tanpa label yang terbaca pun, nomor 16 digit lain di kartu lama adalah NIK.
    let lain = kata
        .iter()
        .filter(|k| !sama(k, jangkar) && !sama(k, baris16))
        .map(nilai_dari);
    let nik = field_nomor("NIK", tabel.ambil("nik").into_iter().chain(lain), 16..=16);
    // Di kartu baru labelnya kadang tidak ada, jadi tanggal yang berdiri sendiri juga diterima.
    let berlabel =
        |k: &Kata| berawalan(&k.isi, "TANGGALTERDAFTAR") || berawalan(&k.isi, "TERDAFTAR");
    let hanya_tanggal =
        |k: &Kata| cari_tanggal(&k.isi).is_some_and(|t| k.isi.len() - (t.akhir - t.mulai) <= 2);
    let label_terdaftar = kata.iter().find(|k| berlabel(k));
    let terdaftar = label_terdaftar
        .filter(|k| cari_tanggal(&k.isi).is_some())
        .or_else(|| {
            kata.iter()
                .filter(|k| jangkar.is_some_and(|j| k.v() > j.v()))
                .find(|k| hanya_tanggal(k))
        });

    // Nama dan alamat tercetak tanpa label, berurutan di bawah nomor. KPP ada di paling
    // bawah di kartu lama, dan di atas nomor di kartu baru.
    let polos: Vec<&Kata> = kata
        .iter()
        .filter(|k| jangkar.is_some_and(|j| k.v() > j.v() + 0.5 * j.tinggi))
        .filter(|k| {
            kpp.filter(|p| jangkar.is_some_and(|j| p.v() > j.v()))
                .is_none_or(|p| k.v() < p.v() - 0.5 * p.tinggi)
        })
        .filter(|k| jangkar.is_some_and(|j| (k.kiri - j.kiri).abs() < 4.0 * j.tinggi))
        .filter(|k| !berawalan(&k.isi, "NIK") && !berawalan(&k.isi, "NPWP"))
        .filter(|k| cari_nomor(&k.isi, 15..=16).is_none())
        .filter(|k| !berlabel(k) && !hanya_tanggal(k))
        .collect();
    // Nama dan alamat dipisahkan baris NIK atau NPWP16. Tanpa itu, di kartu baru alamatnya
    // menjorok ke kanan, dan di kartu lama hanya baris pertama yang berisi nama.
    let batas = [baris_nik, baris16]
        .into_iter()
        .flatten()
        .map(Kata::v)
        .fold(f32::NEG_INFINITY, f32::max);
    let menjorok = |k: &&Kata| k.kiri > polos[0].kiri + 3.0 * polos[0].tinggi;
    let jumlah_nama = match polos.iter().filter(|k| k.v() <= batas).count() {
        0 => polos.iter().position(menjorok).unwrap_or(1),
        // Alamatnya tidak terbaca; jangan sampai barisnya masuk ke nama.
        n if n == polos.len() => 1,
        n => n,
    };
    let (baris_nama, alamat) = polos.split_at(jumlah_nama.min(polos.len()));
    let mut bawah: Vec<&Kata> = alamat.iter().copied().filter(|k| k.v() > batas).collect();
    // Logo di sebelah kanan bukan bagian alamat.
    if let Some(awal) = bawah.first().copied() {
        bawah.retain(|k| (k.kiri - awal.kiri).abs() < 4.0 * awal.tinggi);
    }
    let sambung = |baris: &[&Kata]| gabung(baris.iter().map(|k| nilai_dari(k)));
    let nama = tabel.ambil("nama").or_else(|| sambung(baris_nama));
    let alamat = tabel.ambil("alamat").or_else(|| sambung(&bawah));

    let mut hasil = vec![
        nomor,
        field("Nama", nama),
        field("Alamat", alamat),
        field("KPP", kpp.map(nilai_dari)),
        panjang,
        field_tanggal("Tanggal Terdaftar", terdaftar.map(nilai_dari)),
    ];
    if !baru {
        // Paling akhir, supaya kolom Excel kartu lama dan baru tetap sejajar.
        hasil.push(nik);
    }
    let boleh = [
        ("NIK", baris_nik.is_some()),
        ("KPP", false),
        ("NPWP 16 Digit", label16),
        ("Tanggal Terdaftar", label_terdaftar.is_some()),
    ];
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

/// Kartu cetak digital hanya menulis "Faskes". Labelnya dipanjangkan supaya sama dengan
/// kartu lain; "Faskes Gigi" dibiarkan, karena itu tempat yang berbeda.
fn panjangkan_faskes(isi: &str) -> Option<String> {
    let isi = isi.trim_start();
    let akhir = isi.find([' ', ':']).unwrap_or(isi.len());
    let (label, sisa) = isi.split_at(akhir);
    let sisa = bersih(sisa);
    let lanjutan = inti(sisa);
    let lain = berawalan(sisa, "TINGKAT")
        || ["TK", "GIGI", "DOKTERGIGI", "DRG"]
            .iter()
            .any(|l| lanjutan.starts_with(l));
    (!lain && normalized_levenshtein(&inti(label), "FASKES") >= 0.8)
        .then(|| format!("Faskes Tingkat I: {sisa}"))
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
    let mut kata = kata.to_vec();
    for k in &mut kata {
        if let Some(isi) = panjangkan_faskes(&k.isi) {
            k.isi = isi;
        }
    }
    let kata = &kata[..];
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
        field_alamat(tabel.ambil_berbaris("alamat", "lahir")),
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
    baris1: Option<Baris1>,
    baris2: Vec<char>,
    yakin: f32,
}

/// Baris pertama MRZ: jenis dokumen, negara, dan nama.
struct Baris1 {
    /// Deretan "<" di ujungnya sudah dirapikan.
    isi: String,
    nama: String,
    /// Panjangnya memang 44 saat dibaca, jadi tidak ada "<" yang terlewat.
    pas: bool,
    yakin: f32,
}

const PANJANG_MRZ: usize = 44;
const PEMERIKSA: &str = "angka pemeriksa tidak cocok";
const PANJANG_LAIN: &str = "jumlah karakternya meragukan";
const NAMA_BEDA: &str = "tidak sama dengan nama yang tercetak";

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
            *h = huruf_dari(*h);
        }
        if lolos(&c).iter().filter(|l| **l).count() < 2 {
            return None;
        }
        let baris1 = baris[..i]
            .iter()
            .rev()
            .find(|(n, _)| n.starts_with('P') && n.contains("<<") && n.chars().count() > 10)
            .map(|(n, yakin)| rapikan_baris1(n, *yakin));
        Some(Mrz {
            baris1,
            baris2: c,
            yakin: *yakin,
        })
    })
}

/// Angka yang terbaca di tempat yang pasti berisi huruf.
fn huruf_dari(c: char) -> char {
    match c {
        '1' => 'I',
        '0' => 'O',
        '2' => 'Z',
        '5' => 'S',
        '6' => 'G',
        '8' => 'B',
        c => c,
    }
}

/// Baris pertama tidak pernah berisi angka. "P<IDNRAHAYU<<SITI<WULAN<<<" bernama
/// "SITI WULAN RAHAYU".
fn rapikan_baris1(mentah: &str, yakin: f32) -> Baris1 {
    let huruf: Vec<char> = mentah.chars().map(huruf_dari).collect();
    let (kepala, isi) = huruf.split_at(5);
    let kepala: String = kepala.iter().collect();
    let isi: String = isi.iter().collect();
    let (belakang, depan) = isi.split_once("<<").unwrap_or((&isi, ""));
    // Pengisi "<" di ujung kadang terbaca sebagai huruf; buang apa pun setelah "<<".
    let depan = depan.split("<<").next().unwrap_or("").trim_matches('<');
    let kata = |s: &str| {
        s.split('<')
            .filter(|b| !b.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let nama = format!("{} {}", kata(depan), kata(belakang))
        .trim()
        .to_owned();

    let mut rapi = format!("{kepala}{belakang}");
    if !depan.is_empty() {
        rapi = format!("{rapi}<<{depan}");
    }
    let panjang = rapi.chars().count();
    let wajar = panjang <= PANJANG_MRZ && rapi.chars().all(|c| matches!(c, 'A'..='Z' | '<'));
    if wajar {
        rapi.push_str(&"<".repeat(PANJANG_MRZ - panjang));
    } else {
        rapi = huruf.iter().collect();
    }
    Baris1 {
        isi: rapi,
        nama,
        pas: wajar && huruf.len() == PANJANG_MRZ,
        yakin,
    }
}

/// Baris kedua utuh, dan catatannya bila ada yang tidak bisa dipastikan. Hampir semua isinya
/// ikut dihitung dalam angka pemeriksa terakhir.
fn rapikan_baris2(mentah: &[char]) -> (String, Option<&'static str>) {
    let mut c = mentah.to_vec();
    let n = c.len();
    let mut catatan = None;
    if n != PANJANG_MRZ {
        // Nomor pribadi yang kosong hanya berisi "<", jadi jumlahnya bisa dikembalikan. Dua
        // karakter terakhir adalah angka pemeriksa; "<" di sana bisa jadi sisa deretannya.
        if n >= 30 && c[28..n - 2].iter().all(|h| *h == '<') && c[n - 2] != '<' {
            let ekor = [c[n - 2], c[n - 1]];
            c.truncate(28);
            c.resize(42, '<');
            c.extend(ekor);
        } else {
            catatan = Some(PANJANG_LAIN);
        }
    }
    if catatan.is_none() {
        for p in [42, 43] {
            c[p] = angka_dari(c[p]).unwrap_or(c[p]);
        }
        let pribadi_kosong = c[28..43].iter().all(|h| *h == '<');
        let gabungan = [&c[..10], &c[13..20], &c[21..43]].concat();
        let sah = lolos(&c) == [true; 3]
            && (pribadi_kosong || cocok(&c[28..42], c[42]))
            && cocok(&gabungan, c[43])
            && c.iter().all(|h| matches!(h, 'A'..='Z' | '0'..='9' | '<'))
            // Kewarganegaraan dan jenis kelamin tidak ikut dihitung.
            && c[10..13].iter().all(|h| !h.is_ascii_digit())
            && matches!(c[20], 'M' | 'F' | 'X' | '<');
        catatan = (!sah).then_some(PEMERIKSA);
    }
    (c.into_iter().collect(), catatan)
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
    "NIKIM",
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

/// Tanggal yang tercetak di halaman data, dengan bulan berupa huruf atau angka.
fn tanggal_cetak(teks: &str) -> Option<String> {
    tanggal_bulan(teks).or_else(|| cari_tanggal(teks).map(|t| t.isi))
}

/// "31-12-2020" menjadi "20201231", supaya bisa dibandingkan.
fn urut(tanggal: &str) -> String {
    tanggal.split('-').rev().collect()
}

/// Tanggal penerbitan sebaris dengan masa berlaku, yang sudah pasti dari kode bawah. Jadi masih
/// bisa dikenali bila labelnya salah baca, yang sering terjadi pada gambar kecil. Ikut
/// mengembalikan apakah masa berlaku yang tercetak ditemukan.
fn terbit_sebaris(kata: &[Kata], lahir: &str, berlaku: &str) -> (bool, Option<Nilai>) {
    let tanggal: Vec<(&Kata, String)> = kata
        .iter()
        .filter_map(|k| Some((k, tanggal_cetak(&k.isi)?)))
        .collect();
    let Some((acuan, _)) = tanggal.iter().find(|(_, t)| t == berlaku) else {
        return (false, None);
    };
    let mut calon = tanggal.iter().filter(|(k, t)| {
        (k.v() - acuan.v()).abs() < 0.8 * acuan.tinggi
            && urut(lahir) < urut(t)
            && urut(t) < urut(berlaku)
    });
    let nilai = match (calon.next(), calon.next()) {
        (Some((k, _)), None) => Some(nilai_dari(k)),
        _ => None,
    };
    (true, nilai)
}

/// Tanggal penerbitan tidak ada di kode bawah, jadi dicocokkan dengan masa berlakunya.
fn tanggal_terbit(nilai: Option<Nilai>, berlaku: &str) -> Field {
    let mut f = field("Tanggal Terbit", nilai);
    if f.nilai.is_empty() {
        return f;
    }
    match tanggal_cetak(&f.nilai) {
        Some(t) => {
            if urut(&t) >= urut(berlaku) {
                f.catatan = Some("tidak cocok dengan masa berlaku");
            }
            f.nilai = t;
        }
        None => f.catatan = Some("format tanggal tidak wajar"),
    }
    f
}

/// Nomor registrasi paspor Indonesia, campuran huruf dan angka tanpa angka pemeriksa.
fn nomor_registrasi(nilai: Option<Nilai>) -> Field {
    let nilai = nilai.map(|n| Nilai {
        isi: inti(&n.isi),
        ..n
    });
    let mut f = field("Nomor Registrasi", nilai);
    let ada = |jenis: fn(&char) -> bool| f.nilai.chars().any(|c| jenis(&c));
    let wajar = f.nilai.len() >= 10 && ada(char::is_ascii_digit) && ada(char::is_ascii_alphabetic);
    if !f.nilai.is_empty() && !wajar {
        f.catatan = Some("format nomor tidak wajar");
    }
    f
}

/// Nomor Induk Keimigrasian, di sebelah labelnya, dan apakah labelnya terbaca.
fn nikim(kata: &[Kata]) -> (bool, Field) {
    const NAMA: &str = "NIKIM";
    let sisa = |k: &Kata| {
        let isi = inti(&k.isi);
        let label: String = isi.chars().take(NAMA.len()).map(huruf_dari).collect();
        (label == NAMA).then(|| isi.chars().skip(NAMA.len()).collect::<String>())
    };
    let Some((lab, isi)) = kata.iter().find_map(|k| Some((k, sisa(k)?))) else {
        return (false, field(NAMA, None));
    };
    let nilai = if isi.is_empty() {
        kata.iter()
            .filter(|k| {
                k.kiri >= lab.kanan
                    && k.kiri < lab.kanan + 5.0 * lab.tinggi
                    && (k.v() - lab.v()).abs() < 0.5 * lab.tinggi
            })
            .min_by(|a, b| a.kiri.total_cmp(&b.kiri))
            .map(|k| Nilai {
                isi: inti(&k.isi),
                yakin: k.yakin,
            })
    } else {
        Some(Nilai {
            isi,
            yakin: lab.yakin,
        })
    };
    let mut f = field(NAMA, nilai);
    if !f.nilai.is_empty() {
        match f.nilai.chars().map(angka_dari).collect::<Option<String>>() {
            Some(a) => {
                if a.len() != 12 {
                    f.catatan = Some("jumlah angkanya bukan 12");
                } else if a != f.nilai {
                    f.catatan = Some(DIKOREKSI);
                }
                f.nilai = a;
            }
            None => f.catatan = Some("format nomor tidak wajar"),
        }
    }
    (true, f)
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
    let mut nama = field(
        "Nama",
        m.baris1.as_ref().and_then(|b| nilai(b.nama.clone())),
    );
    let tercetak = di_bawah(kata, &["NAMALENGKAP"]).1;
    if let Some(tercetak) = &tercetak
        && !nama.nilai.is_empty()
        && inti(&tercetak.isi) != inti(&nama.nilai)
    {
        nama.catatan = Some(NAMA_BEDA);
    }

    let mut baris1 = field(
        "MRZ Baris 1",
        m.baris1.as_ref().map(|b| Nilai {
            isi: b.isi.clone(),
            yakin: b.yakin,
        }),
    );
    if let Some(b) = &m.baris1 {
        // Kata-kata yang sama persis membuktikan "<" di antaranya tidak ada yang hilang.
        let sama = tercetak.is_some_and(|t| t.isi.to_uppercase() == b.nama);
        if nama.catatan == Some(NAMA_BEDA) {
            baris1.catatan = nama.catatan;
        } else if !b.pas && !sama {
            baris1.catatan = Some(PANJANG_LAIN);
        }
    }
    let (isi, catatan) = rapikan_baris2(c);
    let mut baris2 = field("MRZ Baris 2", nilai(isi));
    baris2.catatan = catatan;
    let warga = match ambil(10..13).as_str() {
        "IDN" => "INDONESIA".to_owned(),
        lain => lain.to_owned(),
    };
    let lahir = tanggal(13..19, true);
    let berlaku = tanggal(21..27, false);
    let (label_tempat, tempat) = di_bawah(kata, &["TEMPATLAHIR", "PLACEOFBIRTH"]);
    let (label_terbit, terbit) = di_bawah(
        kata,
        &["TGLPENGELUARAN", "TANGGALPENGELUARAN", "DATEOFISSUE"],
    );
    let (ada_berlaku, sebaris) = terbit_sebaris(kata, &lahir, &berlaku);
    let terbit = match terbit {
        Some(n) if tanggal_cetak(&n.isi).is_some() => Some(n),
        lain => sebaris.or(lain),
    };
    let (label_kantor, kantor) = di_bawah(kata, &["KANTORYANGMENGELUARKAN", ISSUING_OFFICE]);
    // Dua nomor ini hanya ada di paspor Indonesia.
    let (label_registrasi, registrasi) = di_bawah(kata, &["REGNO", "NOREG"]);
    let (label_nikim, nikim) = nikim(kata);

    let mut hasil = vec![
        periksa(field("Nomor Paspor", nilai(ambil(0..9))), nomor_sah),
        nama,
        field("Kewarganegaraan", nilai(warga)),
        field("Tempat Lahir", tempat),
        periksa(field("Tanggal Lahir", nilai(lahir)), lahir_sah),
        field("Jenis Kelamin", nilai(kelamin.to_owned())),
        tanggal_terbit(terbit, &berlaku),
        periksa(field("Berlaku Hingga", nilai(berlaku)), berlaku_sah),
        field("Kantor Penerbit", kantor),
        // Isian yang lebih baru ditaruh di akhir, supaya kolom Excel yang sudah dipakai orang
        // tidak bergeser.
        nomor_registrasi(registrasi),
        nikim,
    ];
    let boleh = [
        ("Tempat Lahir", label_tempat),
        ("Tanggal Terbit", label_terbit || ada_berlaku),
        ("Kantor Penerbit", label_kantor),
        ("Nomor Registrasi", label_registrasi),
        ("NIKIM", label_nikim),
    ];
    let curiga = ada_yang_hilang(&hasil, &boleh);
    tandai_kosong(&mut hasil, &boleh, curiga);
    hasil.extend([baris1, baris2]);
    hasil
}

fn tahun_ini() -> u32 {
    let detik = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    1970 + (detik / 31_556_952) as u32
}
