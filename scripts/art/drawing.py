"""The welcome house as a drawing: the color at any point, on a 72-unit grid."""
from functools import lru_cache
from math import hypot, exp
from pathlib import Path
import math, re


root = Path(__file__).resolve().parents[2] / 'src/wizard/intro'
# The 36-pixel picture in art.rs sets the grain.
rows = re.findall(r'"([a-fA-F0-9.]{216})"',(root / 'art.rs').read_text())


def rgb(s):
    return tuple(bytes.fromhex(s)) if s != '......' else None
original = [[rgb(row[i:i + 6]) for i in range(0, len(row), 6)] for row in rows]


def sat(t):
    return max(0, min(1, t))


def mix(a, b, t):
    return lerp(a, b, sat(t))


def lerp(a, b, t):
    return tuple((x + (y - x) * t for x, y in zip(a, b)))


def light(c, n):
    return tuple((x + n for x in c))


def pixel(c):
    return tuple((max(0, min(255, round(x))) for x in c))


@lru_cache(None)
def stops(s):
    return [(x, rgb(c)) for x, c in s]


def ramp(t, *s):
    colors = stops(s)
    for (x,a),(y,b) in zip(colors,colors[1:]):
        if t <= y:
            return mix(a, b, (t - x) / (y - x))
    return colors[-1][1]


def sun(x, y):
    return sat((hypot(x - 38, y - 41) - 8.35) / 9.45)


def ice(x, y, grain):
    d = hypot(x - 36, y - 37)
    blue = lerp(rgb('1d58bb'), rgb('2368dd'), grain)
    white = lerp(rgb('9cb5c9'), rgb('bbd6eb'), grain)
    red = lerp(rgb('b9344a'), rgb('db3c52'), grain)
    c = mix(red, white, (d - 17.58) * 2.1 + 0.5)
    c = mix(c, blue, (d - 25.88) * 2.1 + 0.5)
    return mix((1, 8, 26), c, sun(x, y))


def granite(dx, dy, noise):
    d = hypot(dx, dy)
    l = dx + dy
    rim = ramp(l,
        (-17, '5c7fa5'),
        (-12, '4d6b8e'),
        (-2, '324a67'),
        (8, '17293f'),
        (14, '061325'),
    )
    # Narrow polished shoulder catches light just above the dark lip.
    flare = exp(-((d - 10.4) / 0.73) ** 2) * sat((-l + 6) / 17)
    rim = light(rim, noise * 0.45 + 16 * flare - 5 * sat(d - 11))
    top = ramp(l,
        (-13, 'deefff'),
        (-9, 'afc7df'),
        (-3, '91a5ba'),
        (3, '647387'),
        (9, '405068'),
        (13, '2c3a51'),
    )
    top = light(top, noise * 1.36 + 19 * exp(-((d - 8.4) / 0.68) ** 2) * sat(-l / 9) + 10 * sat(l / 6))
    return mix(rim, top, (9.15 - d) * 2 + 0.5)


def grip(c, dx, dy):
    # u runs along the grip, v crosses its curved face.
    u, v = ((2 * dx - dy) / math.sqrt(5), (dx + 2 * dy) / math.sqrt(5))
    d = hypot(u, v)
    c = mix(c, rgb('071125'), 0.28 * sat(8.0 - hypot(u - 0.7, v - 1.4)))
    # Socket with a raised foot under the grip.
    base = ramp(v,
        (-6, 'ffed80'),
        (-3, 'f7ce52'),
        (1, 'e79a37'),
        (3, '9c400c'),
        (5, 'e18b32'),
        (6.5, 'c66b1f'),
    )
    base = light(base, -u * 1.8 - 10 * sat(d - 5.65))
    c = mix(c, base, (6.6 - d) * 1.65 + 0.5)
    # Stem and cast shadow below the overhang.
    c = mix(c, rgb('471b0a'), 0.82 * sat(4.3 - v) * sat(v - 1) * sat(7.5 - abs(u)))
    neck = ramp(u - 1.55,
        (-4, '924011'),
        (-2.3, 'f49e33'),
        (-1.6, 'ffd969'),
        (0, 'e68c21'),
        (2, '893705'),
        (3, '6b2606'),
    )
    c = mix(c, light(neck, -42 * sat(3.55 - v)), sat(3.1 - abs(u - 1.55)) * sat(5.55 - v - 0.08 * (u - 1.55) ** 2) * sat(v - 1.5))
    # Rounded brass grip. Tilt the normal near the end caps.
    r = max(0, abs(u) - 6.05)
    edge = hypot(r, v + 0.15)
    t = v + 0.05 + 0.135 * r * r + 0.015 * u
    h = ramp(t,
        (-3.6, 'c78018'),
        (-2.6, 'ffcb46'),
        (-2.1, 'ffe690'),
        (-1.6, 'fff5bc'),
        (-0.9, 'ffe993'),
        (0.15, 'ffcd54'),
        (1.1, 'dd8b1c'),
        (1.85, '964008'),
        (2.75, '752306'),
    )
    h = light(h, -max(0, u - 6) * 7 - u * 0.65 + 11 * exp(-((u + 4) ** 2 + (v + 1.8) ** 2)))
    h = mix(h, rgb('fffde0'), exp(-((u - 4.95) ** 2 / 3 + (v + 1.35) ** 2 / 1.25)))
    return mix(c, h, (2.92 - edge) * 1.85 + 0.5)


def draw(x, y, grain, speck):
    # The binary silhouette leaves two empty rows above the ice.
    if hypot(x - 36, y - 37.4) > 35.9:
        return None
    c = ice(x, y, grain)
    dx, dy = (x - 37, y - 37)
    d = hypot(dx, dy)
    if d > 12.5:
        return c
    stone = grip(granite(dx, dy, speck), dx, dy)
    return mix(c, stone, (12.13 - d) * 1.8 + 0.5)
