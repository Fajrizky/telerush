# Implementasi: progres download di Rune

## Tujuan

Berikan feedback yang lebih informatif saat attachment sedang diunduh. Saat
TDLib menyediakan ukuran yang valid, tampilkan persentase/progress; jika tidak,
pertahankan status indeterminate yang ada. Status harus tetap berada di dekat
attachment dan tidak mengubah layout transcript secara agresif.

## Batas perubahan

### Termasuk

- Bawa `downloaded_size` dan ukuran total yang valid dari `updateFile` ke state
  transfer/attachment Rune.
- Perbarui state download yang sedang berlangsung tanpa mengganti statusnya
  menjadi selesai sebelum file benar-benar tersedia.
- Tampilkan teks persentase yang terbaca dan progress indicator pada attachment
  di timeline dan panel informasi attachment bila panel itu menampilkan status
  download yang sama.
- Jika ukuran total nol/tidak diketahui atau nilai progres tidak valid, tampilkan
  status indeterminate `Downloading…`, bukan angka hasil tebakan.
- Tambahkan synthetic tests untuk pemetaan dan perubahan progres, penyelesaian
  download, nilai ukuran tidak valid, serta rendering status/progres.
- Pertahankan aturan aksesibilitas Rune: status dapat dipahami tanpa warna atau
  posisi bar; status disajikan sebagai teks aksesibel; layout tetap membungkus
  pada lebar sempit dan skala teks besar.

### Tidak termasuk

- Tombol batal atau request TDLib `cancelDownloadFile`. Walaupun TDLib
  menyediakannya, Rune belum memiliki jalur cancel dan download saat ini memakai
  request sinkron. Ini perlu rancangan lifecycle terpisah agar cancel tidak
  bertabrakan dengan reply/penyelesaian transfer.
- Progress upload, retry otomatis, perubahan batas ukuran, desain ulang bubble,
  dependency baru, perubahan lockfile, perubahan prototipe lain, atau benchmark
  yang meluncurkan aplikasi.
- Pengujian dengan akun Telegram nyata atau akses kredensial.

## Perilaku yang diharapkan

| Kondisi | Hasil |
|---|---|
| Download baru dimulai | `Starting download…` atau status awal yang sudah ada |
| Ukuran total valid, file belum lengkap | Teks `Downloading · N%` dan progress indicator |
| Ukuran total tidak diketahui/tidak valid | `Downloading…`, tanpa persentase |
| Download selesai | Status/progress diganti dengan aksi attachment yang tersedia |
| Download gagal/tidak tersedia | Pertahankan feedback gagal yang ada |

Persentase dibatasi ke rentang valid agar data TDLib yang tidak konsisten tidak
menampilkan angka di luar rentang. Perubahan angka tidak boleh membuat VoiceOver
membacakan setiap update dengan frekuensi tinggi; teks status tetap tersedia
untuk aksesibilitas.

## Kandidat area kode

- `app/src/messaging.rs` untuk state progres attachment/transfer.
- `app/src/messaging/media.rs` untuk memetakan `updateFile` dan menghitung/
  memvalidasi progres.
- `app/src/messaging/engine/updates.rs` dan `engine/requests.rs` hanya bila
  diperlukan agar snapshot transfer diperbarui secara konsisten.
- `app/src/login/inbox/view/timeline.rs` serta
  `app/src/login/inbox/view/overlays.rs` untuk menampilkan status download.
- Tes sintetis pada modul media, engine, dan inbox.

## Kriteria penerimaan

1. `updateFile` dengan `downloaded_size` dan ukuran total valid memperbarui
   progress yang terlihat tanpa mengubah status menjadi selesai.
2. Ukuran total nol/tidak tersedia atau data progres invalid tidak menghasilkan
   persentase yang menyesatkan; UI tetap menunjukkan status indeterminate.
3. Download selesai tetap menampilkan aksi attachment yang sudah ada dan
   download gagal mempertahankan feedback kegagalannya.
4. Timeline dan panel attachment (jika status ditampilkan di keduanya)
   menyampaikan state yang sama dan tidak menggandakan state sumber.
5. Teks status dapat diakses dengan pembaca layar; narrow layout dan text scale
   tidak menghasilkan clipping atau horizontal overflow.
6. Tidak ada perubahan perilaku upload, batas file, atau akses jaringan akun
   yang tidak diminta.

## Verifikasi

- `cd app && cargo fmt --check`
- `cd app && cargo test --offline --locked`
- Tambahkan/ubah tes sintetis tanpa `--login`, akun nyata, atau jaringan.
- Periksa diff dan pastikan tidak ada file di luar cakupan.
- Setelah implementasi, lakukan antislop audit sesuai pilihan mode sesi
  **setelah selesai**. Laporkan temuan terpisah; jangan memperluas perubahan
  tanpa persetujuan pemilik.

## Risiko dan batas bukti

- TDLib progress hanya membuktikan byte yang terunduh menurut file state, bukan
  waktu tersisa. Jangan tampilkan estimasi waktu.
- Update progress dapat sering; batasi invalidasi/render bila diperlukan tanpa
  menghilangkan perubahan yang terlihat.
- Tes sintetis membuktikan transformasi state dan UI lokal, bukan performa atau
  delivery download Telegram nyata.
- Pembatalan tetap menjadi keputusan/pekerjaan terpisah.
