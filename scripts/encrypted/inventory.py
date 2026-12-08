"""Inventory every FairPlay-encrypted iPod game executable available locally.

Sources: the iPod_Control dump (Games_RO trees) and the .ipg store packages (zips).
For each executable: bundle id, name, user (account id), key index, iviv, priv length, size.
Writes inventory.tsv beside this script and copies .ipg executables + .sinf to ipg_extract/.
"""
import os, sys, zipfile, struct, plistlib, csv

ROOTS = sys.argv[1:]  # inventory.py ROOT...: folders holding Games_RO trees and/or .ipg packages
HERE = os.path.dirname(os.path.abspath(__file__))


def atoms(buf, off=0, end=None):
    end = len(buf) if end is None else end
    while off + 8 <= end:
        size, name = struct.unpack_from(">I4s", buf, off)
        if size < 8:
            break
        yield name.decode("latin1"), off + 8, off + size
        off += size


def parse_sinf(buf):
    out = {}
    def walk(o, e, depth=0):
        for name, s, en in atoms(buf, o, e):
            if name in ("sinf", "schi"):
                walk(s, en, depth + 1)
            else:
                out[name.strip()] = buf[s:en]
    walk(0, len(buf))
    return out


rows = []

def add(source, bundle, gamename, exe_name, exe_bytes, sinf_bytes):
    s = parse_sinf(sinf_bytes)
    user = s.get("user", b"").hex()
    key = struct.unpack(">I", s["key"])[0] if "key" in s else -1
    rows.append({
        "source": source, "bundle": bundle, "game": gamename, "exe": exe_name,
        "size": len(exe_bytes), "user": user, "key": key,
        "iviv": s.get("iviv", b"").hex(), "priv_len": len(s.get("priv", b"")),
        "head": exe_bytes[:4].hex(),
    })

for root in ROOTS:
    for dirpath, dirs, files in os.walk(root):
        for f in files:
            p = os.path.join(dirpath, f)
            if f.endswith(".bin") and os.path.exists(p + ".sinf"):
                bundle_dir = os.path.dirname(os.path.dirname(p))
                name = ""
                mp = os.path.join(bundle_dir, "Manifest.plist")
                if os.path.exists(mp):
                    try:
                        name = plistlib.load(open(mp, "rb")).get("Name", "")
                    except Exception:
                        pass
                add(root, os.path.basename(bundle_dir), name, f, open(p, "rb").read(), open(p + ".sinf", "rb").read())
            elif f.endswith(".ipg"):
                try:
                    z = zipfile.ZipFile(p)
                except zipfile.BadZipFile:
                    continue
                names = z.namelist()
                name = f[:-4]
                bundle = ""
                for n in names:
                    if n.endswith("Manifest.plist"):
                        try:
                            m = plistlib.loads(z.read(n)); name = m.get("Name", name); bundle = m.get("GUID", "")
                        except Exception:
                            pass
                for n in names:
                    if n.endswith(".bin") and n + ".sinf" in names:
                        exe, sinf = z.read(n), z.read(n + ".sinf")
                        add(p, bundle, name, os.path.basename(n), exe, sinf)
                        outd = os.path.join(HERE, "ipg_extract", bundle or name)
                        os.makedirs(outd, exist_ok=True)
                        open(os.path.join(outd, os.path.basename(n)), "wb").write(exe)
                        open(os.path.join(outd, os.path.basename(n) + ".sinf"), "wb").write(sinf)

with open(os.path.join(HERE, "inventory.tsv"), "w", newline="", encoding="utf-8") as fh:
    w = csv.DictWriter(fh, fieldnames=list(rows[0].keys()), delimiter="\t")
    w.writeheader()
    w.writerows(rows)
users = {}
for r in rows:
    users.setdefault(r["user"], set()).add(r["game"])
print(len(rows), "encrypted executables;", len({r['game'] for r in rows}), "games;", len(users), "accounts")
for u, g in sorted(users.items()):
    print(u, len(g), sorted(g)[:6])
