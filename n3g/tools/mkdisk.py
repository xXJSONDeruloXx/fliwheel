#!/usr/bin/env python3
"""Build an iPod nano 3G disk image for the n3g machine.

    mkdisk.py OUT FIRMWARE-PARTITION [--data-mb N]

The nano's FTL serves 2048-byte pages, but RetailOS addresses the disk in 4096-byte blocks
(it reads LBA 0 as two pages). Block 0 is an MBR whose fields count 4096-byte blocks; partition 1 (type 0x00) holds the
firmware partition exactly as iTunes writes it (the IPSW's Firmware-26.9.1.3),
partition 2 (type 0x0b) a FAT32 volume with 4096-byte sectors for the user's data.
"""
import struct
import sys
import time

BS = 4096


def fat32(nsec, hidden, label=b'IPOD       '):
    """A freshly formatted FAT32 volume of `nsec` 2048-byte sectors, as bytes for its
    metadata (reserved area, both FATs and the root directory cluster); the rest is zero."""
    rsvd, nfats, spc = 32, 2, 1
    fatsz = 1
    while True:
        clusters = (nsec - rsvd - nfats * fatsz) // spc
        need = -(-(clusters + 2) * 4 // BS)
        if need <= fatsz:
            break
        fatsz = need
    assert clusters >= 65525, 'too small for FAT32'
    bs = bytearray(BS)
    bs[0:3] = b'\xeb\x58\x90'
    bs[3:11] = b'MSWIN4.1'
    struct.pack_into('<HBHBHHBHHHII', bs, 0x0b, BS, spc, rsvd, nfats, 0, 0, 0xf8, 0, 63, 255, hidden, nsec)
    struct.pack_into('<IHHIHH', bs, 0x24, fatsz, 0, 0, 2, 1, 6)
    # RetailOS's volume classifier looks for "FAT" at +0x34 or +0x2b of the boot sector rather
    # than at +0x52 (as on the classic 6G); +0x34 is reserved space that real FAT drivers ignore.
    bs[0x34:0x37] = b'FAT'
    bs[0x40] = 0x80
    bs[0x42] = 0x29
    struct.pack_into('<I', bs, 0x43, int(time.time()) & 0xffffffff)
    bs[0x47:0x52] = label
    bs[0x52:0x5a] = b'FAT32   '
    bs[0x1fe:0x200] = b'\x55\xaa'
    bs[BS - 2:BS] = b'\x55\xaa'
    fsi = bytearray(BS)
    fsi[0:4] = b'RRaA'
    fsi[0x1e4:0x1e8] = b'rrAa'
    struct.pack_into('<II', fsi, 0x1e8, clusters - 1, 3)
    fsi[0x1fc:0x200] = b'\x00\x00\x55\xaa'
    meta = bytearray((rsvd + nfats * fatsz + spc) * BS)
    for base in (0, 6):
        meta[base * BS:(base + 1) * BS] = bs
        meta[(base + 1) * BS:(base + 2) * BS] = fsi
    for f in range(nfats):
        o = (rsvd + f * fatsz) * BS
        struct.pack_into('<III', meta, o, 0x0ffffff8, 0x0fffffff, 0x0fffffff)
    root = (rsvd + nfats * fatsz) * BS
    meta[root:root + 11] = label
    meta[root + 11] = 0x08
    return bytes(meta)


def main():
    out, fwp = sys.argv[1], sys.argv[2]
    data_mb = 512
    if '--data-mb' in sys.argv:
        data_mb = int(sys.argv[sys.argv.index('--data-mb') + 1])
    fw = open(fwp, 'rb').read()
    fw += b'\0' * (-len(fw) % BS)
    fw_start = 2
    fw_blocks = len(fw) // BS
    fat_start = fw_start + fw_blocks
    fat_blocks = data_mb * 1024 * 1024 // BS
    mbr = bytearray(BS)
    for i, (t, lba, cnt) in enumerate(((0x00, fw_start, fw_blocks), (0x0b, fat_start, fat_blocks))):
        o = 0x1be + 16 * i
        mbr[o + 4] = t
        struct.pack_into('<II', mbr, o + 8, lba, cnt)
    mbr[0x1fe:0x200] = b'\x55\xaa'
    with open(out, 'wb') as f:
        f.write(mbr)
        f.seek(fw_start * BS)
        f.write(fw)
        f.seek(fat_start * BS)
        f.write(fat32(fat_blocks, fat_start))
        f.truncate((fat_start + fat_blocks) * BS)
    print('firmware at block %d (+%d), FAT32 at block %d (+%d), %d MB'
          % (fw_start, fw_blocks, fat_start, fat_blocks, (fat_start + fat_blocks) * BS >> 20))


if __name__ == '__main__':
    main()
