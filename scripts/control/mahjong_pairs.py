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

    def go_to(target, limit=60):
        for _ in range(limit):
            c = settled()[1]
            if c is not None and abs(c[0] - target[0]) <= 2 and abs(c[1] - target[1]) <= 2:
                return True
            step()
        return False

    fails = 0
    p = 0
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
        if not cands or cands[0][0] > SAME_FACE:
            break
        _, a, b = cands[0]
        ok = go_to(a)
        if ok:
            ctl('press action 3')
            ctl('wait 10')
            ok = go_to(b)
            if not ok and go_to(a):
                ctl('press action 3')  # put the first tile back
                ctl('wait 10')
        if not ok:
            # A scan can still catch the board mid-animation: look again.
            fails += 1
            print('  could not reach a pair; rescanning', flush=True)
            if fails >= 4:
                break
            continue
        fails = 0
        ctl('press action 3')
        ctl('wait 40')
        shot().save(os.path.join(out, 'pair_%02d.png' % p))
        print(f'  selected {a} and {b}', flush=True)
        p += 1


if __name__ == '__main__':
    main()
