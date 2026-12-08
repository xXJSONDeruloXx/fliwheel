"""Copy files into a folder on the fake iPod's FAT32 (drive must be unplugged).
put_on_ipod.py IMAGE DESTFOLDER FILE..."""
import os, sys
from pyfatfs.PyFatFS import PyFatFS

img, dest, files = sys.argv[1], sys.argv[2], sys.argv[3:]
fs = PyFatFS(img, offset=32768 * 512, read_only=False)
if not fs.exists(dest):
    fs.makedir(dest)
for f in files:
    with open(f, "rb") as s, fs.open(dest + "/" + os.path.basename(f), "wb") as d:
        d.write(s.read())
print(dest, fs.listdir(dest))
fs.close()
