"""A fake iPod (5G) served to QEMU over the usbredir protocol.

QEMU:  -chardev socket,id=ipod,host=127.0.0.1,port=47555 -device usb-redir,chardev=ipod
or hot-plug through QMP (see attach()).

USB identity: Apple 05AC:1209, serial = FireWire GUID. One mass-storage interface
(class 8 / SCSI transparent / Bulk-Only) backed by a raw disk image. SCSI INQUIRY
answers Apple / iPod and the vendor VPD pages 0xC0.. carry SysInfoExtended XML, which
is how iTunes reads an iPod's identity.

usage: fakeipod.py IMAGE [--port 47555] [--guid HEX] [--serial S]
"""
import argparse
import socket
import struct
import sys
import threading
import time

# usbredir packet types
HELLO, DEVICE_CONNECT, DEVICE_DISCONNECT, RESET = 0, 1, 2, 3
INTERFACE_INFO, EP_INFO = 4, 5
SET_CONFIGURATION, GET_CONFIGURATION, CONFIGURATION_STATUS = 6, 7, 8
SET_ALT_SETTING, GET_ALT_SETTING, ALT_SETTING_STATUS = 9, 10, 11
START_INTERRUPT_RECEIVING, STOP_INTERRUPT_RECEIVING, INTERRUPT_RECEIVING_STATUS = 15, 16, 17
CANCEL_DATA_PACKET = 21
FILTER_FILTER = 23
DEVICE_DISCONNECT_ACK = 24
START_BULK_RECEIVING, STOP_BULK_RECEIVING, BULK_RECEIVING_STATUS = 25, 26, 27
CONTROL_PACKET, BULK_PACKET, ISO_PACKET, INTERRUPT_PACKET, BUFFERED_BULK_PACKET = 100, 101, 102, 103, 104

# capabilities (bit numbers)
CAP_BULK_STREAMS, CAP_CONNECT_DEVICE_VERSION, CAP_FILTER, CAP_DEVICE_DISCONNECT_ACK = 0, 1, 2, 3
CAP_EP_INFO_MAX_PACKET_SIZE, CAP_64BITS_IDS, CAP_32BITS_BULK_LENGTH, CAP_BULK_RECEIVING = 4, 5, 6, 7

STATUS_SUCCESS, STATUS_CANCELLED, STATUS_INVAL, STATUS_IOERROR, STATUS_STALL = 0, 1, 2, 3, 4

TYPE_CONTROL, TYPE_ISO, TYPE_BULK, TYPE_INTERRUPT, TYPE_INVALID = 0, 1, 2, 3, 255

LOG = True
import os as _os
# FAKEIPOD_DUMP_DIR=<dir>: when iTunes writes iEKInfo, snapshot guest RAM there (via QMP) before
# acknowledging the write, while iTunes' minting thread is still blocked in WriteFile.
DUMP_DIR = _os.environ.get("FAKEIPOD_DUMP_DIR", "")
DUMP_ON_KEYBAG = bool(DUMP_DIR)
DUMP_COUNT = [0]


def dump_guest_ram():
    """Synchronous QMP dump-guest-memory (pauses the guest while it runs)."""
    import json
    DUMP_COUNT[0] += 1
    path = f"{DUMP_DIR.rstrip('/')}/ram-at-keybag-write-{time.strftime('%H%M%S')}.elf"
    log(f"  >>> keybag write seen: dumping guest RAM to {path}")
    s = socket.create_connection(("127.0.0.1", 47444), timeout=600)
    f = s.makefile("rw")
    f.readline()

    def cmd(o):
        f.write(json.dumps(o) + "\n")
        f.flush()
        while True:
            m = json.loads(f.readline())
            if "return" in m or "error" in m:
                return m

    cmd({"execute": "qmp_capabilities"})
    r = cmd({"execute": "dump-guest-memory", "arguments": {"paging": False, "protocol": "file:" + path}})
    log(f"  >>> dump result {r}")
    s.close()


def log(*a):
    if LOG:
        print(time.strftime("%H:%M:%S"), *a, flush=True)


def usb_string(s):
    b = s.encode("utf-16-le")
    return bytes([2 + len(b), 3]) + b


class Disk:
    def __init__(self, path):
        self.f = open(path, "r+b")
        self.f.seek(0, 2)
        self.size = self.f.tell()
        self.blocks = self.size // 512
        self.lock = threading.Lock()

    def read(self, lba, n):
        with self.lock:
            self.f.seek(lba * 512)
            return self.f.read(n * 512)

    def write(self, lba, data):
        with self.lock:
            self.f.seek(lba * 512)
            self.f.write(data)
            self.f.flush()


def sysinfo_extended(guid, serial):
    """A real 5G's SysInfoExtended (dstaley/ipod-sysinfo) re-pointed at our identity, plus the
    two keys CCheckpointData::ParseCheckpoint requires that the device document lacks."""
    import os
    ref = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ref-5g-sysinfoextended.plist")
    if os.path.exists(ref):
        doc = open(ref, "rb").read().decode("utf-8")
        doc = doc.replace("000A270014BF5706", guid).replace("JQ551Y5HTXM", serial)
        inject = (f"    <key>GUID</key>\n    <string>{guid}</string>\n"
                  "    <key>BuildVersion</key>\n    <string>1.3</string>\n")
        doc = doc.replace("<dict>", "<dict>\n" + inject, 1)
        return doc.encode("utf-8")
    return sysinfo_extended_stub(guid, serial)


def sysinfo_extended_stub(guid, serial):
    # The keys libgpod and iTunes read. FamilyID 6 / UpdaterFamilyID 20 is the 5G video.
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple Computer//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
\t<key>GUID</key>
\t<string>{guid}</string>
\t<key>BuildID</key>
\t<string>0x06308000</string>
\t<key>BuildVersion</key>
\t<string>1.3</string>
\t<key>VisibleBuildID</key>
\t<string>0x06308000</string>
\t<key>FireWireGUID</key>
\t<string>{guid}</string>
\t<key>SerialNumber</key>
\t<string>{serial}</string>
\t<key>FamilyID</key>
\t<integer>6</integer>
\t<key>UpdaterFamilyID</key>
\t<integer>20</integer>
\t<key>BoardHwName</key>
\t<string>iPod M25</string>
\t<key>ModelNumStr</key>
\t<string>MA146</string>
\t<key>GamesPlatformID</key>
\t<integer>1</integer>
\t<key>GamesPlatformVersion</key>
\t<integer>1</integer>
\t<key>RAM</key>
\t<integer>32</integer>
\t<key>PolledChargeStatus</key>
\t<true/>
\t<key>SupportsSparseArtwork</key>
\t<false/>
\t<key>OEMID</key>
\t<integer>0</integer>
\t<key>OEMU</key>
\t<integer>0</integer>
\t<key>FireWireVersion</key>
\t<integer>0</integer>
\t<key>SQLMusicLibraryPostProcessCommands</key>
\t<array/>
</dict>
</plist>
""".encode()


class FakeIpod:
    def __init__(self, disk, guid, serial):
        self.disk = disk
        self.guid = guid.upper()
        self.serial = serial
        self.sysx = sysinfo_extended(self.guid, serial)
        self.configuration = 0
        self.pending_in = b""     # data phase waiting for the host's IN request
        self.pending_csw = None   # status phase
        self.write_ctx = None     # (lba, remaining_bytes, tag, buffer) for WRITE(10)
        self.sense = (0, 0, 0)
        self.ids64 = False
        self.len32 = False

    # ---------------- descriptors ----------------
    def device_descriptor(self):
        return struct.pack("<BBHBBBBHHHBBBB", 18, 1, 0x0200, 0, 0, 0, 64,
                           0x05AC, 0x1209, 0x0002, 1, 2, 3, 1)

    def config_descriptor(self):
        iface = struct.pack("<BBBBBBBBB", 9, 4, 0, 0, 2, 8, 6, 0x50, 0)
        ep_in = struct.pack("<BBBBHB", 7, 5, 0x81, 2, 512, 0)
        ep_out = struct.pack("<BBBBHB", 7, 5, 0x02, 2, 512, 0)
        body = iface + ep_in + ep_out
        head = struct.pack("<BBHBBBBB", 9, 2, 9 + len(body), 1, 1, 0, 0xC0, 50)
        return head + body

    def string_descriptor(self, idx):
        if idx == 0:
            return bytes([4, 3, 0x09, 0x04])
        return usb_string({1: "Apple Inc.", 2: "iPod", 3: self.guid}.get(idx, ""))

    def qualifier(self):
        return struct.pack("<BBHBBBBBB", 10, 6, 0x0200, 0, 0, 0, 64, 1, 0)

    # ---------------- control ----------------
    def control(self, requesttype, request, value, index, length, data):
        rtype = requesttype & 0x60
        if rtype == 0x00:  # standard
            if request == 6:  # GET_DESCRIPTOR
                dt, di = value >> 8, value & 0xff
                if dt == 1:
                    out = self.device_descriptor()
                elif dt == 2:
                    out = self.config_descriptor()
                elif dt == 3:
                    out = self.string_descriptor(di)
                elif dt == 6:
                    out = self.qualifier()
                else:
                    return STATUS_STALL, b""
                return STATUS_SUCCESS, out[:length]
            if request == 0:  # GET_STATUS
                return STATUS_SUCCESS, b"\x00\x00"[:length]
            if request in (1, 3, 5, 9, 11):  # clear/set feature, set address/config/interface
                return STATUS_SUCCESS, b""
            if request == 8:
                return STATUS_SUCCESS, bytes([self.configuration])[:length]
            if request == 10:
                return STATUS_SUCCESS, b"\x00"[:length]
        elif rtype == 0x20:  # class (mass storage)
            if request == 0xFE:  # GET_MAX_LUN
                return STATUS_SUCCESS, b"\x00"[:length]
            if request == 0xFF:  # BULK-ONLY RESET
                self.pending_in, self.pending_csw, self.write_ctx = b"", None, None
                return STATUS_SUCCESS, b""
        log(f"  control stall rt={requesttype:#x} req={request:#x} val={value:#x} idx={index}")
        return STATUS_STALL, b""

    # ---------------- SCSI ----------------
    def csw(self, tag, residue, status):
        return struct.pack("<IIIB", 0x53425355, tag, residue, status)

    def inquiry(self, cdb, alloc):
        evpd, page = cdb[1] & 1, cdb[2]
        if not evpd:
            d = bytearray(56)
            d[0] = 0x00          # direct access
            d[1] = 0x80          # removable
            d[2] = 0x02
            d[3] = 0x02
            d[4] = 51
            # vendor bytes (36+): GUID, Gestalt ID 0x000B0005 (iPod video) at +8,
            # high bit of +12 = powered. The two fields iPodService reads.
            d[36:44] = bytes.fromhex(self.guid)
            d[44:48] = bytes.fromhex("000B0005")
            d[48] = 0x80
            d[8:16] = b"Apple   "
            d[16:32] = b"iPod            "
            d[32:36] = b"1.62"
            return bytes(d)
        if page == 0x00:
            pages = [0x00, 0x80, 0x83, 0xC0] + self.sysx_pages()
            return bytes([0, 0, 0, len(pages)]) + bytes(pages)
        if page == 0x80:
            s = self.serial.encode()
            return bytes([0, 0x80, 0, len(s)]) + s
        if page == 0x83:
            g = bytes.fromhex(self.guid)
            desc = bytes([0x01, 0x03, 0x00, len(g)]) + g
            return bytes([0, 0x83, 0, len(desc)]) + desc
        if page == 0xC0:
            p = self.sysx_pages()
            return bytes([0, 0xC0, 0, len(p)]) + bytes(p)
        if 0xC2 <= page <= 0xFF:
            idx = page - 0xC2
            chunk = self.sysx[idx * 240:(idx + 1) * 240]
            return bytes([0, page, 0, len(chunk)]) + chunk
        return None

    def sysx_pages(self):
        n = (len(self.sysx) + 239) // 240
        return [0xC2 + i for i in range(n)]

    def scsi(self, cbw):
        sig, tag, dlen, flags, lun, cblen = struct.unpack_from("<IIIBBB", cbw)
        cdb = cbw[15:15 + cblen]
        op = cdb[0]
        data_in = None
        status = 0
        if op == 0x00:  # TEST UNIT READY
            pass
        elif op == 0x12:  # INQUIRY
            alloc = struct.unpack(">H", cdb[3:5])[0]
            r = self.inquiry(cdb, alloc)
            if r is None:
                status, self.sense = 1, (5, 0x24, 0)
                data_in = b""
            else:
                data_in = r[:alloc]
            log(f"  INQUIRY evpd={cdb[1]&1} page={cdb[2]:#x} -> {len(data_in)}")
        elif op == 0x03:  # REQUEST SENSE
            k, asc, ascq = self.sense
            d = bytearray(18)
            d[0], d[2], d[7], d[12], d[13] = 0x70, k, 10, asc, ascq
            data_in = bytes(d)[:cdb[4]]
            self.sense = (0, 0, 0)
        elif op == 0x25:  # READ CAPACITY(10)
            data_in = struct.pack(">II", self.disk.blocks - 1, 512)
        elif op == 0x9E:  # READ CAPACITY(16)
            data_in = struct.pack(">QI", self.disk.blocks - 1, 512) + bytes(20)
            data_in = data_in[:struct.unpack(">I", cdb[10:14])[0]]
        elif op == 0x23:  # READ FORMAT CAPACITIES
            data_in = bytes([0, 0, 0, 8]) + struct.pack(">I", self.disk.blocks) + bytes([2, 0, 2, 0])
        elif op in (0x1A, 0x5A):  # MODE SENSE
            hdr = bytes([3, 0, 0, 0]) if op == 0x1A else bytes([0, 6, 0, 0, 0, 0, 0, 0])
            data_in = hdr
        elif op in (0x1E, 0x1B, 0x35, 0x2F):  # prevent/allow, start/stop, sync cache, verify
            pass
        elif op == 0x28:  # READ(10)
            lba, n = struct.unpack(">I", cdb[2:6])[0], struct.unpack(">H", cdb[7:9])[0]
            data_in = self.disk.read(lba, n)
        elif op == 0x3B or (not flags & 0x80 and dlen > 0 and op not in (0x2A,)):
            # WRITE BUFFER and other host->device payloads (Apple's vendor channel):
            # collect the data phase, log it, answer good status.
            self.write_ctx = ["vendor", dlen, tag, bytearray(), cdb]
            return None
        elif op == 0x3C:  # READ BUFFER
            data_in = bytes(struct.unpack(">I", b"\0" + cdb[6:9])[0])
            log(f"  READ BUFFER cdb={cdb.hex()} -> {len(data_in)} zero bytes")
        elif op == 0x2A:  # WRITE(10)
            lba, n = struct.unpack(">I", cdb[2:6])[0], struct.unpack(">H", cdb[7:9])[0]
            self.write_ctx = [lba, n * 512, tag, bytearray()]
            log(f"  WRITE lba={lba} n={n}")
            return None
        else:
            log(f"  SCSI unsupported op {op:#x} cdb={cdb.hex()}")
            status, self.sense = 1, (5, 0x20, 0)
            data_in = b"" if flags & 0x80 else None
        if data_in is not None:
            data_in = data_in[:dlen]
            self.pending_in = data_in
            self.pending_csw = self.csw(tag, dlen - len(data_in), status)
        else:
            self.pending_in = b""
            self.pending_csw = self.csw(tag, dlen, status) if dlen == 0 or status else self.csw(tag, 0, status)
        return None

    def bulk_out(self, data):
        if self.write_ctx:
            ctx = self.write_ctx
            ctx[3] += data
            if len(ctx[3]) >= ctx[1]:
                if ctx[0] == "vendor":
                    log(f"  VENDOR OUT cdb={ctx[4].hex()} data={bytes(ctx[3]).hex()}")
                    with open("vendor.log", "a") as vl:
                        vl.write(f"{ctx[4].hex()} {bytes(ctx[3]).hex()}\n")
                else:
                    data = bytes(ctx[3][:ctx[1]])
                    if DUMP_ON_KEYBAG and b"sean" in data and b"sess" in data:
                        # iTunes is writing iEKInfo: its minting thread is blocked in WriteFile
                        # until this CSW goes back, so snapshot guest RAM before answering.
                        dump_guest_ram()
                    self.disk.write(ctx[0], data)
                self.pending_in = b""
                self.pending_csw = self.csw(ctx[2], 0, 0)
                self.write_ctx = None
            return
        if len(data) == 31 and data[:4] == b"USBC":
            self.scsi(data)
        else:
            log(f"  stray bulk out {len(data)} bytes")

    def bulk_in(self, length):
        if self.pending_in:
            out, self.pending_in = self.pending_in[:length], self.pending_in[length:]
            return out
        if self.pending_csw is not None:
            out, self.pending_csw = self.pending_csw, None
            return out
        return None  # nothing to send yet


class Server:
    def __init__(self, dev, port):
        self.dev = dev
        self.port = port
        self.held_in = []  # IN requests waiting for data: (id, ep, length)

    def send(self, conn, ptype, pid, payload, data=b""):
        hdr = struct.pack("<II", ptype, len(payload) + len(data))
        hdr += struct.pack("<Q", pid) if self.dev.ids64 else struct.pack("<I", pid & 0xffffffff)
        conn.sendall(hdr + payload + data)

    def recv_exact(self, conn, n):
        buf = b""
        while len(buf) < n:
            c = conn.recv(n - len(buf))
            if not c:
                raise ConnectionError("closed")
            buf += c
        return buf

    def serve(self):
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        srv.bind(("127.0.0.1", self.port))
        srv.listen(1)
        log(f"fake iPod {self.dev.guid} listening on {self.port}")
        current = [None]

        def run(conn):
            try:
                self.session(conn)
            except (ConnectionError, OSError) as e:
                log("disconnected:", e)
            conn.close()

        while True:
            conn, addr = srv.accept()
            conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            log("qemu connected", addr)
            # A new connection is a re-plug: drop whatever session was left behind.
            if current[0] is not None:
                try:
                    current[0].close()
                except OSError:
                    pass
            self.held_in = []
            self.dev.pending_in, self.dev.pending_csw, self.dev.write_ctx = b"", None, None
            current[0] = conn
            threading.Thread(target=run, args=(conn,), daemon=True).start()

    def session(self, conn):
        caps = (1 << CAP_CONNECT_DEVICE_VERSION) | (1 << CAP_EP_INFO_MAX_PACKET_SIZE) \
            | (1 << CAP_64BITS_IDS) | (1 << CAP_32BITS_BULK_LENGTH) | (1 << CAP_DEVICE_DISCONNECT_ACK)
        version = b"fakeipod 1.0".ljust(64, b"\0")
        # hello always uses 32-bit ids
        self.dev.ids64 = False
        self.send(conn, HELLO, 0, version + struct.pack("<I", caps))
        peer_caps = 0
        connected = False
        while True:
            hdr = self.recv_exact(conn, 12 if not self.dev.ids64 else 16)
            ptype, length = struct.unpack_from("<II", hdr)
            pid = struct.unpack_from("<Q" if self.dev.ids64 else "<I", hdr, 8)[0]
            body = self.recv_exact(conn, length) if length else b""
            if ptype == HELLO:
                peer_caps = struct.unpack_from("<I", body, 64)[0] if len(body) >= 68 else 0
                both = peer_caps & caps
                self.dev.ids64 = bool(both & (1 << CAP_64BITS_IDS))
                self.dev.len32 = bool(both & (1 << CAP_32BITS_BULK_LENGTH))
                log(f"hello from {body[:64].rstrip(bytes(1)).decode(errors='replace')} caps={peer_caps:#x} ids64={self.dev.ids64}")
                if not connected:
                    self.announce(conn, both)
                    connected = True
            elif ptype == RESET:
                log("reset")
            elif ptype == SET_CONFIGURATION:
                self.dev.configuration = body[0]
                self.send(conn, CONFIGURATION_STATUS, pid, bytes([STATUS_SUCCESS, body[0]]))
            elif ptype == GET_CONFIGURATION:
                self.send(conn, CONFIGURATION_STATUS, pid, bytes([STATUS_SUCCESS, self.dev.configuration]))
            elif ptype == SET_ALT_SETTING:
                self.send(conn, ALT_SETTING_STATUS, pid, bytes([STATUS_SUCCESS, body[0], body[1]]))
            elif ptype == GET_ALT_SETTING:
                self.send(conn, ALT_SETTING_STATUS, pid, bytes([STATUS_SUCCESS, body[0], 0]))
            elif ptype == CONTROL_PACKET:
                ep, req, rt, st, val, idx, ln = struct.unpack_from("<BBBBHHH", body)
                data = body[10:]
                status, out = self.dev.control(rt, req, val, idx, ln, data)
                if rt & 0x80:
                    self.send(conn, CONTROL_PACKET, pid,
                              struct.pack("<BBBBHHH", ep, req, rt, status, val, idx, len(out)), out)
                else:
                    self.send(conn, CONTROL_PACKET, pid,
                              struct.pack("<BBBBHHH", ep, req, rt, status, val, idx, len(data)))
            elif ptype == BULK_PACKET:
                if self.dev.len32:
                    ep, st, ln, stream, lnhi = struct.unpack_from("<BBHIH", body)
                    ln |= lnhi << 16
                    data = body[10:]
                else:
                    ep, st, ln, stream = struct.unpack_from("<BBHI", body)
                    data = body[8:]
                if ep & 0x80:
                    self.held_in.append((pid, ep, ln))
                else:
                    self.dev.bulk_out(data)
                    self.reply_bulk(conn, pid, ep, STATUS_SUCCESS, len(data), b"")
                self.pump(conn)
            elif ptype == CANCEL_DATA_PACKET:
                for i, (hid, ep, ln) in enumerate(self.held_in):
                    if hid == pid:
                        self.held_in.pop(i)
                        self.reply_bulk(conn, hid, ep, STATUS_CANCELLED, 0, b"")
                        break
            elif ptype in (FILTER_FILTER,):
                pass
            elif ptype == DEVICE_DISCONNECT_ACK:
                pass
            else:
                log(f"unhandled packet type {ptype} len={length}")

    def reply_bulk(self, conn, pid, ep, status, length, data):
        if self.dev.len32:
            head = struct.pack("<BBHIH", ep, status, length & 0xffff, 0, length >> 16)
        else:
            head = struct.pack("<BBHI", ep, status, length & 0xffff, 0)
        self.send(conn, BULK_PACKET, pid, head, data)

    def pump(self, conn):
        while self.held_in:
            pid, ep, ln = self.held_in[0]
            out = self.dev.bulk_in(ln)
            if out is None:
                return
            self.held_in.pop(0)
            self.reply_bulk(conn, pid, ep, STATUS_SUCCESS, len(out), out)

    def announce(self, conn, caps):
        # interface_info
        n = 1
        iface = bytes([0] + [0] * 31)
        cls = bytes([8] + [0] * 31)
        sub = bytes([6] + [0] * 31)
        proto = bytes([0x50] + [0] * 31)
        self.send(conn, INTERFACE_INFO, 0, struct.pack("<I", n) + iface + cls + sub + proto)
        # ep_info: index = (ep & 0x0f) | ((ep & 0x80) >> 3)
        types = [TYPE_INVALID] * 32
        intervals = [0] * 32
        ifaces = [0] * 32
        mps = [0] * 32
        types[0] = types[16] = TYPE_CONTROL
        mps[0] = mps[16] = 64
        types[2] = TYPE_BULK   # 0x02 OUT
        types[17] = TYPE_BULK  # 0x81 IN
        mps[2] = mps[17] = 512
        payload = bytes(types) + bytes(intervals) + bytes(ifaces)
        if caps & (1 << CAP_EP_INFO_MAX_PACKET_SIZE):
            payload += struct.pack("<32H", *mps)
        self.send(conn, EP_INFO, 0, payload)
        # device_connect: speed high(2), class 0, VID/PID, bcdDevice
        dc = struct.pack("<BBBBHH", 2, 0, 0, 0, 0x05AC, 0x1209)
        if caps & (1 << CAP_CONNECT_DEVICE_VERSION):
            dc += struct.pack("<H", 0x0002)
        self.send(conn, DEVICE_CONNECT, 0, dc)
        log("announced iPod 05AC:1209")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("--port", type=int, default=47555)
    ap.add_argument("--guid", default="000A276F0DD08F5C")
    ap.add_argument("--serial", default="JQ5424Q0TXM")
    a = ap.parse_args()
    Server(FakeIpod(Disk(a.image), a.guid, a.serial), a.port).serve()


if __name__ == "__main__":
    main()
