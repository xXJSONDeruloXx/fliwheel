"""Build a 64 MB random test file with one OAEP-SHA1 encoded 16-byte message at a known offset."""
import hashlib, os, struct

def mgf1(seed, n, h=hashlib.sha1):
    out, c = b"", 0
    while len(out) < n:
        out += h(seed + struct.pack(">I", c)).digest()
        c += 1
    return out[:n]

k, hlen = 256, 20
msg = bytes.fromhex("00112233445566778899aabbccddeeff")
lhash = hashlib.sha1(b"").digest()
db = lhash + b"\0" * (k - len(msg) - 2 * hlen - 2) + b"\1" + msg
seed = os.urandom(hlen)
mdb = bytes(a ^ b for a, b in zip(db, mgf1(seed, k - hlen - 1)))
ms = bytes(a ^ b for a, b in zip(seed, mgf1(mdb, hlen)))
em = b"\0" + ms + mdb
data = bytearray(os.urandom(64 << 20))
off = 0x123457
data[off:off + k] = em
data[0x800003:0x800003 + k] = em[::-1]
open(r"D:\ipod\drmwork\oaepscan\test.bin", "wb").write(data)
print("embedded BE at", hex(off), "and LE at 0x800003")
