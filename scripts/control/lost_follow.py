"""lost_follow.py PORT OUTDIR [ROUNDS] -- walk LOST (1B200) toward its on-screen objective arrow.

Start `eapp <1B200 bundle> --headless --control 127.0.0.1:PORT`, advance the intro dialogue until Jack can be walked, then
run this. Each round it finds the yellow-green objective arrow at the screen edge, works out the angle from Jack
(who the camera keeps near (195, 115)) to the arrow, and touches the wheel at that angle: LOST walks toward the touched
position byte (right 0, top 64, left 128, bottom 192, counter-clockwise). A select press advances any dialogue.

`FLIWHEEL_CTL` names the fliwheel-ctl binary. Needs Pillow.
"""
import math
import os
import subprocess
import sys
import tempfile

from PIL import Image

CTL = os.environ.get('FLIWHEEL_CTL', 'fliwheel-ctl')
JACK = (195.0, 115.0)


def main():
    port, out = sys.argv[1], sys.argv[2]
    rounds = int(sys.argv[3]) if len(sys.argv) > 3 else 60
    os.makedirs(out, exist_ok=True)
    shot_path = os.path.join(tempfile.gettempdir(), 'lost_follow.png').replace('\\', '/')

    def ctl(cmd):
        return subprocess.run([CTL, '--addr', f'127.0.0.1:{port}', cmd], capture_output=True, text=True).stdout

    def shot(path=None):
        ctl(f'shot {path or shot_path}')
        return Image.open(path or shot_path).convert('RGB')

    def arrow(im):
        px = im.load()
        pts = [(x, y) for y in range(24, 188) for x in range(0, 320)
               if 150 <= px[x, y][0] <= 200 and 190 <= px[x, y][1] <= 225 and px[x, y][2] < 70]
        if len(pts) < 12:
            return None
        return sum(p[0] for p in pts) / len(pts), sum(p[1] for p in pts) / len(pts)

    for n in range(1, rounds + 1):
        im = shot()
        a = arrow(im)
        ctl('press action 3')
        ctl('wait 30')
        if a is not None:
            theta = math.atan2(JACK[1] - a[1], a[0] - JACK[0])  # counter-clockwise from right, screen y points down
            byte = int(round(theta / (2 * math.pi) * 256)) % 256
            ctl(f'touch {byte} 45')
            ctl('wait 70')
        if os.environ.get('FOLLOW_SPIN'):
            # "Spin the wheel in any direction": LOST reads the finger's position byte, so spinning is a touch
            # point that keeps moving around the ring (wheel scroll units do nothing here).
            for b in range(0, 256, 16):
                ctl(f'touch {b} 2')
                ctl('wait 2')
        if n % 5 == 0:
            shot(os.path.join(out, '%02d.png' % n).replace('\\', '/'))
            print(f'round {n}: arrow {a}', flush=True)


if __name__ == '__main__':
    main()
