"""Writes the 54-pixel house and its whole-cell form: python3 scripts/art/house54.py"""
import random
from math import hypot
import drawing as h

N, K = 54, 72 / 54
DY = 1.4  # centres the ice in the picture
rng = random.Random(1977)

def grain(x, y):
    i, j = min(35, int(x / 2)), min(35, int(y / 2))
    ref = h.original[j][i]
    d = hypot(x - 36, y - 37)
    g = 0.5
    if ref and hypot(x - 37, y - 37) > 12 and h.sun(x, y) > .1:
        k, lo, hi = (2, 187, 221) if d > 25.88 else (0, 156, 187) if d > 17.58 else (0, 185, 219)
        g = h.sat(((ref[k] - (1, 8, 26)[k]) / h.sun(x, y) + (1, 8, 26)[k] - lo) / (hi - lo))
    return max(-0.135, min(1.135, g + rng.gauss(0, 0.17)))

fine = [[None] * N for _ in range(N)]
for b in range(N):
    for a in range(N):
        x, y = (a + .5) * K, (b + .5) * K + DY
        c = h.draw(x, y, grain(x, y), rng.gauss(0, 13))
        # This radius steps evenly along the diagonals at 54 pixels.
        round_ = hypot(x - 36, y - 37.4) <= 35.76
        fine[b][a] = h.pixel(c) if c is not None and round_ else None

whole = [[None] * N for _ in range(N)]
for r in range(N // 2):
    for a in range(N):
        x, y = (a + .5) * K, (2 * r + 1) * K + DY
        if hypot(x - 36, y - 37.4) > 35.9:
            continue
        c = h.draw(x, y, grain(x, y) * .5 + .25, rng.gauss(0, 9))
        whole[2 * r][a] = whole[2 * r + 1][a] = h.pixel(c)

def save(name, art):
    (h.root / name).write_text(''.join(''.join(bytes(p).hex() if p else '......' for p in row) + '\n' for row in art))

save('house54.txt', fine)
save('house54w.txt', whole)
