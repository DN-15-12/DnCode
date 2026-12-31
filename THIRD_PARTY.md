# Dependency dan lisensi

Bukan nasihat hukum. Verifikasi sebelum distribusi.

| Nama | Versi | Kegunaan | Lisensi | Sumber |
|---|---|---|---|---|
| rust-analyzer | snapshot master | language server | MIT OR Apache-2.0 | github.com/rust-lang/rust-analyzer |
| sora-editor (editor, language-textmate) | 0.24.6 | editor, highlighting | LGPL-2.1 | github.com/Rosemoe/sora-editor |
| tm4e (di dalam language-textmate) | ikut sora | grammar TextMate | EPL-2.0 | github.com/eclipse/tm4e |
| desugar_jdk_libs | 2.1.5 | desugaring Java | GPL-2.0 + Classpath Exception | github.com/google/desugar_jdk_libs |
| jni | 0.21.1 | JNI | MIT OR Apache-2.0 | github.com/jni-rs/jni-rs |
| serde, serde_json | 1.x | JSON | MIT OR Apache-2.0 | github.com/serde-rs |
| toml | 0.8 | manifest | MIT OR Apache-2.0 | github.com/toml-rs/toml |
| regex | 1.x | cari/ganti | MIT OR Apache-2.0 | github.com/rust-lang/regex |
| sha2 | 0.10 | checksum | MIT OR Apache-2.0 | github.com/RustCrypto/hashes |
| flate2 | 1.x | gzip | MIT OR Apache-2.0 | github.com/rust-lang/flate2-rs |
| tar | 0.4 | arsip | MIT OR Apache-2.0 | github.com/alexcrichton/tar-rs |
| libc | 0.2 | sinyal proses | MIT OR Apache-2.0 | github.com/rust-lang/libc |
| Android Gradle Plugin | 9.0.1 | build saja | Apache-2.0 | developer.android.com |
| cargo-ndk | 4.1.2 | build saja | Apache-2.0 | github.com/bbqsrc/cargo-ndk |

Dependency transitif sora (antara lain gson, joni, jcodings, snakeyaml-engine, kotlin-stdlib, JDT annotations) perlu dicek dengan `gradle :app:dependencies`. Crate transitif, termasuk seluruh milik rust-analyzer, tercatat di artifact `license-report`.

- Sertakan teks lisensi saat mendistribusikan APK. Belum ada layar lisensi di dalam aplikasi.
- LGPL-2.1 mensyaratkan penerima bisa mengganti library; menyediakan source dan cara build aplikasi membantu memenuhinya.
- Lisensi DnCode sendiri belum ditentukan; itu keputusan Anda.
- Grammar Rust, tema, dan ikon di proyek ini dibuat baru, bukan salinan.
