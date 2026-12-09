# Encrypted titles: where things stand and what would finish them (2026-12-08, evening)

Companion to [`20261208_encrypted_keybag.md`](20261208_encrypted_keybag.md), which records how a real iPod keybag
was minted on Windows. This note is the end-of-day status, written after checking the remaining routes.

## What is in place

- The emulator side is ready: `EappImage::load` decrypts a FairPlay executable when a key is available and accepts the
  result only when it begins with the full eApp header (`65 61 70 70 00 10 00 10`). Keys are read from
  `FLIWHEEL_KEYS` or `%APPDATA%\fliwheel\keys.txt`, one per line, either `account <user-hex> <idx> <key>` (an account
  key, from which the content key is unwrapped from the `.sinf`) or `content <exe> <key>`.
- Everything the title needs after that is the same path the 20 decrypted titles take: retail AsyncFileIO, retail GL,
  the control channel and `docs/game_tests/20261208_matrix.md`.
- The VM, the fake iPod and the keybag for all 12 accounts exist (`D:\ipod\vm`, `scripts/encrypted/`).

## What is missing

One value. The `.sinf` `priv` unwraps with an account key; iTunes holds those keys only inside CoreFP, which wraps them
for the device under a session key that is RSA-encrypted to a key global to every 5G/5.5G iPod. None of that is in
iTunes' memory as plain AES key bytes in any of the five dumps taken after mints (whole-RAM scans, byte- and
word-swapped, with known-answer controls, plus an RSA-OAEP window scan).

## Routes, with my assessment

| Route | Needs | Assessment |
| --- | --- | --- |
| A real 5G/5.5G iPod: read 512 bytes at `0xffff0000` (Rockbox or iPodLinux) | the hardware | Completes the toolchain's chain for **every** title at once, since the device key is global. The cleanest route. |
| Sample iTunes' memory *during* a mint (guest `rundll32 comsvcs.dll, MiniDump` loop, or a timed QMP dump) | VM time; a fresh drive image per attempt, five accounts per sync | Cheap to try, but the toolchain notes describe CoreFP as a virtualising obfuscator (about 32 MB for six exports), so keys may be masked even in flight. |
| Call CoreFP's six exports directly from a helper in the guest ("Requiem" style) | their argument layout, which only iTunes calls | `research/drm/notes/drmcall.md` and `corefp-island.md` in the toolchain map the island (`0x1000`..`0x2700`, a SHA-1 based derivation) but not the exports. A multi-day reverse. |
| Reverse CoreFP statically | days to weeks | Not attempted. |

## State of the VM when I looked

The guest was idle: iTunes open, an administrator `cmd.exe` at a prompt after "1 file(s) copied", unchanged between
9:20 PM and 9:46 PM guest time. I did not touch the VM, QMP or the fake iPod. The other session that owns that work did
not answer a status message sent at about 21:20.

## When a key turns up

1. Put it in `%APPDATA%\fliwheel\keys.txt` (never in the repository).
2. Run the title: `eapp <bundle> --headless --control 127.0.0.1:7777`.
3. A correct key makes the executable load; a wrong one leaves it ciphertext and the loader refuses it.
4. Drive it like the others (see the README's control section) and add a row and evidence to the matrix.

## Update (late evening): host-side CoreFP experiments

Work lives in `D:\ipod\drmwork\corefp32` (`fphost`, a Rust driver for requiem's protocol; the store copy in `sc/latest`
stays pristine, every run uses a fresh copy).

- **The store is not wiped by CoreFP 2.12.8 (x64), as long as the machine id matches.** Machine id = md5 over
  `"cache-controlEthernet"`, md5(volume serial `C20E7ED7`)[..4], md5(BIOS multi-sz)[..4], md5(CPU name)[..4],
  md5(`SC Info.txt`)[..4], where BIOS is `BOCHS  - 1\0 0.0.0\0 EDK II - 10000\0` plus one extra trailing NUL and the CPU
  string is `QEMU Virtual CPU version 2.5+` plus one NUL. Exactly one of 48 variants keeps `SC Info.sidb`/`.sidn`
  intact. It is `fphost --bios-nul2 1` (the flag needs a dummy value). The earlier wipes were a wrong machine id, not the
  macOS shim; the `--probe` sweep must run one variant per process (`--variant N`), because a second `LoadLibrary` in one
  process fails.
- **CoreFP 2.2.19 (x86)** completes requiem's whole authentication but cannot read the 7.0xb store (it rewrites `sidb`
  from 231086 to 285 bytes) and then fails at track init.
- **CoreFP 2.12.8 (x64)** reads the store, accepts the `.sinf` of all tested accounts and returns the 36-byte challenge,
  then rejects requiem's challenge response (opcode `e02fb955`) for every account. The Windows AES key and IV in
  requiem are per-build constants (its macOS key differs), and they are not plain bytes in either DLL. A scan of the
  process for AES-128 key schedules (forward and reversed) during the call finds none, so 2.12.8's verifier does not
  expose its key in a standard schedule.

Remaining unknown: the response key/format for 2.12.8. If it is found, `fphost` decrypts game executables directly with
no key extraction at all.
