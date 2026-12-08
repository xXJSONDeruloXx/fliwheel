# Encrypted titles: minting a real iPod keybag on Windows

Date: 2026-12-08  
Host: Windows 11, QEMU 11.1 (TCG), the iPod Clickwheel Games Preservation Project VM
(Windows 10 LTSC 2019, iTunes 12.6.5.3, 12 purchasing accounts authorised)  
Tools: [`scripts/encrypted/`](../../scripts/encrypted/)

## Result

iTunes in the preservation VM now syncs games to a **software iPod** and mints the iPod-side
keybag for it: `iPod_Control/iTunes/iEKInfo` and `IC-Info.sidb`, for **all 12 accounts** (199
wrapped keys) over three sync rounds of five accounts each, bound to a FireWire GUID we chose
(`000A276F0DD08F5C`, the GUID of a synthetic `A146` NOR from `ipod-boot make-nor --seed 1208`).
The final `IC-Info.sidb` is 23 508 bytes, the size siggifly's toolchain recorded for the same
12-account set. Those 12 accounts own at least one executable of every one of the 56 encrypted
titles (`scripts/encrypted/inventory.py`: 250 executables, 18 `.sinf` accounts in total).

**Not yet decryptable.** The `valu` entries are wrapped under a per-device session key that
iTunes RSA-OAEP-encrypts to a firmware-global device key; neither the session key nor any account
or content key has been found in plain form in iTunes' memory (below). The keybag and the
unpacked bundles are ready for the moment a session key exists: `ipgdec.py --kek` and fliwheel's
FairPlay key loader both take it from there.

## Running the VM on Windows

- The `.utm` bundle's qcow2 boots under QEMU with OVMF; WHPX hangs inside OVMF, TCG with
  `thread=multi` boots in about three minutes. Always boot an overlay qcow2.
- The guest re-applies `C:\Shared Resources\SpoofQEMU.reg` at every logon. FairPlay's machine
  identity is therefore fixed whatever QEMU presents: volume serial `c20e7ed7`,
  `SystemBiosVersion` `BOCHS  - 1 / 0.0.0 / EDK II - 10000`, CPU `QEMU Virtual CPU version 2.5+`.
- Networking off. A sound device (`ich9-intel-hda` + `hda-duplex`) is needed, otherwise iTunes
  starts with an audio-configuration warning. Disable guest sleep (`powercfg -change
  -standby-timeout-ac 0`): an idle guest suspends to S3 and needs `system_wakeup`.
- Files go in through the fake iPod's own writable FAT volume (`put_on_ipod.py` while unplugged).
  iTunes silently refuses to import anything from a read-only vvfat stick.

## The fake iPod (`fakeipod.py`)

A usbredir device server; QEMU attaches it with
`-chardev socket,...,port=47555 -device usb-redir,chardev=...` and it can be hot-plugged over QMP.
What iTunes needed, each found by a failing run:

| layer | requirement |
| --- | --- |
| USB | `05AC:1209`, `bcdDevice 0x0002`, iSerialNumber = the 16-hex FireWire GUID, high speed |
| SCSI INQUIRY | `Apple   ` / `iPod            ` / `1.62`, plus vendor bytes: GUID, Gestalt `000B0005` at +8, `0x80` (powered) at +12 |
| VPD `0xC0`, `0xC2…` | the SysInfoExtended plist in 240-byte pages |
| SysInfoExtended | a **real** 5G document (dstaley/ipod-sysinfo, `models/iPod/5th generation`) with our GUID/serial substituted and `GUID` + `BuildVersion` added; fetch it with `gh api "repos/dstaley/ipod-sysinfo/contents/models/iPod/5th generation/SysInfoExtended.plist" --jq .content \| base64 -d > ref-5g-sysinfoextended.plist` beside the script |
| volume | an `ipod-boot make-disk` drive with `iPod_Control/{Device/SysInfo,iTunes,Music/F00..F49}` created (`populate.py`) |
| vendor channel | `WRITE BUFFER 0x3B` (iTunes sets the clock) answered GOOD |

The order of discoveries matters to anyone repeating this:

1. With a minimal plist iTunes recognises the device, but in **recovery mode**, until
   `iPod_Control` exists on the volume.
2. Games stay greyed out until SysInfoExtended carries `GamesPlatformID 1` /
   `GamesPlatformVersion 1` (the games' manifests require platform 1, version 1).
3. With a minimal plist iTunes **syncs the games but mints no keybag**. The real 5G document
   (which carries `AppleDRMVersion {Minimum 0, Maximum 4, Format 2}`) on a **fresh** drive
   (first-connect "Welcome to Your New iPod") is what makes it write `iEKInfo` + `IC-Info.sidb`.
4. Five Apple IDs per device: unticking the synced titles and syncing the next five grows the
   keybag in place (5 → 10 → 12 accounts).

`FAKEIPOD_DUMP_DIR=<dir>` makes the server take a QMP `dump-guest-memory` the instant a WRITE
carrying `iEKInfo` (`sean`/`sess` tags) arrives, *before* answering it, so iTunes' minting thread
is still blocked in `WriteFile`.

## Where the key search stands

All negative so far, each with a known-answer control:

- Whole-dump scans (siggifly's chain, stride 1, byte- and word-swapped) for the session key,
  every account key and the content key, against exact-build plaintext (Vortex), in dumps taken
  seconds after each of three mints: 0 hits.
- `oaepscan` (this directory): every 256-byte window, both byte orders, unmasked as RSA-OAEP
  (SHA-1 and SHA-256) — the encoded session key is self-validating without the modulus. Found both
  planted blocks in a synthetic control; 0 hits in the three post-mint dumps and in the dump taken
  at the keybag write. PKCS#1 v1.5-shaped windows (≈1 300 per dump, ≈19 000 16-byte slices) all
  fail the decryption chain as a session key.
- Disguising an executable as a protected AAC track (`.sinf` kept, `frma` `mp4a`) imports, and
  iTunes answers *"This computer is not authorized to play … authorize it?"*; with `frma` `game`
  it imports as *Not available*. CoreFP will not open a game `.sinf` on the media path.

So CoreFP does not hold the session key or any account key as plain AES key bytes, and the
OAEP input is not left in memory either — consistent with a white-box implementation.

## What would finish it

siggifly's `ipod-toolchain` (`written/30-the-drm-map.md` §14, at `e2b32e0`) shows the firmware
unwraps the `sess` value with a key built from 372 bytes the 5G/5.5G firmware reads at
`0xffff0000`, and that the wrapped blob is byte-identical across both firmware builds: the key is
**global to every 5G/5.5G**, not per device. Those bytes are in none of the public NOR and boot-ROM
dumps. So either of these completes the chain for every title at once:

1. **A 512-byte read at `0xffff0000` from any real iPod 5G/5.5G** (Rockbox and iPodLinux can both read
   arbitrary addresses). With it the toolchain's chain completes: the device key unwraps the `sess`
   in this keybag, and the GUID our fake iPod uses does not matter.
2. **Instrumenting CoreFP while it mints** (gdbstub on the TCG guest, breaking on the `WriteFile`
   of `iEKInfo` and walking back to the RSA encryption), to read the session key before it is
   wrapped. Untried; the white-box shape above suggests it is not stored as plain bytes there either.

The keybag files and RAM dumps stay local (they hold account-wrapped keys); this document records
how to reproduce them.
