"""Draws assets/icon.png: an orange rounded square with a white TV. Run: python3 scripts/icon.py"""
import struct
import zlib

N = 512


def rbox(x, y, cx, cy, hw, hh, r):
    """Signed distance to a rounded rectangle."""
    qx, qy = abs(x - cx) - hw + r, abs(y - cy) - hh + r
    return (max(qx, 0) ** 2 + max(qy, 0) ** 2) ** 0.5 + min(max(qx, qy), 0) - r


def cover(d):
    return min(max(0.5 - d, 0), 1)


def mix(a, b, t):
    return [p + (q - p) * t for p, q in zip(a, b)]


rows = bytearray()
for j in range(N):
    rows.append(0)
    for i in range(N):
        x, y = i + 0.5, j + 0.5
        tile = cover(rbox(x, y, 256, 256, 232, 232, 108))
        color = mix((255, 176, 46), (242, 103, 0), y / N)
        screen = rbox(x, y, 256, 236, 138, 96, 34)
        white = max(cover(abs(screen) - 13), cover(rbox(x, y, 256, 372, 74, 12, 12)))
        # Play triangle in the middle of the screen.
        tri = max(228 - x, (x - 228) * 0.62 + abs(y - 236) - 46)
        white = max(white, cover(tri))
        color = mix(color, (255, 255, 255), white)
        rows += bytes(round(v) for v in color) + bytes([round(255 * tile)])


def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


with open("assets/icon.png", "wb") as f:
    f.write(b"\x89PNG\r\n\x1a\n")
    f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0)))
    f.write(chunk(b"IDAT", zlib.compress(bytes(rows), 9)))
    f.write(chunk(b"IEND", b""))
