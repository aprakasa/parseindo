// ---- Unduhan sesuai sistem pengunjung ----

const NAMA_OS = { windows: 'Windows', macos: 'macOS' }

/** Paket yang cocok, atau alasan kenapa tidak ada. */
export async function kenaliSistem(nav = navigator) {
  const ua = nav.userAgent
  // iPadOS mengaku sebagai Mac, tetapi punya layar sentuh.
  const ipad = /Macintosh/.test(ua) && nav.maxTouchPoints > 1
  if (ipad || /Android|iPhone|iPad|Mobile/.test(ua)) return { alasan: 'ponsel' }

  const os = /Windows/.test(ua) ? 'windows' : /Macintosh/.test(ua) ? 'macos' : null
  if (!os) return { alasan: /Linux/.test(ua) ? 'linux' : 'asing' }

  // Hanya browser berbasis Chromium yang memberi tahu jenis prosesornya.
  let prosesor = ''
  try {
    prosesor = (await nav.userAgentData?.getHighEntropyValues(['architecture']))?.architecture ?? ''
  } catch {}
  const arm = prosesor === 'arm' || /aarch64|arm64/i.test(ua)

  if (os === 'macos') return prosesor === 'x86' ? { os, alasan: 'mac-intel' } : { os, paket: 'macos-arm64.zip' }
  return { os, paket: `windows-${arm ? 'arm64' : 'x64'}.zip` }
}

const IKON_KIRIM = '<svg class="ikon-unduh" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 15V3M7.5 7.5 12 3l4.5 4.5M8 11H6a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6a2 2 0 0 0-2-2h-2"/></svg>'

/** Tombol yang mengirim `alamat`. Hasilnya ditulis di `kabar` bila tautannya hanya bisa disalin. */
function tombolKirim(alamat, kabar) {
  const tombol = document.createElement('button')
  tombol.type = 'button'
  tombol.className = 'tombol'
  tombol.innerHTML = `${IKON_KIRIM}<span>Kirim tautan ke komputer</span>`
  kabar.setAttribute('role', 'status')
  tombol.addEventListener('click', async () => {
    try {
      if (navigator.share) return await navigator.share({ title: 'Parseindo', url: alamat })
    } catch (e) {
      // Menu berbaginya ditutup oleh pengguna.
      if (e.name === 'AbortError') return
    }
    try {
      await navigator.clipboard.writeText(alamat)
      kabar.textContent = 'Tautan tersalin. Tempel di WhatsApp atau email Anda sendiri, lalu buka di komputer.'
    } catch {
      kabar.textContent = `Buka alamat ini di komputer: ${alamat.replace('https://', '')}`
    }
  })
  return tombol
}

/** Paketnya tidak berguna di ponsel, jadi yang ditawarkan adalah mengirim tautan halaman ini. */
function tawarkanKirim(tautan, keterangan) {
  const alamat = document.querySelector('link[rel=canonical]').href
  keterangan.textContent = 'Parseindo berjalan di Windows dan Mac. Kirim tautannya ke WhatsApp atau email Anda sendiri, lalu buka di komputer.'
  const atas = tombolKirim(alamat, keterangan)
  atas.id = tautan.id
  tautan.replaceWith(atas)
  // Tautan langsung ke paketnya tetap ada di menu ini.
  document.querySelector('#pilihan summary').textContent = 'Unduhan'

  const catatan = document.getElementById('unduh-catatan')
  catatan.textContent = 'Unduh dan pasang dari komputer Anda. Butuh RAM 4 GB ke atas, disarankan 8 GB.'
  catatan.after(tombolKirim(`${alamat}#unduh`, catatan))
  for (const daftar of document.querySelectorAll('.sistem ul')) daftar.remove()
}
async function siapkanUnduhan() {
  const { os, paket, alasan } = await kenaliSistem()
  const tombol = document.getElementById('unduh-utama')
  const keterangan = document.getElementById('unduh-keterangan')
  const versi = keterangan.textContent.match(/Versi (\S+?),/)?.[1] ?? ''

  if (alasan === 'ponsel') {
    tawarkanKirim(tombol, keterangan)
  } else if (alasan === 'linux') {
    keterangan.textContent = 'Parseindo hanya tersedia untuk Windows dan macOS.'
  } else if (alasan === 'mac-intel') {
    keterangan.textContent = 'Mac dengan prosesor Intel tidak didukung. Parseindo butuh Mac Apple Silicon (M1 ke atas).'
  } else if (paket) {
    const tautan = document.querySelector(`.menu [data-paket="${paket}"]`)
    const [jenis, ukuran] = tautan.querySelector('small').textContent.split(', ')
    const prosesor = tautan.firstChild.textContent.trim()
    tombol.href = tautan.href
    tombol.querySelector('span').textContent = `Unduh untuk ${NAMA_OS[os]}`
    keterangan.textContent = `Versi ${versi} untuk ${prosesor}, file ${jenis}, ${ukuran}. Gratis.`
    tautan.setAttribute('aria-current', 'true')
    // Cukup satu tombol yang menonjol: yang cocok dengan komputer ini.
    for (const u of document.querySelectorAll('.unduh')) u.classList.toggle('utama', u.dataset.paket === paket)
  }

  const baris = os && document.querySelector(`.sistem[data-os="${os}"]`)
  if (baris && paket) {
    baris.classList.add('milik-anda')
    const tanda = document.createElement('span')
    tanda.className = 'tanda'
    tanda.textContent = 'Sistem Anda'
    baris.querySelector('h3').append(tanda)
  }
}

/** Panah tombolnya berubah menjadi centang sebentar, supaya kliknya terasa diterima. */
function siapkanTombolUnduh() {
  const pantau = new IntersectionObserver((semua) => {
    for (const { target, isIntersecting } of semua) target.classList.toggle('tampak', isIntersecting)
  }, { threshold: 1 })
  for (const tombol of document.querySelectorAll('.unduh')) pantau.observe(tombol)
  for (const tombol of document.querySelectorAll('.unduh, #unduh-utama')) {
    tombol.addEventListener('click', () => {
      if (tombol.hash === '#unduh') return
      tombol.classList.add('diklik')
      setTimeout(() => tombol.classList.remove('diklik'), 2500)
    })
  }
}

function siapkanMenu() {
  const menu = document.getElementById('pilihan')
  addEventListener('click', (e) => { if (!menu.contains(e.target) || e.target.closest('.menu a')) menu.open = false })
  addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !menu.open) return
    menu.open = false
    menu.querySelector('summary').focus()
  })
}

// ---- Panggung: teks di kartu menjadi isian ----

// Semua data fiktif. Tiap baris kartu: label, lalu [isian, nilai] yang dipisahkan darinya.
const CONTOH = {
  ktp: {
    judul: ['PROVINSI JAWA BARAT', 'KOTA BANDUNG'],
    foto: 'biru',
    baris: [
      ['NIK', ['NIK', '3273015508900003']],
      ['Nama', ['Nama', 'SITI RAHAYU WULANDARI']],
      ['Tempat/Tgl Lahir', ['Tempat Lahir', 'BANDUNG'], ['Tanggal Lahir', '15-08-1990']],
      ['Jenis Kelamin', ['Jenis Kelamin', 'PEREMPUAN']],
      ['Alamat', ['Alamat', 'JL. CIHAMPELAS NO. 160B']],
      ['RT/RW', ['RT/RW', '004/011']],
      ['Kel/Desa', ['Kel/Desa', 'CIPAGANTI']],
    ],
  },
  sim: {
    judul: ['SURAT IZIN MENGEMUDI'],
    foto: 'merah',
    baris: [
      ['No. SIM', ['Nomor SIM', '1385-8511-000417']],
      ['1. Nama', ['Nama', 'BUDI SANTOSO PRAKOSO']],
      ['2. Tempat, Tgl Lahir', ['Tempat Lahir', 'SURABAYA'], ['Tanggal Lahir', '07-11-1985']],
      ['3. Kelamin', ['Jenis Kelamin', 'PRIA']],
      ['4. Alamat', ['Alamat', 'JL. DARMO PERMAI III/28']],
      ['5. Pekerjaan', ['Pekerjaan', 'WIRASWASTA']],
      ['Berlaku s/d', ['Berlaku Hingga', '07-11-2029']],
    ],
  },
  stnk: {
    judul: ['SURAT TANDA NOMOR KENDARAAN BERMOTOR'],
    baris: [
      ['NO. REGISTRASI', ['Nomor Polisi', 'D 1846 QZB']],
      ['NAMA PEMILIK', ['Nama Pemilik', 'AGUS HERMAWAN']],
      ['MERK', ['Merk', 'TOYOTA']],
      ['TYPE', ['Tipe', 'AVANZA 1.3 G M/T']],
      ['WARNA', ['Warna', 'HITAM METALIK']],
      ['NOMOR RANGKA', ['Nomor Rangka', 'MHKM5EA3JJK081562']],
      ['NOMOR MESIN', ['Nomor Mesin', '1NRF408815']],
      ['BERLAKU SAMPAI', ['Berlaku Sampai', '21-03-2028']],
    ],
  },
}

const ORANG = '<svg viewBox="0 0 60 80" aria-hidden="true"><path fill="#10243a" d="M6 80c0-18 10-27 24-27s24 9 24 27z"/><ellipse cx="30" cy="34" rx="13" ry="16" fill="#e8c9ae"/><path fill="#1d1512" d="M16 34c-1-16 5-22 14-22s15 6 14 22c-3-9-6-12-14-12s-11 3-14 12z"/></svg>'
const IKON_SALIN = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="8" y="8" width="13" height="13" rx="2"/><path d="M4 16a2 2 0 0 1-1-2V5a2 2 0 0 1 2-2h9a2 2 0 0 1 2 1"/></svg>'
const IKON_BERES = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m4 12 5 5L20 6"/></svg>'

const buat = (tag, isi = '', kelas = '') => {
  const el = document.createElement(tag)
  if (kelas) el.className = kelas
  el.textContent = isi
  return el
}
const jeda = (ms) => new Promise((r) => setTimeout(r, ms))

function siapkanPanggung() {
  const id = (n) => document.getElementById(n)
  const [panggung, kartu, tinta, kotak, isian, benang, kabar] =
    ['panggung', 'kartu', 'tinta', 'kotak', 'isian', 'benang', 'kabar'].map(id)
  const sinar = kartu.querySelector('.sinar')
  const tenang = matchMedia('(prefers-reduced-motion: reduce)')
  /** Satu entri per isian: teks di kartu, kotaknya, barisnya, dan benangnya. */
  let tali = []
  let putaran = 0

  const sorot = (pilihan) => {
    benang.classList.toggle('pilih', !!pilihan)
    for (const t of tali) {
      t.garis.classList.toggle('sorot', t === pilihan)
      t.kotak.classList.toggle('sorot', t === pilihan)
    }
  }

  async function salin(tombol, nama, nilai) {
    try {
      await navigator.clipboard.writeText(nilai)
    } catch {
      kabar.textContent = `${nama} tidak bisa disalin di browser ini.`
      return
    }
    tombol.innerHTML = IKON_BERES
    kabar.textContent = `${nama} tersalin.`
    await jeda(1400)
    tombol.innerHTML = IKON_SALIN
  }

  function isi(jenis) {
    const c = CONTOH[jenis]
    kartu.dataset.jenis = jenis
    tinta.replaceChildren()
    kotak.replaceChildren()
    isian.replaceChildren()
    benang.replaceChildren()
    tali = []

    const kepala = buat('header')
    kepala.append(...c.judul.map((j) => buat('div', j)))
    tinta.append(kepala)
    for (const [label, ...nilai] of c.baris) {
      const baris = buat('div', '', 'baris')
      const b = buat('b')
      nilai.forEach(([nama, teks], i) => {
        if (i) b.append(', ')
        const asal = buat('span', teks)
        b.append(asal)

        const div = buat('div')
        const tombol = buat('button', '', 'salin')
        tombol.type = 'button'
        tombol.innerHTML = IKON_SALIN
        tombol.setAttribute('aria-label', `Salin ${nama}`)
        tombol.addEventListener('click', () => salin(tombol, nama, teks))
        // Tombolnya di dalam dd, karena baris dl hanya boleh berisi dt dan dd.
        const dd = buat('dd')
        dd.append(buat('span', teks), tombol)
        div.append(buat('dt', nama), dd)
        isian.append(div)

        const garis = document.createElementNS('http://www.w3.org/2000/svg', 'path')
        benang.append(garis)
        const t = { asal, baris: div, garis, kotak: kotak.appendChild(buat('i', teks)) }
        div.addEventListener('pointerenter', () => sorot(t))
        div.addEventListener('pointerleave', () => sorot(null))
        div.addEventListener('focusin', () => sorot(t))
        div.addEventListener('focusout', () => sorot(null))
        tali.push(t)
      })
      baris.append(buat('span', label), b)
      tinta.append(baris)
    }
    if (c.foto) {
      const foto = buat('div', '', 'pasfoto')
      foto.dataset.latar = c.foto
      foto.innerHTML = ORANG
      tinta.append(foto)
    }
    tinta.append(buat('div', 'CONTOH', 'cap'))
    ukur()
  }

  /** Letak kotak dihitung dari tata letak datar, jadi tidak terpengaruh kemiringan kartu. */
  function ukur() {
    kartu.style.setProperty('--u', `${kartu.offsetWidth / 100}px`)
    for (const t of tali) {
      const b = t.asal
      Object.assign(t.kotak.style, {
        left: `${b.offsetLeft - 4}px`, top: `${b.offsetTop + 1}px`,
        width: `${b.offsetWidth + 8}px`, height: `${b.offsetHeight - 2}px`,
      })
    }
    tarikBenang()
  }

  function tarikBenang() {
    const p = panggung.getBoundingClientRect()
    for (const t of tali) {
      const a = t.kotak.getBoundingClientRect()
      const b = t.baris.getBoundingClientRect()
      const x1 = a.right - p.left, y1 = a.top + a.height / 2 - p.top
      const x2 = b.left - p.left, y2 = b.top + b.height / 2 - p.top
      const l = (x2 - x1) * 0.5
      t.garis.setAttribute('d', `M${x1.toFixed(1)} ${y1.toFixed(1)}C${(x1 + l).toFixed(1)} ${y1.toFixed(1)} ${(x2 - l).toFixed(1)} ${y2.toFixed(1)} ${x2.toFixed(1)} ${y2.toFixed(1)}`)
    }
  }

  const angkat = (t, ya) => {
    t.kotak.classList.toggle('ada', ya)
    t.asal.classList.toggle('terangkat', ya)
  }

  function selesai() {
    kartu.classList.remove('rata')
    for (const t of tali) {
      angkat(t, true)
      t.baris.classList.remove('kosong')
      t.garis.style.strokeDasharray = ''
      t.garis.style.visibility = ''
    }
    tarikBenang()
  }

  /** Satu putaran: lapisan kartu terangkat, sinar lewat, lalu tiap teks pindah ke barisnya. */
  async function mainkan() {
    const ini = ++putaran
    const batal = () => ini !== putaran
    if (tenang.matches) return selesai()

    for (const t of tali) {
      angkat(t, false)
      t.baris.classList.add('kosong')
      t.garis.style.visibility = 'hidden'
    }
    kartu.classList.add('rata')
    await jeda(250)
    if (batal()) return
    kartu.classList.remove('rata')
    sinar.getAnimations().forEach((a) => a.cancel())
    const tinggi = kartu.offsetHeight
    sinar.animate([
      { transform: `translate3d(0, ${-tinggi * 0.22}px, 64px)`, opacity: 0 },
      { opacity: 1, offset: 0.12 },
      { opacity: 1, offset: 0.88 },
      { transform: `translate3d(0, ${tinggi * 0.82}px, 64px)`, opacity: 0 },
    ], { duration: 1500, easing: 'linear' })

    await Promise.all(tali.map(async (t) => {
      // Kotak muncul saat sinar melewatinya.
      await jeda(1500 * ((t.asal.offsetTop + t.asal.offsetHeight) / tinggi) + 40)
      if (batal()) return
      angkat(t, true)
      await jeda(460)
      if (batal()) return
      await alirkan(t)
      if (batal()) return
      t.baris.classList.remove('kosong')
    }))
    if (!batal()) selesai()
  }

  /** Benang ditarik dari kotak ke baris, dengan satu titik di ujungnya. */
  async function alirkan(t) {
    if (!benang.checkVisibility()) return
    tarikBenang()
    const panjang = t.garis.getTotalLength()
    const titik = document.createElementNS('http://www.w3.org/2000/svg', 'circle')
    titik.setAttribute('r', 4)
    benang.append(titik)
    t.garis.style.visibility = ''
    const mulai = performance.now(), lama = 620
    await new Promise((beres) => {
      const langkah = (kini) => {
        const s = Math.min(1, Math.max(0, (kini - mulai) / lama))
        const e = s < 0.5 ? 4 * s ** 3 : 1 - (-2 * s + 2) ** 3 / 2
        const { x, y } = t.garis.getPointAtLength(panjang * e)
        titik.setAttribute('cx', x)
        titik.setAttribute('cy', y)
        t.garis.style.strokeDasharray = `${panjang * e} ${panjang * 2}`
        if (s < 1 && titik.isConnected) requestAnimationFrame(langkah)
        else beres()
      }
      requestAnimationFrame(langkah)
    })
    titik.remove()
    t.garis.style.strokeDasharray = ''
  }

  // Kartu ikut miring mengikuti kursor, dan benangnya ikut bergerak.
  let tuju = [0, 0], kini = [0, 0], jalan = false
  const gerak = () => {
    kini = kini.map((k, i) => k + (tuju[i] - k) * 0.09)
    const diam = kini.every((k, i) => Math.abs(tuju[i] - k) < 0.01)
    kartu.style.setProperty('--rx', `${kini[0].toFixed(2)}deg`)
    kartu.style.setProperty('--ry', `${kini[1].toFixed(2)}deg`)
    tarikBenang()
    jalan = !diam
    if (jalan) requestAnimationFrame(gerak)
  }
  const condong = (x, y) => {
    if (tenang.matches) return
    tuju = [y, x]
    if (!jalan) { jalan = true; requestAnimationFrame(gerak) }
  }
  panggung.addEventListener('pointermove', (e) => {
    if (e.pointerType !== 'mouse') return
    const p = panggung.getBoundingClientRect()
    condong(((e.clientX - p.left) / p.width - 0.5) * 16, (0.5 - (e.clientY - p.top) / p.height) * 12)
  })
  panggung.addEventListener('pointerleave', () => condong(0, 0))

  const tombolContoh = [...panggung.querySelectorAll('[data-contoh]')]
  for (const b of tombolContoh) {
    b.addEventListener('click', () => {
      for (const x of tombolContoh) x.setAttribute('aria-pressed', x === b)
      isi(b.dataset.contoh)
      mainkan()
    })
  }

  isi('ktp')
  new ResizeObserver(ukur).observe(panggung)
  document.fonts.ready.then(ukur)
  // Lapisan kartu bergeser setelah transisi, jadi benang diukur ulang di akhirnya.
  kotak.addEventListener('transitionend', (e) => { if (e.propertyName === 'transform') tarikBenang() })
  if (tenang.matches) return selesai()
  for (const t of tali) { t.baris.classList.add('kosong'); t.garis.style.visibility = 'hidden' }
  const pantau = new IntersectionObserver(([e]) => {
    if (!e.isIntersecting) return
    pantau.disconnect()
    mainkan()
  }, { threshold: 0.25 })
  pantau.observe(kartu)
}

siapkanMenu()
siapkanTombolUnduh()
siapkanUnduhan()
siapkanPanggung()
