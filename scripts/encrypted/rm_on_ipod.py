"""Delete paths on the fake iPod's FAT32 (drive must be unplugged). rm_on_ipod.py IMAGE PATH..."""
import sys
from pyfatfs.PyFatFS import PyFatFS

fs = PyFatFS(sys.argv[1], offset=32768 * 512, read_only=False)
for p in sys.argv[2:]:
    if fs.exists(p):
        if fs.isdir(p):
            fs.removetree(p)
        else:
            fs.remove(p)
        print("removed", p)
print(fs.listdir("/iPod_Control/iTunes"))
fs.close()
