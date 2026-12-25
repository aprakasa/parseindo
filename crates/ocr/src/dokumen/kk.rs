//! Kartu Keluarga: kepala kartu, tabel data diri (atas), dan tabel hubungan (bawah).
//!
//! Isi sel dikenali dari bentuknya (NIK, tanggal, kosakata baku) dan urutannya, bukan
//! dari letak judul kolom, karena judul kolom KK berhuruf sangat kecil.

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

pub(super) fn urai(kata: &[Kata]) -> (Vec<Field>, Vec<Vec<Field>>) {
    let semua = baris(kata.to_vec());
    let nik = |b: &[Kata]| b.iter().position(|k| cari_nomor(&k.isi, 16..=16).is_some());

    // Baris anggota memuat NIK dan beberapa sel lain; nomor KK berdiri sendiri.
    let atas: Vec<&Vec<Kata>> = semua
        .iter()
        .filter(|b| b.len() >= 4 && nik(b).is_some())
        .collect();
    let v_atas = atas.first().map_or(f32::INFINITY, |b| puncak(b));
    let v_akhir = atas.last().map_or(f32::INFINITY, |b| puncak(b));
    let bawah: Vec<&Vec<Kata>> = semua
        .iter()
        .filter(|b| puncak(b) > v_akhir && baris_hubungan(b))
        .collect();

    let mut anggota: Vec<Vec<Field>> = atas
        .iter()
        .filter_map(|b| Some(data_diri(b, nik(b)?)))
        .collect();
    if !bawah.is_empty() {
        let kolom_ortu = kolom_orang_tua(&bawah);
        let mut milik: Vec<Option<Vec<Field>>> = vec![None; anggota.len()];
        let nomor: Vec<Option<usize>> = bawah
            .iter()
            .map(|b| b.first().and_then(|k| nomor_urut(&k.isi)))
            .collect();
        let mut sebelumnya = None;
        for (urutan, b) in bawah.iter().enumerate() {
            // Nomor urut di kolom pertama paling pasti. Tanpa itu urutan baris hanya
            // dipercaya bila jumlahnya sama, atau bila tepat mengisi celah di antara
            // baris sebelum dan sesudahnya.
            let celah = || {
                let i = if urutan == 0 { 0 } else { sebelumnya? + 1 };
                (nomor.get(urutan + 1) == Some(&Some(i + 1))).then_some(i)
            };
            let i = nomor[urutan]
                .or((bawah.len() == anggota.len()).then_some(urutan))
                .or_else(celah);
            sebelumnya = i;
            if let Some(tempat) = i.and_then(|i| milik.get_mut(i)) {
                *tempat = Some(data_hubungan(b, kolom_ortu));
            }
        }
        for (a, h) in anggota.iter_mut().zip(milik) {
            a.extend(h.unwrap_or_else(|| data_hubungan(&[], None)));
        }
        let judul = kata.iter().filter(|k| k.v() > v_akhir);
        tanggal_perkawinan(&mut anggota, judul);
    }

    let kepala: Vec<Kata> = kata.iter().filter(|k| k.v() < v_atas).cloned().collect();
    (kepala_kartu(&kepala), anggota)
}

fn puncak(b: &[Kata]) -> f32 {
    b.iter().map(Kata::v).fold(f32::INFINITY, f32::min)
}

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
fn kolom_orang_tua(bawah: &[&Vec<Kata>]) -> Option<(f32, f32)> {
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
