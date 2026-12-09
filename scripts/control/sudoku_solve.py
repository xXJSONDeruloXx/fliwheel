"""sudoku_solve.py PORT SOLUTION.json OUTDIR -- fill a Sudoku (50513) board through the control channel.

Start the title with `eapp <bundle> --headless --control 127.0.0.1:PORT`, reach the board (cursor on the centre cell,
palette shut), then run this. SOLUTION.json is {"puzzle": [[9 ints] * 9], "solution": [[...]]}: read the puzzle off a
screenshot and solve it however you like.

Controls it relies on: a wheel burst of 7 or more units moves the board cursor by a variable number of cells in
row-major order (after cell 81 come the board's buttons). Because the step size varies and the cursor looks different on
empty, given and filled cells, the cursor is *tracked by differencing screenshots*: after each burst the two cells that
changed are the old and the new cursor position. Select opens the 1-9 palette, whose cursor clamps at both ends
(`wheel -10 12` returns to 1, each `wheel 6 1` is one digit); Select enters the digit and closes the palette.

`FLIWHEEL_CTL` names the fliwheel-ctl binary. Needs Pillow and numpy.
"""
import json
import os
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image

CTL = os.environ.get('FLIWHEEL_CTL', 'fliwheel-ctl')
COL0, COLW = 34.0, 23.5   # x of column 1's centre, column pitch
ROW5, ROWH = 120.0, 23.0  # y of row 5's centre, row pitch
HALF = 9                  # half-width of a cell's sample window


def centre(rc):
    return COL0 + COLW * (rc[1] - 1), ROW5 + ROWH * (rc[0] - 5)


def main():
    port, sol_path, out = sys.argv[1], sys.argv[2], sys.argv[3]
    data = json.load(open(sol_path))
    puzzle, solution = data['puzzle'], data['solution']
    os.makedirs(out, exist_ok=True)
    shot_path = os.path.join(tempfile.gettempdir(), 'sudoku_solve.png').replace('\\', '/')

    def ctl(cmd):
        return subprocess.run([CTL, '--addr', f'127.0.0.1:{port}', cmd], capture_output=True, text=True).stdout

    def shot(path=None):
        p = path or shot_path
        ctl(f'shot {p}')
        return np.asarray(Image.open(p).convert('RGB')).astype(int)

    def changed_cells(a, b):
        """Cells whose pixels differ noticeably between two screenshots."""
        out = []
        for r in range(1, 10):
            for c in range(1, 10):
                x, y = centre((r, c))
                x, y = int(round(x)), int(round(y))
                d = np.abs(a[y - HALF:y + HALF, x - HALF:x + HALF] - b[y - HALF:y + HALF, x - HALF:x + HALF]).sum(axis=2)
                if (d > 90).sum() > 30:
                    out.append((r, c))
        return out

    # The cursor visits only the editable cells (the empty ones); the givens are skipped.
    editable = [(r + 1, c + 1) for r in range(9) for c in range(9) if puzzle[r][c] == 0]
    eidx = {rc: i for i, rc in enumerate(editable)}

    # Optional resume: START "r,c" (where the cursor is now) and EXTRA "r,c r,c" (cells before START to still fill).
    start = tuple(int(v) for v in sys.argv[4].split(',')) if len(sys.argv) > 4 else (5, 5)
    extra = [tuple(int(v) for v in t.split(',')) for t in sys.argv[5].split()] if len(sys.argv) > 5 else []
    pos = [start]   # the cursor starts on the centre cell unless told otherwise
    last = [shot()]

    def red_block(im):
        """The cell under the cursor when it sits on an empty cell (a solid red block), else None."""
        a = im[12:232, 12:246]
        m = ((a[..., 0] > 160) & (a[..., 1] < 50) & (a[..., 2] < 40)).astype(int)
        k = 15
        c = np.pad(m.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
        box = c[k:, k:] - c[:-k, k:] - c[k:, :-k] + c[:-k, :-k]
        if box.max() < 200:
            return None
        y, x = np.unravel_index(box.argmax(), box.shape)
        cx, cy = x + 12 + k / 2, y + 12 + k / 2
        return round((cy - ROW5) / ROWH) + 5, round((cx - COL0) / COLW) + 1

    def settle():
        """A screenshot of the board once nothing on it is still animating."""
        prev = shot()
        for _ in range(4):
            ctl('wait 10')
            cur = shot()
            if not changed_cells(prev, cur):
                return cur
            prev = cur
        return prev

    def step(direction):
        """One wheel burst; updates pos from what changed on screen."""
        before = last[0]
        ch = []
        # After the palette's long negative clamp a first small burst can be absorbed: retry larger.
        for size in (7, 10, 14):
            ctl('wheel %d 1' % (size * direction))
            ctl('wait 12')
            after = settle()
            last[0] = after
            ch = [rc for rc in changed_cells(before, after) if rc in eidx and rc != pos[0]]
            if os.environ.get('SUDOKU_DEBUG'):
                print('step', size * direction, 'pos', pos[0], 'changed', changed_cells(before, after), flush=True)
            if ch:
                break
        if len(ch) == 1:
            pos[0] = ch[0]
        elif len(ch) > 1:
            # one new cell is expected; if several changed, trust the one furthest along the direction of travel
            ch.sort(key=lambda rc: eidx[rc])
            pos[0] = ch[-1] if direction > 0 else ch[0]
        # no change: the cursor did not move (an end of the list, or the buttons)
        seen = red_block(last[0])
        if seen is not None and seen in eidx:
            pos[0] = seen  # on an empty cell the block is unambiguous: trust it over the diffs

    def go_to(target):
        for _ in range(160):
            if pos[0] == target:
                return True
            here = eidx.get(pos[0])
            step(1 if here is None or eidx[target] > here else -1)
        return False

    def enter(d):
        ctl('press action 3')
        ctl('wait 25')
        ctl('wheel -10 12')
        ctl('wait 25')
        for _ in range(d - 1):
            ctl('wheel 6 1')
            ctl('wait 8')
        ctl('press action 3')
        ctl('wait 30')
        last[0] = settle()

    # Fill everything from the start cell onward, then any extra earlier cells.
    targets = [rc for rc in editable if eidx[rc] >= eidx[start]] + extra if len(sys.argv) > 4 else list(editable)
    done = 0
    for (r, c) in targets:
        if not go_to((r, c)):
            print('lost the cursor looking for', (r, c), 'believed at', pos[0], flush=True)
            break
        enter(solution[r - 1][c - 1])
        done += 1
        if done % 8 == 0:
            shot(os.path.join(out, 'fill_%02d.png' % done).replace('\\', '/'))
            print(f'{done}/{len(targets)} cells entered', flush=True)
    ctl('wait 200')
    shot(os.path.join(out, 'final.png').replace('\\', '/'))
    print(f'entered {done}/{len(targets)}', flush=True)


if __name__ == '__main__':
    main()
