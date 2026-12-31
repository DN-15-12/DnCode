# Laporan

Belum ada kompilasi, build, atau pengujian perangkat sama sekali.

## 1. Kondisi sebelumnya
Arsip hanya berisi source rust-analyzer. Tidak ada proyek DnCode, kode Android, JNI, atau workflow aplikasi.

## 2. Arsitektur
Activity Java → JNI (JSON) → core Rust → rust-analyzer sebagai proses terpisah. Rinci di ARCHITECTURE.md.

## 3 dan 4. File dibuat / diubah
Semua file selain `third_party/rust-analyzer/` adalah baru (daftar di bawah). Tidak ada file rust-analyzer yang diubah (dibandingkan dengan `diff -r`).

## 5. Implemented (kode sudah ditulis)
- File: buat, buka, simpan, simpan sebagai, ganti nama, hapus, buka folder/file via SAF.
- Editor: highlighting Rust, nomor baris, indentasi, bracket, seleksi, tab, undo/redo, cari/ganti (literal dan regex), bar simbol.
- LSP: lifecycle, sinkronisasi dokumen, completion + auto-import, hover, definition, references, rename, format, diagnostics, timeout, cancel, restart.
- Proyek: buat/buka proyek Cargo, baca workspace, dependensi, Cargo.lock; cargo check/build/run/test dan perintah bebas dengan output.
- Toolchain: status, unduh rust-src/std resmi, impor arsip, verifikasi SHA-256, hapus.
- Mode analisis offline tanpa cargo.
- Tiga workflow dan script pemeriksaan.

## 6. Belum selesai / tidak ada
Terminal interaktif (hanya panel output, tanpa stdin), debugger, git, code action, signature help, semantic highlighting, rename yang memindahkan file modul, foreground service, pemulihan tab setelah aplikasi ditutup, pengaturan lebar tab, layar lisensi, unit test Java. Tidak ada rustc/cargo bawaan.

## 7. Dependency
Lihat THIRD_PARTY.md. Sengaja sedikit: tanpa AndroidX langsung, tanpa runtime async, HTTP memakai bawaan Android.

## 8. Cara kerja rust-analyzer
Lihat RUST_ANALYZER.md. Dikompilasi di CI, dikemas sebagai `librust_analyzer.so`, dijalankan dari `nativeLibraryDir`, bicara LSP lewat stdio.

## 9. Cara kerja JNI
Java memanggil `nativeInit(config)`, `nativeCall({"method","params"})` yang membalas `{"ok","data"|"error"}`, dan `nativeNextEvent(timeout)` dari thread khusus untuk diagnostics, status, dan output proses. Core disimpan dalam `OnceLock`; panic ditangkap.

## 11. Menjalankan build
Push ke GitHub (BUILD.md) → Actions → Build APK → Run workflow → unduh `dncode-apk`.

## 12. Risiko dan batasan
- targetSdk 28: tidak bisa di Google Play.
- rust-analyzer di `jniLibs`, bukan aset (penyimpangan yang disengaja dari permintaan).
- Toolchain Termux yang dikemas ulang belum terbukti bisa linking.
- Phantom process killer dan memori pada Android 12+.
- Folder SAF disalin; perubahan buatan cargo tidak otomatis ditulis balik.

## Statically reviewed
- `scripts/check_static.py`: sintaks XML/JSON/TOML/YAML, signature JNI, nama method UI↔core, konfigurasi Android, keseimbangan kurung, import Java tak terpakai, tanpa `unwrap`/TODO di kode produksi.
- Konfigurasi LSP dan format rust-project dicocokkan dengan source rust-analyzer yang diunggah.
- Dicek ke sumber daring: versi sora-editor dan setup TextMate, AGP 9.0.1 + Gradle 9.1.0, NDK r29, cargo-ndk 4.1.2. Versi GitHub Actions dicek dari sumber sekunder.
- Review manual menemukan dan memperbaiki satu bug: permintaan completion paralel bisa menimpa teks dokumen terbaru.

Script tersebut **bukan parser atau type checker**.

## Not verified
- Apakah Rust, Java, dan Gradle lolos kompilasi. Sebagian signature sora-editor, `jni`, dan `tar` ditulis dari ingatan, bukan dicek ke dokumentasi.
- Unit test Rust (ditulis, belum dijalankan).
- rust-analyzer ter-compile dan berjalan di Android.
- Semua perilaku di perangkat: UI, SAF, eksekusi proses, unduhan, toolchain.

## Daftar file
```
.github/workflows/android.yml
.github/workflows/build-apk.yml
.github/workflows/toolchain.yml
.gitignore
ANDROID.md
ARCHITECTURE.md
BUILD.md
GITHUB_ACTIONS.md
LAPORAN.md
README.md
RUST_ANALYZER.md
THIRD_PARTY.md
app/build.gradle
app/src/main/AndroidManifest.xml
app/src/main/assets/textmate/dncode-dark.json
app/src/main/assets/textmate/dncode-light.json
app/src/main/assets/textmate/languages.json
app/src/main/assets/textmate/rust/language-configuration.json
app/src/main/assets/textmate/rust/syntaxes/rust.tmLanguage.json
app/src/main/java/dev/dncode/ide/App.java
app/src/main/java/dev/dncode/ide/Downloader.java
app/src/main/java/dev/dncode/ide/EditorActivity.java
app/src/main/java/dev/dncode/ide/Highlighting.java
app/src/main/java/dev/dncode/ide/HomeActivity.java
app/src/main/java/dev/dncode/ide/SafBridge.java
app/src/main/java/dev/dncode/ide/SettingsActivity.java
app/src/main/java/dev/dncode/ide/core/Core.java
app/src/main/java/dev/dncode/ide/core/NativeCore.java
app/src/main/java/dev/dncode/ide/ui/Prefs.java
app/src/main/java/dev/dncode/ide/ui/Ui.java
app/src/main/jniLibs/arm64-v8a/.gitkeep
app/src/main/res/drawable/ic_launcher_foreground.xml
app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml
app/src/main/res/values/colors.xml
app/src/main/res/values/strings.xml
app/src/main/res/values/styles.xml
build.gradle
gradle.properties
native/.cargo/config.toml
native/Cargo.toml
native/dncode-core/Cargo.toml
native/dncode-core/src/analyzer.rs
native/dncode-core/src/api.rs
native/dncode-core/src/documents.rs
native/dncode-core/src/error.rs
native/dncode-core/src/events.rs
native/dncode-core/src/fsops.rs
native/dncode-core/src/lib.rs
native/dncode-core/src/lsp/client.rs
native/dncode-core/src/lsp/framing.rs
native/dncode-core/src/lsp/mod.rs
native/dncode-core/src/lsp/uri.rs
native/dncode-core/src/paths.rs
native/dncode-core/src/process.rs
native/dncode-core/src/project.rs
native/dncode-core/src/rust_project.rs
native/dncode-core/src/store.rs
native/dncode-core/src/text.rs
native/dncode-core/src/toolchain.rs
native/dncode-jni/Cargo.toml
native/dncode-jni/src/lib.rs
scripts/check_static.py
scripts/license_report.py
scripts/package_toolchain.py
scripts/verify_elf.py
settings.gradle
```

## 10. GitHub Actions YAML

### .github/workflows/android.yml
```yaml
# Static checks only: nothing from this project is compiled here.
name: Static checks

on:
  push:
    branches: [main]
  pull_request:
  workflow_dispatch:

permissions:
  contents: read

jobs:
  verify:
    runs-on: ubuntu-latest
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@v7

      - uses: actions/setup-java@v6
        with:
          distribution: temurin
          java-version: '17'

      - uses: android-actions/setup-android@v4

      - name: Install Android SDK and NDK
        run: sdkmanager "platforms;android-36" "build-tools;36.0.0" "ndk;29.0.14206865"

      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: aarch64-linux-android

      - name: Install cargo-ndk
        run: cargo install cargo-ndk --version 4.1.2 --locked

      - name: Check structure and configuration
        run: python3 scripts/check_static.py

      - name: Resolve Cargo manifests (no compilation)
        run: |
          cargo metadata --format-version 1 --manifest-path native/Cargo.toml > /dev/null
          cargo metadata --format-version 1 --locked --manifest-path third_party/rust-analyzer/Cargo.toml > /dev/null
```

### .github/workflows/build-apk.yml
```yaml
name: Build APK

on:
  workflow_dispatch:
    inputs:
      variant:
        description: APK to build
        type: choice
        options: [debug, release, both]
        default: debug
  push:
    tags: ['v*']

permissions:
  contents: read

env:
  NDK_VERSION: '29.0.14206865'
  ANDROID_PLATFORM: '28'
  CARGO_NDK_VERSION: '4.1.2'
  PAGE_SIZE_FLAGS: '-C link-arg=-Wl,-z,max-page-size=16384'

jobs:
  rust-analyzer:
    runs-on: ubuntu-latest
    timeout-minutes: 90
    steps:
      - uses: actions/checkout@v7
      - uses: android-actions/setup-android@v4
      - run: sdkmanager "ndk;$NDK_VERSION"
      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: aarch64-linux-android
      - run: cargo install cargo-ndk --version "$CARGO_NDK_VERSION" --locked
      - name: Build rust-analyzer for Android ARM64
        working-directory: third_party/rust-analyzer
        run: |
          export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$NDK_VERSION"
          RUSTFLAGS="$PAGE_SIZE_FLAGS" cargo ndk -t arm64-v8a --platform "$ANDROID_PLATFORM" \
            build --release --locked -p rust-analyzer --bin rust-analyzer
          mkdir -p "$GITHUB_WORKSPACE/out"
          cp target/aarch64-linux-android/release/rust-analyzer "$GITHUB_WORKSPACE/out/librust_analyzer.so"
          "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip" \
            "$GITHUB_WORKSPACE/out/librust_analyzer.so"
      - name: Verify Android ARM64 executable
        run: python3 scripts/verify_elf.py out/librust_analyzer.so --executable
      - uses: actions/upload-artifact@v7
        with:
          name: rust-analyzer-android-arm64
          path: out/librust_analyzer.so
          if-no-files-found: error

  native:
    runs-on: ubuntu-latest
    timeout-minutes: 45
    steps:
      - uses: actions/checkout@v7
      - uses: android-actions/setup-android@v4
      - run: sdkmanager "ndk;$NDK_VERSION"
      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: aarch64-linux-android
      - run: cargo install cargo-ndk --version "$CARGO_NDK_VERSION" --locked
      - name: Core unit tests (host)
        working-directory: native
        run: cargo test -p dncode-core
      - name: Build libdncode.so
        working-directory: native
        run: |
          export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/$NDK_VERSION"
          RUSTFLAGS="$PAGE_SIZE_FLAGS" cargo ndk -t arm64-v8a --platform "$ANDROID_PLATFORM" \
            build --release -p dncode-jni
          mkdir -p "$GITHUB_WORKSPACE/out"
          cp target/aarch64-linux-android/release/libdncode.so "$GITHUB_WORKSPACE/out/"
      - name: Verify Android ARM64 library
        run: python3 scripts/verify_elf.py out/libdncode.so
      - name: Dependency license report
        run: python3 scripts/license_report.py > out/THIRD_PARTY_RUST.txt
      - uses: actions/upload-artifact@v7
        with:
          name: libdncode-android-arm64
          path: out/libdncode.so
          if-no-files-found: error
      - uses: actions/upload-artifact@v7
        with:
          name: license-report
          path: out/THIRD_PARTY_RUST.txt

  apk:
    needs: [rust-analyzer, native]
    runs-on: ubuntu-latest
    timeout-minutes: 30
    steps:
      - uses: actions/checkout@v7
      - uses: actions/download-artifact@v8
        with:
          name: rust-analyzer-android-arm64
          path: app/src/main/jniLibs/arm64-v8a
      - uses: actions/download-artifact@v8
        with:
          name: libdncode-android-arm64
          path: app/src/main/jniLibs/arm64-v8a
      - uses: actions/setup-java@v6
        with:
          distribution: temurin
          java-version: '17'
      - uses: android-actions/setup-android@v4
      - run: sdkmanager "platforms;android-36" "build-tools;36.0.0" "ndk;$NDK_VERSION"
      - uses: gradle/actions/setup-gradle@v6
        with:
          gradle-version: '9.1.0'

      - name: Debug APK
        if: github.event_name != 'workflow_dispatch' || inputs.variant != 'release'
        run: gradle --no-daemon :app:assembleDebug

      - name: Release APK
        if: github.ref_type == 'tag' || inputs.variant == 'release' || inputs.variant == 'both'
        env:
          KEYSTORE_BASE64: ${{ secrets.DNCODE_KEYSTORE_BASE64 }}
          DNCODE_KEYSTORE_PASSWORD: ${{ secrets.DNCODE_KEYSTORE_PASSWORD }}
          DNCODE_KEY_ALIAS: ${{ secrets.DNCODE_KEY_ALIAS }}
          DNCODE_KEY_PASSWORD: ${{ secrets.DNCODE_KEY_PASSWORD }}
          EVENT: ${{ github.event_name }}
        run: |
          if [ -z "$KEYSTORE_BASE64" ]; then
            if [ "$EVENT" = "workflow_dispatch" ]; then
              echo "::error::Signing secrets are not configured (see GITHUB_ACTIONS.md)"; exit 1
            fi
            echo "::warning::Signing secrets are not configured; release APK skipped"; exit 0
          fi
          echo "$KEYSTORE_BASE64" | base64 -d > "$RUNNER_TEMP/dncode.jks"
          export DNCODE_KEYSTORE_FILE="$RUNNER_TEMP/dncode.jks"
          gradle --no-daemon :app:assembleRelease

      - name: Verify APK contents
        run: |
          shopt -s nullglob
          apks=(app/build/outputs/apk/*/*.apk)
          [ ${#apks[@]} -gt 0 ] || { echo "::error::no APK produced"; exit 1; }
          for apk in "${apks[@]}"; do
            listing=$(unzip -l "$apk")
            for lib in librust_analyzer.so libdncode.so; do
              grep -q "lib/arm64-v8a/$lib" <<< "$listing" || { echo "::error::$lib missing in $apk"; exit 1; }
            done
          done

      - uses: actions/upload-artifact@v7
        with:
          name: dncode-apk
          path: app/build/outputs/apk/**/*.apk
          if-no-files-found: error
```

### .github/workflows/toolchain.yml
```yaml
name: Package toolchain (experimental)

on:
  workflow_dispatch:

permissions:
  contents: read

jobs:
  package:
    runs-on: ubuntu-latest
    timeout-minutes: 45
    steps:
      - uses: actions/checkout@v7
      - run: python3 scripts/package_toolchain.py --output out
      - uses: actions/upload-artifact@v7
        with:
          name: dncode-toolchain-aarch64
          path: out/*
          if-no-files-found: error
```
