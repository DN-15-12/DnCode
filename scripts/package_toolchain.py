#!/usr/bin/env python3
"""EXPERIMENTAL, not verified on a device.

Repackages the Android-native Rust toolchain published by Termux into the
archive layout DnCode installs (bin/, lib/, ... at the top). The binaries were
built for Termux's prefix; whether linking works from another location must be
tested on a phone. Each package keeps its own license.
"""
import argparse
import hashlib
import io
import posixpath
import sys
import tarfile
import urllib.request
from pathlib import Path

REPO = "https://packages.termux.dev/apt/termux-main"
INDEX = REPO + "/dists/stable/main/binary-aarch64/Packages"
PREFIX = "data/data/com.termux/files/usr/"
WANTED = ["rust", "rust-std-aarch64-linux-android", "clang", "lld", "ca-certificates", "ndk-sysroot"]
OPTIONAL = ["rust-src"]
SKIP_DIRS = ("share/", "var/")


def fetch(url: str) -> bytes:
    with urllib.request.urlopen(url, timeout=300) as response:
        return response.read()


def parse_index(text: str) -> dict:
    packages = {}
    for stanza in text.split("\n\n"):
        fields = {}
        for line in stanza.splitlines():
            key, separator, value = line.partition(":")
            if separator and not line.startswith((" ", "\t")):
                fields[key] = value.strip()
        if "Package" in fields:
            packages[fields["Package"]] = fields
    return packages


def resolve(packages: dict) -> list:
    provides = {}
    for name, fields in packages.items():
        for item in fields.get("Provides", "").split(","):
            virtual = item.split("(")[0].strip()
            if virtual:
                provides.setdefault(virtual, name)
    selected, queue = [], WANTED + [name for name in OPTIONAL if name in packages]
    while queue:
        name = queue.pop(0)
        if name not in packages:
            name = provides.get(name, name)
        if name not in packages:
            sys.exit(f"package not found in Termux index: {name}")
        if name in selected:
            continue
        selected.append(name)
        for group in packages[name].get("Depends", "").split(","):
            choice = group.split("|")[0].split("(")[0].strip()
            if choice:
                queue.append(choice)
    return selected


def data_member(deb: bytes) -> bytes:
    """A .deb is an `ar` archive; return its data.tar.* member."""
    if not deb.startswith(b"!<arch>\n"):
        sys.exit("not a .deb file")
    offset = 8
    while offset + 60 <= len(deb):
        name = deb[offset:offset + 16].decode().strip().rstrip("/")
        size = int(deb[offset + 48:offset + 58].decode().strip())
        if name.startswith("data.tar"):
            return deb[offset + 60:offset + 60 + size]
        offset += 60 + size + size % 2
    sys.exit(".deb without data.tar")


def inside_prefix(path: str):
    clean = posixpath.normpath(path).lstrip("/")
    return clean[len(PREFIX):] if clean.startswith(PREFIX) else None


def add_package(out: tarfile.TarFile, data: bytes, seen: set) -> None:
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:*") as source:
        for member in source:
            relative = inside_prefix(member.name)
            if not relative or member.isdir() or relative.startswith(SKIP_DIRS) or relative in seen:
                continue
            info = tarfile.TarInfo(relative)
            info.mode = member.mode
            if member.issym():
                target = member.linkname
                if target.startswith("/"):
                    absolute = inside_prefix(target)
                    if absolute is None:
                        print(f"  skipped link outside prefix: {relative} -> {target}")
                        continue
                    target = posixpath.relpath(absolute, posixpath.dirname(relative) or ".")
                info.type, info.linkname = tarfile.SYMTYPE, target
                out.addfile(info)
            elif member.isfile() or member.islnk():
                content = source.extractfile(member).read()
                info.size = len(content)
                out.addfile(info, io.BytesIO(content))
            else:
                continue
            seen.add(relative)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", default="out")
    output = Path(parser.parse_args().output)
    output.mkdir(parents=True, exist_ok=True)

    packages = parse_index(fetch(INDEX).decode())
    archive = output / "dncode-toolchain-aarch64.tar.gz"
    listing, seen = [], set()
    with tarfile.open(archive, "w:gz", format=tarfile.GNU_FORMAT) as out:
        for name in resolve(packages):
            fields = packages[name]
            print(f"{name} {fields['Version']}")
            deb = fetch(f"{REPO}/{fields['Filename']}")
            if hashlib.sha256(deb).hexdigest() != fields["SHA256"]:
                sys.exit(f"checksum mismatch: {name}")
            add_package(out, data_member(deb), seen)
            listing.append(f"{name} {fields['Version']} {fields.get('Homepage', '')}")

    digest = hashlib.sha256()
    with open(archive, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    (output / (archive.name + ".sha256")).write_text(f"{digest.hexdigest()}  {archive.name}\n")
    (output / "packages.txt").write_text("\n".join(listing) + "\n")


if __name__ == "__main__":
    main()
