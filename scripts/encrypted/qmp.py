"""qmp.py shot OUT.png | keys KEY... | type TEXT | cmd JSON
Talks to the preservation VM's QMP socket on 127.0.0.1:4444."""
import json, socket, sys, time, os

def connect():
    s = socket.create_connection(("127.0.0.1", 47444), timeout=30)
    f = s.makefile("rw")
    f.readline()
    send(f, {"execute": "qmp_capabilities"})
    return s, f

def send(f, obj):
    f.write(json.dumps(obj) + "\n")
    f.flush()
    while True:
        line = f.readline()
        if not line:
            return None
        msg = json.loads(line)
        if "return" in msg or "error" in msg:
            return msg

def hmp(f, cmd):
    return send(f, {"execute": "human-monitor-command", "arguments": {"command-line": cmd}})

def main():
    s, f = connect()
    op = sys.argv[1]
    if op == "shot":
        out = os.path.abspath(sys.argv[2])
        ppm = out + ".ppm"
        r = hmp(f, f"screendump {ppm}")
        from PIL import Image
        Image.open(ppm).save(out)
        os.remove(ppm)
        print(out)
    elif op == "keys":
        for k in sys.argv[2:]:
            print(hmp(f, f"sendkey {k}"))
            time.sleep(0.15)
    elif op == "type":
        m = {" ": "spc", ".": "dot", "-": "minus", "/": "slash", "\\": "backslash", ":": "shift-semicolon", "_": "shift-minus",
             "%": "shift-5", "@": "shift-2", "(": "shift-9", ")": "shift-0", "&": "shift-7",
             '"': "shift-apostrophe", ">": "shift-dot", "<": "shift-comma", "=": "equal",
             ",": "comma", ";": "semicolon", "'": "apostrophe", "*": "shift-8", "|": "shift-backslash"}
        for ch in sys.argv[2]:
            k = m.get(ch, ch)
            if ch.isupper():
                k = "shift-" + ch.lower()
            hmp(f, f"sendkey {k}")
            time.sleep(0.05)
    elif op in ("click", "dclick", "move", "rclick"):
        # coordinates in screenshot pixels; the screen size comes from a fresh screendump
        x, y = int(sys.argv[2]), int(sys.argv[3])
        ppm = os.path.abspath("_size.ppm")
        hmp(f, f"screendump {ppm}")
        from PIL import Image
        w, h = Image.open(ppm).size
        os.remove(ppm)
        ax, ay = int(x * 32767 / (w - 1)), int(y * 32767 / (h - 1))
        ev = [{"type": "abs", "data": {"axis": "x", "value": ax}},
              {"type": "abs", "data": {"axis": "y", "value": ay}}]
        send(f, {"execute": "input-send-event", "arguments": {"events": ev}})
        btn = "right" if op == "rclick" else "left"
        for _ in range({"click": 1, "rclick": 1, "dclick": 2, "move": 0}[op]):
            for down in (True, False):
                send(f, {"execute": "input-send-event",
                         "arguments": {"events": [{"type": "btn", "data": {"down": down, "button": btn}}]}})
                time.sleep(0.08)
        print("ok", w, h)
    elif op == "cmd":
        print(send(f, json.loads(sys.argv[2])))
    elif op == "hmp":
        print(hmp(f, sys.argv[2]))

main()
