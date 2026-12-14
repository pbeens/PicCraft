"""
Dress up a screenshot with arrows, highlight boxes, text callouts, numbered steps and zoomed-in
insets, in the colours and font of the PicCraft website.

Usage: python scripts/annotate_screenshot.py spec.json [more.json ...]

A spec sits beside its screenshot:

    {
      "source": "library.png",
      "output": "group-by-folder.webp",
      "crop": [x, y, width, height],            optional
      "marks": [
        {"type": "dim",   "keep": [x, y, width, height]},
        {"type": "box",   "rect": [x, y, width, height]},
        {"type": "zoom",  "rect": [x, y, width, height], "at": [x, y], "scale": 2.5},
        {"type": "arrow", "from": [x, y], "to": [x, y], "bend": 0.2},
        {"type": "label", "text": "Two lines\\nare fine", "at": [x, y]},
        {"type": "step",  "number": 1, "at": [x, y]}
      ]
    }

Marks are drawn in order. Positions are pixels in the source image, even when it is cropped.
"size" (default 1) makes the lines and text of one mark, or of the whole spec, larger or smaller.
Needs Pillow.
"""

import json
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ACCENT = "#a65335"
ON_ACCENT = "#fffaf7"
FONT = Path(__file__).parent.parent / "website/assets/fonts/space-grotesk.woff2"
SMOOTH = 3  # Shapes are drawn this many times larger, then shrunk, for smooth edges.


def paste_shapes(image, draw_shapes, shadow=0):
    """
    Draw on a large transparent layer, shrink it, and put it on the image, with a soft shadow.
    """
    layer = Image.new("RGBA", (image.width * SMOOTH, image.height * SMOOTH), (0, 0, 0, 0))
    draw_shapes(ImageDraw.Draw(layer))
    layer = layer.resize(image.size, Image.LANCZOS)
    if shadow:
        dark = Image.new("RGBA", image.size, (0, 0, 0, 0))
        dark.paste((20, 12, 8, 120), (0, round(shadow / 3)), layer.getchannel("A"))
        image.alpha_composite(dark.filter(ImageFilter.GaussianBlur(shadow)))
    image.alpha_composite(layer)


def big(*values):
    """
    Scale positions up to the size of the large layer.
    """
    return [v * SMOOTH for v in values]


def draw_box(image, mark, size):
    x, y, w, h = mark["rect"]

    def shapes(draw):
        draw.rounded_rectangle(
            big(x, y, x + w, y + h), big(10 * size)[0], outline=ACCENT, width=round(6 * size * SMOOTH)
        )

    paste_shapes(image, shapes, shadow=6 * size)


def draw_dim(image, mark, size):
    x, y, w, h = mark["keep"]
    mask = Image.new("L", image.size, 120)
    ImageDraw.Draw(mask).rounded_rectangle((x, y, x + w, y + h), 10 * size, fill=0)
    shade = Image.new("RGBA", image.size, (32, 24, 20, 255))
    shade.putalpha(mask.filter(ImageFilter.GaussianBlur(2)))
    image.alpha_composite(shade)


def draw_arrow(image, mark, size):
    (x0, y0), (x1, y1) = mark["from"], mark["to"]
    bend = mark.get("bend", 0.2)
    control = ((x0 + x1) / 2 - (y1 - y0) * bend, (y0 + y1) / 2 + (x1 - x0) * bend)
    angle = math.atan2(y1 - control[1], x1 - control[0])
    head = 34 * size

    # The line stops inside the arrowhead, so its blunt end does not show at the tip.
    end = (x1 - math.cos(angle) * head * 0.7, y1 - math.sin(angle) * head * 0.7)
    points = []
    for i in range(61):
        t = i / 60
        points.append(
            tuple(
                (1 - t) ** 2 * a + 2 * t * (1 - t) * c + t**2 * b
                for a, c, b in zip((x0, y0), control, end)
            )
        )
    tip = [(x1, y1)]
    for side in (-1, 1):
        a = angle + math.pi + side * 0.45
        tip.append((x1 + math.cos(a) * head, y1 + math.sin(a) * head))

    def shapes(draw):
        radius = 5.5 * size
        # White first, slightly larger, so the arrow stands out on any background.
        for colour, extra in ((ON_ACCENT, 3 * size), (ACCENT, 0)):
            r = radius + extra
            draw.line([tuple(big(*p)) for p in points], fill=colour, width=round(2 * r * SMOOTH))
            for px, py in (points[0], points[-1]):
                draw.ellipse(big(px - r, py - r, px + r, py + r), fill=colour)
            corners = [tuple(big(*p)) for p in tip]
            draw.polygon(corners, fill=colour)
            if extra:
                draw.line(corners + corners[:2], fill=colour, width=round(2 * extra * SMOOTH), joint="curve")

    paste_shapes(image, shapes, shadow=6 * size)


def load_font(pixels):
    font = ImageFont.truetype(str(FONT), round(pixels))
    font.set_variation_by_name("Bold")
    return font


def draw_label(image, mark, size):
    x, y = mark["at"]
    font = load_font(34 * size * SMOOTH)
    spacing = 8 * size * SMOOTH
    measure = ImageDraw.Draw(Image.new("L", (1, 1)))
    left, top, right, bottom = measure.multiline_textbbox((0, 0), mark["text"], font=font, spacing=spacing)
    pad_x, pad_y = big(24 * size, 16 * size)

    def shapes(draw):
        bx, by = big(x, y)
        draw.rounded_rectangle(
            (bx, by, bx + right - left + 2 * pad_x, by + bottom - top + 2 * pad_y), big(14 * size)[0], fill=ACCENT
        )
        draw.multiline_text(
            (bx + pad_x - left, by + pad_y - top), mark["text"], font=font, fill=ON_ACCENT, spacing=spacing
        )

    paste_shapes(image, shapes, shadow=10 * size)


def draw_step(image, mark, size):
    x, y = mark["at"]
    r = 30 * size

    def shapes(draw):
        draw.ellipse(big(x - r, y - r, x + r, y + r), fill=ACCENT, outline=ON_ACCENT, width=round(4 * size * SMOOTH))
        draw.text(big(x, y), str(mark["number"]), font=load_font(36 * size * SMOOTH), fill=ON_ACCENT, anchor="mm")

    paste_shapes(image, shapes, shadow=6 * size)


def draw_zoom(image, mark, size):
    """
    Show part of the picture enlarged, joined to a box around the original spot.
    """
    x, y, w, h = mark["rect"]
    zx, zy = mark["at"]
    scale = mark.get("scale", 2.5)
    zw, zh = round(w * scale), round(h * scale)
    spot = image.crop((x, y, x + w, y + h))
    detail = spot.resize((zw, zh), Image.LANCZOS)

    def joined(draw):
        small = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
        large = [(zx, zy), (zx + zw, zy), (zx + zw, zy + zh), (zx, zy + zh)]
        # The outline around both rectangles: a soft beam from the spot to its enlargement.
        draw.polygon([tuple(big(*p)) for p in convex_hull(small + large)], fill=(166, 83, 53, 70))

    paste_shapes(image, joined)
    image.paste(spot, (x, y))
    radius = 16 * size
    mask = Image.new("L", (zw * SMOOTH, zh * SMOOTH), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, zw * SMOOTH, zh * SMOOTH), radius * SMOOTH, fill=255)

    def frame(draw):
        edge = 6 * size
        draw.rounded_rectangle(
            big(zx - edge, zy - edge, zx + zw + edge, zy + zh + edge), big(radius + edge)[0], fill=ACCENT
        )

    paste_shapes(image, frame, shadow=18 * size)
    image.paste(detail, (zx, zy), mask.resize((zw, zh), Image.LANCZOS))
    draw_box(image, mark, size * 0.7)


def convex_hull(points):
    """
    The points on the outside of the group, in order around it.
    """
    points = sorted(set(points))

    def half(ordered):
        hull = []
        for p in ordered:
            while len(hull) > 1 and (
                (hull[-1][0] - hull[-2][0]) * (p[1] - hull[-2][1])
                - (hull[-1][1] - hull[-2][1]) * (p[0] - hull[-2][0])
            ) <= 0:
                hull.pop()
            hull.append(p)
        return hull[:-1]

    return half(points) + half(points[::-1])


MARKS = {
    "arrow": draw_arrow,
    "box": draw_box,
    "dim": draw_dim,
    "label": draw_label,
    "step": draw_step,
    "zoom": draw_zoom,
}


def render(spec_path):
    """
    Draw one spec and return the path of the finished picture.
    """
    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    image = Image.open(spec_path.parent / spec["source"]).convert("RGBA")
    for mark in spec["marks"]:
        MARKS[mark["type"]](image, mark, spec.get("size", 1) * mark.get("size", 1))
    if "crop" in spec:
        x, y, w, h = spec["crop"]
        image = image.crop((x, y, x + w, y + h))
    output = spec_path.parent / spec["output"]
    image.convert("RGB").save(output, quality=88)
    return output


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for name in sys.argv[1:]:
        print(render(Path(name)))
