#!/usr/bin/env python3
"""Fails unless a file is an Android AArch64 ELF with 16 KB aligned segments."""
import struct
import sys

PT_LOAD, PT_INTERP, EM_AARCH64, ET_DYN = 1, 3, 183, 3


def main() -> None:
    path, executable = sys.argv[1], "--executable" in sys.argv
    data = open(path, "rb").read()

    def fail(message: str) -> None:
        sys.exit(f"{path}: {message}")

    if data[:6] != b"\x7fELF\x02\x01":
        fail("not a 64-bit little-endian ELF file")
    e_type, machine = struct.unpack_from("<HH", data, 16)
    if machine != EM_AARCH64:
        fail(f"wrong machine {machine}, expected AArch64")
    if e_type != ET_DYN:
        fail("not position independent")
    offset = struct.unpack_from("<Q", data, 32)[0]
    size, count = struct.unpack_from("<HH", data, 54)
    interpreter = None
    for index in range(count):
        header = offset + index * size
        kind = struct.unpack_from("<I", data, header)[0]
        file_offset = struct.unpack_from("<Q", data, header + 8)[0]
        file_size = struct.unpack_from("<Q", data, header + 32)[0]
        align = struct.unpack_from("<Q", data, header + 48)[0]
        if kind == PT_LOAD and align < 16384:
            fail(f"segment aligned to {align}, expected 16384")
        if kind == PT_INTERP:
            interpreter = data[file_offset:file_offset + file_size].rstrip(b"\0").decode()
    # A GNU/Linux binary would name /lib/ld-linux-aarch64.so.1 here.
    if executable and interpreter != "/system/bin/linker64":
        fail(f"interpreter is {interpreter!r}, not the Android linker")
    print(f"{path}: OK")


if __name__ == "__main__":
    main()
