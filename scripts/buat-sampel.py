"""Membuat gambar uji berisi data FIKTIF beserta kunci jawabannya.

Tata letaknya meniru susunan label dan nilai pada dokumen, bukan desain kartunya,
dan setiap gambar diberi tulisan CONTOH. Pakai: python buat-sampel.py <folder>

Tiap gambar punya pasangan .txt: satu nilai yang diharapkan per baris.
"""

import math
import random
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageEnhance, ImageFilter, ImageFont

FONTS = Path("C:/Windows/Fonts")


def font(nama, ukuran):
    return ImageFont.truetype(str(FONTS / nama), ukuran)


class Gambar(ImageDraw.ImageDraw):
    """ImageDraw yang bisa menyempitkan spasi antarkata (rasio terhadap normal)."""

    rasio = 1.0

    def text(self, xy, teks, font=None, fill=None, anchor="la"):
        kata = teks.split(" ")
        jeda = font.getlength(" ") * self.rasio
        lebar = sum(font.getlength(k) for k in kata) + jeda * (len(kata) - 1)
        x = xy[0] - {"l": 0, "m": lebar / 2, "r": lebar}[anchor[0]]
        for k in kata:
            super().text((x, xy[1]), k, font=font, fill=fill, anchor="l" + anchor[1])
            x += font.getlength(k) + jeda


def berlabel(ukuran, latar, judul, baris, x_nilai, huruf, huruf_nilai, tinggi=44):
    """Dokumen dengan susunan 'LABEL : NILAI' (KTP, SIM, STNK)."""
    img = Image.new("RGB", ukuran, latar)
    d = Gambar(img)
    # Pola garis halus sebagai pengganti motif pengaman yang mengganggu OCR.
    gelap = tuple(max(0, c - 14) for c in latar)
    for i in range(-ukuran[1], ukuran[0], 11):
        d.line([(i, 0), (i + ukuran[1], ukuran[1])], fill=gelap)
    y = 24
    for teks in judul:
        d.text((ukuran[0] / 2, y), teks, font=font("arialbd.ttf", 32), fill="black", anchor="ma")
        y += 42
    y += 14
    for label, nilai in baris:
        d.text((36, y), label, font=font(huruf, 26), fill=(25, 25, 25))
        d.text((x_nilai, y), ": " + nilai, font=font(huruf_nilai, 26), fill=(25, 25, 25))
        y += tinggi
    d.text((ukuran[0] - 30, ukuran[1] - 20), "CONTOH", font=font("arialbd.ttf", 40), fill=(190, 60, 60), anchor="rs")
    return img, [nilai for _, nilai in baris]


def ktp():
    return berlabel(
        (1010, 760), (178, 208, 226), ["PROVINSI JAWA BARAT", "KOTA BANDUNG"],
        [("NIK", "3273015508900003"), ("Nama", "SITI RAHAYU WULANDARI"),
         ("Tempat/Tgl Lahir", "BANDUNG, 15-08-1990"), ("Jenis Kelamin", "PEREMPUAN"),
         ("Alamat", "JL. CIHAMPELAS NO. 160B"), ("RT/RW", "004/011"),
         ("Kel/Desa", "CIPAGANTI"), ("Kecamatan", "COBLONG"), ("Agama", "ISLAM"),
         ("Status Perkawinan", "BELUM KAWIN"), ("Pekerjaan", "KARYAWAN SWASTA"),
         ("Kewarganegaraan", "WNI"), ("Berlaku Hingga", "SEUMUR HIDUP")],
        330, "arial.ttf", "arialbd.ttf")


def sim():
    return berlabel(
        (1010, 640), (232, 226, 214), ["SURAT IZIN MENGEMUDI", "A"],
        [("1. Nama", "BUDI SANTOSO PRAKOSO"), ("2. Tempat, Tgl Lahir", "SURABAYA, 07-11-1985"),
         ("3. Gol. Darah / Kelamin", "O / PRIA"), ("4. Alamat", "JL. DARMO PERMAI III/28"),
         ("5. Pekerjaan", "WIRASWASTA"), ("6. Provinsi", "JAWA TIMUR"),
         ("No. SIM", "1385-8511-000417"), ("Berlaku s/d", "07-11-2029")],
        390, "arial.ttf", "arialbd.ttf", 52)


def stnk():
    return berlabel(
        (1240, 860), (238, 232, 205), ["SURAT TANDA NOMOR KENDARAAN BERMOTOR"],
        [("NOMOR REGISTRASI", "D 1846 QZB"), ("NAMA PEMILIK", "AGUS HERMAWAN"),
         ("ALAMAT", "KP. SUKAMAJU RT 02/05 CIMAHI"), ("MERK", "TOYOTA"),
         ("TYPE", "AVANZA 1.3 G M/T"), ("JENIS", "MB. PENUMPANG"), ("MODEL", "MINIBUS"),
         ("TAHUN PEMBUATAN", "2018"), ("ISI SILINDER", "1329 CC"),
         ("NOMOR RANGKA", "MHKM5EA3JJK081562"), ("NOMOR MESIN", "1NRF408815"),
         ("WARNA", "HITAM METALIK"), ("BAHAN BAKAR", "BENSIN"),
         ("NOMOR BPKB", "N08152647"), ("BERLAKU SAMPAI", "21-03-2028")],
        420, "cour.ttf", "courbd.ttf", 48)


def dua_kolom(ukuran, latar, judul, kiri, kanan, huruf, huruf_nilai, besar=24, tinggi=46, x=(36, 400, 840, 1190)):
    """Dokumen dengan dua kolom 'LABEL : NILAI' bersebelahan."""
    img = Image.new("RGB", ukuran, latar)
    d = Gambar(img)
    y = 24
    for teks in judul:
        d.text((ukuran[0] / 2, y), teks, font=font("arialbd.ttf", 30), fill="black", anchor="ma")
        y += 40
    y += 16
    for sisi, (x_label, x_nilai) in ((kiri, x[:2]), (kanan, x[2:])):
        for i, (label, nilai) in enumerate(sisi):
            d.text((x_label, y + i * tinggi), label, font=font(huruf, besar), fill=(25, 25, 25))
            d.text((x_nilai, y + i * tinggi), ": " + nilai, font=font(huruf_nilai, besar), fill=(25, 25, 25))
    d.text((ukuran[0] - 30, ukuran[1] - 16), "CONTOH", font=font("arialbd.ttf", 36), fill=(190, 60, 60), anchor="rs")
    return img, [nilai for _, nilai in kiri + kanan]


def stnk2():
    return dua_kolom(
        (1560, 640), (238, 232, 205), ["SURAT TANDA NOMOR KENDARAAN BERMOTOR"],
        [("NOMOR REGISTRASI", "B 2719 KXR"), ("NAMA PEMILIK", "RATNA DEWANTI"),
         ("ALAMAT", "JL. MELATI III NO. 7"), ("MERK", "HONDA"), ("TYPE", "D1B02N26L2 A/T"),
         ("JENIS", "SEPEDA MOTOR"), ("MODEL", "SOLO"), ("TAHUN PEMBUATAN", "2019"),
         ("NOMOR RANGKA/NIK/VIN", "MH1JM8113KK284075"), ("NOMOR MESIN", "JM81E1285163")],
        [("ISI SILINDER/DAYA LISTRIK", "108 CC"), ("WARNA", "PUTIH"), ("BAHAN BAKAR", "BENSIN"),
         ("WARNA TNKB", "HITAM"), ("TAHUN REGISTRASI", "2019"), ("NOMOR BPKB", "P05318846"),
         ("KODE LOKASI", "09"), ("NO URUT PENDAFTARAN", "0428"), ("BERLAKU SAMPAI", "14-06-2029")],
        "arial.ttf", "arialbd.ttf", 22, 46, (36, 400, 840, 1210))


def bpkb():
    return berlabel(
        (1200, 860), (226, 232, 222), ["BUKU PEMILIK KENDARAAN BERMOTOR", "N-08152647"],
        [("NOMOR REGISTRASI", "D 1846 QZB"), ("NAMA PEMILIK", "AGUS HERMAWAN"),
         ("ALAMAT", "KP. SUKAMAJU RT 02/05"), ("MEREK", "TOYOTA"), ("TIPE", "AVANZA 1.3 G M/T"),
         ("JENIS", "MB. PENUMPANG"), ("MODEL", "MINIBUS"), ("TAHUN PEMBUATAN", "2018"),
         ("ISI SILINDER", "1329 CC"), ("NOMOR RANGKA", "MHKM5EA3JJK081562"),
         ("NOMOR MESIN", "1NRF408815"), ("WARNA", "HITAM METALIK"), ("BAHAN BAKAR", "BENSIN")],
        400, "arial.ttf", "arialbd.ttf", 48)


def polos(ukuran, latar, baris):
    """Baris-baris teks tanpa label: (x, y, teks, huruf, besar)."""
    img = Image.new("RGB", ukuran, latar)
    d = Gambar(img)
    for x, y, teks, huruf, besar in baris:
        d.text((x, y), teks, font=font(huruf, besar), fill=(25, 25, 25))
    d.text((ukuran[0] - 30, ukuran[1] - 16), "CONTOH", font=font("arialbd.ttf", 36), fill=(190, 60, 60), anchor="rs")
    return img, [b[2] for b in baris]


def npwp():
    return polos((1010, 640), (240, 226, 170), [
        (60, 40, "KEMENTERIAN KEUANGAN REPUBLIK INDONESIA", "arialbd.ttf", 26),
        (60, 76, "DIREKTORAT JENDERAL PAJAK", "arialbd.ttf", 26),
        (60, 180, "NPWP : 09.254.294.3-407.000", "arialbd.ttf", 36),
        (60, 250, "SITI RAHAYU WULANDARI", "arialbd.ttf", 30),
        (60, 296, "NIK : 3273015508900003", "arial.ttf", 28),
        (60, 350, "JL. CIHAMPELAS NO. 160B", "arial.ttf", 28),
        (60, 390, "COBLONG KOTA BANDUNG", "arial.ttf", 28),
        (60, 480, "KPP PRATAMA BANDUNG CIBEUNYING", "arial.ttf", 28)])


def npwp_terbitan_baru(nomor, nama, nomor16, terdaftar):
    baris = [
        (522, 62, "KPP PRATAMA BANDUNG CIBEUNYING", "arial.ttf", 25),
        (37, 180, nomor, "arialbd.ttf", 84),
        (56, 328, nama, "arialbd.ttf", 32),
        (56, 394, nomor16, "arial.ttf", 26),
        (226, 460, "JL. CIHAMPELAS NO. 160B RT. 003 RW. 5", "arial.ttf", 24),
        (226, 494, "CIPAGANTI, COBLONG", "arial.ttf", 24),
        (226, 528, "KOTA BANDUNG JAWA BARAT", "arial.ttf", 24),
        (226, 566, terdaftar, "arial.ttf", 24)]
    return polos((1010, 616), (226, 232, 240), [b for b in baris if b[2]])


def npwp_perorangan():
    return npwp_terbitan_baru("09.254.294.3-407.000", "SITI RAHAYU WULANDARI",
                              "NPWP16: 3273 0155 0890 0003", "Tanggal Terdaftar 14/03/2016")


def npwp_badan():
    return npwp_terbitan_baru("01.234.567.8-407.000", "PT. SINAR CONTOH ABADI",
                              "NPWP16: 0012 3456 7840 7000", "14/03/2016")


def npwp_tanpa16():
    return npwp_terbitan_baru("01.234.567.8-407.000", "PT. SINAR CONTOH ABADI", None, "14/03/2016")


def bpjs():
    return berlabel(
        (1010, 640), (222, 238, 226), ["KARTU INDONESIA SEHAT", "BPJS KESEHATAN"],
        [("Nomor Kartu", "0001284519937"), ("Nama", "SITI RAHAYU WULANDARI"),
         ("Alamat", "JL. CIHAMPELAS NO. 160B"), ("Tanggal Lahir", "15-08-1990"),
         ("NIK", "3273015508900003"), ("Faskes Tingkat I", "PUSKESMAS PUTER")],
        330, "arial.ttf", "arialbd.ttf", 56)


def bpjs_cetak():
    """Kartu yang dicetak sendiri dari aplikasi: alamat dua baris, dan labelnya hanya "Faskes"."""
    label = [(264, "Nomor Kartu"), (300, "Nama"), (336, "Alamat"), (400, "Tanggal Lahir"),
             (434, "NIK"), (468, "Faskes")]
    nilai = [(264, "0001284519937"), (300, "SITI RAHAYU WULANDARI"), (336, "JL.CIHAMPELAS NO.160B RT 003/005 CIPAGANTI"),
             (365, "COBLONG, KOTA BANDUNG"), (400, "15-08-1990"), (434, "3273015508900003"),
             (468, "Klinik Melati Sehat")]
    syarat = [(514, "Syarat dan Ketentuan:"), (536, "1. Kartu Peserta harap dibawa ketika berobat."),
              (558, "BPJS Kesehatan Care Center 165")]
    return polos((1050, 660), (238, 244, 240), [
        (269, 60, "Kartu Indonesia Sehat", "arialbd.ttf", 44)]
        + [(102, y, teks, "arial.ttf", 25) for y, teks in label]
        + [(327, y, teks, "arial.ttf", 25) for y, teks in nilai]
        + [(102, y, teks, "arial.ttf", 18) for y, teks in syarat])


def stnk_baru():
    """STNK dengan label gabungan dan huruf rapat, meniru susunan terbitan 2020-an."""
    label = ["NOMOR REGISTRASI", "NAMA PEMILIK", "ALAMAT", "", "MERK/TYPE", "JENIS/MODEL", "TAHUN PEMBUATAN/PERAKITAN:",
             "WARNA KB", "ISI SILINDER/HP", "NOMOR RANGKA/NIK", "NOMOR MESIN", "NO. BPKB", "BERLAKU S/D"]
    nilai = ["D 1846 QZB", "AGUS HERMAWAN", "KP SUKAMAJU RT 002 RW 005", "CIMAHI TENGAH", "TOYOTA/AVANZA 1.3 G M/T",
             "MINIBUS", "2018/2018", "HITAM METALIK", "1329 CC", "MHKM5EA3JJK081562", "1NRF408815", "N08152647", "21 Mar 2028"]
    kanan = [(5, "BAHAN BAKAR", "BENSIN"), (6, "WARNA TNKB", "PUTIH"), (7, "KEPEMILIKAN KE:", "1"), (8, "NO REGISTRASI LAMA:", "")]
    y = lambda i: 90 + i * 46
    x = lambda i: 440 if i == 6 else 330
    return polos((1400, 740), (236, 232, 214), [
        (40, 24, "SURAT KETETAPAN KEWAJIBAN PEMBAYARAN PKB, SWDKLLJ DAN PNBP", "arial.ttf", 26)]
        + [(40, y(i), t, "arial.ttf", 24) for i, t in enumerate(label) if t]
        + [(x(i), y(i) - 3, t, "arialbd.ttf", 28) for i, t in enumerate(nilai)]
        + [(800, y(i), a, "arial.ttf", 24) for i, a, _ in kanan]
        + [(1080, y(i) - 3, b, "arialbd.ttf", 28) for i, _, b in kanan if b])


def halaman_bpkb(judul, isian, tambahan=()):
    """Halaman dalam BPKB: tiap label punya terjemahan Inggris kecil di bawahnya."""
    baris = [(420, 30, judul[0], "arialbd.ttf", 32), (470, 70, judul[1], "ariali.ttf", 22)]
    for i, (label, inggris, nilai) in enumerate(isian):
        y = 130 + i * 74
        baris += [(60, y, label, "arial.ttf", 28), (74, y + 34, inggris, "ariali.ttf", 20), (520, y - 2, nilai, "arialbd.ttf", 32)]
    return polos((1200, 180 + len(isian) * 74), (228, 234, 226), [b for b in baris if b[2]] + list(tambahan))


def bpkb_identitas():
    return halaman_bpkb(("II. IDENTITAS KENDARAAN", "VEHICLE IDENTITY"), [
        ("Nomor Registrasi", "Vehicle Registration Number", "B 2719 KXR"),
        ("Warna TNKB", "Color of Vehicle Registration Number", "PUTIH"), ("Merek", "Brand", "HONDA"),
        ("Tipe", "Type", "D1B02N26L2 A/T"), ("Jenis", "Category", "SEPEDA MOTOR"), ("Model", "Model", "SOLO"),
        ("Tahun Pembuatan", "Manufacture Year", "2019"), ("Isi Silinder", "Cylinder Capacity", "108,20 CC")])


def bpkb_rangka():
    return halaman_bpkb(("II. IDENTITAS KENDARAAN", "VEHICLE IDENTITY"), [
        ("9. Warna", "Color", "PUTIH"), ("10. Nomor Rangka", "Vehicle Identification Number", "MH1JM8113KK284075"),
        ("11. Nomor Mesin", "Engine Number", "JM81E1285163"), ("12. Bahan Bakar", "Type of Fuel", "BENSIN"),
        ("13. Jumlah Sumbu", "Number of Axle", "2 (DUA)"), ("14. Jumlah Roda", "Number of Wheels", "2 (DUA)")],
        [(930, 30, "P-05318846", "arialbd.ttf", 34)])


def bpkb_faktur():
    return halaman_bpkb(("III. DOKUMEN PERSYARATAN REGISTRASI PERTAMA", "REQUIRED DOCUMENTS FOR FIRST REGISTRATION"), [
        ("1. Nomor PIB", "Import Declaration Number", ""), ("5. Nama APM/Importir :", "Name of Importer", "PT. CONTOH MOTOR"),
        ("6. Nomor Faktur", "Invoice Number", "FH/AB/123456/K"), ("7. Tanggal Faktur", "Date of Invoice", "12 OKTOBER 2019")])


def akta_dwibahasa():
    """Kutipan yang isinya, bukan hanya labelnya, ikut diterjemahkan."""
    b, n = "arial.ttf", "arialbd.ttf"
    return polos((1300, 1500), (240, 240, 232), [
        (80, 50, "Nomor Induk Kependudukan", b, 26), (460, 50, "3273015907120004", n, 28), (80, 86, "Personal Registration Number", b, 20),
        (460, 190, "PENCATATAN SIPIL", n, 32), (490, 232, "REGISTRY OFFICE", b, 22),
        (400, 290, "WARGA NEGARA INDONESIA", n, 32), (400, 332, "NATIONALITY", b, 22), (680, 330, "INDONESIA", b, 24),
        (400, 380, "KUTIPAN AKTA KELAHIRAN", n, 34), (410, 424, "EXCERPT OF BIRTH CERTIFICATE", b, 22),
        (80, 540, "Berdasarkan Akta Kelahiran Nomor 3273-LT-02082012-0011", b, 28), (80, 576, "By virtue of Birth Certificate Number", b, 20),
        (80, 616, "menurut stbld", b, 26), (80, 650, "in accordance with state gazette", b, 20),
        (80, 700, "bahwa di", b, 26), (240, 700, "BANDUNG", n, 26), (620, 700, "pada tanggal", b, 26), (800, 700, "SEMBILAN BELAS", n, 26),
        (80, 734, "that in", b, 20), (620, 734, "on date", b, 20), (800, 734, "THE NINETEENTH OF", b, 20),
        (80, 780, "JULI", n, 26), (240, 780, "tahun", b, 26), (340, 780, "DUA RIBU DUA BELAS", n, 26), (1000, 780, "telah lahir", b, 26),
        (80, 814, "JULY", b, 20), (240, 814, "on year", b, 20), (340, 814, "TWO THOUSAND AND TWELVE", b, 20), (1000, 814, "was born", b, 20),
        (440, 870, "NABILA PUTRI GUNAWAN", n, 34),
        (80, 950, "anak ke", b, 26), (210, 950, "DUA, PEREMPUAN DARI AYAH HENDRA GUNAWAN DAN IBU DEWI SARI", n, 26),
        (80, 984, "child no", b, 20), (210, 984, "SECOND, FEMALE FROM FATHER HENDRA GUNAWAN AND MOTHER DEWI SARI", b, 20),
        (600, 1130, "Kutipan ini dikeluarkan KOTA BANDUNG", b, 26), (600, 1164, "The excerpt is issued", b, 20),
        (600, 1204, "pada tanggal DUA AGUSTUS", b, 26), (600, 1238, "on date", b, 20), (740, 1238, "THE SECOND OF AUGUST", b, 20),
        (600, 1276, "DUA RIBU DUA BELAS", b, 26), (600, 1310, "TWO THOUSAND AND TWELVE", b, 20),
        (600, 1360, "Kepala DINAS KEPENDUDUKAN DAN", b, 26), (600, 1394, "PENCATATAN SIPIL", b, 26)])


def periksa(isi):
    nilai = lambda c: 0 if c == "<" else int(c, 36)
    return str(sum(nilai(c) * [7, 3, 1][i % 3] for i, c in enumerate(isi)) % 10)


def paspor():
    """Kode negara UTO (Utopia) khusus contoh menurut ICAO 9303."""
    nomor, lahir, akhir = "X4820915<", "900815", "310322"
    baris1 = "P<UTOWULANDARI<<SITI<RAHAYU".ljust(44, "<")
    inti = nomor + periksa(nomor), lahir + periksa(lahir), akhir + periksa(akhir), "<" * 14 + "0"
    baris2 = f"{inti[0]}UTO{inti[1]}F{inti[2]}{inti[3]}" + periksa("".join(inti))
    img, _ = polos((1300, 860), (214, 226, 232), [
        (420, 60, "PASPOR / PASSPORT", "arialbd.ttf", 34),
        (420, 150, "NAMA LENGKAP / FULL NAME", "arial.ttf", 18), (420, 176, "SITI RAHAYU WULANDARI", "arialbd.ttf", 28),
        (420, 250, "TGL. LAHIR / DATE OF BIRTH", "arial.ttf", 18), (420, 276, "15 AUG 1990", "arialbd.ttf", 28),
        (860, 250, "TEMPAT LAHIR / PLACE OF BIRTH", "arial.ttf", 18), (880, 276, "BANDUNG", "arialbd.ttf", 28),
        (420, 350, "TGL. PENGELUARAN / DATE OF ISSUE", "arial.ttf", 18), (420, 376, "22 MAR 2021", "arialbd.ttf", 28),
        (860, 350, "TGL. HABIS BERLAKU / DATE OF EXPIRY", "arial.ttf", 18), (880, 376, "22 MAR 2031", "arialbd.ttf", 28),
        (860, 450, "KANTOR YANG MENGELUARKAN /", "arial.ttf", 18), (960, 472, "ISSUING OFFICE", "arial.ttf", 18),
        (880, 498, "JAKARTA", "arialbd.ttf", 28),
        (420, 450, "REG. NO.", "arial.ttf", 18), (420, 498, "1A11AB1234ABCD", "arialbd.ttf", 28),
        (40, 585, "NIKIM 100012345678", "arialbd.ttf", 26),
        (40, 660, baris1, "consola.ttf", 50), (40, 730, baris2, "consola.ttf", 50)])
    return img, ["SITI RAHAYU WULANDARI", baris2[:28]]


def kk():
    """Dua tabel lebar berhuruf kecil; bagian tersulit."""
    img = Image.new("RGB", (2300, 1180), (246, 246, 240))
    d = Gambar(img)
    d.text((1150, 24), "KARTU KELUARGA", font=font("arialbd.ttf", 44), fill="black", anchor="ma")
    d.text((1150, 78), "No. 3273012304120007", font=font("arialbd.ttf", 32), fill="black", anchor="ma")
    f, fb = font("arial.ttf", 21), font("arialbd.ttf", 21)
    kiri = [("Nama Kepala Keluarga", "HENDRA GUNAWAN"), ("Alamat", "JL. SETIABUDI NO. 41"),
            ("RT/RW", "002/006"), ("Desa/Kelurahan", "LEDENG")]
    kanan = [("Kecamatan", "CIDADAP"), ("Kabupaten/Kota", "KOTA BANDUNG"), ("Kode Pos", "40143"),
             ("Provinsi", "JAWA BARAT")]
    for sisi, x in ((kiri, 60), (kanan, 1500)):
        for i, (a, b) in enumerate(sisi):
            d.text((x, 140 + i * 32), a, font=f, fill="black")
            d.text((x + 270, 140 + i * 32), ": " + b, font=f, fill="black")

    def tabel(y0, kolom, kepala, isi, t=52):
        for r, baris in enumerate([kepala] + isi):
            for c, teks in enumerate(baris):
                d.rectangle([kolom[c], y0 + r * t, kolom[c + 1], y0 + (r + 1) * t], outline=(60, 60, 60))
                d.text((kolom[c] + 10, y0 + r * t + 14), teks, font=fb if r == 0 else f, fill="black")

    atas = [
        ["1", "HENDRA GUNAWAN", "3273012506780002", "LAKI-LAKI", "BANDUNG", "25-06-1978", "ISLAM", "DIPLOMA IV/STRATA I", "PEGAWAI NEGERI SIPIL"],
        ["2", "DEWI KARTIKASARI", "3273016201810005", "PEREMPUAN", "GARUT", "22-01-1981", "ISLAM", "AKADEMI/DIPLOMA III", "GURU"],
        ["3", "RIZKY FADHILAH GUNAWAN", "3273011403080001", "LAKI-LAKI", "BANDUNG", "14-03-2008", "ISLAM", "SLTA/SEDERAJAT", "PELAJAR/MAHASISWA"],
        ["4", "NABILA PUTRI GUNAWAN", "3273015907120004", "PEREMPUAN", "BANDUNG", "19-07-2012", "ISLAM", "TAMAT SD/SEDERAJAT", "PELAJAR/MAHASISWA"],
    ]
    tabel(300, [60, 120, 480, 740, 940, 1130, 1320, 1470, 1800, 2240],
          ["No", "Nama Lengkap", "NIK", "Jenis Kelamin", "Tempat Lahir", "Tanggal Lahir", "Agama", "Pendidikan", "Jenis Pekerjaan"], atas)
    bawah = [
        ["1", "KAWIN TERCATAT", "12-09-2005", "KEPALA KELUARGA", "WNI", "-", "-", "DADANG SUPRIATNA", "ENTIN SUMARNI"],
        ["2", "KAWIN TERCATAT", "12-09-2005", "ISTRI", "WNI", "-", "-", "UJANG KOSASIH", "IIS AISYAH"],
        ["3", "BELUM KAWIN", "-", "ANAK", "WNI", "-", "-", "HENDRA GUNAWAN", "DEWI KARTIKASARI"],
        ["4", "BELUM KAWIN", "-", "ANAK", "WNI", "-", "-", "HENDRA GUNAWAN", "DEWI KARTIKASARI"],
    ]
    tabel(640, [60, 120, 400, 650, 980, 1230, 1400, 1570, 1900, 2240],
          ["No", "Status Perkawinan", "Tgl Perkawinan", "Status Hubungan", "Kewarganegaraan", "No. Paspor", "No. KITAP", "Ayah", "Ibu"], bawah)
    d.text((2240, 1150), "CONTOH", font=font("arialbd.ttf", 40), fill=(190, 60, 60), anchor="rs")
    harapan = ["3273012304120007"] + [b for _, b in kiri + kanan]
    harapan += [sel for baris in atas + bawah for sel in baris[1:] if sel != "-"]
    return img, harapan


def kk_dua_baris():
    """KK dengan sel yang isinya terlipat, judul dua baris, dan baris nomor kolom."""
    img = Image.new("RGB", (2600, 1840), (247, 248, 243))
    d = Gambar(img)
    f, fb, fk = font("arial.ttf", 19), font("arialbd.ttf", 19), font("arial.ttf", 23)
    d.text((1300, 32), "KARTU KELUARGA", font=font("arialbd.ttf", 52), fill="black", anchor="ma")
    d.text((1300, 98), "No. 9901010703190012", font=font("arialbd.ttf", 36), fill="black", anchor="ma")
    kiri = [("Nama Kepala Keluarga", "MUHAMMAD FAUZAN AL-GHIFARI, S.T."), ("Alamat", "KP. BABAKAN CIKERUH BLOK C2 NO. 17A"),
            ("RT/RW", "003/014"), ("Desa/Kelurahan", "CIKERUH")]
    kanan = [("Kecamatan", "JATINANGOR"), ("Kabupaten/Kota", "SUMEDANG"), ("Kode Pos", "45363"),
             ("Provinsi", "JAWA BARAT")]
    for sisi, x in ((kiri, 60), (kanan, 1750)):
        for i, (a, b) in enumerate(sisi):
            d.text((x, 162 + i * 34), a, font=fk, fill="black")
            d.text((x + 290, 162 + i * 34), ": " + b, font=fk, fill="black")

    def tabel(y, kolom, judul, isi):
        nomor = [""] + [f"({i})" for i in range(1, len(judul))]
        for tinggi, huruf, tengah, baris in [(56, fb, True, judul), (28, f, True, nomor)] + [(52, f, False, b) for b in isi]:
            for x0, x1, sel in zip(kolom, kolom[1:], baris):
                d.rectangle([x0, y, x1, y + tinggi], outline=(60, 60, 60))
                potong = sel.split("\n")
                for i, teks in enumerate(potong):
                    v = y + tinggi / 2 + 22 * (i - (len(potong) - 1) / 2)
                    d.text(((x0 + x1) / 2 if tengah else x0 + 8, v), teks, font=huruf, fill="black", anchor="mm" if tengah else "lm")
            y += tinggi

    atas = [
        ["1", "MUHAMMAD FAUZAN AL-GHIFARI, S.T.", "9901011204840003", "LAKI-LAKI", "SUMEDANG", "12-04-1984", "ISLAM", "DIPLOMA IV/STRATA I", "KARYAWAN SWASTA", "O"],
        ["2", "SITI NUR'AINI PUSPITASARI", "9901015609870001", "PEREMPUAN", "BANDUNG", "16-09-1987", "ISLAM", "STRATA II", "DOSEN", "B"],
        ["3", "AHMAD ZAKI FAUZAN", "9901010301120002", "LAKI-LAKI", "SUMEDANG", "03-01-2012", "ISLAM", "BELUM TAMAT\nSD/SEDERAJAT", "PELAJAR/MAHASISWA", "O"],
        ["4", "AISYAH HUMAIRA FAUZAN", "9901014907150001", "PEREMPUAN", "SUMEDANG", "09-07-2015", "ISLAM", "TIDAK/BELUM SEKOLAH", "BELUM/TIDAK BEKERJA", "TIDAK TAHU"],
        ["5", "SITI KHADIJAH AZ-ZAHRA RAMADHANI\nPUTRI FAUZAN", "9901016105180004", "PEREMPUAN", "KAB. SUMEDANG", "21-05-2018", "ISLAM", "TIDAK/BELUM SEKOLAH", "BELUM/TIDAK BEKERJA", "TIDAK TAHU"],
        ["6", "HJ. ENOK ROHAETI", "9901014112550002", "PEREMPUAN", "GARUT", "01-12-1955", "ISLAM", "TAMAT SD/SEDERAJAT", "MENGURUS RUMAH\nTANGGA", "A"],
    ]
    tabel(320, [60, 110, 560, 790, 940, 1130, 1290, 1390, 1700, 2080, 2300],
          ["No", "Nama Lengkap", "NIK", "Jenis\nKelamin", "Tempat Lahir", "Tanggal\nLahir", "Agama", "Pendidikan", "Jenis Pekerjaan", "Golongan\nDarah"], atas)
    ortu = ["MUHAMMAD FAUZAN\nAL-GHIFARI, S.T.", "SITI NUR'AINI\nPUSPITASARI"]
    bawah = [
        ["1", "KAWIN TERCATAT", "14-02-2010", "KEPALA KELUARGA", "WNI", "-", "-", "H. DADANG SURYANA", "HJ. ENOK ROHAETI"],
        ["2", "KAWIN TERCATAT", "14-02-2010", "ISTRI", "WNI", "-", "-", "ASEP SAEPULLOH", "LILIS SURYATI"],
        ["3", "BELUM KAWIN", "-", "ANAK", "WNI", "-", "-", *ortu],
        ["4", "BELUM KAWIN", "-", "ANAK", "WNI", "-", "-", *ortu],
        ["5", "BELUM KAWIN", "-", "ANAK", "WNI", "-", "-", *ortu],
        ["6", "CERAI MATI", "-", "ORANG TUA", "WNI", "-", "-", "UDIN", "IYAH"],
    ]
    tabel(746, [60, 110, 400, 600, 900, 1110, 1290, 1470, 1880, 2300],
          ["No", "Status Perkawinan", "Tanggal\nPerkawinan", "Status Hubungan\nDalam Keluarga", "Kewarga-\nnegaraan", "No. Paspor", "No. KITAP", "Ayah", "Ibu"], bawah)
    d.text((60, 1172), "Dikeluarkan Tanggal : 07-03-2024", font=fk, fill="black")
    d.text((900, 1172), "KEPALA KELUARGA", font=fk, fill="black")
    d.text((1700, 1172), "KEPALA DINAS KEPENDUDUKAN DAN PENCATATAN SIPIL", font=f, fill="black")
    d.text((1000, 1322), "MUHAMMAD FAUZAN AL-GHIFARI, S.T.", font=f, fill="black", anchor="ma")
    d.text((2560, 1824), "CONTOH", font=font("arialbd.ttf", 40), fill=(190, 60, 60), anchor="rs")
    harapan = ["9901010703190012"] + [b for _, b in kiri + kanan]
    harapan += [p for baris in atas + bawah for sel in baris[1:] if sel != "-" for p in sel.split("\n")]
    return img, harapan


def akta():
    """Bunyi formulir F-2.20 (Permendagri 109/2019), dengan terjemahan Inggris."""
    b, i, n = "arial.ttf", "ariali.ttf", "arialbd.ttf"
    return polos((1240, 1500), (244, 240, 226), [
        (90, 60, "NOMOR INDUK KEPENDUDUKAN: 3273011203130004", b, 24), (90, 92, "Personal Registration Number", i, 18),
        (470, 180, "PENCATATAN SIPIL", n, 32), (520, 220, "REGISTRY OFFICE", i, 20),
        (420, 280, "WARGA NEGARA INDONESIA", n, 28), (545, 316, "NATIONALITY", i, 20),
        (390, 390, "KUTIPAN AKTA KELAHIRAN", n, 36), (440, 436, "EXCERPT OF BIRTH CERTIFICATE", i, 20),
        (90, 540, "Berdasarkan Akta Kelahiran Nomor", b, 26), (560, 540, "3273-LU-12042013-0045", n, 26),
        (90, 574, "By virtue of Birth Certificate Number", i, 18),
        (90, 630, "bahwa di", b, 26), (240, 630, "BANDUNG", n, 26), (560, 630, "pada tanggal", b, 26), (760, 630, "DUA BELAS MARET", n, 26),
        (90, 664, "that in", i, 18), (560, 664, "on date", i, 18),
        (90, 720, "tahun", b, 26), (240, 720, "DUA RIBU TIGA BELAS", n, 26), (760, 720, "telah lahir:", b, 26),
        (90, 754, "year", i, 18), (760, 754, "was born", i, 18),
        (430, 830, "RIZKY FADHILAH GUNAWAN", n, 32),
        (90, 920, "anak ke", b, 26), (240, 920, "SATU, LAKI-LAKI", n, 26), (90, 954, "child no", i, 18),
        (90, 1010, "dari", b, 26), (240, 1010, "HENDRA GUNAWAN", n, 26), (620, 1010, "dan", b, 26), (700, 1010, "DEWI KARTIKASARI", n, 26),
        (90, 1044, "from", i, 18), (620, 1044, "and", i, 18),
        (560, 1150, "Kutipan ini dikeluarkan", b, 24), (850, 1150, "KOTA BANDUNG", n, 24), (560, 1182, "The excerpt is issued in", i, 18),
        (560, 1220, "Pada tanggal", b, 24), (740, 1220, "DUA BELAS APRIL", n, 24), (560, 1252, "on date", i, 18),
        (560, 1284, "DUA RIBU TIGA BELAS", n, 24),
        (560, 1330, "Pejabat Pencatatan Sipil", b, 24)])


def akta2():
    """Kalimat format lama: rujukan staatsblad, nomor pendek, dan hanya nama ibu."""
    b, n = "times.ttf", "timesbd.ttf"
    return polos((1240, 1300), (236, 238, 228), [
        (440, 80, "PENCATATAN SIPIL", n, 34), (400, 130, "WARGA NEGARA INDONESIA", n, 30),
        (390, 200, "KUTIPAN AKTA KELAHIRAN", n, 36),
        (90, 330, "Berdasarkan Akta Kelahiran Nomor", b, 28), (560, 330, "1284/2004", n, 28),
        (90, 385, "menurut stbld. 1920 No. 751 jo. 1927 No. 564", b, 28),
        (90, 440, "bahwa di Garut pada tanggal dua puluh tujuh Agustus", b, 28),
        (90, 495, "tahun dua ribu empat telah lahir", b, 28),
        (450, 570, "NABILA PUTRI", n, 34),
        (90, 660, "anak ke dua, perempuan dari seorang ibu IIS AISYAH", b, 28),
        (560, 800, "Kutipan ini dikeluarkan di Garut", b, 26),
        (560, 850, "pada tanggal 3 September 2004", b, 26),
        (560, 910, "Kepala Dinas Kependudukan", b, 26)])


def koefisien(tujuan, asal):
    """Koefisien transformasi perspektif Pillow (eliminasi Gauss 8x8)."""
    m = []
    for (x, y), (u, v) in zip(tujuan, asal):
        m.append([x, y, 1, 0, 0, 0, -u * x, -u * y, u])
        m.append([0, 0, 0, x, y, 1, -v * x, -v * y, v])
    for i in range(8):
        p = max(range(i, 8), key=lambda r: abs(m[r][i]))
        m[i], m[p] = m[p], m[i]
        m[i] = [a / m[i][i] for a in m[i]]
        for r in range(8):
            if r != i:
                m[r] = [a - m[r][i] * b for a, b in zip(m[r], m[i])]
    return [baris[8] for baris in m]


def foto(img, acak):
    """Meniru foto HP: miring, agak buram, cahaya tak rata, derau, JPEG."""
    w, h = img.size
    W, H = int(w * 1.25), int(h * 1.35)
    g = lambda: acak.uniform(0.02, 0.09)
    sudut = [(W * (0.06 + g()), H * (0.06 + g())), (W * (0.94 - g()), H * (0.06 + g())),
             (W * (0.94 - g()), H * (0.94 - g())), (W * (0.06 + g()), H * (0.94 - g()))]
    k = koefisien(sudut, [(0, 0), (w, 0), (w, h), (0, h)])
    kartu = img.transform((W, H), Image.Transform.PERSPECTIVE, k, Image.Resampling.BICUBIC)
    topeng = Image.new("L", (w, h), 255).transform((W, H), Image.Transform.PERSPECTIVE, k)
    hasil = Image.new("RGB", (W, H), (96, 78, 62))
    hasil.paste(kartu, mask=topeng)
    cahaya = Image.linear_gradient("L").rotate(acak.choice([0, 90, 180])).resize((W, H))
    hasil = Image.composite(hasil, ImageEnhance.Brightness(hasil).enhance(0.55), cahaya)
    hasil = hasil.filter(ImageFilter.GaussianBlur(1.1))
    derau = Image.effect_noise((W, H), 22).convert("RGB")
    return Image.blend(hasil, derau, 0.10)


def jauh(img, acak):
    """Foto dari jauh: kartunya kecil dan agak miring di atas meja polos."""
    w, h = img.size
    W, H = 1600, 1200
    lebar = W * acak.uniform(0.42, 0.52)
    tinggi = lebar * h / w
    miring = math.radians(acak.uniform(-7, 7))
    x0, y0 = W / 2 + acak.uniform(-40, 40), H / 2 + acak.uniform(-40, 40)
    geser = lambda: acak.uniform(-0.03, 0.03) * lebar
    sudut = [(x0 + x * math.cos(miring) - y * math.sin(miring) + geser(),
              y0 + x * math.sin(miring) + y * math.cos(miring) + geser())
             for x, y in [(-lebar / 2, -tinggi / 2), (lebar / 2, -tinggi / 2), (lebar / 2, tinggi / 2), (-lebar / 2, tinggi / 2)]]
    # Dikecilkan dulu, karena transformasi Pillow tidak merata-ratakan piksel.
    kecil = img.resize((int(lebar), int(tinggi)), Image.Resampling.LANCZOS)
    w, h = kecil.size
    k = koefisien(sudut, [(0, 0), (w, 0), (w, h), (0, h)])
    kartu = kecil.transform((W, H), Image.Transform.PERSPECTIVE, k, Image.Resampling.BICUBIC)
    topeng = Image.new("L", (w, h), 255).transform((W, H), Image.Transform.PERSPECTIVE, k)
    hasil = Image.new("RGB", (W, H), acak.choice([(205, 200, 190), (110, 90, 70), (65, 60, 60)]))
    hasil.paste(kartu, mask=topeng)
    hasil = ImageEnhance.Brightness(hasil).enhance(acak.uniform(0.75, 1.0))
    hasil = hasil.filter(ImageFilter.GaussianBlur(0.7))
    return Image.blend(hasil, Image.effect_noise((W, H), 22).convert("RGB"), 0.10)


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    pindaian = []
    for i, (nama, buat) in enumerate([("ktp", ktp), ("sim", sim), ("stnk", stnk), ("kk", kk), ("stnk2", stnk2),
                                 ("bpkb", bpkb), ("npwp", npwp), ("bpjs", bpjs), ("paspor", paspor),
                                 ("akta", akta), ("akta2", akta2),
                                 ("kk-dua-baris", kk_dua_baris), ("npwp-perorangan", npwp_perorangan),
                                 ("npwp-badan", npwp_badan), ("bpjs-cetak", bpjs_cetak),
                                 ("npwp-tanpa16", npwp_tanpa16), ("stnk-baru", stnk_baru),
                                 ("bpkb-identitas", bpkb_identitas), ("bpkb-rangka", bpkb_rangka),
                                 ("bpkb-faktur", bpkb_faktur), ("akta-dwibahasa", akta_dwibahasa)]):
        img, harapan = buat()
        acak = random.Random(100 + i)
        varian = {
            "bersih": (img, 95),
            "foto": (foto(img, acak), 60),
            "putar90": (foto(img, acak).rotate(90, expand=True), 60),
            "putar180": (foto(img, acak).rotate(180), 60),
            "kecil": (img.resize((img.width // 2, img.height // 2), Image.Resampling.LANCZOS), 60),
        }
        if nama in ("ktp", "akta"):
            # Terlalu buram untuk dipercaya: aplikasi harus memperingatkan.
            varian["buram"] = (foto(img.filter(ImageFilter.GaussianBlur(3.4)), acak), 70)
        Gambar.rasio = 0.6
        rapat = foto(buat()[0], acak)
        Gambar.rasio = 1.0
        varian["rapat"] = (rapat.resize((rapat.width * 3 // 4, rapat.height * 3 // 4), Image.Resampling.LANCZOS), 70)
        if nama in ("ktp", "akta", "kk"):
            pindaian.append(varian["bersih"][0])
        for v, (gambar, mutu) in varian.items():
            gambar.save(folder / f"{nama}-{v}.jpg", quality=mutu)
            (folder / f"{nama}-{v}.txt").write_text("\n".join(harapan) + "\n", encoding="utf-8")

    # Dari 1.600 benih, inilah yang paling yakin dikira terbalik oleh model arah halaman.
    for i, benih in enumerate([301, 365, 405, 515, 622, 912, 1101, 1244], 1):
        jauh(ktp()[0], random.Random(benih)).save(folder / f"ktp-jauh{i}.jpg", quality=80)

    # Hasil pindai beberapa dokumen dalam satu PDF: KTP, KK, akta.
    pindaian[0].save(folder / "gabungan.pdf", save_all=True, append_images=pindaian[1:], resolution=150)


main()
