"""
Makes RAW/JPEG pairs from Sample Gallery pictures, for the Review RAW/JPEG Pairs screenshot.

Each picture becomes a JPEG and a small, uncompressed Bayer DNG that looks a little flatter and
darker, as a RAW does. Point it at the Landscapes folder of a throwaway demo gallery only.

Usage: python scripts/make_demo_raws.py <folder> [count]
"""
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image


def srational(values):
    """
    Packs numbers as signed TIFF rationals.
    """
    return b"".join(struct.pack("<ii", round(v * 10000), 10000) for v in values)


def write_dng(path, rgb):
    """
    Writes linear RGB (0 to 1) as a 16-bit RGGB DNG.
    """
    height, width = (n // 2 * 2 for n in rgb.shape[:2])
    cfa = np.empty((height, width))
    cfa[0::2, 0::2] = rgb[0:height:2, 0:width:2, 0]
    cfa[0::2, 1::2] = rgb[0:height:2, 1:width:2, 1]
    cfa[1::2, 0::2] = rgb[1:height:2, 0:width:2, 1]
    cfa[1::2, 1::2] = rgb[1:height:2, 1:width:2, 2]
    data = (cfa.clip(0, 1) * 65535).astype("<u2").tobytes()
    # XYZ (D65) to linear sRGB, so the camera's colours are sRGB's.
    matrix = [3.2406, -1.5372, -0.4986, -0.9689, 1.8758, 0.0415, 0.0557, -0.2040, 1.0570]
    short = lambda *v: (3, len(v), struct.pack(f"<{len(v)}H", *v))
    long = lambda *v: (4, len(v), struct.pack(f"<{len(v)}I", *v))
    text = lambda v: (2, len(v) + 1, v.encode() + b"\0")
    tags = {
        254: long(0), 256: long(width), 257: long(height), 258: short(16), 259: short(1),
        262: short(32803), 271: text("PicCraft"), 272: text("Demo"), 273: long(0), 274: short(1),
        277: short(1), 278: long(height), 279: long(len(data)), 284: short(1),
        33421: short(2, 2), 33422: (1, 4, bytes([0, 1, 1, 2])),
        50706: (1, 4, bytes([1, 4, 0, 0])), 50707: (1, 4, bytes([1, 1, 0, 0])),
        50708: text("PicCraft Demo"), 50714: short(0), 50717: long(65535),
        50721: (10, 9, srational(matrix)), 50728: (5, 3, srational([1, 1, 1])), 50778: short(21),
    }
    extra_at = 8 + 2 + 12 * len(tags) + 4
    extra_size = sum(len(v) + len(v) % 2 for _, _, v in tags.values() if len(v) > 4)
    tags[273] = long(extra_at + extra_size)
    entries, extra = b"", b""
    for tag, (kind, count, value) in sorted(tags.items()):
        if len(value) > 4:
            entries += struct.pack("<HHII", tag, kind, count, extra_at + len(extra))
            extra += value + b"\0" * (len(value) % 2)
        else:
            entries += struct.pack("<HHI", tag, kind, count) + value.ljust(4, b"\0")
    path.write_bytes(b"II*\0" + struct.pack("<IH", 8, len(tags)) + entries + b"\0" * 4 + extra + data)


def main():
    """
    Converts the first pictures in the folder.
    """
    folder = Path(sys.argv[1])
    if not any((parent / ".piccraft-demo").is_file() for parent in folder.resolve().parents):
        sys.exit("That folder is not in a demo home (no .piccraft-demo file above it).")
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 6
    for source in sorted(folder.glob("*.png"))[:count]:
        picture = Image.open(source).convert("RGB")
        picture.save(source.with_suffix(".jpg"), quality=92)
        srgb = np.asarray(picture) / 255.0
        linear = np.where(srgb <= 0.04045, srgb / 12.92, ((srgb + 0.055) / 1.055) ** 2.4)
        grey = linear.mean(axis=2, keepdims=True)
        write_dng(source.with_suffix(".dng"), (grey + (linear - grey) * 0.75) * 0.7)


if __name__ == "__main__":
    main()
