"""Writes the app icons as RGBA PNGs with no third-party modules.

tray.png: black template image (macOS tints it). icon.png: the app icon.
Run: python3 app/icons/make_icons.py
"""
import struct
import zlib
from pathlib import Path


def png(path, size, pixel):
    rows = b"".join(
        b"\0" + b"".join(bytes(pixel(x, y)) for x in range(size)) for y in range(size)
    )

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    Path(path).write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
    )


def shape(x, y, n):
    """Three bars with a dot at the left: a list of running things."""
    u = n / 18
    for row in (4, 8, 12):
        top, bottom = row * u, (row + 2) * u
        if top <= y < bottom:
            if 2 * u <= x < 4 * u or 6 * u <= x < 16 * u:
                return True
    return False


here = Path(__file__).parent
png(here / "tray.png", 36, lambda x, y: (0, 0, 0, 255) if shape(x, y, 36) else (0, 0, 0, 0))
png(
    here / "icon.png",
    128,
    lambda x, y: (255, 255, 255, 255) if shape(x, y, 128) else (40, 90, 200, 255),
)
