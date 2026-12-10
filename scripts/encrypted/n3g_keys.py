"""Extract fliwheel content keys for games synced to an iPod nano 3G that you own.

The nano 3G keeps its FairPlay account keys in iPod_Control/iTunes/IC-Info.sidb, encrypted
with a key the firmware derives in software from the device's FireWire GUID. The derivation
and the .sinf unwrap are control-flow flattened, so this tool does not reimplement them: it
runs the device's own RetailOS 1.1.3 routines under Unicorn and records the AES key and IV
the firmware hands to the SoC's AES engine when it decrypts an executable.

Inputs, all from your own device:
  --osos   decrypted RetailOS 1.1.3 payload (the IMG1 body of "osos", 10790256 bytes)
  --guid   the 8-byte FireWire GUID as 16 hex digits, or --nor a NOR dump (SysCfg "FwId")
  --itunes a copy of iPod_Control/iTunes (only IC-Info.sidb is needed)
  bundles  game directories (Manifest.plist + Executables/*.bin + *.bin.sinf)

Output: `content <executable> <key> <iv>` lines appended to --out (keep that file out of any
repository), and with --decrypt-to the decrypted executables. Nothing secret is printed.

usage: n3g_keys.py --osos OSOS (--guid HEX | --nor NOR) --itunes DIR --out keys.txt BUNDLE...
needs: pip install unicorn pycryptodome
"""
import argparse, hashlib, os, plistlib, random, struct, sys

from Crypto.Cipher import AES
from unicorn import Uc, UcError, UC_ARCH_ARM, UC_MODE_ARM, UC_HOOK_BLOCK, UC_HOOK_MEM_READ
from unicorn.arm_const import (UC_ARM_REG_R0, UC_ARM_REG_SP, UC_ARM_REG_LR, UC_ARM_REG_PC,
                               UC_ARM_REG_CPSR)

OSOS_SHA256 = "ff5980009c6720742f5b85f3e80a5c853bd0e3caa433d015e6836c209e08081a"
LOW_SIZE = 0xF8DC                    # head of the payload, runs at 0x22000000
MAIN, LOW = 0x08000000, 0x22000000
STACK, HEAP, HEAP_SIZE, RET = 0x30000000, 0x40000000, 0x10000000, 0x50000000
EAPP_MAGIC = bytes.fromhex("6561707000100010")

# RetailOS 1.1.3 (nano 3G) entry points
FP_CONTEXT_CREATE = 0x080541C4       # (0, {u32 len; u8 guid[8]}, "iPod_Control/iTunes/", &ctx)
FP_EAPP_OPEN = 0x082B7508            # (ctx, exe, len, manifest digest, sinf, sinf len, &handle)
FP_DECRYPT = 0x08050BBC              # (handle, in, out, len)
FILE_EXISTS = 0x080DACDC             # (path object, volume)
FILE_READ_ALL = 0x0805516C           # (file object, &buf, &len)
AES_ENGINE = 0x08017EFC              # (encrypt, key type, key, out, in, len, iv)
SHA1_ENGINE = 0x08044F40             # (ctx, data, len)
RANDOM32 = 0x080342C4
MALLOCS = (0x0800D454, 0x082A3D04, 0x080D101C)
FREES = (0x0800D470, 0x080CCEB8)
REALLOCS = (0x0800D494, 0x080D3588)
MUTEX_OPS = (0x08056E68, 0x080646B4, 0x08064790)


def _rol(x, n):
    return ((x << n) | (x >> (32 - n))) & 0xFFFFFFFF


def sha1_compress(h, block):
    w = list(struct.unpack(">16I", block))
    for i in range(16, 80):
        w.append(_rol(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1))
    a, b, c, d, e = h
    for i in range(80):
        if i < 20:
            f, k = (b & c) | (~b & d), 0x5A827999
        elif i < 40:
            f, k = b ^ c ^ d, 0x6ED9EBA1
        elif i < 60:
            f, k = (b & c) | (b & d) | (c & d), 0x8F1BBCDC
        else:
            f, k = b ^ c ^ d, 0xCA62C1D6
        a, b, c, d, e = (_rol(a, 5) + (f & 0xFFFFFFFF) + e + k + w[i]) & 0xFFFFFFFF, a, _rol(b, 30), c, d
    return [(x + y) & 0xFFFFFFFF for x, y in zip(h, (a, b, c, d, e))]


class Firmware:
    def __init__(self, osos, root):
        self.root = root
        uc = self.uc = Uc(UC_ARCH_ARM, UC_MODE_ARM)
        uc.mem_map(MAIN, 0x02000000)
        uc.mem_write(MAIN, osos[LOW_SIZE:])
        uc.mem_map(LOW, 0x00100000)
        uc.mem_write(LOW, osos[:LOW_SIZE])
        uc.mem_map(STACK - 0x100000, 0x100000)
        uc.mem_map(HEAP, HEAP_SIZE)
        uc.mem_map(RET, 0x1000)
        uc.mem_map(0x38000000, 0x08000000)   # peripherals: clock gates and timers read as zero
        self.brk = HEAP + 0x100
        self.sizes = {}
        self.rng = random.Random(1)
        self.aes_calls = []
        self.hooks = {RANDOM32: lambda: self.rng.getrandbits(32), FILE_EXISTS: self._exists,
                      FILE_READ_ALL: self._read_all, AES_ENGINE: self._aes, SHA1_ENGINE: self._sha1}
        for a in MALLOCS:
            self.hooks[a] = lambda: self.malloc(self.r(0))
        for a in FREES + MUTEX_OPS:
            self.hooks[a] = lambda: 0
        for a in REALLOCS:
            self.hooks[a] = self._realloc
        uc.hook_add(UC_HOOK_BLOCK, self._block)

    # guest access
    def r(self, n):
        return self.uc.reg_read(UC_ARM_REG_R0 + n)

    def sarg(self, n):
        return self.u32(self.uc.reg_read(UC_ARM_REG_SP) + 4 * n)

    def u32(self, a):
        return struct.unpack("<I", self.uc.mem_read(a, 4))[0]

    def w32(self, a, v):
        self.uc.mem_write(a, struct.pack("<I", v & 0xFFFFFFFF))

    def rd(self, a, n):
        return bytes(self.uc.mem_read(a, n))

    def wr(self, a, b):
        self.uc.mem_write(a, bytes(b))

    def cstr(self, a):
        b = self.rd(a, 512)
        return b[:b.index(0)].decode()

    def malloc(self, n):
        n = (n + 15) & ~7
        a = self.brk
        self.brk += n + 16
        if self.brk > HEAP + HEAP_SIZE:
            raise RuntimeError("guest heap exhausted")
        self.sizes[a] = n
        return a

    def put(self, b):
        a = self.malloc(len(b) + 1)
        self.wr(a, b + b"\0")
        return a

    # replaced firmware services
    def _realloc(self):
        p, n = self.r(0), self.r(1)
        if n == 0:
            return 0
        a = self.malloc(n)
        if p:
            self.wr(a, self.rd(p, min(n, self.sizes.get(p, 0))))
        return a

    def _host(self, path_obj):
        # the firmware asks for "iPod_Control/iTunes/<file>": serve that name from the --itunes copy
        return os.path.join(self.root, os.path.basename(self.cstr(self.u32(path_obj + 4))))

    def _exists(self):
        return 1 if os.path.exists(self._host(self.r(0))) else 0

    def _read_all(self):
        obj, pbuf, plen = self.r(0), self.r(1), self.r(2)
        p = self._host(obj + 4)
        if not os.path.exists(p):
            return 0xFFFFFFD5                 # fnfErr
        d = open(p, "rb").read()
        a = self.malloc(len(d))
        self.wr(a, d)
        self.wr(obj, b"\x01")
        self.w32(pbuf, a)
        self.w32(plen, len(d))
        return 0

    def _aes(self):
        """The S5L8702 AES engine, CBC. Key type 0 is a caller-supplied key; 1 and 2 are fused."""
        enc, ktype, kp, dst = self.r(0), self.r(1), self.r(2), self.r(3)
        src, n, ivp = self.sarg(0), self.sarg(1), self.sarg(2)
        if n == 0:
            return 0x28
        if n & 15 or ktype > 2:
            return 9
        if ktype != 0:
            raise RuntimeError("firmware asked for a fused hardware key (type %d)" % ktype)
        key = self.rd(kp, 16)
        iv = self.rd(ivp, 16) if ivp else bytes(16)
        c = AES.new(key, AES.MODE_CBC, iv)
        data = self.rd(src, n)
        self.wr(dst, c.encrypt(data) if enc else c.decrypt(data))
        self.aes_calls.append((enc, key, iv))
        return 0

    def _sha1(self):
        """The hardware SHA-1 driver: ctx+0x40 byte count, +0x50 flags (1 reset, 2 finalize),
        +0x54 state as big-endian words."""
        ctx, data, n = self.r(0), self.r(1), self.r(2)
        flags = self.u32(ctx + 0x50)
        if flags & 1:
            h, count = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0], 0
        else:
            h = list(struct.unpack(">5I", self.rd(ctx + 0x54, 20)))
            count = self.u32(ctx + 0x40) | (self.u32(ctx + 0x44) << 32)
        buf = self.rd(data, n) if n else b""
        count += n
        if flags & 2:
            buf += b"\x80" + bytes((55 - count) % 64) + struct.pack(">Q", count * 8)
        elif n % 64:
            raise RuntimeError("SHA-1 engine given a partial block without finalize")
        for i in range(0, len(buf), 64):
            h = sha1_compress(h, buf[i:i + 64])
        self.w32(ctx + 0x40, count & 0xFFFFFFFF)
        self.w32(ctx + 0x44, count >> 32)
        self.wr(ctx + 0x54, struct.pack(">5I", *h))
        return 0

    def _block(self, uc, addr, size, ud):
        h = self.hooks.get(addr)
        if h is None:
            return
        res = h()
        if res is not None:
            uc.reg_write(UC_ARM_REG_R0, res & 0xFFFFFFFF)
        uc.reg_write(UC_ARM_REG_PC, uc.reg_read(UC_ARM_REG_LR))
        self.redirect = True

    def compared_digest(self, digest_ptr, open_call):
        """Run an eApp open and return the 20 bytes the firmware compared the given digest with:
        the first byte it loads after touching ours is the head of its own."""
        state = {"armed": False, "found": None}

        def on_read(uc, access, addr, size, value, ud):
            if digest_ptr <= addr < digest_ptr + 20:
                state["armed"] = True
            elif state["armed"] and state["found"] is None and size == 1:
                state["found"] = bytes(uc.mem_read(addr, 20))

        hook = self.uc.hook_add(UC_HOOK_MEM_READ, on_read)
        # code translated before the hook existed carries no read callbacks
        self.uc.ctl_flush_tb()
        try:
            open_call()
        finally:
            self.uc.hook_del(hook)
        return state["found"]

    def call(self, addr, *args):
        uc = self.uc
        sp = (STACK - 0x1000 - 4 * len(args[4:])) & ~7
        for i, a in enumerate(args[4:]):
            self.w32(sp + 4 * i, a)
        for i, a in enumerate(args[:4]):
            uc.reg_write(UC_ARM_REG_R0 + i, a & 0xFFFFFFFF)
        uc.reg_write(UC_ARM_REG_SP, sp)
        uc.reg_write(UC_ARM_REG_LR, RET)
        uc.reg_write(UC_ARM_REG_CPSR, 0x13)
        pc = addr
        while pc != RET:
            self.redirect = False
            try:
                uc.emu_start(pc, RET)
            except UcError as e:
                if not self.redirect:
                    raise RuntimeError("firmware fault at %08x: %s" % (uc.reg_read(UC_ARM_REG_PC), e))
            pc = uc.reg_read(UC_ARM_REG_PC)
        return uc.reg_read(UC_ARM_REG_R0)


def signed(v):
    return v - (1 << 32) if v >> 31 else v


def guid_from_nor(nor):
    """SysCfg entry "FwId" (stored as 'dIwF'): 4 bytes, then the GUID little-endian."""
    i = nor.find(b"dIwF")
    if i < 0:
        raise SystemExit("no FwId entry in the NOR dump")
    return nor[i + 8:i + 16][::-1]


def manifest_executables(bundle):
    with open(os.path.join(bundle, "Manifest.plist"), "rb") as f:
        m = plistlib.load(f)
    for ent in m.get("Files", []):
        # platform 4 builds (nano 4G) carry Digest2 instead of Digest
        digest = ent.get("Digest") or ent.get("Digest2")
        if ent.get("DRM") and digest:
            yield ent["Path"], bytes.fromhex(digest)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--osos", required=True)
    ap.add_argument("--guid")
    ap.add_argument("--nor")
    ap.add_argument("--itunes", required=True, help="copy of iPod_Control/iTunes holding IC-Info.sidb")
    ap.add_argument("--out", required=True, help="keys.txt to append to")
    ap.add_argument("--decrypt-to", help="also write decrypted executables here")
    ap.add_argument("bundles", nargs="+")
    a = ap.parse_args()

    osos = open(a.osos, "rb").read()
    if hashlib.sha256(osos).hexdigest() != OSOS_SHA256:
        raise SystemExit("--osos is not the decrypted nano 3G RetailOS 1.1.3 payload this tool knows "
                         "(sha256 %s)" % hashlib.sha256(osos).hexdigest())
    if a.guid:
        guid = bytes.fromhex(a.guid)
    elif a.nor:
        guid = guid_from_nor(open(a.nor, "rb").read())
    else:
        raise SystemExit("give --guid or --nor")
    if len(guid) != 8:
        raise SystemExit("the GUID is 8 bytes")
    if not os.path.exists(os.path.join(a.itunes, "IC-Info.sidb")):
        raise SystemExit("no IC-Info.sidb in " + a.itunes)

    fw = Firmware(osos, os.path.abspath(a.itunes))
    g = fw.malloc(16)
    fw.wr(g, struct.pack("<I", 8) + guid)
    out = fw.malloc(8)
    fw.w32(out, 0)
    try:
        r = fw.call(FP_CONTEXT_CREATE, 0, g, fw.put(b"iPod_Control/iTunes/"), out)
    except RuntimeError:
        # with a keystore it cannot read, the firmware goes on to discard it through the file system
        raise SystemExit("IC-Info.sidb did not decrypt: wrong GUID for this keystore?")
    ctx = fw.u32(out)
    if r != 0 or ctx == 0:
        raise SystemExit("the firmware could not open the keystore (error %d)" % signed(r))
    heap = fw.rd(HEAP, fw.brk - HEAP)
    if b"grup" not in heap:
        raise SystemExit("IC-Info.sidb did not decrypt: wrong GUID for this keystore?")
    print("keystore opened: %d account(s), %d key(s)" % (heap.count(b"user") , heap.count(b"valu")))

    lines, failed = [], 0
    for bundle in a.bundles:
        for rel, digest in manifest_executables(bundle):
            exe_path = os.path.join(bundle, rel)
            name = os.path.basename(rel)
            try:
                exe = open(exe_path, "rb").read()
                sinf = open(exe_path + ".sinf", "rb").read()
            except OSError as e:
                print("%s: %s" % (name, e))
                failed += 1
                continue
            if exe[:4] == b"eapp":
                print("%s: already plaintext" % name)
                continue
            ep = fw.malloc(len(exe))
            fw.wr(ep, exe)
            h = fw.malloc(8)
            fw.w32(h, 0)
            def eapp_open(dp):
                # the firmware works on the .sinf in place, so every call gets a fresh copy
                return fw.call(FP_EAPP_OPEN, ctx, ep, len(exe), dp, fw.put(sinf), len(sinf), h)

            dp = fw.put(digest)
            r = eapp_open(dp)
            if signed(r) == -42022:
                # A nano 4G build: its manifest carries Digest2, which this firmware does not
                # compute. Hand the firmware the digest it expects so the key path still runs.
                own = fw.compared_digest(dp, lambda: eapp_open(dp))
                if own:
                    r = eapp_open(fw.put(own))
            if r != 0 or fw.u32(h) == 0:
                print("%s: the firmware refused it (error %d): no key for this account on this iPod?"
                      % (name, signed(r)))
                failed += 1
                continue
            ob = fw.malloc(32)
            fw.aes_calls.clear()
            fw.call(FP_DECRYPT, fw.u32(h), ep, ob, 16)
            dec = [(k, iv) for enc, k, iv in fw.aes_calls if not enc]
            if not dec or AES.new(dec[-1][0], AES.MODE_CBC, dec[-1][1]).decrypt(exe[:16])[:8] != EAPP_MAGIC:
                print("%s: no key recovered" % name)
                failed += 1
                continue
            key, iv = dec[-1]
            lines.append("content %s %s %s" % (name, key.hex(), iv.hex()))
            print("%s: key recovered" % name)
            if a.decrypt_to:
                n = len(exe) & ~15
                os.makedirs(a.decrypt_to, exist_ok=True)
                with open(os.path.join(a.decrypt_to, name), "wb") as f:
                    f.write(AES.new(key, AES.MODE_CBC, iv).decrypt(exe[:n]) + exe[n:])
    if lines:
        os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
        have = open(a.out).read().splitlines() if os.path.exists(a.out) else []
        new = [l for l in lines if l not in have]
        with open(a.out, "a") as f:
            for l in new:
                f.write(l + "\n")
        print("%d line(s) added to %s" % (len(new), a.out))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
