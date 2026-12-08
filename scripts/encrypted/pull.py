"""List the iPod drive's FAT32 and copy out keystore files.  pull.py IMAGE OUTDIR"""
import os, sys
from pyfatfs.PyFatFS import PyFatFS

img, out = sys.argv[1], sys.argv[2]
fs = PyFatFS(img, offset=32768 * 512, read_only=True)
for path in fs.walk.files("/"):
    info = fs.getinfo(path, namespaces=["details"])
    size = info.size
    low = path.lower()
    print(f"{size:>10} {path}")
    if "games_ro" in low and not low.endswith((".sinf", "manifest.plist", ".p7b")) and "/executables/" not in low:
        continue
    if size > 4 * 1024 * 1024:
        continue
    dst = os.path.join(out, path.strip("/").replace("/", os.sep))
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    with fs.open(path, "rb") as src, open(dst, "wb") as d:
        d.write(src.read())
fs.close()
