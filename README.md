# fliwheel

`fliwheel` runs iPod click-wheel games on the desktop. It loads a game's
executable, runs its ARM code, and stands in for the iPod's game runtime
(OpenGLES, audio, files, the click wheel) with high-level emulation.

## Games

fliwheel launches all 63 bundles of the decrypted iPod games set. **42 reach
real gameplay**, 9 get partway, 5 stop at name entry under the generic test
driver and 7 do not work yet. Every screenshot below is a frame fliwheel
rendered itself.

The status comes from the headed tour of the whole set on 2026-12-10
([report](docs/game_tests/20261210_ipod_games_tour.md),
[contact sheets](docs/evidence/20261210_play)). The tour's generic input
cannot get past some menus, so Vortex, PAC-MAN 1.0, Mini Golf 1.0,
Mahjong 1.0, LOST and musika are shown from the title-specific play runs of
2026-12-08 ([matrix](docs/game_tests/20261208_matrix.md)). Song Summoner,
Crystal Defenders and Tiger Woods were fixed after the tour
([report](docs/game_tests/20261210_retail_path_ops.md)).
Vortex, Vortex Demo and PAC-MAN 1.0 need the live-GL options shown under
[Quick start](#quick-start).

### Playable (42)

Reaches real gameplay.

<table>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/11002.png" width="200" alt="iQuiz"><br><b>iQuiz</b> <code>11002</code><br><sub>Questions, scoring, last score</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/11070.png" width="200" alt="SAT Prep Reading 2008"><br><b>SAT Prep Reading 2008</b> <code>11070</code><br><sub>Timed sections</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/11071.png" width="200" alt="SAT Prep Writing 2008"><br><b>SAT Prep Writing 2008</b> <code>11071</code><br><sub>Sections, overview, results</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/11072.png" width="200" alt="SAT Prep Mathematics 2008"><br><b>SAT Prep Mathematics 2008</b> <code>11072</code><br><sub>Sections, answers</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/11800.png" width="200" alt="Reversi"><br><b>Reversi</b> <code>11800</code><br><sub>Board, timer, scores</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/11802.png" width="200" alt="Chinese Checkers"><br><b>Chinese Checkers</b> <code>11802</code><br><sub>Board, timer</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/12100.png" width="200" alt="Bejeweled 1.1"><br><b>Bejeweled 1.1</b> <code>12100</code><br><sub>Hint, gem selector</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/55555.png" width="200" alt="Bejeweled 1.0"><br><b>Bejeweled 1.0</b> <code>55555</code><br><sub>Hint, gem selector</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/12102.png" width="200" alt="Zuma 1.1"><br><b>Zuma 1.1</b> <code>12102</code><br><sub>Level 1-1</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/44444.png" width="200" alt="Zuma 1.0"><br><b>Zuma 1.0</b> <code>44444</code><br><sub>Level 1-1, combos</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/12345.png" width="200" alt="Vortex"><br><b>Vortex</b> <code>12345</code><br><sub>Tunnel, lives, score (live GL)</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/12346.png" width="200" alt="Vortex Demo"><br><b>Vortex Demo</b> <code>12346</code><br><sub>Tunnel, lives, score (live GL)</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/13100.png" width="200" alt="Cubis 2"><br><b>Cubis 2</b> <code>13100</code><br><sub>Level brief and board</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/14003.png" width="200" alt="Pole Position Remix"><br><b>Pole Position Remix</b> <code>14003</code><br><sub>Race, timer, lap</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/14005.png" width="200" alt="Ms. PAC-MAN Demo"><br><b>Ms. PAC-MAN Demo</b> <code>14005</code><br><sub>Maze, ghosts, score</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/14024.png" width="200" alt="Ms. PAC-MAN 1.2"><br><b>Ms. PAC-MAN 1.2</b> <code>14024</code><br><sub>Maze, ghosts, score</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/14020.png" width="200" alt="PAC-MAN 1.1"><br><b>PAC-MAN 1.1</b> <code>14020</code><br><sub>Stage 1</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/AAAAA.png" width="200" alt="PAC-MAN 1.0"><br><b>PAC-MAN 1.0</b> <code>AAAAA</code><br><sub>Stage 1 (live GL)</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/14006.png" width="200" alt="Star Trigon"><br><b>Star Trigon</b> <code>14006</code><br><sub>Trigon hopping</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/15012.png" width="200" alt="Scrabble"><br><b>Scrabble</b> <code>15012</code><br><sub>Board, rack</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/15014.png" width="200" alt="Yahtzee"><br><b>Yahtzee</b> <code>15014</code><br><sub>Dice, scorecard</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/15032.png" width="200" alt="The Sims Bowling"><br><b>The Sims Bowling</b> <code>15032</code><br><sub>Lane, power and spin</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/15035.png" width="200" alt="The Sims Pool"><br><b>The Sims Pool</b> <code>15035</code><br><sub>Table, shots</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/1B200.png" width="200" alt="LOST"><br><b>LOST</b> <code>1B200</code><br><sub>Chapter 1, touch walking</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/1C300.png" width="200" alt="musika"><br><b>musika</b> <code>1C300</code><br><sub>Songs to the results screen</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/1D000.png" width="200" alt="Phase"><br><b>Phase</b> <code>1D000</code><br><sub>Soundtrack highway</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/20000.png" width="200" alt="Bomberman"><br><b>Bomberman</b> <code>20000</code><br><sub>Normal mode levels</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/20002.png" width="200" alt="Lode Runner"><br><b>Lode Runner</b> <code>20002</code><br><sub>Stage select, levels</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/22014.png" width="200" alt="CSI Miami"><br><b>CSI Miami</b> <code>22014</code><br><sub>Dialogue, tutorial</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/22020.png" width="200" alt="Asphalt 4"><br><b>Asphalt 4</b> <code>22020</code><br><sub>Race with HUD</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/22022.png" width="200" alt="Wonder Blocks"><br><b>Wonder Blocks</b> <code>22022</code><br><sub>Levels, score</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/23000.png" width="200" alt="Chalkboard Sports Baseball"><br><b>Chalkboard Sports Baseball</b> <code>23000</code><br><sub>Lineup, at-bat</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/25002.png" width="200" alt="Cake Mania 3"><br><b>Cake Mania 3</b> <code>25002</code><br><sub>Story, baking</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/33333.png" width="200" alt="Texas Hold'em 1.0"><br><b>Texas Hold'em 1.0</b> <code>33333</code><br><sub>Table, flop</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/33353.png" width="200" alt="Texas Hold'em 1.1"><br><b>Texas Hold'em 1.1</b> <code>33353</code><br><sub>Table, flop</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/50514.png" width="200" alt="Royal Solitaire"><br><b>Royal Solitaire</b> <code>50514</code><br><sub>Aces Up and variants</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/50533.png" width="200" alt="Sudoku"><br><b>Sudoku</b> <code>50533</code><br><sub>Tutorial, board</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/77777.png" width="200" alt="Mahjong 1.0"><br><b>Mahjong 1.0</b> <code>77777</code><br><sub>Board, 30 pairs cleared</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/88888.png" width="200" alt="Mini Golf 1.0"><br><b>Mini Golf 1.0</b> <code>88888</code><br><sub>Every course, score card</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/24000.png" width="200" alt="SONG SUMMONER"><br><b>SONG SUMMONER</b> <code>24000</code><br><sub>Story battles; saves persist</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/24002.png" width="200" alt="CRYSTAL DEFENDERS"><br><b>CRYSTAL DEFENDERS</b> <code>24002</code><br><sub>Stage select, placing units</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/15038.png" width="200" alt="Tiger Woods PGA TOUR"><br><b>Tiger Woods PGA TOUR</b> <code>15038</code><br><sub>Menus and the course</sub></td></tr>
</table>

### Partial (9)

Boots into menus or a first scene, with a rendering or input gap before full play.

<table>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/14008.png" width="200" alt="Tamagotchi Round the World"><br><b>Tamagotchi Round the World</b> <code>14008</code><br><sub>Mission 1; mission scene partly corrupt</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/66666.png" width="200" alt="Tetris 1.0"><br><b>Tetris 1.0</b> <code>66666</code><br><sub>Name entry (live GL); text missing under retail GL</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/66686.png" width="200" alt="Tetris 1.2"><br><b>Tetris 1.2</b> <code>66686</code><br><sub>Menus, controls screen</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/77770.png" width="200" alt="Mahjong 1.1"><br><b>Mahjong 1.1</b> <code>77770</code><br><sub>Menus</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/88908.png" width="200" alt="Mini Golf 1.1"><br><b>Mini Golf 1.1</b> <code>88908</code><br><sub>Menus</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/15042.png" width="200" alt="Trivial Pursuit"><br><b>Trivial Pursuit</b> <code>15042</code><br><sub>Menus, wheel board</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/21008.png" width="200" alt="Bubble Bash"><br><b>Bubble Bash</b> <code>21008</code><br><sub>Menus, island map</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/22000.png" width="200" alt="Pirates of the Caribbean"><br><b>Pirates of the Caribbean</b> <code>22000</code><br><sub>Title menu</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/15010.png" width="200" alt="Spore Origins"><br><b>Spore Origins</b> <code>15010</code><br><sub>Menus with garbled text, name entry</sub></td></tr>
</table>

### Name entry (5)

Boots and takes input; the generic tour driver could not confirm the name, so gameplay is unverified (a driver limit, not a known fault).

<table>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/15040.png" width="200" alt="Monopoly"><br><b>Monopoly</b> <code>15040</code><br><sub>Name entry</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/21000.png" width="200" alt="Brain Challenge"><br><b>Brain Challenge</b> <code>21000</code><br><sub>Name entry</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/21006.png" width="200" alt="Naval Battle"><br><b>Naval Battle</b> <code>21006</code><br><sub>Name entry</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/22010.png" width="200" alt="Mystery Mansion Pinball"><br><b>Mystery Mansion Pinball</b> <code>22010</code><br><sub>Name entry</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/25000.png" width="200" alt="Slyder Adventures"><br><b>Slyder Adventures</b> <code>25000</code><br><sub>Name entry</sub></td></tr>
</table>

### Not working (7)

Blank, stuck, corrupt or faulting.

<table>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/12104.png" width="200" alt="Peggle 1.1"><br><b>Peggle 1.1</b> <code>12104</code><br><sub>Dark-blue tint, no board</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/15036.png" width="200" alt="The Sims DJ"><br><b>The Sims DJ</b> <code>15036</code><br><sub>Guest fault after name entry</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/18000.png" width="200" alt="Sonic The Hedgehog"><br><b>Sonic The Hedgehog</b> <code>18000</code><br><sub>Scanline noise</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/21002.png" width="200" alt="Chess and Backgammon Classics"><br><b>Chess and Backgammon Classics</b> <code>21002</code><br><sub>Stuck on the title logo</sub></td></tr>
<tr><td align="center" valign="top" width="25%"><img src="docs/images/games/21004.png" width="200" alt="Block Breaker Deluxe"><br><b>Block Breaker Deluxe</b> <code>21004</code><br><sub>Mostly black play field</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/22012.png" width="200" alt="UNO"><br><b>UNO</b> <code>22012</code><br><sub>Blank after boot</sub></td><td align="center" valign="top" width="25%"><img src="docs/images/games/22018.png" width="200" alt="Real Soccer 2009"><br><b>Real Soccer 2009</b> <code>22018</code><br><sub>White-washed title, no progress</sub></td></tr>
</table>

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

## Credits

fliwheel builds on these projects:

- [clicky](https://github.com/daniel5151/clicky) by Daniel Prilik: the iPod
  emulator fliwheel started from, by way of the
  [`clickwheel-games` branch of its fork](https://github.com/xXJSONDeruloXx/clicky).
- [armv4t_emu](https://github.com/daniel5151/armv4t_emu) by Sean Purcell and
  Daniel Prilik: the ARM interpreter, vendored under `vendor/` (MIT).
- [ipod-emulator](https://github.com/siggifly/ipod-emulator) and `ipod-games` by
  siggifly: the full 5.5G firmware and RetailOS reference, and the `.ipg`, EAPP
  and game ABI research.
- [iPod Clickwheel Games Preservation Project](https://github.com/Olsro/ipodclickwheelgamespreservationproject)
  by Olsro: the title and version matrix.
- [wInd3x](https://github.com/freemyipod/wInd3x) (freemyipod),
  [Rockbox](https://github.com/Rockbox/rockbox) and
  [iPodLinux](https://github.com/iPodLinux/iPodLinux-SVN): hardware and
  firmware research on real iPods.
