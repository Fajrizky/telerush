# TeleRush Brand Identity

Panduan **Brand Identity resmi untuk TeleRush**, dirancang selaras dengan sistem desain di [`DESIGN.md`](./DESIGN.md) sehingga aplikasi macOS, repository GitHub, benchmark, dan materi publik terasa sebagai satu produk yang utuh.

---

## 1. Filosofi & Esensi Brand

### Makna Nama
- **TeleRush** menggabungkan *Tele* (komunikasi jarak jauh / Telegram via TDLib) dan *Rush* (kecepatan instan, ringan, tanpa jeda).
- Berakar dari nama kode awal proyek ini, **Layang** ([`benchmarks/2026-12-27-ram.md`](./benchmarks/2026-12-27-ram.md)) — surat yang meluncur ringan dan tepat sasaran.

### Metafora Inti: *"Calm Speed — Like Reading a Transcript"*
Kebanyakan aplikasi chat modern cepat tetapi berisik (penuh animasi, notifikasi, dan konsumsi RAM tinggi). TeleRush mengambil posisi sebaliknya: **kecepatan native dengan ketenangan editorial**.

- Mengikuti prinsip `DESIGN.md`: **ENERGY 1 / RHYTHM 1 / MOTION 1**.
- Cepat dibuka dan di-scroll, namun tenang saat dibaca.

### 4 Pilar Nilai Brand
1. **Quiet Craft** — UI yang tahu diri: tidak berebut perhatian dengan isi percakapan.
2. **Measured Honesty** — Semua klaim berbasis angka yang bisa direproduksi, lengkap dengan batasannya.
3. **Native Discipline** — Menghormati macOS: RAM rendah, keyboard-first, VoiceOver, dan tampilan sistem.
4. **Local-First Privacy** — Tanpa telemetri, demo offline terpisah, kendali penuh di perangkat pengguna.

### Tagline
- **Utama (Hero / GitHub):** *"Calm speed for Telegram on macOS."*
- **Teknis (HN / Reddit / Dev):** *"A 58 MiB native Telegram client for Apple Silicon."*
- **Singkat (Social Bio):** *"Read like a transcript. Run like native."*

---

## 2. Sistem Warna (Color System)

TeleRush **sengaja tidak memakai biru Telegram (`#2AABEE`)**. Warna utamanya adalah **satu aksen Teal tenang** di atas netral bernuansa hijau-pinus (*pine-tinted neutrals*). Selain memberi karakter instrumen presisi yang tenang, ini juga menghindari kemiripan *trade dress* dengan klien resmi Telegram.

### A. Warna Brand & Aksen Utama
| Nama Token | Hex | Peran |
| :--- | :--- | :--- |
| **Rush Teal** | `#00695F` | Warna utama brand (Light mode, CTA, Send, badge GitHub, focus ring) |
| **Signal Mint** | `#71DECB` | Aksen utama Dark mode, sparkline Diagnostics, highlight grafik gelap |
| **Mist Teal** | `#D8EFEB` | Surface terpilih (Light), callout lembut, outgoing bubble (Light) |
| **Abyssal Teal** | `#183D38` | Surface terpilih (Dark), dasar gradasi App Icon & banner gelap |

### B. Netral (Light Mode — *Paper & Ink*)
| Nama Token | Hex | Peran |
| :--- | :--- | :--- |
| **Pine Ink** | `#192322` | Teks utama, judul, nama kontak |
| **Muted Slate** | `#505D5C` | Teks sekunder, timestamp, preview, label metadata |
| **Alabaster Mist** | `#F3F6F5` | Background sidebar & kartu sekunder |
| **Paper White** | `#FFFFFF` | Kanvas utama percakapan |

### C. Netral (Dark Mode — *Obsidian & Chalk*)
| Nama Token | Hex | Peran |
| :--- | :--- | :--- |
| **Chalk** | `#F1F5F4` | Teks utama & judul |
| **Silver Mist** | `#B1BFBD` | Teks sekunder, preview, metadata |
| **Graphite Teal** | `#202827` | Background sidebar & kartu sekunder |
| **Obsidian Slate** | `#151B1B` | Kanvas utama & latar banner marketing |

### Aturan Proporsi Warna (*90 / 8 / 2 Rule*)
- **90% Netral** (kanvas + tinta teks) agar fokus tetap di pesan/konten.
- **8% Soft Teal** (`#D8EFEB` / `#183D38`) untuk status terpilih atau area sorotan.
- **2% Solid Accent** (`#00695F` / `#71DECB`) hanya untuk aksi utama (*Send*, item aktif, atau bar pemenang pada grafik benchmark).
- **Aksesibilitas:** Semua pasangan teks wajib minimal rasio kontras **4.5:1**, focus ring minimal **3:1**.

---

## 3. Logo & App Icon Resmi: *"The Swift Transcript"*

> **Catatan Trademark:** Karena TeleRush adalah klien unofficial, ikon **tidak boleh** menggunakan siluet pesawat kertas biru milik Telegram.

### A. Anatomi & Makna Simbol (Opsi A — Final)
Simbol resmi TeleRush adalah ***The Swift Transcript***, terdiri dari 2 elemen geometris yang saling mengunci:
1. **Bilah Atas Miring (*The Rush Blade* — Signal Mint `#71DECB`)**: bilah diagonal tegas yang meluncur ke kanan atas (~21°), merepresentasikan kecepatan native dan pesan yang melesat tanpa jeda.
2. **Tiang & Sayap Paralel (*The Transcript Stem* — Chalk `#F1F5F4`)**: garis atas sejajar dengan bilah Signal Mint dan batang vertikal tegak lurus ke bawah, membentuk huruf **`T`** abstrak sekaligus jangkar baca transkrip yang tenang.

### B. Spesifikasi Teknis macOS App Icon (HIG Grid `1024 × 1024`)
- **Canvas Ekspor:** `1024 × 1024 px` PNG transparan.
- **Area Squircle Terlihat:** `824 × 824 px` (margin aman `100 px` di tiap sisi agar selaras dengan Dock macOS dan drop shadow sistem).
- **Corner Radius:** `186 px` (proporsi continuous curve macOS pada skala `824 px`).
- **Latar Squircle:** Gradasi vertikal linear dari **Obsidian Slate (`#151B1B`)** di atas ke **Abyssal Teal (`#183D38`)** di bawah.
- **Inner Rim Highlight:** Garis tepi dalam tipis `5 px` (setara `~1 px` pada ukuran kecil) warna **Signal Mint (`#71DECB`)** dengan opacity `18%`.
- **Safe Area Simbol:** Simbol berada di dalam grid tengah ~`50%–58%` dari lebar squircle agar tetap bernapas lega di Dock.

### C. Panduan Ukuran `.iconset` macOS
| File PNG | Ukuran (px) | Catatan |
| :--- | :--- | :--- |
| `icon_16x16.png` | `16 × 16` | Gunakan versi vektor tajam atau monokrom bila di menubar |
| `icon_16x16@2x.png` / `icon_32x32.png` | `32 × 32` | Celah antar dua bilah wajib tetap terbuka jelas |
| `icon_32x32@2x.png` | `64 × 64` | Skala kecil Sidebar / Spotlight |
| `icon_128x128.png` | `128 × 128` | Tampilan standar Finder |
| `icon_128x128@2x.png` / `icon_256x256.png` | `256 × 256` | Tampilan besar Finder / Dock |
| `icon_256x256@2x.png` / `icon_512x512.png` | `512 × 512` | High-res preview |
| `icon_512x512@2x.png` | `1024 × 1024` | Master asset (`AppIcon.icns`) |

### D. Aturan Penggunaan & Larangan (Do / Don't)
- **Clear Space:** Jarak kosong minimal di sekitar ikon = **`1/4` lebar squircle** (`0.25×`).
- **Gunakan varian monokrom** (`telerush-icon-mono.svg`) untuk macOS menubar template image (`isTemplate = true`), favicon `16×16`, dan badge monokrom README.
- **Jangan** memutar, membalik secara horizontal, atau mengubah kemiringan sudut bilah atas.
- **Jangan** mengganti Signal Mint dengan biru Telegram (`#2AABEE`).
- **Jangan** menambahkan *drop shadow* berat di luar squircle di dalam master SVG (biarkan macOS / kontainer UI yang memberi elevasi).

### E. Wordmark & File Aset SVG
- Penulisan resmi: **`TeleRush`** (PascalCase, tanpa spasi), **SF Pro Display Semibold** / **Inter Semibold**, tracking `-0.02em`.
- Variasi dual-tone: `Tele` (`#192322` Light / `#F1F5F4` Dark) + `Rush` (`#00695F` Light / `#71DECB` Dark).

| File | Penggunaan |
| :--- | :--- |
| `telerush-icon.svg` | Master App Icon squircle `1024×1024` (*The Swift Transcript*) |
| `telerush-icon-mono.svg` | Ikon monokrom `24×24` (`currentColor`) untuk menubar, favicon, dan badge |
| `telerush-wordmark-dark.svg` | Wordmark dual-tone untuk Dark Mode & banner Obsidian Slate |
| `telerush-wordmark-light.svg` | Wordmark dual-tone untuk Light Mode & README |

---

## 4. Tipografi

### A. Dalam Aplikasi (Native macOS — sesuai `DESIGN.md`)
- **Font:** macOS System Font (**SF Pro**).
- **Skala:**
  - Isi pesan: `15 pt / 21 pt` Regular
  - Nama kontak / pengirim: `14 pt / 19 pt` Semibold
  - Preview & metadata: `13 pt / 18 pt` Regular
- **Angka:** Wajib `tabular-nums` untuk timestamp, posisi halaman, dan angka Diagnostics agar tidak bergeser saat berubah.

### B. Materi Marketing, Web & Grafik Sosial
- **Headline / Display:** **SF Pro Display** atau **Inter** (Semibold / Bold, tracking `-0.025em`).
- **Body Copy:** **Inter** atau **SF Pro Text** (Regular, line-height `1.5–1.6`).
- **Data, Benchmark & CLI:** **SF Mono** atau **JetBrains Mono** — dipakai untuk menonjolkan angka (`58 MiB`), shortcut (`Cmd+Shift+D`), dan perintah CLI (`--login`).

---

## 5. Bahasa Visual Marketing

1. **GitHub Social Preview (`1280 × 640 px`):**
   - Latar **Obsidian Slate (`#151B1B`)** dengan grid titik sangat tipis.
   - **Sisi Kiri:** Ikon squircle + wordmark `TeleRush` + subjudul *"Native macOS Telegram client prototypes"* + 3 pill monospace (`58 MiB`, `Apple Silicon`, `Apache-2.0`).
   - **Sisi Kanan:** Tangkapan layar UI Rune (Dark mode) dengan panel **Resources & Diagnostics (`Cmd+Shift+D`)** terbuka.
2. **Gaya Grafik Benchmark:**
   - Hindari efek 3D atau warna pelangi.
   - Gunakan bar horizontal bersih: bar **Rust + Rune** menggunakan **Signal Mint (`#71DECB`)** di latar gelap atau **Rush Teal (`#00695F`)** di latar terang; prototipe lain menggunakan **Muted Slate (`#505D5C`)**.
   - Selalu sertakan catatan metodologi kecil di footer grafik (*"Median physical footprint · 176 launches · Apple Silicon · offline demo + TDLib probe"*).
3. **Gaya Motion (Video Demo / GIF):**
   - Cepat, bersih, tanpa transisi heboh (*MOTION 1*).
   - Fokus memperlihatkan responsivitas nyata: scroll cepat 100.000 pesan, pencarian `Cmd+K`, dan sparkline RAM yang stabil di bawah 60 MiB.

---

## 6. Brand Voice & Tone

**Kepribadian:** *Engineer-to-engineer, tenang, lugas, dan rendah hati.*

| Lakukan (Do) | Hindari (Don't) |
| :--- | :--- |
| Pakai angka spesifik & terukur (*"58 MiB median physical footprint across 176 launches"*) | Klaim bombastis (*"Blazingly fast", "Telegram killer", "Revolutionary"*) |
| Jujur soal status alpha & keterbatasan (*"Experimental, ad-hoc signed, offline demo by default"*) | Menyembunyikan caveat benchmark atau status belum notarized |
| Kalimat pendek, aktif, dan langsung ke inti | Paragraf pemasaran panjang penuh buzzword |
| Cantumkan *"Unofficial native macOS client for Telegram"* di deskripsi publik | Memberi kesan berafiliasi resmi dengan Telegram |
