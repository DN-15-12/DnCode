# Arsitektur

```
Java (UI)   Home · Editor · Settings · SafBridge · Downloader
   │        3 fungsi JNI, pesan JSON
libdncode.so (dncode-jni)
   │
dncode-core (Rust, tanpa kode Android, bisa diuji di host)
   ├─ api          dispatch method → modul
   ├─ documents    teks, versi, revisi, status belum tersimpan
   ├─ analyzer     siklus hidup dan fitur rust-analyzer
   ├─ lsp          framing, JSON-RPC, URI
   ├─ rust_project analisis tanpa cargo
   ├─ project      Cargo.toml, workspace, Cargo.lock
   ├─ toolchain    status, lingkungan, pemasangan arsip
   ├─ process      cargo di latar belakang
   └─ fsops, store, text, events
        │ stdio
   librust_analyzer.so (proses terpisah)
```

## Keputusan utama

- **Activity Java + JNI**, bukan NativeActivity: editor teks membutuhkan IME, seleksi, dan lifecycle View biasa.
- **Komponen editor** sora-editor hanya di lapisan UI. Cari/ganti, penerapan completion, format, dan rename dihitung di Rust.
- **JNI minimal**: `nativeInit`, `nativeCall`, `nativeNextEvent`. Tidak ada callback dari thread native ke Java; UI menarik event.
- **Revisi dokumen**: tiap edit punya nomor naik. Core menolak permintaan lama sehingga teks baru tidak tertimpa.

## Threading

Java: `ORDERED` (tulis dokumen), `LIFECYCLE` (start/stop server), `POOL` (query). UI thread tidak pernah memanggil JNI yang memblok, kecuali `nativeInit` saat aplikasi mulai.
Rust: thread pembaca stdout dan stderr rust-analyzer, serta thread output per proses cargo.

## Keamanan dan error

- Operasi file dibatasi ke folder aplikasi (menolak `..` dan symlink keluar).
- Arsip toolchain: cek SHA-256, tolak path dan symlink yang keluar, unduhan HTTPS saja.
- Error dikirim sebagai `{code, message}`; panic ditangkap di batas JNI.
- Antrian event dibatasi 4000, output UI 60.000 karakter, file teks 4 MB, tab 10.
