//! Kartu Keluarga: kepala kartu, tabel data diri (atas), dan tabel hubungan (bawah).
//!
//! Isi sel dikenali dari bentuknya (NIK, tanggal, kosakata baku) dan urutannya, bukan
//! dari letak judul kolom, karena judul kolom KK berhuruf sangat kecil.
//!
//! Isi sel yang panjang dilipat menjadi beberapa baris. Karena itu anggota tidak dicari per
//! baris teks, tetapi lewat jangkar yang selalu satu baris: NIK di tabel atas dan nomor urut
//! di tabel bawah. Teks lain ikut jangkar terdekat.

use std::collections::VecDeque;

use super::*;

const LABEL: DaftarLabel = &[
    ("kepala", &["Nama Kepala Keluarga", "Kepala Keluarga"]),
    ("alamat", &["Alamat"]),
    ("rtrw", &["RT/RW"]),
    ("pos", &["Kode Pos"]),
    ("desa", &["Desa/Kelurahan", "Kelurahan/Desa"]),
    ("kecamatan", &["Kecamatan"]),
    ("kota", &["Kabupaten/Kota"]),
    ("provinsi", &["Provinsi"]),
];

/// Semua isian anggota yang mungkin ada, berurutan. Golongan darah dan tanggal perkawinan
/// tidak ada di semua terbitan KK.
pub const KOLOM_ANGGOTA: &[&str] = &[
    "Nama",
    "NIK",
    "Jenis Kelamin",
    "Tempat Lahir",
    "Tanggal Lahir",
    "Agama",
    "Pendidikan",
    "Pekerjaan",
    "Golongan Darah",
    "Status Perkawinan",
    "Tanggal Perkawinan",
    "Hubungan Keluarga",
    "Kewarganegaraan",
    "Nama Ayah",
    "Nama Ibu",
];

const HUBUNGAN: &[&str] = &[
    "KEPALA KELUARGA",
    "SUAMI",
    "ISTRI",
    "ANAK",
    "MENANTU",
    "CUCU",
    "ORANG TUA",
    "MERTUA",
    "FAMILI LAIN",
    "PEMBANTU",
    "LAINNYA",
];

/// Ada teks tabel di dekat anggota ini yang tidak jelas miliknya siapa.
const TEKS_LEPAS: &str = "ada teks di dekatnya yang tidak masuk ke isian";

pub(super) fn urai(kata: &[Kata]) -> (Vec<Field>, Vec<Vec<Field>>) {
    let datar = datarkan(kata);

    // Baris anggota memuat NIK dan beberapa sel lain; nomor KK berdiri sendiri.
    let mut nik: Vec<&Kata> = datar
        .iter()
        .filter(|k| cari_nomor(&k.isi, 16..=16).is_some())
        .filter(|k| datar.iter().filter(|x| jarak(x, k) < 0.8).count() >= 4)
        .collect();
    nik.sort_by(|a, b| a.v().total_cmp(&b.v()));
    let mut atas: Vec<Jangkar> = nik
        .iter()
        .enumerate()
        .map(|(i, k)| Jangkar::baru(k, Some(i)))
        .collect();
    // Baris yang NIK-nya tidak terbaca tetap punya tempat, supaya isinya tidak terbawa ke
    // anggota di atas atau di bawahnya.
    for b in baris_datar(&datar) {
        if let Some(k) = baris_diri(&b).filter(|k| nik.iter().all(|n| jarak(k, n) > 0.7)) {
            atas.push(Jangkar::baru(k, None));
        }
    }
    if nik.is_empty() {
        return (kepala_kartu(kata), vec![]);
    }
    let bagian = Bagian::baru(&datar, atas);
    let mut anggota: Vec<Vec<Field>> = bagian
        .milik()
        .map(|(i, isi)| {
            let b = satukan(isi, Some(nik[i]));
            let i_nik = b.iter().position(|k| k.kiri >= nik[i].kiri).unwrap_or(0);
            data_diri(&b, i_nik)
        })
        .collect();
    for i in bagian.lepas(&datar) {
        tandai(&mut anggota[i], "Nama");
    }

    let v_akhir = nik.last().map_or(f32::INFINITY, |k| k.v());
    tabel_hubungan(&datar, v_akhir, &bagian.urutan(), &mut anggota);

    let v_atas = bagian.jangkar[0].v;
    let kepala: Vec<Kata> = kata
        .iter()
        .zip(&datar)
        .enumerate()
        .filter(|(i, (_, d))| d.v() < v_atas && bagian.pemilik[*i].is_none())
        .map(|(_, (k, _))| k.clone())
        .collect();
    (kepala_kartu(&kepala), anggota)
}

/// `urutan` adalah nomor urut tiap anggota di tabel atas, mulai dari 0. Nomornya melompat
/// bila ada anggota yang NIK-nya tidak terbaca.
fn tabel_hubungan(datar: &[Kata], v_akhir: f32, urutan: &[usize], anggota: &mut [Vec<Field>]) {
    let bawah: Vec<Kata> = datar.iter().filter(|k| k.v() > v_akhir).cloned().collect();
    // Nomor urut ada di kiri semua kolom lain.
    let kiri = bawah
        .iter()
        .filter(|k| baku(&k.isi, HUBUNGAN).is_some() || baku(&k.isi, STATUS_KAWIN).is_some())
        .map(|k| k.kiri)
        .fold(f32::INFINITY, f32::min);
    let mut calon: Vec<(&Kata, Option<usize>)> = bawah
        .iter()
        .filter(|k| k.kanan < kiri)
        .filter_map(|k| Some((k, Some(nomor_urut(&k.isi)?))))
        .collect();
    // Nomor urut kadang tidak terbaca; baris yang isinya jelas tetap dipakai.
    let tersusun = baris_datar(&bawah);
    for b in tersusun.iter().filter(|b| baris_hubungan(b)) {
        if let Some(k) = hubungan(b).map(|i| &b[i])
            && calon.iter().all(|(n, _)| jarak(k, n) > 0.7)
        {
            calon.push((k, None));
        }
    }
    calon.sort_by(|a, b| a.0.v().total_cmp(&b.0.v()));

    // Yang bukan baris anggota (baris kosong bernomor, angka di kaki kartu) dibuang dulu,
    // lalu teksnya dibagi ulang di antara yang tersisa.
    let jangkar = |calon: &[(&Kata, Option<usize>)]| {
        let j = calon.iter().enumerate();
        Bagian::baru(
            &bawah,
            j.map(|(i, (k, _))| Jangkar::baru(k, Some(i))).collect(),
        )
    };
    let sah: Vec<bool> = jangkar(&calon)
        .milik()
        .map(|(_, isi)| baris_hubungan(&satukan(isi, None)))
        .collect();
    let mut sah = sah.into_iter();
    calon.retain(|_| sah.next() == Some(true));
    if calon.is_empty() {
        return;
    }

    let bagian = jangkar(&calon);
    let isi: Vec<Vec<Kata>> = bagian.milik().map(|(_, isi)| satukan(isi, None)).collect();
    let kolom_ortu = kolom_orang_tua(&isi);
    let mut milik: Vec<Option<Vec<Field>>> = vec![None; anggota.len()];
    let mut tujuan: Vec<Option<usize>> = vec![];
    let utuh = isi.len() == urutan.last().map_or(0, |u| u + 1);
    for (ke, (b, (_, nomor))) in isi.iter().zip(&calon).enumerate() {
        // Nomor urut di kolom pertama paling pasti. Tanpa itu urutan baris hanya
        // dipercaya bila jumlahnya sama, atau bila tepat mengisi celah di antara
        // baris sebelum dan sesudahnya.
        let celah = || {
            let i = match ke {
                0 => 0,
                _ => tujuan[ke - 1]? + 1,
            };
            (calon.get(ke + 1)?.1 == Some(i + 1)).then_some(i)
        };
        let i = nomor.or(utuh.then_some(ke)).or_else(celah);
        if let Some(a) = i.and_then(|i| urutan.iter().position(|u| *u == i)) {
            milik[a] = Some(data_hubungan(b, kolom_ortu));
        }
        tujuan.push(i);
    }
    for (a, h) in anggota.iter_mut().zip(milik) {
        a.extend(h.unwrap_or_else(|| data_hubungan(&[], None)));
    }

    // Teks di sela baris, dan baris yang tidak punya anggota.
    let ada = |i: usize| urutan.iter().position(|u| Some(*u) == tujuan[i]);
    let mut perlu: Vec<usize> = bagian.lepas(&bawah).into_iter().filter_map(ada).collect();
    for i in (0..tujuan.len()).filter(|i| ada(*i).is_none()) {
        let dekat = (0..tujuan.len())
            .filter(|j| ada(*j).is_some())
            .min_by_key(|j| j.abs_diff(i));
        perlu.extend(dekat.and_then(ada));
    }
    for i in perlu {
        tandai(&mut anggota[i], "Hubungan Keluarga");
    }
    tanggal_perkawinan(anggota, bawah.iter());
}

/// Menandai satu isian tanpa menimpa alasan yang sudah ada.
fn tandai(anggota: &mut [Field], nama: &str) {
    if let Some(f) = anggota.iter_mut().find(|f| f.nama == nama) {
        f.catatan = f.catatan.or(Some(TEKS_LEPAS));
    }
}

// ---------------------------------------------------------------- baris tabel

/// Jarak tegak lurus dua teks dibanding tinggi hurufnya.
fn jarak(a: &Kata, b: &Kata) -> f32 {
    (a.v() - b.v()).abs() / a.tinggi.min(b.tinggi).max(1.0)
}

/// Membuat semua baris mendatar, supaya letak `v` bisa dibandingkan dari ujung ke ujung.
///
/// Tabel KK lebar dan barisnya rapat, jadi kemiringan kecil saja sudah menggeser ujung kanan
/// ke baris lain. Pada foto miring, garis yang sejajar bertemu di satu titik sehingga
/// kemiringannya berubah lurus menurut tinggi: `a + b * v`.
fn datarkan(kata: &[Kata]) -> Vec<Kata> {
    let tengah = |k: &Kata| (k.kiri + k.kanan) / 2.0;
    let acuan = kata.iter().map(tengah).sum::<f32>() / kata.len().max(1) as f32;
    let mut v: Vec<f32> = kata.iter().map(Kata::v).collect();
    for _ in 0..4 {
        // Kuadrat terkecil; teks panjang lebih berbobot karena kemiringannya lebih pasti.
        let (mut w, mut sv, mut ss) = (0.0, 0.0, 0.0);
        let contoh: Vec<(f32, f32, f32)> = kata
            .iter()
            .zip(&v)
            .filter(|(k, _)| k.kanan - k.kiri > 2.0 * k.tinggi)
            .map(|(k, v)| {
                let lebar = k.kanan - k.kiri;
                (lebar * lebar, *v, (k.v_kanan - k.v_kiri) / lebar)
            })
            .collect();
        for (bobot, v, s) in &contoh {
            w += bobot;
            sv += bobot * v;
            ss += bobot * s;
        }
        if w <= 0.0 {
            break;
        }
        let (sv, ss) = (sv / w, ss / w);
        let (mut atas, mut bawah) = (0.0, 0.0);
        for (bobot, v, s) in &contoh {
            atas += bobot * (v - sv) * (s - ss);
            bawah += bobot * (v - sv) * (v - sv);
        }
        let b = if bawah > 0.0 { atas / bawah } else { 0.0 };
        let a = ss - b * sv;
        for (v, k) in v.iter_mut().zip(kata) {
            let u = tengah(k) - acuan;
            *v = (k.v() - a * u) / (1.0 + b * u).max(0.5);
        }
    }
    kata.iter()
        .zip(v)
        .map(|(k, v)| Kata {
            v_kiri: v,
            v_kanan: v,
            ..k.clone()
        })
        .collect()
}

/// `baris` butuh urutan dari atas, dan pelurusan bisa mengubah urutannya.
fn baris_datar(kata: &[Kata]) -> Vec<Vec<Kata>> {
    let mut kata = kata.to_vec();
    kata.sort_by(|a, b| a.v().total_cmp(&b.v()));
    baris(kata)
}

struct Jangkar {
    v: f32,
    tinggi: f32,
    /// Kosong untuk baris yang ada, tetapi tidak bisa dipastikan milik siapa.
    nomor: Option<usize>,
}

impl Jangkar {
    fn baru(k: &Kata, nomor: Option<usize>) -> Self {
        Jangkar {
            v: k.v(),
            tinggi: k.tinggi,
            nomor,
        }
    }
}

/// Teks tabel yang sudah dibagi ke jangkar terdekat.
struct Bagian {
    jangkar: Vec<Jangkar>,
    /// Indeks jangkar untuk tiap teks.
    pemilik: Vec<Option<usize>>,
    isi: Vec<Vec<Kata>>,
}

impl Bagian {
    fn baru(kata: &[Kata], mut jangkar: Vec<Jangkar>) -> Self {
        jangkar.sort_by(|a, b| a.v.total_cmp(&b.v));
        // Jarak antarbaris yang paling rapat. Teks yang lebih jauh dari ini bukan lipatan.
        let rapat = jangkar
            .windows(2)
            .map(|j| j[1].v - j[0].v)
            .zip(&jangkar)
            .filter(|(celah, j)| *celah > j.tinggi)
            .map(|(celah, _)| celah)
            .fold(f32::INFINITY, f32::min);
        let mut isi = vec![vec![]; jangkar.len()];
        let mut pemilik = vec![None; kata.len()];
        for (tempat, k) in pemilik.iter_mut().zip(kata) {
            let mut dekat: Vec<(f32, usize)> = jangkar
                .iter()
                .enumerate()
                .map(|(i, j)| ((j.v - k.v()).abs(), i))
                .collect();
            dekat.sort_by(|a, b| a.0.total_cmp(&b.0));
            let Some(&(d, i)) = dekat.first() else {
                break;
            };
            let j = &jangkar[i];
            let batas = if rapat.is_finite() {
                0.65 * rapat
            } else {
                1.5 * j.tinggi
            };
            let di_tepi = (i == 0 && k.v() < j.v) || (i + 1 == jangkar.len() && k.v() > j.v);
            if d > batas || (di_tepi && d > 0.5 * j.tinggi && judul_kolom(&k.isi)) {
                continue;
            }
            let mut k = k.clone();
            // Hampir sama dekatnya dengan baris sebelah: tetap diisi, tetapi minta diperiksa.
            if dekat.get(1).is_some_and(|(d2, _)| d2 - d < 0.25 * k.tinggi) {
                k.yakin = 0.0;
            }
            *tempat = Some(i);
            isi[i].push(k);
        }
        Bagian {
            jangkar,
            pemilik,
            isi,
        }
    }

    /// Nomor urut (mulai dari 0) tiap baris yang jelas pemiliknya. Nomor yang tercetak
    /// dipakai bila masuk akal; bila tidak, letak barisnya yang dihitung.
    fn urutan(&self) -> Vec<usize> {
        let baris = self.jangkar.iter().zip(&self.isi).enumerate();
        let baris: Vec<(usize, Option<usize>)> = baris
            .filter(|(_, (j, _))| j.nomor.is_some())
            .map(|(i, (_, isi))| {
                let kiri = isi.iter().min_by(|a, b| a.kiri.total_cmp(&b.kiri));
                (i, kiri.and_then(|k| nomor_urut(&k.isi)))
            })
            .collect();
        let mut hasil: Vec<usize> = vec![];
        for (letak, tercetak) in &baris {
            let minimal = hasil.last().map_or(*letak, |u| (u + 1).max(*letak));
            match tercetak {
                Some(n) if *n < minimal => return baris.iter().map(|(i, _)| *i).collect(),
                Some(n) => hasil.push(*n),
                None => hasil.push(minimal),
            }
        }
        hasil
    }

    /// Isi tiap baris yang jelas nomornya.
    fn milik(&self) -> impl Iterator<Item = (usize, &[Kata])> {
        let isi = self.jangkar.iter().zip(&self.isi);
        isi.filter_map(|(j, isi)| Some((j.nomor?, isi.as_slice())))
    }

    /// Nomor yang paling dekat dengan tiap teks tabel yang tidak punya tempat.
    fn lepas(&self, kata: &[Kata]) -> Vec<usize> {
        let (Some(awal), Some(akhir)) = (self.jangkar.first(), self.jangkar.last()) else {
            return vec![];
        };
        let sisa = kata.iter().zip(&self.pemilik).filter(|(k, p)| match p {
            Some(i) => self.jangkar[*i].nomor.is_none(),
            None => (awal.v..=akhir.v).contains(&k.v()),
        });
        sisa.filter(|(k, _)| inti(&k.isi).len() >= 2 && nomor_urut(&k.isi).is_none())
            .filter_map(|(k, _)| {
                let bernomor = self.jangkar.iter().filter(|j| j.nomor.is_some());
                bernomor
                    .min_by(|a, b| (a.v - k.v()).abs().total_cmp(&(b.v - k.v()).abs()))?
                    .nomor
            })
            .collect()
    }
}

/// Judul kolom dan nomornya, "(3)". Isi KK selalu berhuruf besar.
fn judul_kolom(isi: &str) -> bool {
    let kecil = isi.chars().filter(|c| c.is_lowercase()).count();
    inti(isi).chars().count() <= 2 || kecil * 2 > isi.chars().filter(|c| c.is_alphabetic()).count()
}

/// Baris tabel atas dikenali dari isinya, untuk baris yang NIK-nya tidak terbaca.
fn baris_diri(b: &[Kata]) -> Option<&Kata> {
    let cocok = [
        b.iter().find(|k| baku(&k.isi, KELAMIN).is_some()),
        b.iter().find(|k| cari_tanggal(&k.isi).is_some()),
        b.iter().find(|k| baku(&k.isi, AGAMA).is_some()),
    ];
    let mut cocok = cocok.into_iter().flatten();
    let pertama = cocok.next()?;
    cocok.next().map(|_| pertama)
}

/// Menyatukan sel yang terlipat, lalu mengurutkan sel dari kiri. Semua teks di kiri NIK
/// adalah nama.
fn satukan(isi: &[Kata], nik: Option<&Kata>) -> Vec<Kata> {
    let mut sel: Vec<Vec<Kata>> = vec![];
    let (nama, lain): (Vec<Kata>, Vec<Kata>) = isi
        .iter()
        .cloned()
        .partition(|k| nik.is_some_and(|n| k.kiri < n.kiri) && nomor_urut(&k.isi).is_none());
    if !nama.is_empty() {
        sel.push(nama);
    }
    for k in lain {
        // Sekolom bila bertumpuk ke samping, tetapi berbeda baris.
        let sekolom = |m: &Kata| {
            let tumpuk = m.kanan.min(k.kanan) - m.kiri.max(k.kiri);
            let sempit = (m.kanan - m.kiri).min(k.kanan - k.kiri);
            jarak(m, &k) > 0.5 && tumpuk > (0.3 * k.tinggi).min(0.5 * sempit)
        };
        let (mut kena, sisa): (Vec<_>, Vec<_>) = sel
            .into_iter()
            .partition(|s| nik.is_none_or(|n| s[0].kiri >= n.kiri) && s.iter().any(sekolom));
        sel = sisa;
        kena.push(vec![k]);
        sel.push(kena.concat());
    }
    let mut hasil: Vec<Kata> = sel.into_iter().filter_map(satu_sel).collect();
    hasil.sort_by(|a, b| a.kiri.total_cmp(&b.kiri));
    hasil
}

/// Menyambung isi satu sel dari atas ke bawah.
fn satu_sel(isi: Vec<Kata>) -> Option<Kata> {
    let baris = baris_datar(&isi);
    // Dua teks sebaris yang berjauhan berarti dua kolom ikut tersambung oleh teks di
    // atas atau di bawahnya.
    let campur = baris.len() > 1
        && baris
            .iter()
            .any(|b| b.windows(2).any(|k| k[1].kiri - k[0].kanan > k[0].tinggi));
    let mut hasil = baris.into_iter().flatten().reduce(|a, b| {
        // Lipatan setelah garis miring atau tanda hubung tidak memakai spasi:
        // "TAMAT SD/" dan "SEDERAJAT".
        let rapat = a.isi.ends_with(['/', '-']) || b.isi.starts_with('/');
        Kata {
            isi: format!("{}{}{}", a.isi, if rapat { "" } else { " " }, b.isi),
            yakin: a.yakin.min(b.yakin),
            kiri: a.kiri.min(b.kiri),
            kanan: a.kanan.max(b.kanan),
            ..a
        }
    })?;
    if campur {
        hasil.yakin = 0.0;
    }
    Some(hasil)
}

// ---------------------------------------------------------------- isi
fn nomor_urut(isi: &str) -> Option<usize> {
    let n: usize = bersih(isi).parse().ok()?;
    (1..=20).contains(&n).then(|| n - 1)
}

fn kepala_kartu(kata: &[Kata]) -> Vec<Field> {
    static AWALAN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^N[o0]\s*[.:]*\s*").unwrap());
    let tabel = Tabel::bebas(kata, LABEL);
    let nomor = field_nomor(
        "Nomor KK",
        kata.iter().map(|k| Nilai {
            isi: AWALAN.replace(&k.isi, "").into_owned(),
            yakin: k.yakin,
        }),
        16..=16,
    );
    let mut pos = field("Kode Pos", tabel.ambil("pos"));
    if !pos.nilai.is_empty() {
        match cari_nomor(&pos.nilai, 5..=5) {
            Some((n, _)) => pos.nilai = n,
            None => pos.catatan = Some("bukan 5 digit"),
        }
    }
    let mut hasil = vec![
        nomor,
        field("Kepala Keluarga", tabel.ambil("kepala")),
        field_alamat(tabel.ambil_berbaris("alamat", "rtrw")),
        field_rtrw(tabel.ambil("rtrw")),
        field("Desa/Kelurahan", tabel.ambil("desa")),
        field("Kecamatan", tabel.ambil("kecamatan")),
        field("Kabupaten/Kota", tabel.ambil("kota")),
        pos,
        field("Provinsi", tabel.ambil("provinsi")),
    ];
    let boleh = [("Kode Pos", tabel.ada("pos"))];
    let curiga = ada_yang_hilang(&hasil, &boleh);
    tandai_kosong(&mut hasil, &boleh, curiga);
    hasil
}

/// Satu baris tabel atas: No, Nama, NIK, Kelamin, Tempat, Tanggal, Agama,
/// Pendidikan, Pekerjaan, dan kadang Golongan Darah.
fn data_diri(b: &[Kata], i_nik: usize) -> Vec<Field> {
    static NOMOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,2}[\s.]+").unwrap());
    static KELAMIN_AWAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(LAKI\s*-?\s*LAKI|PEREMPUAN)\s+").unwrap());

    let nama = gabung(
        b[..i_nik]
            .iter()
            .filter(|k| nomor_urut(&k.isi).is_none())
            .map(|k| Nilai {
                isi: NOMOR.replace(&k.isi, "").into_owned(),
                yakin: k.yakin,
            }),
    );
    let mut nik = field_nomor("NIK", [nilai_dari(&b[i_nik])], 16..=16);

    let mut antre: VecDeque<Nilai> = b[i_nik + 1..]
        .iter()
        .map(nilai_dari)
        .filter(|n| !n.isi.is_empty())
        .collect();
    let (mut kelamin, mut tanggal, mut agama, mut darah) = (None, None, None, None);
    let mut tempat: Vec<Nilai> = vec![];
    let mut sisa: Vec<Nilai> = vec![];
    while let Some(mut n) = antre.pop_front() {
        if kelamin.is_none() && baku(&n.isi, KELAMIN).is_some() {
            kelamin = Some(n);
        } else if let Some(c) = KELAMIN_AWAL.captures(&n.isi).filter(|_| kelamin.is_none()) {
            // Dua sel terbaca sebagai satu teks.
            kelamin = Some(Nilai {
                isi: c[1].to_owned(),
                yakin: n.yakin,
            });
            let ekor = n.isi[c[0].len()..].to_owned();
            antre.push_front(Nilai { isi: ekor, ..n });
        } else if let Some(t) = cari_tanggal(&n.isi).filter(|_| tanggal.is_none()) {
            let ekor = bersih(&n.isi[t.akhir..]).to_owned();
            if !ekor.is_empty() {
                antre.push_front(Nilai {
                    isi: ekor,
                    yakin: n.yakin,
                });
            }
            let depan = bersih(&n.isi[..t.mulai]).to_owned();
            if !depan.is_empty() {
                tempat.push(Nilai {
                    isi: depan,
                    yakin: n.yakin,
                });
            }
            n.isi = n.isi[t.mulai..t.akhir].to_owned();
            tanggal = Some(n);
        } else if tanggal.is_none() {
            tempat.push(n);
        } else if agama.is_none() && sisa.is_empty() && baku(&n.isi, AGAMA).is_some() {
            agama = Some(n);
        } else if sisa.len() >= 2
            && matches!(
                inti(&n.isi).as_str(),
                "A" | "B" | "AB" | "O" | "0" | "TIDAKTAHU"
            )
        {
            darah = Some(n);
        } else {
            sisa.push(n);
        }
    }

    let mut kelamin = field_baku("Jenis Kelamin", kelamin, KELAMIN);
    let mut tanggal = field_tanggal("Tanggal Lahir", tanggal);
    cek_silang(&mut nik, &mut tanggal, &mut kelamin);
    let mut sisa = sisa.into_iter();
    let pendidikan = sisa.next();
    let mut hasil = vec![
        field("Nama", nama),
        nik,
        kelamin,
        field("Tempat Lahir", gabung(tempat)),
        tanggal,
        field_baku("Agama", agama, AGAMA),
        field("Pendidikan", pendidikan),
        field("Pekerjaan", gabung(sisa)),
    ];
    if darah.is_some() {
        hasil.push(field("Golongan Darah", darah));
    }
    hasil
}

fn hubungan(b: &[Kata]) -> Option<usize> {
    b.iter().position(|k| baku(&k.isi, HUBUNGAN).is_some())
}

/// Kolom Tanggal Perkawinan hanya ada di KK terbitan baru. Di KK lama isiannya dibuang,
/// di KK baru yang kosong ditandai bila perkawinannya tercatat.
fn tanggal_perkawinan<'a>(anggota: &mut [Vec<Field>], bawah: impl Iterator<Item = &'a Kata>) {
    const NAMA: &str = "Tanggal Perkawinan";
    let nilai = |a: &[Field], nama: &str| {
        a.iter()
            .find(|f| f.nama == nama)
            .map_or(String::new(), |f| f.nilai.clone())
    };
    // Judul kolomnya dua: "Status Perkawinan" dan "Tanggal Perkawinan". Status
    // "KAWIN TERCATAT" juga baru dikenal sejak kolom itu ada.
    let judul: usize = bawah
        .map(|k| inti(&k.isi).matches("PERKAWINAN").count())
        .sum();
    let ada = judul >= 2
        || anggota.iter().any(|a| {
            !nilai(a, NAMA).is_empty() || nilai(a, "Status Perkawinan").contains("TERCATAT")
        });
    for a in anggota {
        if !ada {
            a.retain(|f| f.nama != NAMA);
        } else if nilai(a, "Status Perkawinan") == "KAWIN TERCATAT"
            && let Some(f) = a.iter_mut().find(|f| f.nama == NAMA && f.nilai.is_empty())
        {
            f.catatan = Some(TIDAK_TERBACA);
        }
    }
}

/// Baris anggota di tabel bawah. Kaki kartu juga memuat "Kepala Keluarga" (lembar arsip
/// dan tanda tangan), tetapi tanpa status perkawinan atau kewarganegaraan.
fn baris_hubungan(b: &[Kata]) -> bool {
    let ada = |bagian: &[Kata], daftar| bagian.iter().any(|k| baku(&k.isi, daftar).is_some());
    hubungan(b).is_some_and(|i| ada(&b[..i], STATUS_KAWIN) || ada(&b[i + 1..], &["WNI", "WNA"]))
}

/// Nama orang tua di satu baris: teks setelah kolom hubungan yang bukan
/// kewarganegaraan, tanda hubung, atau nomor dokumen.
fn orang_tua(b: &[Kata]) -> Vec<&Kata> {
    let Some(i) = hubungan(b) else {
        return vec![];
    };
    b[i + 1..]
        .iter()
        .filter(|k| {
            inti(&k.isi).len() >= 2
                && !k.isi.chars().any(|c| c.is_ascii_digit())
                && !matches!(inti(&k.isi).as_str(), "WNI" | "WNA")
        })
        .collect()
}

/// Letak kolom (ayah, ibu), diambil dari baris yang keduanya terbaca.
fn kolom_orang_tua(bawah: &[Vec<Kata>]) -> Option<(f32, f32)> {
    bawah.iter().find_map(|b| match orang_tua(b)[..] {
        [.., ayah, ibu] => Some((ayah.kiri, ibu.kiri)),
        _ => None,
    })
}

/// Satu baris tabel bawah: Status, Tanggal Perkawinan, Hubungan, Kewarganegaraan,
/// dokumen imigrasi, Ayah, Ibu.
fn data_hubungan(b: &[Kata], kolom: Option<(f32, f32)>) -> Vec<Field> {
    let i = hubungan(b);
    let depan = &b[..i.unwrap_or(0)];
    let cari = |bagian: &[Kata], daftar: &[&'static str]| {
        bagian
            .iter()
            .find(|k| baku(&k.isi, daftar).is_some())
            .map(nilai_dari)
    };
    let (ayah, ibu) = match orang_tua(b)[..] {
        [.., a, i] => (Some(nilai_dari(a)), Some(nilai_dari(i))),
        [satu] => match kolom {
            Some((ka, ki)) if (satu.kiri - ka).abs() <= (satu.kiri - ki).abs() => {
                (Some(nilai_dari(satu)), None)
            }
            Some(_) => (None, Some(nilai_dari(satu))),
            None => (None, None),
        },
        [] => (None, None),
    };
    let tanggal = depan
        .iter()
        .find(|k| cari_tanggal(&k.isi).is_some())
        .map(nilai_dari);
    vec![
        field_baku("Status Perkawinan", cari(depan, STATUS_KAWIN), STATUS_KAWIN),
        opsional(field_tanggal("Tanggal Perkawinan", tanggal)),
        field_baku("Hubungan Keluarga", i.map(|i| nilai_dari(&b[i])), HUBUNGAN),
        field_baku(
            "Kewarganegaraan",
            cari(&b[i.map_or(0, |i| i + 1)..], &["WNI", "WNA"]),
            &["WNI", "WNA"],
        ),
        field("Nama Ayah", ayah),
        field("Nama Ibu", ibu),
    ]
}
