<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/branding/telerush-wordmark-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/branding/telerush-wordmark-light.svg">
  <img alt="TeleRush" src="docs/branding/telerush-wordmark-light.svg" width="320">
</picture>

**Klien Telegram desktop yang lebih tenang.**

Proyek klien desktop Telegram tidak resmi dan ringan, berpusat pada prototipe UI native dan data chat sintetis bersama.

Kami membandingkan empat prototipe desktop native dengan riwayat sintetis yang sama. Dalam benchmark Apple Silicon macOS, build terdepan (Rust + Rune + TDLib) membuka demo chat 100,000 pesan dengan jejak fisik median **58 MiB** dari 176 peluncuran.

[![Status: early alpha](https://img.shields.io/badge/status-early%20alpha-505D5C?style=flat-square)](#status-and-license)
[![Platform: macOS · Linux · Windows](https://img.shields.io/badge/platform-macOS%20%C2%B7%20Linux%20%C2%B7%20Windows-00695F?style=flat-square)](#status-and-license)
[![TDLib: 1.8.72](https://img.shields.io/badge/TDLib-1.8.72-00695F?style=flat-square)](native/tdlib/README.md)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-505D5C?style=flat-square)](LICENSE)

[Mengapa TeleRush](#why-telerush) · [Benchmark](#benchmarks) · [Cara kerja](#how-it-works) · [Di dalam aplikasi Rune](#inside-the-rune-app) · [Mulai cepat](#quick-start) · [Login langsung](#trying-your-real-telegram-account) · [Roadmap](#where-the-project-is-headed)

[English](README.md) · [Bahasa Indonesia](README.id.md) · [简体中文](README.zh-CN.md) · [Español](README.es.md)

</div>

> [!NOTE]
> TeleRush adalah proyek desktop eksperimental tidak resmi yang membandingkan empat prototipe UI native. Belum ada toolkit produksi yang dipilih, dan dukungan platform berbeda menurut prototipe. Untuk mencoba dengan aman, jalankan Rune dengan `--demo`; menjalankan Rune tanpa flag itu dapat terhubung ke akun Telegram sungguhan.

<a id="quick-start"></a>

## Mulai cepat

Ini adalah jalur mulai cepat **macOS Apple Silicon untuk Rune**, bukan perintah build desktop universal. Diperlukan Xcode Command Line Tools dan toolchain Rust terkini. Artefak rilis Linux dan Windows masih eksperimental; lihat [Status dan lisensi](#status-and-license) untuk cakupannya.

Perintah di sini memakai `--offline --locked` setelah dependensi Cargo tersimpan di lokal. Pada mesin baru, unduh dependensi terkunci terlebih dahulu, lalu build dan buka Rune secara offline:

```sh
# Hanya pertama kali (menyimpan dependensi Cargo terkunci):
cargo fetch --locked --manifest-path app/Cargo.toml
cargo fetch --locked --manifest-path fixtures/Cargo.toml

# Build dan jalankan demo offline Rune:
cargo build --offline --locked --release --manifest-path app/Cargo.toml
./app/target/release/telerush-rune --demo
```

Ingin mencoba stack lain? Lihat [Blood](prototypes/blood/README.md), [Iced](prototypes/iced/README.md), atau [Slint](prototypes/slint/README.md).

<a id="why-telerush"></a>

## Mengapa TeleRush

| Gagasan | Wujudnya dalam praktik |
| --- | --- |
| Ukur RAM, jangan menebak | Kami membuat empat prototipe native Apple Silicon dengan riwayat chat palsu yang persis sama dan menjalankan 176 peluncuran terukur. Rust + Rune + TDLib unggul dengan 58 MiB, 37 MiB lebih ringan daripada prototipe Slint pada layar yang sama. |
| Dirancang agar terbaca seperti transkrip | Tepi kiri konsisten, warna macOS terang dan gelap yang tenang, satu aksen teal untuk fokus dan pilihan, tombol 44 × 44 pt berlabel VoiceOver, serta kendali keyboard penuh. |
| Sandbox offline yang aman | Blood, Iced, dan Slint hanya berjalan offline. Rune menyediakan flag `--demo` eksplisit untuk chat lokal palsu, sedangkan peluncuran normal langsung membuka login/chat langsung. |
| Lihat penggunaan sumber daya aplikasi | Tekan `Cmd+Shift+D` di Rune untuk membuka Resources & Diagnostics. Panel ini menampilkan angka CPU, RAM, dan disk saat diperlukan, lalu berhenti melakukan polling sepenuhnya saat ditutup atau dijeda. |

<a id="benchmarks"></a>

## Benchmark

Segera setelah diluncurkan, Rust + Rune + TDLib menggunakan RAM paling sedikit pada demo chat penuh (**58 MiB**), sedikit di bawah Blood (**60 MiB**). Jika hanya membuka jendela kosong tanpa TDLib, Blood paling ringan (**35 MiB**).

```mermaid
xychart-beta
    title "Memori Setelah Peluncuran (Lebih Rendah Lebih Baik, MiB)"
    x-axis ["Rust + Rune", "Blood", "Rust + Iced", "Rust + Slint"]
    y-axis "RAM (MiB)" 0 --> 100
    bar [58, 60, 71, 95]
    line [42, 35, 64, 85]
```

Batang menunjukkan demo chat penuh dengan TDLib dimuat (`58`, `60`, `71`, `95` MiB). Garis menunjukkan baseline jendela kosong tanpa TDLib (`42`, `35`, `64`, `85` MiB).

| Prototipe | Kosong (MiB) | Kosong + TDLib (MiB) | Demo chat (MiB) | Demo chat + TDLib (MiB) | Demo chat + TDLib (visual) |
| --- | ---: | ---: | ---: | ---: | --- |
| **Rust + Rune** | **42** | **43** | **56** | **58** | `██████░░░░` 58 MiB |
| Blood | 35 | 37 | 58 | 60 | `██████░░░░` 60 MiB |
| Rust + Iced | 64 | 65 | 69 | 71 | `███████░░░` 71 MiB |
| Rust + Slint | 85 | 87 | 94 | 95 | `█████████░` 95 MiB |

Ini adalah **pengukuran Apple Silicon macOS**, bukan hasil lintas platform. Pengujian dilakukan pada Mac arm64 (macOS 27.2.1) dengan jendela 1000 × 700 selama 176 peluncuran (1 pemanasan dan 10 pengukuran per baris). Mode TDLib memuat `libtdjson` 1.8.72 dan menjalankan pemeriksaan parser teks singkat (`getTextEntities`).

Catatan penting: angka ini mengukur *physical footprint* macOS (biaya memori nyata yang dilaporkan untuk satu proses) sekitar 3 detik setelah peluncuran. Angka ini belum menjelaskan RAM idle jangka panjang, kecepatan startup, kelancaran scrolling, atau sinkronisasi akun sungguhan. Karena itu Rust + Rune + TDLib adalah kandidat terdepan, belum pilihan final. Detail tersedia di [laporan benchmark lengkap](benchmarks/2026-12-27-ram.md) dan [protokol benchmark](benchmarks/README.md).

<a id="how-it-works"></a>

## Cara kerja

Mode demo dan mode Telegram langsung sepenuhnya terpisah. Pesan dari akun nyata tidak pernah bercampur dengan chat demo palsu.

```mermaid
flowchart LR
    subgraph Demo["Demo Offline (--demo di Rune)"]
        A["Jalankan prototipe demo<br/>(atau telerush-rune --demo)"] --> B["Chat lokal palsu<br/>(1.000 chat, tanpa jaringan)"] --> C["Jendela Demo macOS"]
    end

    subgraph Live["Akun Langsung (Default Rune)"]
        D["Jalankan TeleRush / telerush-rune"] --> E["TDLib lokal 1.8.72<br/>+ database.key lokal"] --> F["Server Telegram"] --> G["Jendela Kotak Masuk Langsung"]
    end
```

Perbandingan keempat prototipe saat ini:

| Prototipe | Dibangun dengan | Sidebar | Draf | Mode |
| --- | --- | --- | --- | --- |
| [Rune](app/Cargo.toml) | Rust + Rune | Virtualisasi (merender baris yang terlihat) | Disimpan per chat | Login langsung (default) dan `--demo` |
| [Blood](prototypes/blood/README.md) | Blood (`ui.app`, Clang 16+) | 1,000 tombol (semua dibuat di awal) | Dihapus saat berpindah | Demo offline saja |
| [Iced](prototypes/iced/README.md) | Rust + Iced 0.14 (`tiny-skia`) | Daftar bergulir | Dihapus saat berpindah | Demo offline saja |
| [Slint](prototypes/slint/README.md) | Rust + Slint 1.19.1 (`winit` + `FemtoVG`) | Daftar bergulir | Dihapus saat berpindah | Demo offline saja (lihat catatan lisensi Slint) |

<a id="inside-the-rune-app"></a>

## Di dalam aplikasi Rune

Susunan jendela tiga panel Rune di macOS:

```text
┌────────┬──────────────────────┬──────────────────────────────────────────┐
│  All   │  Search chats...     │  Chat Title         Older  Newer  Latest │
│ Unread ├──────────────────────┼──────────────────────────────────────────┤
│ Pinned │ [AB] Alice     10:42 │  ┌─────────────────────────┐             │
│ Drafts │      See you at 5!   │  │ Alice                   │             │
│  Mute  │                      │  │ Did you check the build?│             │
│        │ [CD] Dev Team  09:15 │  └─────────────────────────┘             │
│        │      Draft: Pushing  │                  ┌─────────────────────┐ │
│        │                      │                  │ You                 │ │
│        │ [EF] Notes     Mon   │                  │ Yep, 58 MiB on Mac. │ │
│        │      Saved locally   │                  └─────────────────────┘ │
│  Diag  │                      ├──────────────────────────────────────────┤
│  Sets  │                      │  Message...                      [Send]  │
└────────┴──────────────────────┴──────────────────────────────────────────┘
```

| Area | Fitur Rune |
| --- | --- |
| Navigasi dan penemuan | Rel folder ramping (`All`, `Unread`, `Pinned`, `Drafts`, `Muted`, `Archived`), pencarian chat, pencarian pesan global lintas chat, pencarian **New chat** berdasarkan kontak atau `@username`, pintasan **Saved Messages**, pengurutan, banner status koneksi, status online/terakhir terlihat, dan menu konteks klik kanan (pin, mute, tandai belum dibaca, arsipkan, hapus draf, salin nama). |
| Membaca dan berkirim pesan | Chat privat, Groups, Channels hanya-baca, dan Supergroup Forum Topics (isolasi draf per topik). Salin dengan drag-select, entitas teks kaya TDLib (bold, italic, kode monospace, blok preformat, spoiler, tautan, mention), format markdown saat mengirim, balas/kutip, pemilih forward, reaksi emoji cepat, banner pesan tersemat, lompat ke pesan dengan sorotan, voting polling interaktif, pin/unpin pesan, Edit dan Delete di tempat, Join/Leave chat, sinkronisasi draf server, dan menu gelembung klik kanan. |
| Berkas, media, dan keamanan | Chat Info dengan berkas bersama, unggah foto/dokumen dengan caption, lampiran drag-and-drop, tempel gambar clipboard (`Cmd+Shift+V` di macOS), thumbnail foto inline dan penampil gambar (BMP + konverter fallback OS di macOS, Linux, dan Windows), kartu Voice/Video/Video note/Sticker dengan unduhan dan **Open in player**, pratinjau teks aman 16 KiB, serta konfirmasi sebelum membuka tautan web apa pun. |
| Pengaturan dan diagnostik | Settings lokal (`~/Library/Application Support/TeleRush/settings.json` di macOS) untuk tampilan, ukuran teks, kepadatan, lebar sidebar, dan pintasan kirim, serta panel Resources & Diagnostics sesuai permintaan (`Cmd+Shift+D`). |

### Pintasan keyboard

| Pintasan | Fungsi |
| --- | --- |
| `Cmd+1` hingga `Cmd+6` | Beralih folder sidebar (`All`, `Unread`, `Pinned`, `Drafts`, `Muted`, `Archived`) |
| `Alt+Up` / `Alt+Down` | Pindah ke chat sebelumnya atau berikutnya pada daftar yang difilter |
| `Cmd+K` | Fokus ke pencarian chat (kembali ke sidebar pada jendela sempit) |
| `Cmd+F` | Buka dan fokus ke pencarian pesan dalam chat |
| `Cmd+Shift+V` | Siapkan gambar PNG dari clipboard untuk dikirim (macOS) |
| `Cmd+,` | Buka Settings |
| `Cmd+Shift+D` | Tampilkan/sembunyikan Resources & Diagnostics |
| `Escape` | Tutup dialog, penampil, konfirmasi, Settings, atau Diagnostics yang terbuka |

<a id="trying-your-real-telegram-account"></a>

## Mencoba akun Telegram sungguhan

> [!CAUTION]
> Menjalankan Rune tanpa `--demo` menghubungkan aplikasi ke akun Telegram sungguhan. Pesan dan berkas yang dikirim akan sampai kepada orang sungguhan, dan pemuatan riwayat atau media memakai koneksi jaringan (atau data seluler). Jika hanya ingin menjelajahi UI, gunakan `--demo`.

1. Build Rune seperti di atas dan siapkan [library TDLib lokal](native/tdlib/README.md). Pastikan berfungsi dengan `./app/target/release/telerush-rune --tdlib-check` (ini tidak menghubungkan ke Telegram).
2. Build paket menyertakan pasangan API aplikasi TeleRush saat build. Build dari source dapat memakai ulang pasangan API yang sudah tersimpan di Keychain; tanpa salah satunya, build tersebut tidak akan terhubung.
3. Buka TeleRush (atau jalankan `./app/target/release/telerush-rune`):

   ```sh
   ./app/target/release/telerush-rune
   ```

4. Rune terhubung otomatis saat diluncurkan. Build tertanam memakai pasangan bawaannya tanpa membaca kredensial API dari Keychain, dan menyimpan kunci database TDLib secara lokal di `~/Library/Application Support/TeleRush/database.key` (`0600`) sehingga tidak perlu prompt Keychain untuk kunci database. Jika pernah masuk sebelumnya, sesi mungkin terbuka kembali tanpa pemindaian QR baru.
5. Jika kode QR muncul, buka Telegram di ponsel, masuk ke **Settings > Devices > Link Desktop Device**, lalu pindai. Jika memakai verifikasi dua langkah, masukkan kata sandi hanya di kolom kata sandi. Jangan pernah membagikan QR login atau tangkapan layarnya.

Menutup jendela membuat sesi siap digunakan lagi. Logout hanya mengonfirmasi bahwa TeleRush menghapus data secara lokal; ini tidak menjamin sesi dicabut dari server Telegram. Periksa **Settings > Devices** di ponsel dan akhiri sesi TeleRush yang tersisa (meskipun pemindaian QR dibatalkan). Baca [SECURITY.md](SECURITY.md) sebelum pengujian dan [PRIVACY.md](PRIVACY.md) untuk cara kerja penyimpanan lokal, pembersihan logout, dan notifikasi.

<details>
<summary><strong>Tips inbox langsung, batas berkas, indikator dibaca, dan notifikasi</strong></summary>

Coba **Saved Messages** terlebih dahulu untuk pengujian privat yang aman. Periksa kembali judul chat sebelum mengirim, lalu cek ponsel untuk memastikan pesan tiba. Tutup jendela, buka kembali dengan `--login`, lalu klik **Connect** untuk menguji pemulihan sesi.

Inbox langsung mendukung chat privat, grup biasa, channel siaran hanya-baca, topik forum supergroup, dan chat arsip (`chatListArchive`). Secret chat tidak didukung. Gunakan kontrol riwayat untuk memuat pesan lama, lompat ke pesan tertentu yang dipin/dikutip/ditemukan, atau kembali ke pesan terbaru. Celah pada riwayat lokal tidak berarti Telegram menghapus sesuatu.

Indikator dibaca hanya dikirim untuk pesan masuk yang terlihat di layar saat jendela Rune kembali mendapat fokus. Menggulir saat jendela tetap fokus saat ini tidak mengirim indikator dibaca (detail di [PRIVACY.md](PRIVACY.md)).

Pemeriksaan ukuran berkas dilakukan sebelum unggah: maksimal 10 MiB untuk foto JPEG/PNG dan 20 MiB untuk dokumen. Jangan ubah berkas sampai unggahan selesai. Unduhan mengekspor maksimal 20 MiB ke `~/Downloads/TeleRush-*.download` (batas ini berlaku untuk berkas yang diekspor, bukan total lalu lintas jaringan atau cache TDLib). Perlakukan berkas masuk sebagai tidak tepercaya.

Notifikasi desktop bersifat opsional dan hanya muncul saat TeleRush terbuka. Peringatan menyembunyikan pengirim, chat, dan teks pesan. Jika macOS memblokir banner, periksa Focus dan System Settings > Notifications. Notifikasi AppleScript lokal mungkin muncul di bawah Script Editor, bukan TeleRush.

</details>

## Flag yang berguna

| Flag | Perilaku |
| --- | --- |
| `(no flags)` | Pada Blood, Iced, dan Slint, membuka demo offline. Pada Rune, langsung membuka login/chat dan terhubung otomatis (sama dengan `--login`). |
| `--demo` | Pada Rune, membuka demo offline dengan 1,000 chat palsu (masing-masing 100,000 pesan, 256 ditampilkan sekaligus). |
| `--empty` | Membuka jendela kosong 1000 × 700 untuk pemeriksaan baseline memori (berfungsi pada keempat prototipe). |
| `--tdlib-check` | Menjalankan tes parser TDLib offline singkat `getTextEntities` tanpa membuka jendela (memerlukan [build TDLib lokal](native/tdlib/README.md)). |
| `--tdlib` | Menjalankan `--tdlib-check` terlebih dahulu, lalu membuka demo offline. Tetap tanpa login Telegram. |
| `--login` | Secara eksplisit membuka jendela login/chat Rune (kini default saat dijalankan tanpa flag). |

## Tata letak proyek dan pemeriksaan lokal

```text
telerush/
├── prototypes/
│   ├── rune/        # Rust + Rune (kandidat terdepan, memiliki --login opsional)
│   ├── blood/       # Blood ui.app (lihat prototypes/blood/README.md)
│   ├── iced/        # Rust + Iced 0.14 (lihat prototypes/iced/README.md)
│   └── slint/       # Rust + Slint 1.19.1 (lihat prototypes/slint/README.md)
├── fixtures/        # Generator chat palsu bersama (lihat fixtures/README.md)
├── native/tdlib/    # Build TDLib lokal 1.8.72 dan smoke test (lihat native/tdlib/README.md)
├── benchmarks/      # Sampler peluncuran, runner, dan laporan RAM (lihat benchmarks/README.md)
├── docs/branding/   # Aset merek (wordmark SVG, ikon aplikasi, pratinjau sosial)
└── release/         # Pengemasan lokal offline dan pemeriksaan lisensi (lihat release/README.md)
```

Jalankan pemeriksaan offline cepat berikut dari root proyek tanpa membuka jendela:

```sh
cargo test --offline --locked --manifest-path fixtures/Cargo.toml
python3 -B -m unittest discover -s benchmarks
```

Anda juga dapat menghitung ulang ringkasan benchmark dari CSV lokal tanpa meluncurkan aplikasi: `python3 -B benchmarks/compare.py --summary <csv>`. Untuk build atau menguji tiap prototipe secara terpisah, lihat [CONTRIBUTING.md](CONTRIBUTING.md).

<a id="where-the-project-is-headed"></a>

## Arah proyek

```mermaid
flowchart LR
    S1["1. Four offline demos<br/>& 176 RAM tests (Done)"] --> S2["2. Virtualize Blood<br/>sidebar (Next)"]
    S2 --> S3["3. Measure idle RAM,<br/>CPU & scroll speed"]
    S3 --> S4["4. Pick the final<br/>desktop toolkit"]
```

Jika ingin membantu, hal berikut paling kami perlukan:

- Memvirtualisasi sidebar Blood agar dapat dibandingkan secara adil dengan Rune pada daftar 1,000 chat yang sama.
- Mengukur RAM dan CPU idle berkelanjutan, waktu startup, dan kelancaran scrolling.
- Menguji navigasi keyboard dan VoiceOver pada tampilan macOS terang dan gelap.

Lihat [ROADMAP.md](ROADMAP.md) untuk rencana lengkap, [CONTRIBUTING.md](CONTRIBUTING.md) untuk aturan build offline, dan [DESIGN.md](DESIGN.md) untuk pemeriksaan antarmuka.

## Dokumen dan tautan

| Dokumen | Isi |
| --- | --- |
| [ROADMAP.md](ROADMAP.md) | Yang sudah selesai, berikutnya, dan cakupan pengujian langsung |
| [DESIGN.md](DESIGN.md) | Warna, jarak, kendali keyboard, dan pemeriksaan penerimaan |
| [BRANDING.md](BRANDING.md) | Identitas merek resmi, token warna, aset logo, dan panduan gaya bahasa |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Aturan build offline, perintah prototipe, dan cara melaporkan perubahan |
| [SECURITY.md](SECURITY.md) | Keamanan akun, penanganan Keychain/API, data lokal, dan pelaporan privat |
| [PRIVACY.md](PRIVACY.md) | Penyimpanan, polling diagnostik, pembersihan logout, dan batas saat ini |
| [CHANGELOG.md](CHANGELOG.md) | Status alpha dan pembaruan Rune yang belum dirilis |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Harapan komunitas |
| [benchmarks/2026-12-27-ram.md](benchmarks/2026-12-27-ram.md) | Laporan benchmark RAM lengkap dan detail penyiapan |
| [release/README.md](release/README.md) | Langkah pengemasan lokal Apple Silicon dan daftar periksa rilis |

<a id="status-and-license"></a>

## Status dan lisensi

TeleRush adalah proyek eksperimental alpha awal. GitHub Releases menyediakan artefak untuk tiga platform:

- **macOS (Apple Silicon, platform utama yang diukur):** `TeleRush-<tag>-arm64.dmg` dan `TeleRush-<tag>-arm64.zip` berisi `TeleRush.app` (`io.github.fajrizky.telerush`). Build ditandatangani ad-hoc untuk pengujian pribadi, bukan ditandatangani Developer ID atau dinotariskan Apple.
- **Linux (`x86_64`, awal/eksperimental):** `TeleRush-<tag>-linux-x86_64.tar.gz` (`telerush-rune` + `libtdjson.so`).
- **Windows (`x86_64`, awal/eksperimental):** `TeleRush-<tag>-windows-x86_64.zip` (`telerush-rune.exe` + `tdjson.dll`).

Checksum diterbitkan bersama setiap rilis dalam `SHA256SUMS`. Anda juga dapat build lokal dari source dengan perintah offline di atas. Perlu diketahui bahwa build Linux dan Windows belum di-benchmark atau diuji terhadap sesi langsung sedalam macOS Apple Silicon.

Proyek ini berada di `Fajrizky/telerush` dan merupakan open source dengan lisensi [Apache-2.0](LICENSE). Jika berencana merilis prototipe Slint sendiri, baca [prototypes/slint/README.md](prototypes/slint/README.md) terlebih dahulu karena Slint memiliki aturan lisensi tersendiri.
