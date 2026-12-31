# Build

Build resmi proyek ini lewat GitHub Actions (`.github/workflows/build-apk.yml`). Tidak perlu memasang apa pun secara lokal.

## Push dari ponsel (Termux)

Upload lewat web GitHub tidak praktis karena source rust-analyzer berisi ribuan file. Buat repository kosong, lalu:

```sh
pkg install git unzip
unzip dncode.zip && cd dncode
git init -b main
git add .
git commit -m "DnCode"
git remote add origin https://github.com/NAMA/dncode.git
git push -u origin main
```

Token GitHub yang dipakai harus punya izin **workflow**, jika tidak push folder `.github/workflows` ditolak.

## Jalankan

Actions → **Build APK** → Run workflow → pilih `debug`. Job pertama mengompilasi rust-analyzer dan merupakan yang paling lama.

## Build lokal (nanti, opsional)

Perlu JDK 17, Gradle 9.1.0, Android SDK 36, NDK 29.0.14206865, Rust stable ≥ 1.98, target `aarch64-linux-android`, dan cargo-ndk 4.1.2. Ikuti langkah job `rust-analyzer`, `native`, dan `apk` di workflow. Hasil kedua library harus berada di `app/src/main/jniLibs/arm64-v8a/`. Proyek tidak menyertakan Gradle wrapper.

## Setelah build pertama berhasil

`native/Cargo.lock` belum ada (dibuat saat cargo pertama kali berjalan). Commit file itu agar versi dependency terkunci.
