# rust-analyzer

Source: `third_party/rust-analyzer` (snapshot `master` yang diunggah, tidak diubah; `rust-version = 1.98`). Tanpa metadata git, string versinya mungkin tidak informatif.

## Build dan kemasan

Job `rust-analyzer` menjalankan `cargo ndk -t arm64-v8a --platform 28 build --release --locked -p rust-analyzer`, lalu `strip`, lalu `verify_elf.py` (AArch64, interpreter `/system/bin/linker64`, alignment 16 KB). Binary Linux GNU akan ditolak pemeriksaan ini.

## LSP

- JSON-RPC di stdio dengan header `Content-Length`; posisi UTF-16.
- `initialize` → `initialized` → ... → `shutdown` → `exit`, dibunuh jika tidak berhenti.
- didOpen, didChange (teks penuh, versi naik), didSave, didClose.
- completion (+ `completionItem/resolve` untuk auto-import), hover, definition, references, rename, formatting, publishDiagnostics.
- Timeout per permintaan, `$/cancelRequest` saat timeout atau completion baru.

## Konfigurasi

`linkedProjects`, `checkOnSave`, `check.command`, `cargo.buildScripts.enable`, `cargo.sysroot`, `cargo.sysrootSrc`, `procMacro.enable`, `files.watcher=server`, `cachePriming.enable`, `numThreads`, `lru.capacity`.

## Dua mode

| Mode | Syarat | Perilaku |
|---|---|---|
| cargo | cargo + rustc + Cargo.toml | discovery Cargo biasa, dependensi eksternal, diagnostics rustc/clippy |
| offline | tanpa toolchain | DnCode membuat `rust-project.json` inline dari Cargo.toml; std dari `sysroot_project` jika rust-src ada |

Batas mode offline: crate dari crates.io tidak dikenali, proc-macro dan build script tidak jalan, diagnostics hanya dari rust-analyzer sendiri, dan cfg target diisi manual.

Setelah memasang toolchain atau mengubah opsi, pilih **Mulai ulang rust-analyzer**.
