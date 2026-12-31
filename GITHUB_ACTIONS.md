# GitHub Actions

| File | Pemicu | Fungsi |
|---|---|---|
| `android.yml` | push `main`, PR, manual | pemeriksaan statis dan `cargo metadata`, tanpa kompilasi proyek |
| `build-apk.yml` | manual, tag `v*` | rust-analyzer → libdncode (+unit test) → APK |
| `toolchain.yml` | manual | paket toolchain eksperimental |

Artifact: `rust-analyzer-android-arm64`, `libdncode-android-arm64`, `license-report`, `dncode-apk`.

`android.yml` memasang cargo-ndk (itu mengompilasi alat tersebut, bukan proyek ini).

## Signing release

Buat keystore sekali, simpan baik-baik, jangan di-commit:

```sh
keytool -genkeypair -v -keystore dncode.jks -alias dncode -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 dncode.jks
```

Settings → Secrets and variables → Actions:
`DNCODE_KEYSTORE_BASE64`, `DNCODE_KEYSTORE_PASSWORD`, `DNCODE_KEY_ALIAS`, `DNCODE_KEY_PASSWORD`.

## Jika build gagal

Kirim log langkah yang gagal. Titik yang paling mungkin: API sora-editor (Java), tipe di `dncode-core` (langkah unit test), atau kompatibilitas AGP/Gradle.
