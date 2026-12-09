"""mahjong_pairs.py PORT PAIRS OUTDIR -- remove Mahjong (77777) tile pairs through the control channel.

Start the title with `eapp <bundle> --headless --control 127.0.0.1:PORT`, reach a board, then
run this. It steps the cursor (one wheel step at a time) across the selectable tiles, crops the
face under the cursor at each stop, picks the two most similar faces, steps until the cursor sits
on each in turn and selects it, and saves a screenshot after each pair to OUTDIR.

`FLIWHEEL_CTL` names the fliwheel-ctl binary (default: `fliwheel-ctl` on PATH).
Needs Pillow.
"""
import os
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageStat

CTL = os.environ.get('FLIWHEEL_CTL', 'fliwheel-ctl')
HIGHLIGHT = ((255, 206, 0), (206, 0, 41))  # the cursor frame's two colours
TRIES = 10  # pairs to try when no two faces are identical
MAX_SHUFFLES = 4  # in-game shuffles allowed when no free pair is left
SAME_FACE = 8.0  # mean RGB difference; identical faces measure under 1, different ones over 50


def main():
    port, pairs, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    os.makedirs(out, exist_ok=True)
    shot_path = os.path.join(tempfile.gettempdir(), 'mahjong_pairs.png').replace('\\', '/')

    def ctl(cmd):
        return subprocess.run([CTL, '--addr', f'127.0.0.1:{port}', cmd], capture_output=True, text=True).stdout

    def shot():
        ctl(f'shot {shot_path}')
        return Image.open(shot_path).convert('RGB')

    def cursor(im):
        px = im.load()
        pts = [(x, y) for y in range(25, 212) for x in range(52, 268) if px[x, y] in HIGHLIGHT]
        if len(pts) < 40:
            return None  # on the top buttons
        return (min(p[0] for p in pts), min(p[1] for p in pts), max(p[0] for p in pts), max(p[1] for p in pts))

    def step():
        ctl('wheel 6 1')
        ctl("wait 12")

    def face(im, box):
        x0, y0, x1, y1 = box
        if x1 - x0 < 28 or y1 - y0 < 34:
            return None  # partly hidden
        return im.crop((x0 + 6, y0 + 6, x0 + 24, y0 + 31))

    def diff(a, b):
        return sum(ImageStat.Stat(ImageChops.difference(a, b)).mean)

    def settled():
        """A screenshot and cursor box that two reads in a row agree on."""
        im = shot()
        c = cursor(im)
        for _ in range(4):
            ctl('wait 4')
            im2 = shot()
            c2 = cursor(im2)
            if c2 == c:
                return im2, c2
            im, c = im2, c2
        return im, c

    def counter(im):
        return im.crop((205, 220, 245, 238))

    def top_button(im):
        """x of the highlighted top button (undo, hint, shuffle from left to right), or None."""
        # The frame round a highlighted button is a pure bright yellow, brighter than the gold of the buttons
        # themselves (255, 214, 16) and of the tile cursor (255, 206, 0).
        px = im.load()
        pts = [x for y in range(0, 24) for x in range(100, 215) if px[x, y][0] > 240 and px[x, y][1] > 245 and px[x, y][2] < 40]
        return sum(pts) / len(pts) if len(pts) >= 12 else None

    def shuffle():
        """Walk the cursor onto the rightmost top button and press it."""
        for _ in range(60):
            if top_button(shot()) is not None:
                break
            step()
        else:
            return False
        for _ in range(6):
            x = top_button(shot())
            if x is not None and x > 170:
                ctl('press action 3')
                ctl('wait 150')
                return True
            step()
        return False

    def near(x, y):
        return x is not None and y is not None and abs(x[0] - y[0]) <= 2 and abs(x[1] - y[1]) <= 2

    def go_to(target, limit=60):
        for _ in range(limit):
            c = settled()[1]
            if c is not None and abs(c[0] - target[0]) <= 2 and abs(c[1] - target[1]) <= 2:
                return True
            step()
        return False

    fails = 0
    shuffles = 0
    p = 0
    pending = None
    while p < pairs:
        faces = {}
        for _ in range(30):
            im, c = settled()
            if c is not None and c not in faces:
                f = face(im, c)
                if f is not None:
                    faces[c] = f
            step()
        pos = list(faces)
        # Two sightings of one tile (its box differs by a pixel or two while a
        # neighbour animates) must not pair with each other.
        cands = sorted(
            (diff(faces[pos[a]], faces[pos[b]]), pos[a], pos[b])
            for a in range(len(pos))
            for b in range(a + 1, len(pos))
            if abs(pos[a][0] - pos[b][0]) >= 8 or abs(pos[a][1] - pos[b][1]) >= 8
        )
        print(f'pair {p}: {len(pos)} selectable tiles, closest {[round(c[0], 1) for c in cands[:4]]}', flush=True)
        if not cands:
            break
        # Identical faces first. When none is left (flowers and seasons match
        # any of their kind), try the closest-looking pairs: a wrong pick only
        # moves the selection, so a failed attempt costs time and nothing else.
        tries = cands[:TRIES]
        cleared = False
        before_all = counter(shot())
        for _, a, b in tries:
            # `pending` is the tile left selected by the last pick; picking the
            # other half of a pair against it is the attempt itself.
            first, second = (b, a) if near(pending, b) else (a, b)
            if os.environ.get('MAHJONG_VERBOSE'):
                print(f'    try {first} then {second} (pending {pending})', flush=True)
            if not near(pending, first):
                if not go_to(first):
                    if os.environ.get('MAHJONG_VERBOSE'):
                        print('    could not reach first', flush=True)
                    break
                ctl('press action 3')
                ctl('wait 10')
                pending = first
            if not go_to(second):
                pending = None
                break
            ctl('press action 3')
            ctl('wait 40')
            pending = second
            if diff(counter(shot()), before_all) > 6:
                cleared = True
                pending = None
                break
        if not cleared:
            fails += 1
            print('  no pair cleared; rescanning', flush=True)
            if fails >= 2 and shuffles < MAX_SHUFFLES:
                # A position with no free pair: use the game's own shuffle.
                shuffles += 1
                ok = shuffle()
                print('  pressed shuffle' if ok else '  could not reach shuffle', flush=True)
                pending = None
                fails = 0
                shot().save(os.path.join(out, 'shuffle_%02d.png' % shuffles))
                continue
            if fails >= 3:
                break
            continue
        fails = 0
        shot().save(os.path.join(out, 'pair_%02d.png' % p))
        print(f'  cleared a pair ({a} and {b})', flush=True)
        p += 1


if __name__ == '__main__':
    main()
