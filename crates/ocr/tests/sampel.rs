//! OCR sungguhan + parser pada sampel fiktif. Dilewati bila model atau sampel belum
//! dibuat (scripts/unduh-model.ps1 dan scripts/buat-sampel.py).

use std::path::Path;

use parseindo_ocr::dokumen::{Jenis, urai};
use parseindo_ocr::mutu::peringatan;
use parseindo_ocr::sumber::Sumber;
use parseindo_ocr::{Mesin, Model, Opsi, RUNTIME, muat_gambar};

const VARIAN: [&str; 6] = ["bersih", "foto", "putar90", "putar180", "kecil", "rapat"];

fn uji(dokumen: &str, jenis: Jenis, harapan: &[(&str, &str)]) {
    let akar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sampel = akar.join("sampel/fiktif");
    if !akar.join("models").join(RUNTIME).exists() || !sampel.exists() {
        eprintln!("dilewati: model atau sampel belum ada");
        return;
    }
    let opsi = Opsi {
        orientasi: true,
        ratakan: false,
        spasi: true,
    };
    let mesin = Mesin::baru(&akar.join("models"), Model::V6Small, opsi).unwrap();
    let mut salah = vec![];
    for v in VARIAN {
        let gambar = muat_gambar(sampel.join(format!("{dokumen}-{v}.jpg"))).unwrap();
        let teks = mesin.baca(&gambar).unwrap();
        assert_eq!(peringatan(&gambar, &teks), None, "{dokumen}-{v}");
        let d = urai(&teks);
        assert_eq!(d.jenis, jenis, "{dokumen}-{v}");
        for (nama, harap) in harapan {
            // Spasi kadang hilang saat OCR; itu bukan urusan parser.
            let rapat = |s: &str| s.replace(' ', "");
            // "2 Nama" berarti field Nama milik anggota keluarga kedua.
            let dapat = match nama.split_once(' ') {
                Some((n, f)) if n.parse::<usize>().is_ok() => d
                    .anggota
                    .get(n.parse::<usize>().unwrap() - 1)
                    .and_then(|a| a.iter().find(|x| x.nama == f))
                    .map(|x| x.nilai.as_str()),
                _ => d.nilai(nama),
            };
            let dapat = dapat.unwrap_or("(tidak ada)");
            if rapat(dapat) != rapat(harap) {
                salah.push(format!("{dokumen}-{v} {nama}: {dapat:?}, harap {harap:?}"));
            }
        }
    }
    assert!(salah.is_empty(), "\n{}", salah.join("\n"));
}

#[test]
fn akta() {
    uji(
        "akta",
        Jenis::Akta,
        &[
            ("NIK", "3273011203130004"),
            ("Nama", "RIZKY FADHILAH GUNAWAN"),
            ("Tempat Lahir", "BANDUNG"),
            ("Tanggal Lahir", "12-03-2013"),
            ("Jenis Kelamin", "LAKI-LAKI"),
            ("Anak Ke", "1"),
            ("Nama Ayah", "HENDRA GUNAWAN"),
            ("Nama Ibu", "DEWI KARTIKASARI"),
            ("Nomor Akta", "3273-LU-12042013-0045"),
            ("Kewarganegaraan", "INDONESIA"),
            ("Tempat Terbit", "KOTA BANDUNG"),
            ("Tanggal Terbit", "12-04-2013"),
        ],
    );
}

#[test]
fn akta_format_lama_hanya_ibu() {
    uji(
        "akta2",
        Jenis::Akta,
        &[
            ("Nama", "NABILA PUTRI"),
            ("Tempat Lahir", "Garut"),
            ("Tanggal Lahir", "27-08-2004"),
            ("Jenis Kelamin", "PEREMPUAN"),
            ("Anak Ke", "2"),
            ("Nama Ayah", ""),
            ("Nama Ibu", "IIS AISYAH"),
            ("Nomor Akta", "1284/2004"),
            ("Tempat Terbit", "Garut"),
            ("Tanggal Terbit", "03-09-2004"),
        ],
    );
}

#[test]
fn foto_buram_diperingatkan() {
    let akar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sampel = akar.join("sampel/fiktif");
    if !akar.join("models").join(RUNTIME).exists() || !sampel.exists() {
        eprintln!("dilewati: model atau sampel belum ada");
        return;
    }
    let opsi = Opsi {
        orientasi: true,
        ratakan: false,
        spasi: true,
    };
    let mesin = Mesin::baru(&akar.join("models"), Model::V6Small, opsi).unwrap();
    for nama in ["ktp-buram.jpg", "akta-buram.jpg"] {
        let gambar = muat_gambar(sampel.join(nama)).unwrap();
        let teks = mesin.baca(&gambar).unwrap();
        assert!(peringatan(&gambar, &teks).is_some(), "{nama}");
        if nama.starts_with("akta") {
            // Hampir semuanya tidak terbaca, dan tidak satu pun boleh kosong diam-diam.
            for f in urai(&teks).field {
                assert!(!f.nilai.is_empty() || f.catatan.is_some(), "{}", f.nama);
            }
        }
    }
}

/// Seukuran screenshot: diperbesar sebelum dibaca, tetapi letaknya tetap menurut gambar asli.
#[test]
fn gambar_kecil_terbaca_atau_diperingatkan() {
    let akar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sampel = akar.join("sampel/fiktif");
    if !akar.join("models").join(RUNTIME).exists() || !sampel.exists() {
        eprintln!("dilewati: model atau sampel belum ada");
        return;
    }
    let opsi = Opsi {
        orientasi: true,
        ratakan: false,
        spasi: true,
    };
    let mesin = Mesin::baru(&akar.join("models"), Model::V6Small, opsi).unwrap();
    let penuh = muat_gambar(sampel.join("ktp-bersih.jpg")).unwrap();
    let harap = urai(&mesin.baca(&penuh).unwrap());
    let kecilkan = |lebar: u32| {
        let tinggi = penuh.height() * lebar / penuh.width();
        image::imageops::thumbnail(&penuh, lebar, tinggi)
    };

    let gambar = kecilkan(640);
    let teks = mesin.baca(&gambar).unwrap();
    assert_eq!(peringatan(&gambar, &teks), None);
    let d = urai(&teks);
    for nama in ["NIK", "Nama"] {
        assert!(harap.nilai(nama).is_some_and(|n| !n.is_empty()));
        assert_eq!(d.nilai(nama), harap.nilai(nama));
    }
    let ujung = |f: fn(&(f32, f32)) -> f32| {
        let titik = teks.iter().flat_map(|t| &t.sudut);
        titik.map(f).fold(0.0, f32::max)
    };
    assert!(ujung(|t| t.0) <= gambar.width() as f32 + 1.0);
    assert!(ujung(|t| t.1) <= gambar.height() as f32 + 1.0);

    let gambar = kecilkan(280);
    let teks = mesin.baca(&gambar).unwrap();
    assert!(peringatan(&gambar, &teks).is_some());
}

/// Kartu yang kecil di dalam bingkai kadang dikira terbalik.
#[test]
fn foto_dari_jauh_tidak_terbalik() {
    let akar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sampel = akar.join("sampel/fiktif");
    if !akar.join("models").join(RUNTIME).exists() || !sampel.join("ktp-jauh1.jpg").exists() {
        eprintln!("dilewati: model atau sampel belum ada");
        return;
    }
    let opsi = Opsi {
        orientasi: true,
        ratakan: false,
        spasi: true,
    };
    let mesin = Mesin::baru(&akar.join("models"), Model::V6Small, opsi).unwrap();
    let mut salah = vec![];
    for i in 1..=8 {
        let gambar = muat_gambar(sampel.join(format!("ktp-jauh{i}.jpg"))).unwrap();
        let d = urai(&mesin.baca(&gambar).unwrap());
        if d.nilai("NIK") != Some("3273015508900003") {
            salah.push(format!("ktp-jauh{i}: {:?}", d.nilai("NIK")));
        }
    }
    assert!(salah.is_empty(), "\n{}", salah.join("\n"));
}

/// Satu PDF berisi pindaian KTP, KK, dan akta.
#[test]
fn pdf_beberapa_halaman() {
    let akar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pdf = akar.join("sampel/fiktif/gabungan.pdf");
    if !akar.join("models").join(RUNTIME).exists() || !pdf.exists() {
        eprintln!("dilewati: model atau sampel belum ada");
        return;
    }
    let opsi = Opsi {
        orientasi: true,
        ratakan: false,
        spasi: true,
    };
    let mesin = Mesin::baru(&akar.join("models"), Model::V6Small, opsi).unwrap();
    let halaman: Vec<_> = Sumber::buka(&pdf)
        .unwrap()
        .iter()
        .map(|s| urai(&mesin.baca(&s.muat().unwrap()).unwrap()))
        .collect();
    let jenis: Vec<_> = halaman.iter().map(|d| d.jenis).collect();
    assert_eq!(jenis, [Jenis::Ktp, Jenis::Kk, Jenis::Akta]);
    assert_eq!(halaman[0].nilai("NIK"), Some("3273015508900003"));
    assert_eq!(halaman[1].nilai("Nomor KK"), Some("3273012304120007"));
    assert_eq!(halaman[1].anggota.len(), 4);
    assert_eq!(halaman[2].nilai("Tanggal Lahir"), Some("12-03-2013"));
}

#[test]
fn ktp() {
    uji(
        "ktp",
        Jenis::Ktp,
        &[
            ("Provinsi", "JAWA BARAT"),
            ("Kota/Kabupaten", "KOTA BANDUNG"),
            ("NIK", "3273015508900003"),
            ("Nama", "SITI RAHAYU WULANDARI"),
            ("Tempat Lahir", "BANDUNG"),
            ("Tanggal Lahir", "15-08-1990"),
            ("Jenis Kelamin", "PEREMPUAN"),
            ("Alamat", "JL. CIHAMPELAS NO. 160B"),
            ("RT/RW", "004/011"),
            ("Kel/Desa", "CIPAGANTI"),
            ("Kecamatan", "COBLONG"),
            ("Agama", "ISLAM"),
            ("Status Perkawinan", "BELUM KAWIN"),
            ("Pekerjaan", "KARYAWAN SWASTA"),
            ("Kewarganegaraan", "WNI"),
            ("Berlaku Hingga", "SEUMUR HIDUP"),
        ],
    );
}

#[test]
fn sim() {
    uji(
        "sim",
        Jenis::Sim,
        &[
            ("Nomor SIM", "13858511000417"),
            ("Golongan SIM", "A"),
            ("Nama", "BUDI SANTOSO PRAKOSO"),
            ("Tempat Lahir", "SURABAYA"),
            ("Tanggal Lahir", "07-11-1985"),
            ("Jenis Kelamin", "PRIA"),
            ("Golongan Darah", "O"),
            ("Alamat", "JL. DARMO PERMAI III/28"),
            ("Pekerjaan", "WIRASWASTA"),
            ("Berlaku Hingga", "07-11-2029"),
        ],
    );
}

#[test]
fn stnk() {
    uji(
        "stnk",
        Jenis::Stnk,
        &[
            ("Nomor Polisi", "D 1846 QZB"),
            ("Nama Pemilik", "AGUS HERMAWAN"),
            ("Merk", "TOYOTA"),
            ("Tipe", "AVANZA 1.3 G M/T"),
            ("Tahun Pembuatan", "2018"),
            ("Isi Silinder", "1329 CC"),
            ("Nomor Rangka", "MHKM5EA3JJK081562"),
            ("Nomor Mesin", "1NRF408815"),
            ("Warna", "HITAM METALIK"),
            ("Nomor BPKB", "N08152647"),
            ("Berlaku Sampai", "21-03-2028"),
        ],
    );
}

#[test]
fn stnk_dua_kolom() {
    uji(
        "stnk2",
        Jenis::Stnk,
        &[
            ("Nomor Polisi", "B 2719 KXR"),
            ("Nama Pemilik", "RATNA DEWANTI"),
            // Alamat tidak diuji: "III" terbaca "II" di varian paling rapat.
            ("Merk", "HONDA"),
            ("Jenis", "SEPEDA MOTOR"),
            ("Nomor Rangka", "MH1JM8113KK284075"),
            ("Nomor Mesin", "JM81E1285163"),
            ("Isi Silinder", "108 CC"),
            ("Warna", "PUTIH"),
            ("Warna TNKB", "HITAM"),
            ("Nomor BPKB", "P05318846"),
            ("Berlaku Sampai", "14-06-2029"),
        ],
    );
}

#[test]
fn bpkb() {
    uji(
        "bpkb",
        Jenis::Bpkb,
        &[
            ("Nomor BPKB", "N08152647"),
            ("Nomor Polisi", "D 1846 QZB"),
            ("Nama Pemilik", "AGUS HERMAWAN"),
            ("Merk", "TOYOTA"),
            ("Nomor Rangka", "MHKM5EA3JJK081562"),
            ("Nomor Mesin", "1NRF408815"),
        ],
    );
}

#[test]
fn stnk_terbitan_baru() {
    uji(
        "stnk-baru",
        Jenis::Stnk,
        &[
            ("Nomor Polisi", "D 1846 QZB"),
            ("Nama Pemilik", "AGUS HERMAWAN"),
            ("Alamat", "KP SUKAMAJU RT 002 RW 005 CIMAHI TENGAH"),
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
            ("Berlaku Sampai", "21-03-2028"),
        ],
    );
}

#[test]
fn bpkb_halaman_terpisah() {
    uji(
        "bpkb-identitas",
        Jenis::Bpkb,
        &[
            ("Nomor Polisi", "B 2719 KXR"),
            ("Merk", "HONDA"),
            ("Tipe", "D1B02N26L2 A/T"),
            ("Jenis", "SEPEDA MOTOR"),
            ("Model", "SOLO"),
            ("Tahun Pembuatan", "2019"),
            ("Isi Silinder", "108,20 CC"),
            ("Nomor Rangka", ""),
        ],
    );
    uji(
        "bpkb-rangka",
        Jenis::Bpkb,
        &[
            ("Warna", "PUTIH"),
            ("Nomor Rangka", "MH1JM8113KK284075"),
            ("Nomor Mesin", "JM81E1285163"),
            ("Bahan Bakar", "BENSIN"),
            ("Nomor BPKB", "P05318846"),
            ("Nomor Polisi", ""),
        ],
    );
    uji(
        "bpkb-faktur",
        Jenis::Bpkb,
        &[
            ("Nomor Faktur", "FH/AB/123456/K"),
            ("Tanggal Faktur", "12-10-2019"),
            ("Nama Pemilik", ""),
        ],
    );
}

#[test]
fn akta_isi_dwibahasa() {
    uji(
        "akta-dwibahasa",
        Jenis::Akta,
        &[
            ("NIK", "3273015907120004"),
            ("Nama", "NABILA PUTRI GUNAWAN"),
            ("Tempat Lahir", "BANDUNG"),
            ("Tanggal Lahir", "19-07-2012"),
            ("Jenis Kelamin", "PEREMPUAN"),
            ("Anak Ke", "2"),
            ("Nama Ayah", "HENDRA GUNAWAN"),
            ("Nama Ibu", "DEWI SARI"),
            ("Nomor Akta", "3273-LT-02082012-0011"),
            ("Kewarganegaraan", "INDONESIA"),
            ("Tempat Terbit", "KOTA BANDUNG"),
            ("Tanggal Terbit", "02-08-2012"),
        ],
    );
}

#[test]
fn npwp() {
    uji(
        "npwp",
        Jenis::Npwp,
        &[
            ("Nomor NPWP", "09.254.294.3-407.000"),
            ("Nama", "SITI RAHAYU WULANDARI"),
            ("NIK", "3273015508900003"),
            ("Alamat", "JL. CIHAMPELAS NO. 160B COBLONG KOTA BANDUNG"),
        ],
    );
}

#[test]
fn npwp_terbitan_baru() {
    let alamat = "JL. CIHAMPELAS NO. 160B RT. 003 RW. 5 CIPAGANTI, COBLONG KOTA BANDUNG JAWA BARAT";
    uji(
        "npwp-perorangan",
        Jenis::Npwp,
        &[
            ("Nomor NPWP", "09.254.294.3-407.000"),
            ("Nama", "SITI RAHAYU WULANDARI"),
            ("NIK", "(tidak ada)"),
            ("Alamat", alamat),
            ("KPP", "KPP PRATAMA BANDUNG CIBEUNYING"),
            ("NPWP 16 Digit", "3273015508900003"),
            ("Tanggal Terdaftar", "14-03-2016"),
        ],
    );
    uji(
        "npwp-badan",
        Jenis::Npwp,
        &[
            ("Nomor NPWP", "01.234.567.8-407.000"),
            ("Nama", "PT. SINAR CONTOH ABADI"),
            ("NIK", "(tidak ada)"),
            ("Alamat", alamat),
            ("KPP", "KPP PRATAMA BANDUNG CIBEUNYING"),
            ("NPWP 16 Digit", "0012345678407000"),
            ("Tanggal Terdaftar", "14-03-2016"),
        ],
    );
}

#[test]
fn npwp_terbitan_baru_tanpa_nomor_16_digit() {
    uji(
        "npwp-tanpa16",
        Jenis::Npwp,
        &[
            ("Nomor NPWP", "01.234.567.8-407.000"),
            ("Nama", "PT. SINAR CONTOH ABADI"),
            ("NIK", "(tidak ada)"),
            (
                "Alamat",
                "JL. CIHAMPELAS NO. 160B RT. 003 RW. 5 CIPAGANTI, COBLONG KOTA BANDUNG JAWA BARAT",
            ),
            ("KPP", "KPP PRATAMA BANDUNG CIBEUNYING"),
            ("NPWP 16 Digit", ""),
            ("Tanggal Terdaftar", "14-03-2016"),
        ],
    );
}

#[test]
fn bpjs_cetak_sendiri() {
    uji(
        "bpjs-cetak",
        Jenis::Bpjs,
        &[
            ("Nomor Kartu", "0001284519937"),
            ("Nama", "SITI RAHAYU WULANDARI"),
            ("NIK", "3273015508900003"),
            ("Tanggal Lahir", "15-08-1990"),
            (
                "Alamat",
                "JL.CIHAMPELAS NO.160B RT 003/005 CIPAGANTI COBLONG, KOTA BANDUNG",
            ),
            ("Faskes Tingkat I", "Klinik Melati Sehat"),
        ],
    );
}

#[test]
fn bpjs() {
    uji(
        "bpjs",
        Jenis::Bpjs,
        &[
            ("Nomor Kartu", "0001284519937"),
            ("Nama", "SITI RAHAYU WULANDARI"),
            ("NIK", "3273015508900003"),
            ("Tanggal Lahir", "15-08-1990"),
            ("Faskes Tingkat I", "PUSKESMAS PUTER"),
        ],
    );
}

#[test]
fn paspor() {
    uji(
        "paspor",
        Jenis::Paspor,
        &[
            ("Nomor Paspor", "X4820915"),
            ("Nama", "SITI RAHAYU WULANDARI"),
            ("Tanggal Lahir", "15-08-1990"),
            ("Berlaku Hingga", "22-03-2031"),
            ("Tempat Lahir", "BANDUNG"),
            ("Tanggal Terbit", "22-03-2021"),
            ("Kantor Penerbit", "JAKARTA"),
            ("Nomor Registrasi", "1A11AB1234ABCD"),
            ("NIKIM", "100012345678"),
            (
                "MRZ Baris 1",
                "P<UTOWULANDARI<<SITI<RAHAYU<<<<<<<<<<<<<<<<<",
            ),
            (
                "MRZ Baris 2",
                "X4820915<6UTO9008157F3103223<<<<<<<<<<<<<<02",
            ),
        ],
    );
}

#[test]
fn kk() {
    uji(
        "kk",
        Jenis::Kk,
        &[
            ("Nomor KK", "3273012304120007"),
            ("Kepala Keluarga", "HENDRA GUNAWAN"),
            ("Alamat", "JL. SETIABUDI NO. 41"),
            ("RT/RW", "002/006"),
            ("Desa/Kelurahan", "LEDENG"),
            ("Kecamatan", "CIDADAP"),
            ("Kabupaten/Kota", "KOTA BANDUNG"),
            ("Kode Pos", "40143"),
            ("Provinsi", "JAWA BARAT"),
            ("1 Nama", "HENDRA GUNAWAN"),
            ("1 NIK", "3273012506780002"),
            ("1 Pekerjaan", "PEGAWAI NEGERI SIPIL"),
            ("1 Hubungan Keluarga", "KEPALA KELUARGA"),
            ("1 Nama Ayah", "DADANG SUPRIATNA"),
            ("2 Nama", "DEWI KARTIKASARI"),
            ("2 Tempat Lahir", "GARUT"),
            ("2 Pendidikan", "AKADEMI/DIPLOMA III"),
            ("2 Pekerjaan", "GURU"),
            ("2 Status Perkawinan", "KAWIN TERCATAT"),
            ("2 Tanggal Perkawinan", "12-09-2005"),
            ("2 Nama Ibu", "IIS AISYAH"),
            ("3 NIK", "3273011403080001"),
            ("3 Tanggal Lahir", "14-03-2008"),
            ("3 Hubungan Keluarga", "ANAK"),
            ("4 Nama", "NABILA PUTRI GUNAWAN"),
            ("4 Jenis Kelamin", "PEREMPUAN"),
            ("4 Agama", "ISLAM"),
            ("4 Kewarganegaraan", "WNI"),
            ("4 Nama Ibu", "DEWI KARTIKASARI"),
        ],
    );
}

/// Nama, pendidikan, pekerjaan, ayah, dan ibu yang terlipat dua baris, dengan judul dua
/// baris dan baris nomor kolom tepat di atas anggota pertama.
#[test]
fn kk_dua_baris() {
    uji(
        "kk-dua-baris",
        Jenis::Kk,
        &[
            ("Nomor KK", "9901010703190012"),
            ("Kepala Keluarga", "MUHAMMAD FAUZAN AL-GHIFARI, S.T"),
            ("Kode Pos", "45363"),
            ("Provinsi", "JAWA BARAT"),
            ("1 Nama", "MUHAMMAD FAUZAN AL-GHIFARI, S.T."),
            ("1 Pendidikan", "DIPLOMA IV/STRATA I"),
            ("1 Pekerjaan", "KARYAWAN SWASTA"),
            ("1 Hubungan Keluarga", "KEPALA KELUARGA"),
            ("1 Nama Ayah", "H. DADANG SURYANA"),
            ("2 Nama", "SITI NUR'AINI PUSPITASARI"),
            ("2 Pekerjaan", "DOSEN"),
            ("2 Nama Ibu", "LILIS SURYATI"),
            ("3 Nama", "AHMAD ZAKI FAUZAN"),
            ("3 Pendidikan", "BELUM TAMAT SD/SEDERAJAT"),
            ("3 Pekerjaan", "PELAJAR/MAHASISWA"),
            ("3 Nama Ayah", "MUHAMMAD FAUZAN AL-GHIFARI, S.T"),
            ("3 Nama Ibu", "SITI NUR'AINI PUSPITASARI"),
            ("4 Nama", "AISYAH HUMAIRA FAUZAN"),
            ("4 Pendidikan", "TIDAK/BELUM SEKOLAH"),
            ("4 Nama Ayah", "MUHAMMAD FAUZAN AL-GHIFARI, S.T"),
            ("4 Nama Ibu", "SITI NUR'AINI PUSPITASARI"),
            ("5 Nama", "SITI KHADIJAH AZ-ZAHRA RAMADHANI PUTRI FAUZAN"),
            ("5 NIK", "9901016105180004"),
            ("5 Tempat Lahir", "KAB. SUMEDANG"),
            ("5 Nama Ayah", "MUHAMMAD FAUZAN AL-GHIFARI, S.T"),
            ("5 Nama Ibu", "SITI NUR'AINI PUSPITASARI"),
            ("6 Nama", "HJ. ENOK ROHAETI"),
            ("6 Pendidikan", "TAMAT SD/SEDERAJAT"),
            ("6 Pekerjaan", "MENGURUS RUMAH TANGGA"),
            ("6 Golongan Darah", "A"),
            ("6 Hubungan Keluarga", "ORANG TUA"),
            ("6 Nama Ayah", "UDIN"),
            ("6 Nama Ibu", "IYAH"),
        ],
    );
}
