"""tour.py LIBRARY OUTDIR [--only ID,ID] [--jobs N] -- launch every bundle headed and take a generic first-contact tour.

For each `Name VERSION [ID]` directory in LIBRARY (the "iPod Games Decrypted" layout; "copy N" duplicates are skipped)
it starts `eapp <bundle> --control 127.0.0.1:PORT` with a window, waits for boot, then repeats: press Action, nudge the
wheel, wait, screenshot. It records whether the process survived, then writes OUTDIR/<ID>/NN.png, a tour.json result
and OUTDIR/<ID>/sheet.png (a contact sheet). Needs Pillow. `FLIWHEEL_EAPP` / `FLIWHEEL_CTL` name the binaries.
"""
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EAPP = os.environ.get('FLIWHEEL_EAPP', os.path.join(ROOT, 'target', 'release', 'eapp.exe'))
CTL = os.environ.get('FLIWHEEL_CTL', os.path.join(ROOT, 'target', 'release', 'fliwheel-ctl.exe'))

MODE = os.environ.get('TOUR_MODE', 'tour')
BOOT_FRAMES = 450
ROUNDS = 10


def bundles(lib):
    out = []
    for name in sorted(os.listdir(lib)):
        m = re.match(r'^(.*) \[([0-9A-Za-z]+)\]$', name)
        if m and os.path.isdir(os.path.join(lib, name)):
            out.append((m.group(2).upper(), m.group(1), os.path.join(lib, name)))
    return out


def ctl(port, cmd, timeout=120):
    try:
        r = subprocess.run([CTL, '--addr', f'127.0.0.1:{port}', cmd], capture_output=True, text=True, timeout=timeout)
        return r.returncode == 0, r.stdout + r.stderr
    except subprocess.TimeoutExpired:
        return False, 'timeout'


def tour(job):
    idx, (gid, title, path), out = job
    port = 7900 + idx
    d = os.path.join(out, gid)
    os.makedirs(d, exist_ok=True)
    log = open(os.path.join(d, 'eapp.log'), 'w')
    t0 = time.time()
    proc = subprocess.Popen([EAPP, path, '--control', f'127.0.0.1:{port}'], stdout=log, stderr=subprocess.STDOUT)
    res = {'id': gid, 'title': title, 'shots': 0, 'alive': True}
    for _ in range(40):
        ok, _o = ctl(port, 'frame', 5)
        if ok or proc.poll() is not None:
            break
        time.sleep(0.5)
    shots = []

    def shot(n):
        p = os.path.join(d, f'{n:02d}.png').replace('\\', '/')
        ok, o = ctl(port, f'shot {p}')
        if ok and os.path.exists(p):
            shots.append(p)
        return ok

    ok, _ = ctl(port, f'wait {BOOT_FRAMES}', 180)
    if ok:
        shot(0)
        for n in range(1, ROUNDS + 1):
            if MODE == 'play':
                # confirm the name (wheel back to the tick, Action), then walk menus / gameplay with Action
                first = 'wheel -3 8; wait 20; ' if n == 1 else ''
                ok, _ = ctl(port, f'{first}press action 3; wait 40; press action 3; wait 50', 120)
            else:
                wheel = 'wheel 2 6; wait 20; ' if n % 3 == 0 else ''
                ok, _ = ctl(port, f'{wheel}press action 3; wait 25; press down 2; wait 60', 120)
            if not ok:
                break
            if not shot(n):
                break
    res['alive'] = proc.poll() is None
    res['seconds'] = round(time.time() - t0)
    res['shots'] = len(shots)
    ctl(port, 'quit', 5)
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
    log.close()
    if shots:
        ims = [Image.open(s).convert('RGB') for s in shots]
        w, h = ims[0].size
        cols = 4
        rows = (len(ims) + cols - 1) // cols
        sheet = Image.new('RGB', (cols * w, rows * h))
        for i, im in enumerate(ims):
            sheet.paste(im, ((i % cols) * w, (i // cols) * h))
        sheet.save(os.path.join(d, 'sheet.png'))
    with open(os.path.join(d, 'tour.json'), 'w') as f:
        json.dump(res, f)
    print(json.dumps(res), flush=True)
    return res


def main():
    lib, out = sys.argv[1], sys.argv[2]
    only = None
    jobs = 3
    a = sys.argv[3:]
    while a:
        if a[0] == '--only':
            only = {x.upper() for x in a[1].split(',')}
        elif a[0] == '--jobs':
            jobs = int(a[1])
        a = a[2:]
    seen = set()
    todo = []
    for b in bundles(lib):
        if b[0] in seen or (only and b[0] not in only) or ' copy ' in b[2]:
            continue
        seen.add(b[0])
        todo.append(b)
    with ThreadPoolExecutor(jobs) as ex:
        list(ex.map(tour, [(i, b, out) for i, b in enumerate(todo)]))


if __name__ == '__main__':
    main()
