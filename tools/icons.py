"""Draws the logo, a cheerful sheet with bars leaping out of it: every icon size, the SVG the app animates,
and the setup program's artwork. Run from the repo root. Needs nothing beyond Python."""
import os
import struct
import zlib

GRID = 32
INK, PAPER, FOLD, WHITE = (28, 43, 51), (247, 240, 221), (217, 201, 160), (255, 255, 255)
PINK, MUSTARD, MUSTARD_LIGHT = (222, 140, 120), (227, 168, 59), (244, 205, 124)
RUST, RUST_LIGHT, GREEN, GREEN_LIGHT = (194, 90, 44), (222, 134, 90), (0, 135, 104), (60, 170, 138)
# A petrol badge with soft horizontal bands.
BADGE = [(36, 76, 88), (40, 84, 96), (45, 93, 104), (50, 102, 112), (55, 111, 120), (61, 121, 128)]


def sheet():
    """The page: a plum outline, a folded top-right corner and a face."""
    out = {}
    left, right, top, bottom, fold = 7, 24, 14, 28, 5
    for y in range(top, bottom + 1):
        for x in range(left, right + 1):
            cut = (x - (right - fold)) - (y - top)
            if cut > 0:
                continue
            flap = x >= right - fold and y <= top + fold
            edge = x in (left, right) or y in (top, bottom) or cut == 0 or (flap and (x == right - fold or y == top + fold))
            out[x, y] = INK if edge else FOLD if flap else PAPER
    for ex in (11, 19):
        for dx in (0, 1):
            for dy in (0, 1, 2):
                out[ex + dx, 20 + dy] = INK
        out[ex, 20] = WHITE
    for x, y in [(13, 24), (14, 25), (15, 25), (16, 25), (17, 25), (18, 24)]:
        out[x, y] = INK
    for x in (9, 10, 21, 22):
        out[x, 24] = PINK
    return out


def bar(left, top, bottom, fill, light):
    """One bar, four squares wide, outlined, lit from the left."""
    out = {}
    for y in range(top, bottom + 1):
        for x in range(left, left + 5):
            edge = x in (left, left + 4) or y in (top, bottom)
            out[x, y] = INK if edge else light if x == left + 1 else fill
    return out


def bars():
    return [bar(5, 7, 12, MUSTARD, MUSTARD_LIGHT), bar(12, 3, 11, RUST, RUST_LIGHT), bar(19, 5, 10, GREEN, GREEN_LIGHT)]


# Little dashes under each bar, as if it has just jumped.
SPARKS = {(6, 13): PAPER, (8, 13): PAPER, (13, 13): PAPER, (15, 13): PAPER, (20, 12): PAPER, (22, 12): PAPER}


def badge():
    """The petrol square behind everything, with stepped corners and a dark edge."""
    out = {}
    for y in range(GRID):
        for x in range(GRID):
            a, b = min(x, GRID - 1 - x), min(y, GRID - 1 - y)
            if a + b < 3:
                continue
            out[x, y] = INK if a == 0 or b == 0 or a + b == 3 else BADGE[y * len(BADGE) // GRID]
    return out


def whole():
    art = badge()
    art.update(SPARKS)
    for layer in bars():
        art.update(layer)
    art.update(sheet())
    return art


ART = whole()


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))


def png(n, art=None):
    """The badge n pixels wide, smoothed only when n isn't a multiple of the grid."""
    art = art or ART
    k, raw = (1 if n % GRID == 0 else 6), b""
    for j in range(n):
        raw += b"\0"
        for i in range(n):
            px = [art.get((int((i + (a + .5) / k) * GRID / n), int((j + (b + .5) / k) * GRID / n))) for a in range(k) for b in range(k)]
            on = [p for p in px if p]
            raw += bytes([sum(p[c] for p in on) // len(on) for c in range(3)] + [255 * len(on) // len(px)]) if on else bytes(4)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def ico(sizes):
    head, body, off = struct.pack("<HHH", 0, 1, len(sizes)), b"", 6 + 16 * len(sizes)
    for n in sizes:
        p = png(n)
        head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(p), off + len(body))
        body += p
    return head + body


def rects(pixels):
    """SVG squares, joined along each row."""
    out = []
    for y in range(GRID):
        x = 0
        while x < GRID:
            c = pixels.get((x, y))
            end = x + 1
            while c and pixels.get((end, y)) == c:
                end += 1
            if c:
                out.append(f'<path fill="#{c[0]:02x}{c[1]:02x}{c[2]:02x}" d="M{x} {y}h{end - x}v1H{x}z"/>')
            x = end
    return "".join(out)


def svg():
    """The same logo with each bar in its own group, so the app can make them jump."""
    groups = "".join(f'<g class="bar bar{i + 1}">{rects(layer)}</g>' for i, layer in enumerate(bars()))
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {GRID} {GRID}" shape-rendering="crispEdges" aria-hidden="true">'
            f'{rects(badge())}<g class="sparks">{rects(SPARKS)}</g>{groups}{rects(sheet())}</svg>\n')


def rgb(w, lines):
    """PNG from rows of raw RGB bytes."""
    h, rows = len(lines), [b"\0" + r for r in lines]
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b""))


SKY = [(20, 38, 45), (26, 49, 57), (33, 61, 68), (44, 77, 82), (68, 101, 95), (125, 132, 102), (201, 159, 88)]
HILLS = [3, 4, 5, 6, 6, 7, 7, 6, 5, 4, 4, 5, 6, 7, 8, 9, 9, 10, 9, 8, 7, 6, 5, 5, 4, 5, 6, 7, 7, 8, 8, 7, 6, 5, 4, 4, 5, 6, 6, 5, 4]
STARS = {(5, 5), (13, 11), (35, 4), (8, 20), (21, 4), (4, 30), (33, 15)}


def panel_cell(x, y):
    """One square of the setup window's side picture: the sheet standing on the hills at sunset."""
    ground, hx, hy = 62, 5, 30
    art = {**SPARKS, **{k: v for layer in bars() for k, v in layer.items()}, **sheet()}
    if (x - hx, y - hy) in art:
        return art[x - hx, y - hy]
    if y >= ground:
        # A bar chart as the road
        heights = (3, 5, 4, 7, 6, 9, 11)
        column, part = (x - 3) // 5, (x - 3) % 5
        if 0 <= column < 7 and part < 4 and 76 - heights[column] <= y < 76:
            return (MUSTARD, BADGE[5], RUST, GREEN_LIGHT)[column % 4]
        return MUSTARD if y == ground else INK
    if y >= ground - HILLS[x]:
        return (18, 34, 42)
    if (x - 28) ** 2 + (y - 22) ** 2 <= 90 and not (y > 22 and (y - 22) % 3 == 2):
        return PAPER
    if (x, y) in STARS:
        return WHITE
    return SKY[min(y * len(SKY) // ground, len(SKY) - 1)]


def panel(k):
    """The side picture with squares of k pixels, in the 164 x 314 shape Setup uses."""
    w, h = 41 * k, 314 * k // 4
    cells = [[bytes(panel_cell(x, y)) for x in range(41)] for y in range(79)]
    return rgb(w, [b"".join(cells[j // k][i // k] for i in range(w)) for j in range(h)])


def backdrop(page, bottom, edge, bar_color):
    """The setup window's background, laid out like the app: a plain bar with three stripes, page, bottom bar."""
    w, h, head, foot = 1592, 1150, 154, 1030

    def row(y):
        if y < head - 18:
            return bar_color
        if y < head:
            return (MUSTARD, RUST, GREEN)[(y - head + 18) // 6]
        return edge if foot <= y < foot + 3 else bottom if y >= foot else page

    return rgb(w, [bytes(row(y)) * w for y in range(h)])


def save(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


if __name__ == "__main__":
    save("app/icons/icon.ico", ico([16, 24, 32, 48, 64, 128, 256]))
    save("app/icons/icon.png", png(256))
    save("ui/src/logo.svg", svg().encode())
    for k in (4, 6, 8):
        save(f"setup/art/side-{k * 25}.png", panel(k))
    save("setup/art/back-light.png", backdrop((251, 248, 240), (236, 231, 219), (222, 214, 196), (31, 58, 68)))
    save("setup/art/back-dark.png", backdrop((24, 39, 46), (15, 25, 30), (44, 65, 74), (10, 18, 22)))
    for n in (64, 96, 128):
        save(f"setup/art/logo-{n}.png", png(n))
    print("icons and artwork written")
