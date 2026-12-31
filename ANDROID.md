# Catatan Android

| | |
|---|---|
| ABI | arm64-v8a |
| minSdk / targetSdk / compileSdk | 28 / **28** / 36 |
| Izin | INTERNET |

## Eksekusi binary

Aplikasi dengan targetSdk 29+ tidak boleh `execve` file di folder datanya sendiri (W^X, ditegakkan SELinux). Karena itu:

- **rust-analyzer** dikemas sebagai `jniLibs/arm64-v8a/librust_analyzer.so`. Installer mengekstraknya ke `nativeLibraryDir`, yang boleh dieksekusi. Ini sengaja berbeda dari rencana "aset lalu ekstrak saat first launch". Integritasnya dijamin tanda tangan APK.
- **Toolchain yang diunduh** harus berada di folder data, sehingga targetSdk dipatok 28 (pendekatan yang sama dengan Termux).

**Akibatnya, APK ini tidak bisa dirilis di Google Play.** Distribusikan lewat sideload. Play Protect mungkin menampilkan peringatan untuk targetSdk lama.

## Toolchain

Proyek Rust tidak menyediakan rustc/cargo resmi yang berjalan di Android. Pilihan:

| Komponen | Sumber |
|---|---|
| rust-src, rust-std Android | resmi dari static.rust-lang.org (tombol di Pengaturan) |
| rustc, cargo, rustfmt, clang/lld | arsip "DnCode" (`bin/`, `lib/` di level teratas) |

Workflow `Package toolchain` mengemas ulang paket Termux menjadi arsip tersebut. **Eksperimental**: binary Termux dibangun untuk prefix Termux, jadi linking dan TLS dari lokasi lain belum terbukti. Unduh artifact-nya, ekstrak zip, lalu impor file `.tar.gz` dari Pengaturan.

Hapus toolchain sebelum mengganti versi, karena pemasangan menimpa tanpa menghapus file lama. rust-std harus persis seversi dengan rustc.

## Batasan sistem

- Android 12+ bisa mematikan proses anak (*phantom process killer*), terutama saat aplikasi di latar belakang. rust-analyzer di-restart otomatis maksimal 3 kali dalam 2 menit. Belum ada foreground service, jadi biarkan aplikasi terbuka saat build panjang.
- rust-analyzer dan cargo bisa memakai ratusan MB sampai lebih dari 1 GB RAM. "Mode hemat memori" aktif secara default.
- Binary dan library di-link dengan alignment 16 KB.

## Akses file

cargo dan rust-analyzer membutuhkan path asli, sedangkan Storage Access Framework hanya memberi URI. Folder/file pilihan pengguna **disalin** ke penyimpanan aplikasi, lalu perubahan lewat editor ditulis balik. `target/` dan `.git/` tidak diimpor (batas 200 MB, 5000 file). Perubahan buatan cargo pada file yang tidak sedang dibuka tidak ditulis balik; gunakan "Ekspor ke folder". Menghapus aplikasi juga menghapus semua salinan.
