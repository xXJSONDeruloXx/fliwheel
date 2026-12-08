"""Create the iPod_Control tree RetailOS writes on first boot, inside the drive's FAT32.
populate.py IMAGE GUID SERIAL"""
import sys
from pyfatfs.PyFatFS import PyFatFS

img, guid, serial = sys.argv[1], sys.argv[2], sys.argv[3]
fs = PyFatFS(img, offset=32768 * 512, read_only=False)
print("root before:", fs.listdir("/"))
for d in ["/iPod_Control", "/iPod_Control/Device", "/iPod_Control/iTunes",
          "/iPod_Control/Music", "/Calendars", "/Contacts", "/Notes"]:
    if not fs.exists(d):
        fs.makedir(d)
for i in range(50):
    p = f"/iPod_Control/Music/F{i:02d}"
    if not fs.exists(p):
        fs.makedir(p)
sysinfo = (
    "BoardHwName: iPod M25\n"
    "pszSerialNumber: " + serial + "\n"
    "ModelNumStr: MA146\n"
    "FirewireGuid: 0x" + guid + "\n"
    "HddFirmwareRev: 1.00\n"
    "RegionCode: LL(0x0001)\n"
    "PolicyFlags: 0x00000000\n"
    "buildID: 0x01308000 (1.3)\n"
    "visibleBuildID: 0x01308000 (1.3)\n"
    "boardHwRev: 0x00000000 (0 0.0)\n"
    "boardHwSwInterfaceRev: 0x000b0005 (11 0.5)\n"
    "bootLoaderImageRev: 0x00000000 (0.0 0)\n"
    "diskModeImageRev: 0x00000000 (0.0 0)\n"
    "diagImageRev: 0x00000000 (0.0 0)\n"
    "osImageRev: 0x00000000 (0.0 0)\n"
    "iPodFamily: 0x00000006\n"
    "updaterFamily: 0x00000014\n"
)
with fs.open("/iPod_Control/Device/SysInfo", "w") as f:
    f.write(sysinfo)
print("root after:", fs.listdir("/"))
print("iPod_Control:", fs.listdir("/iPod_Control"))
fs.close()
