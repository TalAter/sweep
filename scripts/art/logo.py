"""Prints the large logo: letters drawn as a mask, outlined by the rule the small logo follows."""
ORIG = [
"███████╗██╗    ██╗███████╗███████╗██████╗",
"██╔════╝██║    ██║██╔════╝██╔════╝██╔══██╗",
"███████╗██║ █╗ ██║█████╗  █████╗  ██████╔╝",
"╚════██║██║███╗██║██╔══╝  ██╔══╝  ██╔═══╝",
"███████║╚███╔███╔╝███████╗███████╗██║",
"╚══════╝ ╚══╝╚══╝ ╚══════╝╚══════╝╚═╝",
]
def outline(mask, half=()):
    h, w = len(mask) + 1, max(map(len, mask)) + 1
    m = lambda r, c: 0 <= r < len(mask) and 0 <= c < len(mask[r]) and mask[r][c] == '#'
    out = []
    for r in range(h):
        row = ''
        for c in range(w):
            L, U, D = m(r, c - 1), m(r - 1, c), m(r - 1, c - 1)
            if m(r, c): ch = '▄' if r in half and not U else '█'
            elif L and U: ch = '╔'
            elif L: ch = '║' if D else '╗'
            elif U: ch = '═' if D else '╚'
            elif D: ch = '╝'
            else: ch = ' '
            row += ch
        out.append(row.rstrip())
    return out
mask = [''.join('#' if ch == '█' else ' ' for ch in row) for row in ORIG[:5]]
assert outline(mask) == ORIG, outline(mask)

S = ["###########"] * 2 + ["###"] + ["###########"] * 2 + ["        ###"] + ["###########"] * 2
E_ = ["###########"] * 2 + ["###"] + ["########"] * 2 + ["###"] + ["###########"] * 2
P = ["#########"] * 2 + ["###     ###"] + ["###########", "#########"] + ["###"] * 3
P[1] = "###########"
W = ["###       ###"] * 3 + ["###   #   ###", "###  ###  ###", "### ##### ###", "#############", " ##### #####"]
letters = [(S, 12), (W, 14), (E_, 12), (E_, 12), (P, 12)]
big = [''.join(l[r].ljust(a) for l, a in letters) for r in range(8)]
for row in outline(big, half=(0, 3, 6)):
    print('    "' + row + '",')
