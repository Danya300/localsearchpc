from pathlib import Path
import math

from PIL import Image, ImageDraw, ImageFilter

try:
    import numpy as np
except ImportError:
    np = None

ROOT = Path(__file__).resolve().parent.parent
S = 1024
SS = 3


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def gradient(size, start, end, angle=45):
    rad = math.radians(angle)
    dx, dy = math.cos(rad), math.sin(rad)
    if np is not None:
        yy, xx = np.mgrid[0:size, 0:size]
        t = np.clip((xx * dx + yy * dy) / (abs(dx) * size + abs(dy) * size), 0.0, 1.0)
        t = t[..., None]
        arr = np.array(start, dtype=float) * (1 - t) + np.array(end, dtype=float) * t
        return Image.fromarray(arr.astype("uint8"), "RGB")
    img = Image.new("RGB", (size, size))
    px = img.load()
    for y in range(size):
        for x in range(size):
            t = (x * dx + y * dy) / (abs(dx) * size + abs(dy) * size)
            px[x, y] = lerp(start, end, max(0.0, min(1.0, t)))
    return img


def rounded_mask(size, radius):
    mask = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(mask)
    d.rounded_rectangle((0, 0, size - 1, size - 1), radius=radius, fill=255)
    return mask


def lens_layer(size, scale=1.0, glow=False):
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    cx = cy = size / 2
    radius = size * 0.255 * scale
    ring = size * 0.052 * scale
    handle_w = size * 0.085 * scale
    handle_start = radius * 0.78
    handle_end = size * 0.395 * scale
    angle = math.radians(45)
    hx = cx + math.cos(angle) * handle_end
    hy = cy + math.sin(angle) * handle_end
    sx = cx + math.cos(angle) * handle_start
    sy = cy + math.sin(angle) * handle_start

    color = gradient(size, (66, 220, 255), (150, 105, 255), 35).convert("RGBA")
    glow_layer = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow_layer)
    gd.line((sx, sy, hx, hy), fill=(110, 190, 255, 110), width=int(handle_w * 1.6))
    gd.ellipse(
        (cx - radius - ring, cy - radius - ring, cx + radius + ring, cy + radius + ring),
        outline=(110, 190, 255, 100),
        width=int(ring * 1.8),
    )
    if glow:
        glow_layer = glow_layer.filter(ImageFilter.GaussianBlur(size * 0.035))
        canvas.alpha_composite(glow_layer)

    handle = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    hd = ImageDraw.Draw(handle)
    hd.line((sx, sy, hx, hy), fill=(255, 255, 255, 255), width=int(handle_w))
    hd.ellipse(
        (hx - handle_w / 2, hy - handle_w / 2, hx + handle_w / 2, hy + handle_w / 2),
        fill=(255, 255, 255, 255),
    )
    handle.putalpha(handle.getchannel("A").point(lambda value: int(value * 0.96)))
    handle = Image.composite(color, handle, handle.getchannel("A"))
    canvas.alpha_composite(handle)

    disc = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    dd = ImageDraw.Draw(disc)
    inner = radius - ring * 0.58
    dd.ellipse((cx - inner, cy - inner, cx + inner, cy + inner), fill=(9, 14, 24, 255))
    dd.ellipse(
        (cx - inner * 0.83, cy - inner * 0.83, cx + inner * 0.83, cy + inner * 0.83),
        outline=(96, 140, 220, 38),
        width=max(1, int(size * 0.004)),
    )
    canvas.alpha_composite(disc)

    ring_mask = Image.new("L", (size, size), 0)
    rd = ImageDraw.Draw(ring_mask)
    rd.ellipse(
        (cx - radius, cy - radius, cx + radius, cy + radius),
        outline=255,
        width=int(ring),
    )
    ring_col = Image.composite(color, Image.new("RGBA", (size, size), (0, 0, 0, 0)), ring_mask)
    canvas.alpha_composite(ring_col)

    hi = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    hd = ImageDraw.Draw(hi)
    hd.arc(
        (cx - radius + ring * 0.5, cy - radius + ring * 0.5, cx + radius - ring * 0.5, cy + radius - ring * 0.5),
        start=198,
        end=292,
        fill=(255, 255, 255, 135),
        width=max(2, int(size * 0.009)),
    )
    canvas.alpha_composite(hi)

    spark = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    sd = ImageDraw.Draw(spark)
    scx, scy = size * 0.705, size * 0.275
    sr = size * 0.045
    sd.polygon(
        [
            (scx, scy - sr),
            (scx + sr * 0.24, scy - sr * 0.24),
            (scx + sr, scy),
            (scx + sr * 0.24, scy + sr * 0.24),
            (scx, scy + sr),
            (scx - sr * 0.24, scy + sr * 0.24),
            (scx - sr, scy),
            (scx - sr * 0.24, scy - sr * 0.24),
        ],
        fill=(160, 225, 255, 220),
    )
    spark = spark.filter(ImageFilter.GaussianBlur(size * 0.002))
    canvas.alpha_composite(spark)
    return canvas


def make_icon(size, path):
    big = size * SS
    bg = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(bg)
    d.rounded_rectangle((0, 0, big - 1, big - 1), radius=int(big * 0.22), fill=(9, 12, 19, 255))
    sheen = gradient(big, (20, 27, 42), (10, 14, 22), 60).convert("RGBA")
    sheen.putalpha(rounded_mask(big, int(big * 0.22)).point(lambda value: int(value * 0.92)))
    bg.alpha_composite(sheen)
    bg.alpha_composite(lens_layer(big, 1.0, glow=True))
    out = bg.resize((size, size), Image.Resampling.LANCZOS)
    out.save(ROOT / path)


def make_logo(size, path):
    big = size * SS
    canvas = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    canvas.alpha_composite(lens_layer(big, 1.0, glow=True))
    out = canvas.resize((size, size), Image.Resampling.LANCZOS)
    out.save(ROOT / path)


if __name__ == "__main__":
    make_icon(1024, "icon.png")
    make_icon(256, "icon-256.png")
    make_logo(512, "assets/logo.png")
    print("icons written")
