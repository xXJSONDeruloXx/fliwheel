# fliwheel

`fliwheel` is a clean working repository for progressively improving emulation of
decrypted iPod click-wheel games.

The initial code baseline is the decrypted-game HLE from the `clicky` fork. It
keeps the ARM interpreter, EAPP loader, OpenGLES emulation, live framebuffer
path, DMA overlays, input plumbing, game probes, and the existing per-game
research notes. The repository is deliberately separate so new experiments can
be measured against a known baseline without rewriting the original checkout.

## Current baseline

The starting point is clicky commit `d1d735973f404ca53cd3e4b9f6e4e3dcb38b4df1`.
The baseline runs decrypted `Games_RO/<bundle-id>` directories through the
experimental EAPP HLE. It is not yet a full RetailOS boot path and it does not
load encrypted `.ipg` packages.

The current compatibility assessment is recorded in
[`docs/game_tests/20260826_interactive_matrix.md`](docs/game_tests/20260826_interactive_matrix.md).

## Quick start

```sh
cargo build --release -p fliwheel-desktop --bin eapp
TIMEOUT_SECONDS=8 ./scripts/test_decrypted_games.sh /path/to/Games_RO
```

Open the user-facing library launcher with no bundle argument:

```sh
target/release/eapp
```

The launcher discovers known `Games_RO` roots, lets users add or forget a
source without touching its files, and starts each selected game in its own
window. Use `target/release/eapp --library /path/to/Games_RO` to register a
library source explicitly.

Run one bundle directly:

```sh
FLIWHEEL_EXPERIMENTAL_GL_HLE=1 \
FLIWHEEL_GL_GATE_B=1 \
FLIWHEEL_GL_LIVE_CONTINUOUS=1 \
FLIWHEEL_GL_PRESENT_VFLIP=1 \
./target/release/eapp /path/to/Games_RO/66666 --headless
```

## Driving a running game (agent control channel)

`eapp` can serve a local control socket so scripts and agents can play a game
without synthesising host key events. Commands are applied at guest frame
boundaries, so a press always lasts whole frames:

```sh
target/release/eapp /path/to/Games_RO/88888 --control 127.0.0.1:7777 &
target/release/fliwheel-ctl press action 3 ; wait 60 ; shot hole1.png
target/release/fliwheel-ctl wheel 2 10 ; frame
target/release/fliwheel-ctl quit
```

Commands: `frame`, `press KEY [FRAMES]` (`action`, `menu`, `up`, `down`,
`left`, `right`), `wheel DELTA [FRAMES]`, `touch SIDE|BYTE [FRAMES]` (a finger
resting on the wheel: `right` `top` `left` `bottom` or the position byte; LOST
walks this way), `wait FRAMES`, `shot PATH`
(`.png` or `.ppm`), `release`, `quit`. For debugging, `peek ADDR [LEN]` dumps
guest memory (hex address) and `trace ADDR [N]` logs the registers the next N
times the guest reaches that PC. It works headed and `--headless`.
Headless control runs are lockstep: the guest only advances during a `wait`, so an agent can inspect and act between frames (`FLIWHEEL_CONTROL_LOCKSTEP=0` runs freely).
Headed play is paced to 30 guest frames per second (`FLIWHEEL_FPS`, 0 for
unthrottled); headless runs are not paced.

In the headed window the keys are Enter (Action), M (Menu), the arrow keys
(directions) and the mouse wheel (the click wheel); Escape quits.
`scripts/control/send_key.ps1` delivers genuine keystrokes and wheel clicks to
that window for automated checks (minifb on Windows maps keys by hardware
scancode, so a scancode-less `keybd_event` is silently ignored).

## Music library

Games that browse the iPod's music (musika, iQuiz) see a synthetic library
built from the `.m4a`/`.aac`/`.mp4`/`.wav` files in `FLIWHEEL_MUSIC_DIR` (one
or more folders, separated like `PATH`), or the title's own bundled songs when
that is unset. Titles, artists, albums and genres come from the files' iTunes
tags; the game's soundtrack streams and the songs it picks play through the
desktop audio output. `FLIWHEEL_MUSIC_FORCE_MS=<ms>` reports every track as that
long, so a game that plays a song to its end can be taken to its game-over or
results screen in a short run (musika needs at least 51 seconds).

## Working model

- Decrypted game bundles and firmware stay outside the repository.
- SC Info, FairPlay keys, saves, and other identity-bearing material are never
  copied into this checkout.
- Every rendering or behavior change should have a reproducible run, a small
  hypothesis, and a note in `docs/` or the relevant game report.
- The workspace is intentionally limited to the decrypted EAPP core and native
  desktop runner. Historical firmware, web, and decryption material is under
  [`docs/archive/`](docs/archive/).

The `FLIWHEEL_*` namespace is canonical for runtime options and scripts. The
runtime still accepts historical `CLICKY_*` aliases through one compatibility
shim; current documentation and launchers use only the fliwheel names.

## Reference work

The sibling checkouts under `~/Developer` and their exact starting commits are
listed in [`docs/FLIWHEEL_BASELINE.md`](docs/FLIWHEEL_BASELINE.md). The
`siggifly/ipod-emulator` repository is the reference for the full 5.5G
firmware/ARM/RetailOS path. The `ipod-games` and DRM repositories provide
format, ABI, and authorization context; they are references, not vendored
dependencies.

## Purchased (FairPlay) titles

A bundle whose executable is still encrypted is decrypted in memory at load
time with the user's own keys. fliwheel ships no keys. Put them in
`FLIWHEEL_KEYS` or `%APPDATA%\fliwheel\keys.txt` (`$XDG_DATA_HOME/fliwheel/keys.txt`
elsewhere), one per line:

```text
account <user-hex> <key-index> <32 hex digits>
content <executable file name> <32 hex digits> [<32 hex digit IV>]
```

For games synced to an iPod nano 3G you own, `scripts/encrypted/n3g_keys.py` writes the
`content` lines from the device's own firmware payload, FireWire GUID and `IC-Info.sidb`
(see its header for the inputs).

`eapp` also opens `.ipg` packages directly (unpacked once into the local cache), and
the library lists them beside `Games_RO` bundles. The `user` and `key` values come
from the executable's `.sinf`. A key is only
used if the result begins with the eApp magic.
