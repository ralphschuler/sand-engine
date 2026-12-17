#!/usr/bin/env python3
"""Draw the Sand Engine pixel-dune mark without external assets or libraries."""
import math
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib


def png_chunk(tag, body):
    return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))


def pixel(x, y):
    if math.hypot(max(0, abs(x - 31.5) - 19), max(0, abs(y - 31.5) - 19)) > 11:
        return 0, 0, 0, 0
    if math.hypot(x - 45, y - 19) <= 6:
        return 255, 207, 135, 255
    if y > 45 + x * 0.1 - 8 * math.sin(x * 0.07):
        return 225 + (x + y) % 17, 143 + x % 20, 84, 255
    if y > 41 - x * 0.16 + 7 * math.sin(x * 0.105):
        return 171 + x % 17, 88, 88 + (x + y) % 12, 255
    if y > 35 + 5 * math.sin(x * 0.10):
        return 105 + x % 8, 63, 94, 255
    return 32 + y, 37 + y // 2, 61 + y, 255


def draw(size, path):
    scanlines = b"".join(
        b"\0" + b"".join(bytes(pixel(x * 64 // size, y * 64 // size)) for x in range(size))
        for y in range(size)
    )
    header = struct.pack(">2I5B", size, size, 8, 6, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", header)
                     + png_chunk(b"IDAT", zlib.compress(scanlines)) + png_chunk(b"IEND", b""))


def main():
    with tempfile.TemporaryDirectory(prefix="sand-engine-icon-") as root:
        iconset = Path(root) / "SandEngine.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            draw(size, iconset / f"icon_{size}x{size}.png")
            draw(2 * size, iconset / f"icon_{size}x{size}@2x.png")
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", sys.argv[1]], check=True)


if __name__ == "__main__":
    main()
