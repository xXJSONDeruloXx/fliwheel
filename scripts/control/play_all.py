"""play_all.py LIBRARY OUTDIR [--only ID,ID] [--jobs N] -- play every bundle into its game, headless.

For each `Name VERSION [ID]` directory in LIBRARY (the "iPod Games Decrypted" layout; "copy N"
duplicates are skipped) it starts `eapp <bundle> --headless --control 127.0.0.1:PORT` with a fresh,
private save area (FLIWHEEL_SAVE_ROOT under OUTDIR, so the library's own saves are neither read nor
written) and replays that title's route from routes.json beside this script, or the generic route
when the title has none. `snap` in a route takes a screenshot. It writes OUTDIR/<ID>/NN.png, a
sheet.png contact sheet, result.json (alive, fault, frames) and OUTDIR/summary.json.

Routes are lists of control-channel commands (see the README); `env` adds environment variables.
Needs Pillow. `FLIWHEEL_EAPP` names the binary.
"""
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
EAPP = os.environ.get('FLIWHEEL_EAPP', os.path.join(ROOT, 'target', 'release', 'eapp.exe' if os.name == 'nt' else 'eapp'))
ROUTES = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'routes.json')))
try:
    import tomllib
    DB = tomllib.load(open(os.path.join(ROOT, 'runtime', 'games.toml'), 'rb'))
except ImportError:
    DB = {}
DB = {k.upper(): v for k, v in DB.items()}
# What runtime/src/db.rs env_for sets for a title whose `gl` is "live".
LIVE_ENV = {'FLIWHEEL_EXPERIMENTAL_GL_HLE': '1', 'FLIWHEEL_GL_GATE_B': '1',
            'FLIWHEEL_GL_LIVE_CONTINUOUS': '1', 'FLIWHEEL_GL_PRESENT_VFLIP': '1'}
PLATFORM = None
EXTRA = 0
IDLE = 0
# The key tapped every 1500 idle frames: Left keeps a game awake without steering it; Action
# also launches a waiting ball or dismisses a dialog, so a game runs on to its loss.
TAP = 'left'
# Tap once per this many 300-frame idle steps (5 = every 1500 frames).
TAP_EVERY = 5


def models(gid):
    """The models games.toml lists for a title: 1 = 5G, 2 = nano."""
    st = DB.get(gid, {}).get('status', {})
    return [p for p, k in ((1, 'g5'), (2, 'nano')) if k in st]


def generic_route(route=None):
    """Boot, confirm a name, then Action through menus into play.

    A route's `confirm` replaces the generic name confirmation (a wheel turn back to the tick). Name
    screens differ: most follow the wheel only while it keeps turning (a touch wheel measures motion
    between consecutive samples), some step one letter per sharp flick, a few wrap around, and the
    ones with "Hold Center to validate" want a long press. `rounds` sets how many Action pairs follow.
    """
    route = route or {}
    if 'confirm' in route:
        confirm = ['press action 3', 'wait 40', 'press action 3', 'wait 40'] + route['confirm'] + ['wait 20', 'snap']
    else:
        confirm = ['wheel -3 8', 'wait 20']
    r = ['wait %d' % route.get('boot', 450), 'snap'] + confirm
    for _ in range(route.get('rounds', 9)):
        r += ['press action 3', 'wait 40', 'press action 3', 'wait 50', 'snap']
    r += route.get('play', ['wheel 3 20', 'wait 30', 'press action 3', 'wait 90', 'snap', 'press right 20', 'wait 60', 'snap'])
    return r


def bundles(lib):
    out = []
    for name in sorted(os.listdir(lib)):
        m = re.search(r'\[([0-9A-Fa-f]+)\]$', name)
        if m and 'copy' not in name and os.path.isdir(os.path.join(lib, name)):
            out.append((m.group(1).upper(), name, os.path.join(lib, name)))
    return out


def run(job):
    idx, (gid, name, path), out = job
    port = 7600 + idx
    d = os.path.join(out, gid)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    saves = os.path.join(out, '_saves', gid)
    shutil.rmtree(saves, ignore_errors=True)
    route = ROUTES.get(gid, {})
    # `p1` / `p2` hold what differs on the 5G or the nano version.
    if PLATFORM and ('p%d' % PLATFORM) in route:
        route = {**route, **route['p%d' % PLATFORM]}
    steps = list(route.get('steps') or generic_route(route))
    # --extra N: N more rounds of mixed play (turns both ways, Action, the side buttons),
    # about 230 frames each, a screenshot per round.
    for i in range(EXTRA):
        side = 'right' if i % 2 == 0 else 'left'
        steps += ['wheel 2 10', 'wait 20', 'press action 3', 'wait 60', 'press %s 3' % side, 'wait 40',
                  'wheel -2 10', 'wait 20', 'press action 3', 'wait 60', 'snap']
    # --idle N: then N frames with no input, a screenshot every 300: games with lives or a
    # timer run themselves to their game-over screen.
    # Games quit by themselves after 3 minutes (5400 frames) with no input, so a short Left
    # tap every 1500 frames keeps them running without steering the play.
    for i in range(IDLE // 300):
        steps += ['wait 300', 'snap'] + (['press %s %d' % (TAP, 1 if TAP == 'left' else 3)] if i % TAP_EVERY == TAP_EVERY - 1 else [])
    env = dict(os.environ, FLIWHEEL_SAVE_ROOT=os.path.join(out, '_saves'))
    # Info level for EAPP, so a game that quits by its own Exit says so in the log.
    env.setdefault('RUST_LOG', 'EAPP=info')
    if DB.get(gid, {}).get('gl') == 'live':
        env.update(LIVE_ENV)
    if PLATFORM:
        env['FLIWHEEL_PLATFORM'] = str(PLATFORM)
    env.update(route.get('env', {}))
    log = open(os.path.join(d, 'eapp.log'), 'w', errors='replace')
    proc = subprocess.Popen([EAPP, path, '--headless', '--control', '127.0.0.1:%d' % port],
                            stdout=log, stderr=subprocess.STDOUT, env=env)
    sock = None
    for _ in range(100):
        try:
            # A step that takes this long means the guest never finished a frame (a hang). Heavy
            # frames (Reversi's AI) can take over 90 s when many runs share the CPU.
            sock = socket.create_connection(('127.0.0.1', port), timeout=240)
            break
        except OSError:
            if proc.poll() is not None:
                break
            time.sleep(0.2)
    shots, frame, ok, hung = [], 0, sock is not None, False
    if sock:
        f = sock.makefile('rw', newline='\n')
        try:
            for cmd in steps:
                if cmd == 'snap':
                    p = os.path.join(d, '%02d.png' % len(shots)).replace('\\', '/')
                    cmd = 'shot ' + p
                    shots.append(p)
                f.write(cmd + '\n')
                f.flush()
                reply = f.readline()
                if not reply:
                    ok = False
                    break
                m = re.search(r'frame (\d+)', reply)
                if m:
                    frame = int(m.group(1))
            f.write('quit\n')
            f.flush()
        except OSError:
            ok = False
            hung = True
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
    log.close()
    text = open(os.path.join(d, 'eapp.log'), errors='replace').read()
    fault = re.search(r'fatal eapp error[^\n]{0,160}|panicked at[^\n]{0,160}', text)
    # The game left by its own Exit: not a hang, but the route stopped playing.
    quit_at = re.search(r'frame (\d+): the game quit', text)
    if quit_at and hung:
        hung = False
        ok = True
    shots = [s for s in shots if os.path.exists(s)]
    if shots:
        ims = [Image.open(s).convert('RGB') for s in shots]
        w, h = ims[0].size
        sheet = Image.new('RGB', (4 * w, ((len(ims) + 3) // 4) * h))
        for i, im in enumerate(ims):
            sheet.paste(im, ((i % 4) * w, (i // 4) * h))
        sheet.save(os.path.join(d, 'sheet.png'))
    res = {'id': gid, 'platform': PLATFORM, 'name': name, 'alive': ok and not fault and not hung, 'frames': frame, 'shots': len(shots),
           'fault': fault.group(0) if fault else ('hang: no frame for 240 s' if hung else None), 'route': 'title' if route.keys() - {'env'} else 'generic',
           'quit_at': int(quit_at.group(1)) if quit_at else None}
    json.dump(res, open(os.path.join(d, 'result.json'), 'w'), indent=1)
    print(json.dumps(res), flush=True)
    return res


def main():
    lib, out = sys.argv[1], sys.argv[2]
    only, jobs, a = None, 4, sys.argv[3:]
    while a:
        if a[0] == '--only':
            only = {x.upper() for x in a[1].split(',')}
        elif a[0] == '--jobs':
            jobs = int(a[1])
        elif a[0] == '--platform':
            global PLATFORM
            PLATFORM = int(a[1])
        elif a[0] == '--extra':
            global EXTRA
            EXTRA = int(a[1])
        elif a[0] == '--idle':
            global IDLE
            IDLE = int(a[1])
        elif a[0] == '--tap':
            global TAP
            TAP = a[1]
        elif a[0] == '--tap-every':
            global TAP_EVERY
            TAP_EVERY = max(1, int(a[1]))
        a = a[2:]
    todo = [b for b in bundles(lib) if (not only or b[0] in only) and (not PLATFORM or PLATFORM in models(b[0]))]
    os.makedirs(out, exist_ok=True)
    with ThreadPoolExecutor(jobs) as ex:
        res = list(ex.map(run, [(i, b, out) for i, b in enumerate(todo)]))
    old = {}
    sp = os.path.join(out, 'summary.json')
    if os.path.exists(sp):
        old = {r['id']: r for r in json.load(open(sp))}
    old.update({r['id']: r for r in res})
    json.dump(sorted(old.values(), key=lambda r: r['id']), open(sp, 'w'), indent=1)


if __name__ == '__main__':
    main()
