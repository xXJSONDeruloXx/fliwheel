"""Decrypt FairPlay iPod game executables from an iPod-side keybag (iEKInfo).

Chain (siggifly ipod-toolchain research/drm, ipg-decrypt.c):
  user_key    = iEKInfo[user][key index]                       (optionally KEK-unwrapped first:
                AES-CBC-dec(KEK, iv = bswap32(index) x 4, valu))
  priv'       = AES-CBC-dec(user_key, iv = sinf iviv or zero, priv[0:440])
  content_key = a 16-byte slot of priv' that decrypts the payload to "eapp"
  plaintext   = AES-CBC-dec(content_key, iviv, payload), whole blocks only

usage: ipgdec.py IEKINFO SINF BIN [OUT] [--kek HEX]
"""
import struct, sys
from Crypto.Cipher import AES


def be32(b, o):
    return struct.unpack_from(">I", b, o)[0]


def parse_sinf(d):
    s = {}
    o = 0
    while o + 8 <= len(d):
        sz = be32(d, o)
        ty = d[o + 4:o + 8]
        if sz < 8 or o + sz > len(d):
            break
        body = d[o + 8:o + sz]
        if ty == b"user":
            s["user"] = be32(body, 0)
        elif ty == b"key ":
            s["key"] = be32(body, 0)
        elif ty == b"iviv":
            s["iviv"] = body[:16]
        elif ty == b"priv":
            s["priv"] = body[:440]
        o += 8 if ty in (b"sinf", b"schi") else sz
    return s


def find_user_key(d, user, idx):
    n = len(d)
    o = d.find(b"user", 4)
    while o != -1:
        usz = be32(d, o - 4)
        if 8 <= usz and o - 4 + usz <= n and be32(d, o + 4) == user:
            end = o - 4 + usz
            k = d.find(b"key ", o, end)
            while k != -1:
                ksz = be32(d, k - 4)
                if 8 <= ksz and k - 4 + ksz <= end and be32(d, k + 4) == idx:
                    kend = k - 4 + ksz
                    v = d.find(b"valu", k, kend)
                    while v != -1:
                        if be32(d, v - 4) >= 8 + 12 + 16:
                            return d[v + 4 + 12:v + 4 + 12 + 16]
                        v = d.find(b"valu", v + 1, kend)
                k = d.find(b"key ", k + 1, end)
        o = d.find(b"user", o + 1)
    return None


def cbc_dec(key, iv, data):
    n = len(data) & ~15
    return AES.new(key, AES.MODE_CBC, iv).decrypt(data[:n]) + data[n:]


def decrypt(iekinfo, sinf, payload, kek=None):
    s = parse_sinf(sinf)
    ukey = find_user_key(iekinfo, s["user"], s["key"])
    if ukey is None:
        return None, f"no key {s['key']} for user {s['user']:#010x}"
    if kek is not None:
        iv = struct.pack(">I", s["key"])[::-1] * 4
        ukey = AES.new(kek, AES.MODE_CBC, iv).decrypt(ukey)
    for iv in (s["iviv"], bytes(16)):
        pv = AES.new(ukey, AES.MODE_CBC, iv).decrypt(s["priv"][:432]) + s["priv"][432:440]
        for slot in range(0, 440 - 15, 4):
            ck = pv[slot:slot + 16]
            if AES.new(ck, AES.MODE_CBC, s["iviv"]).decrypt(payload[:16])[:4] == b"eapp":
                return cbc_dec(ck, s["iviv"], payload), f"user {s['user']:#010x} key {s['key']} slot {slot}"
    return None, f"user {s['user']:#010x} key {s['key']}: no slot decrypts to eapp"


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    kek = None
    if "--kek" in sys.argv:
        kek = bytes.fromhex(sys.argv[sys.argv.index("--kek") + 1])
        args = [a for a in args if a != sys.argv[sys.argv.index("--kek") + 1]]
    ik, sf, bn = (open(p, "rb").read() for p in args[:3])
    out, why = decrypt(ik, sf, bn, kek)
    print(why)
    if out is not None:
        print("PLAINTEXT", out[:4], len(out))
        if len(args) > 3:
            open(args[3], "wb").write(out)
