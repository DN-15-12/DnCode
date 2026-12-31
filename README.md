# DnCode

IDE Rust untuk Android ARM64 (Android 9+). Core ditulis dalam Rust, UI dalam Java, editor memakai sora-editor, dan rust-analyzer ikut dibundel di dalam APK.

**Status: belum pernah dikompilasi atau dijalankan.** Semua pemeriksaan sejauh ini statis. Build pertama dilakukan lewat GitHub Actions dan kemungkinan masih menemukan error kompilasi.

## Mulai

1. Push folder ini ke repository GitHub (lihat BUILD.md).
2. Buka tab **Actions → Build APK → Run workflow**.
3. Unduh artifact `dncode-apk`, lalu pasang APK-nya.

## Yang bisa dilakukan tanpa toolchain

Edit file, kelola proyek Cargo, dan analisis rust-analyzer (completion, hover, definisi, referensi, rename) untuk kode proyek dan path dependency. Analisis std memerlukan `rust-src` (satu kali unduh dari Pengaturan).

`cargo check/build/run/test` dan format **memerlukan toolchain** (rustc, cargo, rustfmt, linker), yang tidak ada di dalam APK. Lihat ANDROID.md.

## Dokumen

BUILD.md · ARCHITECTURE.md · ANDROID.md · RUST_ANALYZER.md · GITHUB_ACTIONS.md · THIRD_PARTY.md · LAPORAN.md
# dncode
# dncode
