"""unpack_ipg.py DEST SRC...  Unpack every .ipg store package found under SRC into DEST/<GUID>/
(executables still encrypted). Newest version wins when two packages share a GUID.
Prints a table of what landed where."""
import os, zipfile, plistlib, sys

if len(sys.argv) < 3:
    sys.exit(__doc__)
DST, SRC = sys.argv[1], sys.argv[2:]
os.makedirs(DST, exist_ok=True)
seen = {}
for root in SRC:
    for dp, ds, fs in os.walk(root):
        for f in fs:
            if not f.lower().endswith(".ipg"):
                continue
            p = os.path.join(dp, f)
            try:
                z = zipfile.ZipFile(p)
            except zipfile.BadZipFile:
                print("bad zip", p)
                continue
            man = next((n for n in z.namelist() if n.endswith("Manifest.plist")), None)
            if not man:
                continue
            m = plistlib.loads(z.read(man))
            guid, name, ver = m.get("GUID", "?"), m.get("Name", f), m.get("Version", "0")
            prefix = man[: -len("Manifest.plist")]
            key = guid
            if key in seen and seen[key][1] >= ver:
                continue
            out = os.path.join(DST, guid)
            for n in z.namelist():
                if not n.startswith(prefix) or n.endswith("/"):
                    continue
                rel = n[len(prefix):]
                dst = os.path.join(out, rel.replace("/", os.sep))
                os.makedirs(os.path.dirname(dst), exist_ok=True)
                with open(dst, "wb") as fh:
                    fh.write(z.read(n))
            seen[key] = (name, ver, p)
for g, (n, v, p) in sorted(seen.items()):
    print(f"{g}\t{v}\t{n}\t{os.path.basename(p)}")
print(len(seen), "bundles")
