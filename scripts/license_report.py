#!/usr/bin/env python3
"""Lists every Rust crate shipped in the APK with version, license and source."""
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    for title, manifest in (("libdncode", "native/Cargo.toml"),
                            ("rust-analyzer", "third_party/rust-analyzer/Cargo.toml")):
        raw = subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--manifest-path", str(ROOT / manifest),
             "--filter-platform", "aarch64-linux-android"])
        print(f"== {title}")
        for package in sorted(json.loads(raw)["packages"], key=lambda p: p["name"]):
            print(f"{package['name']} {package['version']} | {package.get('license') or 'LIHAT FILE LISENSI'}"
                  f" | {package.get('repository') or package.get('source') or 'lokal'}")


if __name__ == "__main__":
    main()
