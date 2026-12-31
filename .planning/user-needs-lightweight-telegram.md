# TeleRush: kebutuhan pengguna untuk aplikasi Telegram ringan

## Tujuan

Menentukan prioritas pengalaman pengguna berikutnya untuk TeleRush berdasarkan
kondisi proyek saat ini. Fokus pada aplikasi desktop yang terasa ringan dalam
pemakaian harian, dapat dipercaya saat jaringan bermasalah, dan tidak
menyesatkan tentang status pesan atau kemampuan yang belum tersedia.

TeleRush masih proyek eksperimen dan belum memilih toolkit produksi. Usulan ini
tidak menetapkan toolkit maupun menjanjikan kesiapan menggantikan klien resmi.

## Dasar saat ini

Rune sudah memiliki login/live inbox, pencarian chat dan pesan, folder,
draft per chat, pengiriman pesan, lampiran, reaksi, polling, notifikasi
opsional, dan panel diagnostik. Proyek telah mencatat RAM dekat waktu launch,
tetapi belum mengukur penggunaan idle jangka panjang, waktu sampai interaktif,
kelancaran scrolling, atau biaya sinkronisasi akun nyata.

Roadmap yang ada memprioritaskan perbandingan virtualisasi, pengukuran performa
berkelanjutan, dan keputusan stack. Pengujian akun mencakup pemulihan sesi,
paging, pengiriman, transfer file, izin notifikasi, dan logout.

## Prioritas yang diusulkan

### P0 — Kepercayaan pada pengiriman dan koneksi

- Tampilkan keadaan koneksi secara jelas: tersambung, offline, menyambung ulang,
  dan gagal.
- Saat pengiriman gagal, pertahankan isi draft dan sediakan tindakan coba lagi.
- Bedakan status proses/pengiriman/gagal hanya jika status tersebut didukung
  secara nyata oleh data Telegram.
- Cegah retry atau pemulihan koneksi menghasilkan pengiriman ganda.

### P1 — Unread dan notifikasi yang konsisten

- Verifikasi read receipt pada kondisi fokus, scroll, dan perpindahan chat.
- Beri kontrol notifikasi per chat (mute dan durasi) serta jelaskan izin sistem.
- Pastikan klik notifikasi membuka chat/pesan yang sesuai.
- Pertahankan privasi notifikasi; jangan tampilkan isi pesan tanpa pilihan jelas.

### P1 — Pemulihan tugas umum

- Hasil pencarian harus dapat dibuka dan pengguna dapat kembali ke konteks
  sebelumnya tanpa kehilangan posisi baca.
- Upload/download menampilkan progres, hasil, dan kegagalan; batalkan transfer
  bila didukung.
- Jelaskan batas ukuran dan tujuan penyimpanan sebelum atau selama transfer.
- Untuk aksi berisiko, gunakan konfirmasi atau undo jika tersedia dan aman.

### P2 — Kejelasan akun dan dukungan

- Jelaskan fitur yang belum didukung (termasuk Secret Chats) agar pengguna
  tidak menganggap percakapan hilang.
- Beri instruksi logout yang akurat dan bedakan penghapusan sesi lokal dengan
  pencabutan sesi dari sisi Telegram.
- Uji login, pemulihan sesi, dan logout hanya menggunakan akun uji yang
  diizinkan; jangan gunakan kredensial pengguna dalam pengujian agen.

### P0 — Bukti bahwa aplikasi tetap ringan

Tambahkan evaluasi performa yang merepresentasikan penggunaan harian:

- waktu sampai aplikasi interaktif;
- CPU dan RAM saat idle dalam periode panjang;
- kelancaran scrolling untuk riwayat besar;
- biaya pemuatan/sinkronisasi dan perpindahan antar-chat;
- perilaku pada jaringan lambat atau terputus.

Pertahankan hasil benchmark terdahulu; simpan hasil baru sebagai pengukuran
terpisah dan dokumentasikan perangkat serta kondisi pengujian.

## Kriteria penerimaan

1. Setiap kondisi koneksi dan kegagalan pengiriman memiliki pesan/tindakan yang
   jelas; draft tidak hilang dan retry tidak menggandakan pesan.
2. Perilaku read receipt dan notifikasi diuji pada skenario fokus, scroll,
   chat mute, dan pembukaan target notifikasi; hasil yang tidak didukung
   dicatat sebagai batasan, bukan dianggap lulus.
3. Kegagalan transfer dapat dipahami dan dipulihkan tanpa kehilangan konteks;
   batas ukuran dan lokasi penyimpanan dinyatakan dengan jelas.
4. Pengguna dapat mengetahui batas dukungan akun dan langkah logout yang tepat.
5. Benchmark baru mengukur metrik performa di atas tanpa mengubah atau
   menimpa hasil historis.
6. Pengujian akun nyata hanya dilakukan secara eksplisit pada perangkat/akun
   uji yang dipercaya; demo sintetis tetap offline dan terpisah.

## Di luar cakupan

- Implementasi fitur atau perubahan kode pada tahap spesifikasi ini.
- Pemilihan toolkit produksi atau dukungan lintas platform yang dijanjikan.
- Secret Chats, fitur baru yang belum teridentifikasi dari kebutuhan pengguna,
  atau perubahan yang memerlukan akses kredensial akun nyata.
- Menjalankan benchmark yang mengambil fokus keyboard atau memulai sesi
  Telegram tanpa persetujuan eksplisit.

## Urutan kerja setelah persetujuan

1. Validasi alur Rune yang sudah ada dan catat kekurangan dengan akun uji.
2. Perbaiki kejelasan dan pemulihan pengiriman/koneksi.
3. Verifikasi unread dan notifikasi.
4. Lakukan benchmark performa jangka panjang terpisah dari data historis.
5. Tinjau hasil dan baru putuskan prioritas fitur berikutnya.

## Verifikasi yang direncanakan

- Gunakan check yang ditentukan `CONTRIBUTING.md` untuk modul yang kelak diubah.
- Untuk evaluasi performa, ikuti protokol `benchmarks/README.md`; jangan
  mengklaim performa harian hanya dari sampel RAM saat launch.
- Catat setiap kontrol UI yang diuji, hasilnya, dan kondisi yang tidak dapat
  diverifikasi tanpa akun/perangkat uji.
