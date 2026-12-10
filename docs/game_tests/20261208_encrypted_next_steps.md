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

## Update (09 Dec): what the host experiments ruled out

- **iTunes 10.7 ships CoreFP 2.2.19** (checked from the archive.org 10.7 installer, `iTunes.cab`), the same DLL as
  `refs/requiem/CoreFPWin-2.2.19`. Requiem works up to iTunes 10.7 and breaks at iTunes 11, so there is no intermediate
  CoreFP that has both the old authentication and the 7.0xb store.
- **2.2.19 on the real store:** patching the `sidr`/`sidb` header `00 07 00 0b` to `00 07 00 0a` (or `09`) stops it
  wiping the store, and requiem's authentication then passes ("authenticated"), but track init (`a458f619`) fails for all
  123 extracted `.sinf` files. The 7.0xb store *body* is not readable by 2.2.19, not just its version field.
- **2.12.8 on the real store:** reads it, issues challenges, rejects requiem's response for every account. Skipping the
  response also fails. A single-step trace of the verifier (about 810k instructions) shows: control-flow-flattened and
  MBA-obfuscated code, about 13 blocks of SHA-1 (nonce plus the 740-byte certificate, as on our side), then a short
  bignum phase (RSA-sized), no AES-NI, no AES key schedule on the stack, no `GetSystemTimeAsFileTime` or shared-data time
  read in the path (the client certificate expired in 2015, so a time check was a suspect). The four AES key schedules in
  `ram-after-mint3.elf` do not work as the response key with either IV.
- **Credentials:** the preservation VM README documents no Apple ID credentials, so re-authorizing the accounts with
  iTunes 10.7 (which would write a 2.2.19-readable store) is not possible from here.

Remaining routes: the device key from a real 5G/5.5G iPod (route A above), or reversing the changed iTunes 11+
authentication (hooking the YlCJ3lg calls of the guest iTunes 12 while it plays a DRM'd track would show the real
exchange).

## Update (09 Dec, later): route 3 (iTunes 12 in the guest) so far

- `D:\ipod\frida\ylc.log` (a Frida hook on `YlCJ3lg` inside the guest iTunes 12 during a mint) shows iTunes calling the
  dispatcher with different function ids (`4a74424f` x312, `72694d76`, `91f427df`, `66fa6d20`, ...) and a different
  argument shape from requiem's (an 8-argument call with a per-call counter; the buffer that requiem calls `info` is
  scrambled per call). None of requiem's opcodes appear and the handshake was not captured (iTunes had already
  initialised). So the log cannot be decoded into the new authentication as it stands.
- The 2.12.8 verifier (`e02fb955`), traced: it requires the 740-byte certificate (a wrapper carrying the 718-byte iTunes
  certificate with an RSA signature made with the known iTunes key is rejected after about 45k instructions instead of
  283k), hashes nonce || certificate, runs an RSA-sized bignum phase, and decides without calling any time API
  (system calls in the path: mutexes, one heap allocation, `CryptGenRandom` after the decision). A certificate expiry
  check is therefore ruled out.
- 16 variants of "RSA signature with the iTunes key over SHA-1 of nonce/certificate" were all rejected.

To progress: capture the handshake and the whole call sequence from iTunes 12 during playback of a DRM'd track
(`D:\ipod\vmshare\2_protected.m4p`, `3_payload.m4p`) with a hook installed before iTunes initialises CoreFP, including
the pointed-to buffers, then diff it against the host's calls.

## Update: guest CoreFP capture harness (route 3)

- A Frida hook that logs every CoreFP export call with full buffers works in the guest iTunes 12 (inject while iTunes runs, dump the log over COM1 to a host file).
- The iTunes startup handshake (WIn9UJ86JKdV4dM with an 1101-byte Apple certificate, then f4419e34 open-keystore) was captured; both calls return an error code in this guest, so it is not yet the successful key exchange.
- Attaching after startup only shows the iPod status polling (selectors 4a74424f, 72694d76, 91f427df); opening a protected .m4p or plugging the fake iPod did not yet trigger a track-init or authenticate exchange.
- iTunes in the guest runs elevated: a non-elevated frida cannot see it, and spawning it elevated under frida makes it fail with error -42408.
- Next: find the iTunes action that makes it call 66eb8880 / e02fb955 (a real protected playback or sync with an authorized account), then replay the captured response in fphost.

## Update: real iPod nano 1G probed with Rockbox (route 4)

- A 4 GB iPod nano 1G (USB 05AC:120A, board M26) was imaged read-only, then given the Rockbox bootloader next to Apple's, plus a lab Rockbox 4.0 build with a "dump high page" and "dump SDRAM" entry.
- Its register at 0x70000000 reads PP5022C and the 8 KB mask ROM at 0xffff0000 gives byte-for-byte the same unwrap result as siggifly's 5.5G page (same instruction count, same entropy, no DER), so the ROM is not the missing piece.
- The nano's firmware does not contain the 609-byte wrapped device-key blob that the 5.5G OSOS holds, and a SDRAM dump after a short Apple OS session did not contain it either: the nano does not use the game key. It cannot supply the key.
- Next: the same RAM-after-warm-reset experiment on a real 5G/5.5G after a game launch, or an on-hardware call of the 5.5G key getters.

## Update: crypto-boundary capture during a real 5G mint (route 3b)

- Fresh 5G identity (SysInfoExtended of a real 5G on a **wiped** drive) makes iTunes 12.6.5 run the "Welcome to Your New iPod" flow and mint `iEKInfo` + `IC-Info.sidb` (5 accounts, 81 `valu` blocks). Reproduced twice with Frida attached to the elevated iTunes.
- Pitfall: Windows lets several `fakeipod.py` servers listen on 47555 at once (SO_REUSEADDR); QEMU connects to the oldest one, which serves a stale image. Kill every listener (`netstat -ano | findstr 47555`) before starting a new one, or iTunes sees an already-minted device and never mints.
- The guest hooks (`hook5.js`: RtlGenRandom, CryptGenRandom, BCryptGenRandom, BCrypt/Crypt import and encrypt calls) saw no OS-level AES or RSA at all during the mint: CoreFP and iTunes do both in-process. The only randomness drawn is 16-byte `CryptGenRandom` pairs, 10-byte and 4-byte draws, and four 40-byte `BCryptGenRandom` seeds right before the first `c7ed7951` dispatcher call (those look like seeds of a CoreFP-internal generator).
- With the minted keybag as an oracle (`ipgdec.py --kek` against 38 sinf/bin pairs for the 5 accounts present), none of the 22 293 candidate 16-byte windows of the whole RNG stream, nor MD5/SHA-1/SHA-256 of each draw, is the session key. The session key is therefore not a plain OS-RNG output; it comes from CoreFP's internal generator.
- The dispatcher exposes new selectors during the mint (`c7ed7951`, `1a619647`, `5ba99d93`, `629bb270`, `c4a34332`, `d1b5c224`, `66fa6d20`, `2420ce1d`, `a3e5377e`, `e9f653e1`, `ed9f97d3`, `46c39610`) next to the polling ones, all with scrambled 16-byte message headers.
- Next: either trace CoreFP's internal generator from the 40-byte seeds (Stalker on the mint thread), or catch the OAEP encoded message (`00 || maskedSeed || maskedDB`) while the RSA step runs, which in the TCG guest is slow enough to poll for.

## Update: hardware probes on the nano 1G, and a games-capable nano 3G (route 4b)

- The firmware's own transform at `0x84b48` is confirmed to be plain AES-CBC over the whole 624-byte wrapped device-key blob (the cipher-oracle test in siggifly's `descramble.rs`). With the nano 1G's real 8 KB ROM page, and with its real chip ID mapped at `0x70000000`, the unwrap still yields no DER. The ROM page and the chip ID are not the missing inputs.
- Cache configuration does not change what `0xffff0000` returns: six PP5022 cache modes (as found, vector remap, cache off, off plus remap, init only, and the status words rewritten) all read back the same ROM bytes on the real nano 1G.
- The nano 1G now runs a lab Rockbox 4.0 build with siggifly's console autostarted. The PP502x USB controller has only three endpoints, so the build exposes the CDC serial function alone (no mass storage) and adds file commands (`F`/`D`/`C`/`G`/`S`) and a reboot (`Q`). Rockbox's ACM control requests hang Windows `usbser`, so the host (`drmwork/ipodlab.py`) runs under WSL and talks raw bulk through usbipd. Stock Rockbox posts a 32-byte OUT request, so any longer USB packet is dropped whole: the lab build raises it to 512 bytes, with a 16 KB receive ring and 4 KB command lines, which gives about 37 KB/s. Builds install, reboot and reattach with no hands.
- A games-capable iPod nano 3G (S5L8702) holds a purchased title with two builds (platform 1 = iPod 5G, platform 2 = nano 3G), one `.sinf` per build for the same account, and an `IC-Info.sidb` of 1652 bytes (`00 06 00 02` header, then 103 encrypted AES blocks) with **no `iEKInfo`**. So on the nano 3G the account keys live only in `IC-Info.sidb`.
- The wInd3x bootrom exploit works on that nano 3G through usbipd (DFU `05ac:1223`), including the bootrom AES routine at `0x20001f04` (key 1 = GID, key 2 = UID). A small `aesx` subcommand runs it on 0x40-byte chunks. Fed raw `IC-Info.sidb` blocks (from offset 0 or 4), neither the GID nor the UID key gives structure, so the keystore is not encrypted directly with a hardware key; the key is derived (on the 5G, siggifly traced the input to the NOR FireWire GUID).
- The nano 3G 1.1.3 RetailOS (`osos`, IMG1 format 3) is being decrypted on the device with wInd3x (about 770 bytes/s, resumable). Next: find the `IC-Info.sidb` reader in it, reproduce its key derivation with the device's AES, decrypt the keystore, then take the account key through the existing `ipgdec` chain to decrypt the platform-1 (5G) executable.

## Update (10 Dec): nano 3G keys extracted, an encrypted title loads (route 4b, done)

- **Result.** `scripts/encrypted/n3g_keys.py` recovers the content key and IV of every DRM executable in a bundle synced
  to a nano 3G, in about 4 seconds, with no device attached. Both builds of the purchased title on the test nano 3G
  (platform 1 and platform 2) decrypt to images that start with the full eApp header, and `eapp <bundle> --headless`
  loads the encrypted bundle with the resulting `keys.txt` (and refuses it with an empty one).
- **How.** The tool runs the nano 3G RetailOS 1.1.3 FairPlay routines themselves under Unicorn instead of reimplementing
  them (they are control-flow flattened, with XOR-scrambled file names): context create `0x080541c4`, eApp open
  `0x082b7508` (executable, Manifest digest, `.sinf`), decrypt `0x08050bbc`. Heap, mutexes, the RNG, whole-file reads, the
  hardware SHA-1 driver (`0x08044f40`) and the hardware AES driver (`0x08017efc`) are replaced by host code. The firmware
  ends by handing a plain 16-byte key and IV to the AES engine with key type 0 (caller key); the tool records that call.
- **Inputs, all from the owner's device:** the decrypted `osos` payload (wInd3x), the 8-byte FireWire GUID (SysCfg `FwId`
  in the NOR dump, or `--guid`), `iPod_Control/iTunes/IC-Info.sidb`, and the game bundle.
- **The keystore key is software-derived from the GUID alone.** No fused key (GID/UID) is requested anywhere on the path,
  which is why feeding raw `IC-Info.sidb` blocks to the bootrom AES gave nothing. With the right GUID the heap holds the
  plaintext keystore (`sean` > `grup` > `head`/`guid`, then `user` > `key ` > `valu`, `type`); with a wrong one the
  firmware goes on to discard the file.
- **The nano 3G scheme is not the 5G one.** The account key from the keystore does not unwrap `priv` with plain
  AES-CBC (no IV tried gives the content key at any offset), and the executable's IV is derived by the firmware: it is
  not the `.sinf` `iviv`. So the tool writes `content <exe> <key> <iv>` lines, and `fairplay.rs` now accepts that
  optional fourth field (without it the `iviv` is used, as before).
- **Reproduce:** `python scripts/encrypted/n3g_keys.py --osos osos-1.1.3.bin --nor nor0.bin --itunes <copy of
  iPod_Control/iTunes> --out %APPDATA%/fliwheel/keys.txt <bundle>...` (needs `unicorn` and `pycryptodome`; the payload is
  checked by SHA-256, since the addresses are those of 1.1.3). Controls: a wrong GUID stops at the keystore; a title
  whose account is not on the iPod is refused by the firmware's own check.
- **Open:** the test bundle was copied without its resources (only `Manifest.plist` and `Executables/`), so it has no
  matrix row yet: copy the whole `iPod_Control/games_RO/15036` directory and drive it like the others. The 12 accounts
  of the preservation VM still need a nano 3G (or classic) that is authorised for them; this route covers titles on a
  nano 3G the user owns.

## Update (10 Dec, later): keys for the whole preservation set, no device attached

- iTunes in the preservation VM will mint a nano 3G keystore for a **software** nano 3G. Besides a
  real nano 3G SysInfoExtended it needs the device's FairPlay sync request (`rbsync`), which the
  1.1.3 firmware builds in software from the GUID and the clock; the firmware routine run under
  Unicorn produces one iTunes accepts. Three sync rounds of five accounts grew one keystore to all
  12 accounts (199 keys, 23 652 bytes).
- One game per account is enough: the keystore holds every key of each account, and the `.sinf`
  files in the store packages are the ones iTunes copies to a device.
- `n3g_keys.py` over every encrypted executable found locally (128 in 66 bundles): **120 keys**,
  each checked by decrypting to an eApp image. The 8 without a key belong to six accounts that are
  not authorised in the VM (firmware error -42004).
- Nano 4G builds (platform 4) carry `Digest2` in the manifest, which the 3G firmware does not
  compute. `n3g_keys.py` reads the digest the firmware compares against and hands it back; the key
  path behind the check works for those builds too.
- With the resulting `keys.txt`, `eapp <bundle> --headless --cycles 30000000` exits 0 for 45 of the
  49 bundles of the "All iPods" set. The other four decrypt and then fault in the emulator:
  Cubis 2 (13100), Phase (1D000), Real Soccer 2009 (22018), Asphalt 4 (22020).
- Tooling and notes for the VM side live in the private `n3g-fairplay` repository.
