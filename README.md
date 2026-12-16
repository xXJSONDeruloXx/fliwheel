# fliwheel

[![fliwheel in 40 seconds: the iPod menus, Peggle, save states, fast-forward and rewind in Zuma, nano colours on Sonic, PAC-MAN, Tetris, Cubis 2, Bejeweled, Asphalt 4, Mystery Mansion Pinball, and Apple's own iPod firmware playing Brick](docs/media/fliwheel-reel-4x5.webp)](docs/media/fliwheel-reel-4x5.mp4)

*40 seconds of fliwheel ([MP4](docs/media/fliwheel-reel-4x5.mp4)): the iPod menus, save states, fast-forward and rewind, nano housings, a run of games, and Apple's own iPod firmware.*

`fliwheel` runs iPod click-wheel games on the desktop. It loads a game's
executable, runs its ARM code, and stands in for the iPod's game runtime
(OpenGLES, audio, files, the click wheel) with high-level emulation.

## The app

Download fliwheel for Windows, macOS, Linux, Android or iPhone from the
[releases page](https://github.com/xXJSONDeruloXx/fliwheel/releases). fliwheel
ships no games and no keys: you bring the copies you own.

<p>
<img src="docs/images/app/desktop-library.jpg" width="49%" alt="The library on Windows">
<img src="docs/images/app/desktop-game.jpg" width="49%" alt="Peggle playing on the white housing">
<img src="docs/images/app/desktop-options.jpg" width="49%" alt="A game's options: model and wheel mode">
<img src="docs/images/app/desktop-pause.jpg" width="49%" alt="The pause menu">
<img src="docs/images/app/android-library.jpg" width="49%" alt="The library on an Android handheld">
<img src="docs/images/app/ipod-interface.jpg" width="49%" alt="The iPod interface: main menu and the game list with artwork">
</p>
<p>
<img src="docs/images/app/ipod-firmware.jpg" width="98%" alt="iPod Firmware: Apple's RetailOS main menu, Extras and the built-in Brick">
</p>

- **Adding games:** point it at a folder of game bundles, a copy of an iPod's
  `Games_RO`, or `.ipg` files from iTunes Media, or import files. Keys for
  purchased copies go in Settings; a banner says when any game needs one.
- **Music:** games that play your iPod's songs (musika, iQuiz) take them from
  the music folders in Settings: `.m4a`, `.mp3`, `.aac` and `.wav`, with their
  tags.
- **Library:** one tap or click plays a game; tap 5G or nano on a card to play
  that version. The ⋯ on a card (or right-click, long-press, Y) sets its model,
  wheel mode (Press, or Touch for games that read the finger's position) and
  save data.
- **Playing:** an on-screen click wheel (drag to turn, tap its buttons), the
  keyboard (Enter select, Backspace menu, arrows, Q/E turn, Esc pause menu) or a
  controller (A select, B menu, D-pad, shoulders or the right stick turn the
  wheel, Start pauses). In Touch mode the D-pad and the arrows touch that side
  of the wheel instead of clicking it, and Y is Play. Housings: the iPod's white and black, every iPod nano
  colour from the first generation to the seventh, or the screen alone. The
  pause menu and the device sleeping pause the game and its sound.
- **Updates:** the app checks GitHub for a newer release and offers it in the
  library (Settings → Software update) and the iPod menus (Settings → Software
  Update). Android installs the new APK through its own installer; Windows runs
  the new installer; macOS and Linux open the release page; on iPhone, install
  the new `.ipa` the way you installed the first.
- **iPod interface:** Settings → Interface → iPod swaps the library for an
  iPod's own menus, after the iPod nano's firmware, all driven by the click
  wheel (or the keyboard or a controller): Games with artwork and play counts
  (the centre plays, ⏭ opens a game's options, model, wheel and save states),
  Recently Played, Shuffle Games, and every setting, down to Reset Settings.
  On dual-screen handhelds the wheel sits on the second screen; the phone page
  uses it too.
- **Save states, rewind, fast-forward:** save and load from the pause menu, in
  a quick slot and eight more, each with a picture of the moment (F5 and F9
  for the quick slot). A state is the whole moment, the game's own save files
  included. Hold the rewind button on the device, R or a controller's left
  trigger to go back through the last stretch of play; hold F, Tab or the right
  trigger to fast-forward (2×, 4×, 8× or as fast as it goes, in Settings), or
  tap the fast-forward button to leave it on.
- **iPod Firmware:** Apple's own iPod software (RetailOS 1.3) running on an
  emulated iPod 5.5G, from the library or the iPod interface's main menu: the
  real menus, Clock, Calendar, Notes, Stopwatch, Screen Lock and the built-in
  Brick, Parachute, Solitaire and Music Quiz. The first start downloads the
  firmware from Apple (6.5 MB) and checks its SHA-256; the iPod's drive is a
  sparse 8 GiB file that takes about 15 MB. Quitting parks the iPod, so it
  picks up where you left it, and its clock follows the computer's. It runs on
  the machine from [ipod-emulator](https://github.com/siggifly/ipod-emulator),
  vendored in `vendor/ipod-emulator`; Settings can hide it. A computer can sync
  it like a real iPod (see
  [Sync an iPod with a computer](#sync-an-ipod-with-a-computer)).
- **iPod nano Firmware:** the iPod nano 3G's RetailOS 1.1.3 on fliwheel's own
  S5L8702 emulator (`n3g/`): its menus, Clocks, Calendars, Notes, Stopwatch and
  the built-in iPod Quiz, Klondike and Vortex. Apple shipped this OS encrypted,
  so it needs your own decrypted `osos-1.1.3.bin` (10,790,256 bytes) in a
  library folder; the first start then downloads the nano's firmware bundle from
  Apple (61 MB) for its drive. The first boot takes about 20 seconds; after that
  quitting parks the nano like the 5.5G. A computer can sync it like a real nano
  (see [Sync an iPod with a computer](#sync-an-ipod-with-a-computer)).
- **Android:** full screen, the handheld's own buttons and sticks work, and on
  dual-screen handhelds the game shows on the top screen with the wheel on the
  bottom one. Copy games to
  `Android/data/io.github.fliwheel/files/games` or import them from the app.
- **iPhone and iPad:** the `.ipa` is unsigned: install it with a sideloading
  tool (AltStore, SideStore, Sideloadly), which signs it with your Apple ID.
  Copy games to On My iPhone → fliwheel → Games in the Files app, and songs to
  its Music folder, or import them from the app.
- **Play on a phone:** Settings → Play on a phone serves the library to
  browsers on the same Wi-Fi.
- macOS builds are not notarised: the first time, right-click fliwheel and
  choose Open.

Build it yourself with `npm ci && npx tauri build` in `app/`
(`scripts/release/android.sh` for the APK, `scripts/release/ios.sh` on a Mac
for the IPA). The game database that sets each
title's defaults is [`runtime/games.toml`](runtime/games.toml).

## Games

A game bundle carries one executable per iPod: the **5G** build (platform 1,
the iPod with video) and, for 49 of the 63 titles, a **nano** build
(platforms 2 and 3: nano 3G, classic) that imports a different framework
table and is compiled for ARMv5. fliwheel runs both; select the nano build
with `FLIWHEEL_PLATFORM=2`.

**5G builds:** all 63 launch and **all 63 reach real gameplay**.
**nano builds:** support is new (2026-12-10); all 49 are
tested and **all 49 reach real gameplay**. Each card below shows
the 5G screenshot and, where tested, the nano one; every screenshot is a
frame fliwheel rendered itself.

The 5G status comes from the headed tour of 2026-12-10
([report](docs/game_tests/20261210_ipod_games_tour.md),
[contact sheets](docs/evidence/20261210_play)) and the title-specific runs
since ([matrix](docs/game_tests/20261208_matrix.md),
[AsyncFileIO fixes](docs/game_tests/20261210_retail_path_ops.md)). Vortex,
Vortex Demo and PAC-MAN 1.0 need the live-GL options shown under
[Quick start](#quick-start).

### Playable (63)

The 5G build reaches real gameplay.

<table>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/11002.png" width="150" alt="iQuiz 5G"><br><b>iQuiz</b> <code>11002</code><br><sub><b>5G:</b> Questions, scoring, last score<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/11070.png" width="150" alt="SAT Prep Reading 2008 5G"> <img src="docs/images/games/11070_nano.png" width="150" alt="SAT Prep Reading 2008 nano"><br><b>SAT Prep Reading 2008</b> <code>11070</code><br><sub><b>5G:</b> Timed sections<br><b>nano:</b> playable, Reading passage</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/11071.png" width="150" alt="SAT Prep Writing 2008 5G"> <img src="docs/images/games/11071_nano.png" width="150" alt="SAT Prep Writing 2008 nano"><br><b>SAT Prep Writing 2008</b> <code>11071</code><br><sub><b>5G:</b> Sections, overview, results<br><b>nano:</b> playable, Sentence errors</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/11072.png" width="150" alt="SAT Prep Mathematics 2008 5G"> <img src="docs/images/games/11072_nano.png" width="150" alt="SAT Prep Mathematics 2008 nano"><br><b>SAT Prep Mathematics 2008</b> <code>11072</code><br><sub><b>5G:</b> Sections, answers<br><b>nano:</b> playable, Algebra question</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/11800.png" width="150" alt="Reversi 5G"> <img src="docs/images/games/11800_nano.png" width="150" alt="Reversi nano"><br><b>Reversi</b> <code>11800</code><br><sub><b>5G:</b> Board, timer, scores<br><b>nano:</b> playable, Board, timer, scores</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/11802.png" width="150" alt="Chinese Checkers 5G"> <img src="docs/images/games/11802_nano.png" width="150" alt="Chinese Checkers nano"><br><b>Chinese Checkers</b> <code>11802</code><br><sub><b>5G:</b> Board, timer<br><b>nano:</b> playable, Board, timer</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/12100.png" width="150" alt="Bejeweled 1.1 5G"> <img src="docs/images/games/12100_nano.png" width="150" alt="Bejeweled 1.1 nano"><br><b>Bejeweled 1.1</b> <code>12100</code><br><sub><b>5G:</b> Hint, gem selector<br><b>nano:</b> playable, Gem board</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/55555.png" width="150" alt="Bejeweled 1.0 5G"><br><b>Bejeweled 1.0</b> <code>55555</code><br><sub><b>5G:</b> Hint, gem selector<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/12102.png" width="150" alt="Zuma 1.1 5G"> <img src="docs/images/games/12102_nano.png" width="150" alt="Zuma 1.1 nano"><br><b>Zuma 1.1</b> <code>12102</code><br><sub><b>5G:</b> Level 1-1<br><b>nano:</b> playable, Level 1-1, ball chain</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/44444.png" width="150" alt="Zuma 1.0 5G"><br><b>Zuma 1.0</b> <code>44444</code><br><sub><b>5G:</b> Level 1-1, combos<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/12345.png" width="150" alt="Vortex 5G"><br><b>Vortex</b> <code>12345</code><br><sub><b>5G:</b> Tunnel, lives, score (live GL)<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/12346.png" width="150" alt="Vortex Demo 5G"><br><b>Vortex Demo</b> <code>12346</code><br><sub><b>5G:</b> Tunnel, lives, score (live GL)<br><b>nano:</b> no nano build</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/13100.png" width="150" alt="Cubis 2 5G"> <img src="docs/images/games/13100_nano.png" width="150" alt="Cubis 2 nano"><br><b>Cubis 2</b> <code>13100</code><br><sub><b>5G:</b> Level running, coloured cubes<br><b>nano:</b> playable, Level running, cubes</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/14003.png" width="150" alt="Pole Position Remix 5G"> <img src="docs/images/games/14003_nano.png" width="150" alt="Pole Position Remix nano"><br><b>Pole Position Remix</b> <code>14003</code><br><sub><b>5G:</b> Race, timer, lap<br><b>nano:</b> playable, Race start, track</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/14005.png" width="150" alt="Ms. PAC-MAN Demo 5G"><br><b>Ms. PAC-MAN Demo</b> <code>14005</code><br><sub><b>5G:</b> Maze, ghosts, score<br><b>nano:</b> no nano build</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/14024.png" width="150" alt="Ms. PAC-MAN 1.2 5G"> <img src="docs/images/games/14024_nano.png" width="150" alt="Ms. PAC-MAN 1.2 nano"><br><b>Ms. PAC-MAN 1.2</b> <code>14024</code><br><sub><b>5G:</b> Maze, ghosts, score<br><b>nano:</b> playable, Maze, ghosts, score</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/14020.png" width="150" alt="PAC-MAN 1.1 5G"> <img src="docs/images/games/14020_nano.png" width="150" alt="PAC-MAN 1.1 nano"><br><b>PAC-MAN 1.1</b> <code>14020</code><br><sub><b>5G:</b> Maze, ghosts, score<br><b>nano:</b> playable, Maze, ghosts, score</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/AAAAA.png" width="150" alt="PAC-MAN 1.0 5G"><br><b>PAC-MAN 1.0</b> <code>AAAAA</code><br><sub><b>5G:</b> Maze, ghosts, score (live GL)<br><b>nano:</b> no nano build</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/14006.png" width="150" alt="Star Trigon 5G"> <img src="docs/images/games/14006_nano.png" width="150" alt="Star Trigon nano"><br><b>Star Trigon</b> <code>14006</code><br><sub><b>5G:</b> Trigon hopping<br><b>nano:</b> playable, Tutorial level</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/15012.png" width="150" alt="Scrabble 5G"> <img src="docs/images/games/15012_nano.png" width="150" alt="Scrabble nano"><br><b>Scrabble</b> <code>15012</code><br><sub><b>5G:</b> Board, rack<br><b>nano:</b> playable, Board, tile rack</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/15014.png" width="150" alt="Yahtzee 5G"> <img src="docs/images/games/15014_nano.png" width="150" alt="Yahtzee nano"><br><b>Yahtzee</b> <code>15014</code><br><sub><b>5G:</b> Dice, scorecard<br><b>nano:</b> playable, Dice roll</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/15032.png" width="150" alt="The Sims Bowling 5G"> <img src="docs/images/games/15032_nano.png" width="150" alt="The Sims Bowling nano"><br><b>The Sims Bowling</b> <code>15032</code><br><sub><b>5G:</b> Lane, power and spin<br><b>nano:</b> playable, Lane, aiming</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/15035.png" width="150" alt="The Sims Pool 5G"> <img src="docs/images/games/15035_nano.png" width="150" alt="The Sims Pool nano"><br><b>The Sims Pool</b> <code>15035</code><br><sub><b>5G:</b> Table, shots<br><b>nano:</b> playable, Table, cue</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/15040.png" width="150" alt="Monopoly 5G"> <img src="docs/images/games/15040_nano.png" width="150" alt="Monopoly nano"><br><b>Monopoly</b> <code>15040</code><br><sub><b>5G:</b> Board, dice, cards<br><b>nano:</b> playable, Board, dice, income tax</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/15042.png" width="150" alt="Trivial Pursuit 5G"> <img src="docs/images/games/15042_nano.png" width="150" alt="Trivial Pursuit nano"><br><b>Trivial Pursuit</b> <code>15042</code><br><sub><b>5G:</b> Board, questions<br><b>nano:</b> playable, Board, category question</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/1B200.png" width="150" alt="LOST 5G"><br><b>LOST</b> <code>1B200</code><br><sub><b>5G:</b> Chapter 1, touch walking<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/1C300.png" width="150" alt="musika 5G"><br><b>musika</b> <code>1C300</code><br><sub><b>5G:</b> Songs to the results screen<br><b>nano:</b> no nano build</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/1D000.png" width="150" alt="Phase 5G"> <img src="docs/images/games/1D000_nano.png" width="150" alt="Phase nano"><br><b>Phase</b> <code>1D000</code><br><sub><b>5G:</b> Soundtrack highway<br><b>nano:</b> playable, Song running, targets</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/20000.png" width="150" alt="Bomberman 5G"> <img src="docs/images/games/20000_nano.png" width="150" alt="Bomberman nano"><br><b>Bomberman</b> <code>20000</code><br><sub><b>5G:</b> Normal mode levels<br><b>nano:</b> playable, Arena, bombs, score</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/20002.png" width="150" alt="Lode Runner 5G"> <img src="docs/images/games/20002_nano.png" width="150" alt="Lode Runner nano"><br><b>Lode Runner</b> <code>20002</code><br><sub><b>5G:</b> Stage select, levels<br><b>nano:</b> playable, Stage 1</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/21000.png" width="150" alt="Brain Challenge 5G"> <img src="docs/images/games/21000_nano.png" width="150" alt="Brain Challenge nano"><br><b>Brain Challenge</b> <code>21000</code><br><sub><b>5G:</b> Tests: balance, arithmetic<br><b>nano:</b> playable, Intro, user, coach selection (2D sprites)</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/21006.png" width="150" alt="Naval Battle 5G"> <img src="docs/images/games/21006_nano.png" width="150" alt="Naval Battle nano"><br><b>Naval Battle</b> <code>21006</code><br><sub><b>5G:</b> Tutorial battle, placing ships<br><b>nano:</b> playable, Naval training</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/21008.png" width="150" alt="Bubble Bash 5G"> <img src="docs/images/games/21008_nano.png" width="150" alt="Bubble Bash nano"><br><b>Bubble Bash</b> <code>21008</code><br><sub><b>5G:</b> Level 1-1, shooting bubbles<br><b>nano:</b> playable, Bubble Island map</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/22010.png" width="150" alt="Mystery Mansion Pinball 5G"> <img src="docs/images/games/22010_nano.png" width="150" alt="Mystery Mansion Pinball nano"><br><b>Mystery Mansion Pinball</b> <code>22010</code><br><sub><b>5G:</b> Table in play<br><b>nano:</b> playable, Table tour</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/22014.png" width="150" alt="CSI Miami 5G"> <img src="docs/images/games/22014_nano.png" width="150" alt="CSI Miami nano"><br><b>CSI Miami</b> <code>22014</code><br><sub><b>5G:</b> Dialogue, tutorial<br><b>nano:</b> playable, First case intro</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/22020.png" width="150" alt="Asphalt 4 5G"> <img src="docs/images/games/22020_nano.png" width="150" alt="Asphalt 4 nano"><br><b>Asphalt 4</b> <code>22020</code><br><sub><b>5G:</b> Race with HUD<br><b>nano:</b> playable, Race</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/22022.png" width="150" alt="Wonder Blocks 5G"> <img src="docs/images/games/22022_nano.png" width="150" alt="Wonder Blocks nano"><br><b>Wonder Blocks</b> <code>22022</code><br><sub><b>5G:</b> Levels, score<br><b>nano:</b> playable, First level</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/23000.png" width="150" alt="Chalkboard Sports Baseball 5G"> <img src="docs/images/games/23000_nano.png" width="150" alt="Chalkboard Sports Baseball nano"><br><b>Chalkboard Sports Baseball</b> <code>23000</code><br><sub><b>5G:</b> Lineup, at-bat<br><b>nano:</b> playable, Starting defense</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/24000.png" width="150" alt="SONG SUMMONER 5G"> <img src="docs/images/games/24000_nano.png" width="150" alt="SONG SUMMONER nano"><br><b>SONG SUMMONER</b> <code>24000</code><br><sub><b>5G:</b> Story battles; saves persist<br><b>nano:</b> playable, First battle</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/24002.png" width="150" alt="CRYSTAL DEFENDERS 5G"> <img src="docs/images/games/24002_nano.png" width="150" alt="CRYSTAL DEFENDERS nano"><br><b>CRYSTAL DEFENDERS</b> <code>24002</code><br><sub><b>5G:</b> Stage select, placing units<br><b>nano:</b> playable, Wave 1 field</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/15038.png" width="150" alt="Tiger Woods PGA TOUR 5G"> <img src="docs/images/games/15038_nano.png" width="150" alt="Tiger Woods PGA TOUR nano"><br><b>Tiger Woods PGA TOUR</b> <code>15038</code><br><sub><b>5G:</b> Menus and the course<br><b>nano:</b> playable, Pebble Beach hole 1</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/25000.png" width="150" alt="Slyder Adventures 5G"> <img src="docs/images/games/25000_nano.png" width="150" alt="Slyder Adventures nano"><br><b>Slyder Adventures</b> <code>25000</code><br><sub><b>5G:</b> Levels in play<br><b>nano:</b> playable, Exploration level</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/25002.png" width="150" alt="Cake Mania 3 5G"> <img src="docs/images/games/25002_nano.png" width="150" alt="Cake Mania 3 nano"><br><b>Cake Mania 3</b> <code>25002</code><br><sub><b>5G:</b> Story, baking<br><b>nano:</b> playable, Story intro</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/33333.png" width="150" alt="Texas Hold'em 1.0 5G"><br><b>Texas Hold'em 1.0</b> <code>33333</code><br><sub><b>5G:</b> Table, flop<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/33353.png" width="150" alt="Texas Hold'em 1.1 5G"> <img src="docs/images/games/33353_nano.png" width="150" alt="Texas Hold'em 1.1 nano"><br><b>Texas Hold'em 1.1</b> <code>33353</code><br><sub><b>5G:</b> Table, flop<br><b>nano:</b> playable, Table, blinds, chips</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/50514.png" width="150" alt="Royal Solitaire 5G"><br><b>Royal Solitaire</b> <code>50514</code><br><sub><b>5G:</b> Aces Up and variants<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/50533.png" width="150" alt="Sudoku 5G"> <img src="docs/images/games/50533_nano.png" width="150" alt="Sudoku nano"><br><b>Sudoku</b> <code>50533</code><br><sub><b>5G:</b> Tutorial, board<br><b>nano:</b> playable, Puzzle, cursor</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/66686.png" width="150" alt="Tetris 1.2 5G"> <img src="docs/images/games/66686_nano.png" width="150" alt="Tetris 1.2 nano"><br><b>Tetris 1.2</b> <code>66686</code><br><sub><b>5G:</b> Falling pieces<br><b>nano:</b> playable, Marathon, pieces falling</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/77777.png" width="150" alt="Mahjong 1.0 5G"><br><b>Mahjong 1.0</b> <code>77777</code><br><sub><b>5G:</b> Board, 30 pairs cleared<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/88888.png" width="150" alt="Mini Golf 1.0 5G"><br><b>Mini Golf 1.0</b> <code>88888</code><br><sub><b>5G:</b> Every course, score card<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/14008.png" width="150" alt="Tamagotchi Round the World 5G"> <img src="docs/images/games/14008_nano.png" width="150" alt="Tamagotchi Round the World nano"><br><b>Tamagotchi Round the World</b> <code>14008</code><br><sub><b>5G:</b> Mission 1, Get Ready<br><b>nano:</b> playable, Mission 1</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/66666.png" width="150" alt="Tetris 1.0 5G"><br><b>Tetris 1.0</b> <code>66666</code><br><sub><b>5G:</b> Marathon, level, goal, score<br><b>nano:</b> no nano build</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/77770.png" width="150" alt="Mahjong 1.1 5G"> <img src="docs/images/games/77770_nano.png" width="150" alt="Mahjong 1.1 nano"><br><b>Mahjong 1.1</b> <code>77770</code><br><sub><b>5G:</b> Emperor challenge layout<br><b>nano:</b> playable, Tile layout</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/88908.png" width="150" alt="Mini Golf 1.1 5G"> <img src="docs/images/games/88908_nano.png" width="150" alt="Mini Golf 1.1 nano"><br><b>Mini Golf 1.1</b> <code>88908</code><br><sub><b>5G:</b> Hole 1, putting<br><b>nano:</b> playable, Hole 1, putting</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/22000.png" width="150" alt="Pirates of the Caribbean 5G"> <img src="docs/images/games/22000_nano.png" width="150" alt="Pirates of the Caribbean nano"><br><b>Pirates of the Caribbean</b> <code>22000</code><br><sub><b>5G:</b> At sea, ship<br><b>nano:</b> playable, At sea, ship</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/15010.png" width="150" alt="Spore Origins 5G"> <img src="docs/images/games/15010_nano.png" width="150" alt="Spore Origins nano"><br><b>Spore Origins</b> <code>15010</code><br><sub><b>5G:</b> Primordial Ooze, tutorial<br><b>nano:</b> playable, Primordial Ooze, tutorial</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/12104.png" width="150" alt="Peggle 1.1 5G"> <img src="docs/images/games/12104_nano.png" width="150" alt="Peggle 1.1 nano"><br><b>Peggle 1.1</b> <code>12104</code><br><sub><b>5G:</b> Stage one, pegs, shots<br><b>nano:</b> playable, Stage one, pegs</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/15036.png" width="150" alt="The Sims DJ 5G"> <img src="docs/images/games/15036_nano.png" width="150" alt="The Sims DJ nano"><br><b>The Sims DJ</b> <code>15036</code><br><sub><b>5G:</b> Club, first gig<br><b>nano:</b> playable, DJ created, Pleasantview intro</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/18000.png" width="150" alt="Sonic The Hedgehog 5G"> <img src="docs/images/games/18000_nano.png" width="150" alt="Sonic The Hedgehog nano"><br><b>Sonic The Hedgehog</b> <code>18000</code><br><sub><b>5G:</b> Green Hill, tutorial<br><b>nano:</b> playable, Green Hill, tutorial</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/21002.png" width="150" alt="Chess and Backgammon Classics 5G"> <img src="docs/images/games/21002_nano.png" width="150" alt="Chess and Backgammon Classics nano"><br><b>Chess and Backgammon Classics</b> <code>21002</code><br><sub><b>5G:</b> Board vs CPU, clocks<br><b>nano:</b> playable, Chess board vs CPU</sub></td></tr>
<tr><td align="center" valign="top" width="33%"><img src="docs/images/games/21004.png" width="150" alt="Block Breaker Deluxe 5G"> <img src="docs/images/games/21004_nano.png" width="150" alt="Block Breaker Deluxe nano"><br><b>Block Breaker Deluxe</b> <code>21004</code><br><sub><b>5G:</b> Bricks, ball, paddle<br><b>nano:</b> playable, Bricks, ball, bonuses</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/22012.png" width="150" alt="UNO 5G"> <img src="docs/images/games/22012_nano.png" width="150" alt="UNO nano"><br><b>UNO</b> <code>22012</code><br><sub><b>5G:</b> Card table, hands<br><b>nano:</b> playable, Card table</sub></td><td align="center" valign="top" width="33%"><img src="docs/images/games/22018.png" width="150" alt="Real Soccer 2009 5G"> <img src="docs/images/games/22018_nano.png" width="150" alt="Real Soccer 2009 nano"><br><b>Real Soccer 2009</b> <code>22018</code><br><sub><b>5G:</b> Match running, pitch, players<br><b>nano:</b> playable, Kick-off, formation</sub></td></tr>
</table>

### Partial (0)

Boots into menus or a first scene, with a rendering or input gap before full play.

<table>
</table>

### Not working (0)

Blank, stuck, corrupt or faulting.

<table>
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

## Play on a phone (local network)

`fliwheel-web` serves the library to any browser on the same Wi-Fi. The PC runs
the games; the phone gets an iPod classic with the game list on its screen, a
click wheel (drag to scroll, tap MENU / ⏮ / ⏭ / ⏯, hold for long presses) and
the game's music and effects.

```sh
cargo run --release -p fliwheel-desktop --bin fliwheel-web -- --library "<folder of game bundles>"
```

It prints the address to open (e.g. `http://192.168.0.109:8080/`). Pick a game
with the wheel or by tapping it, choose 5G or nano under the artwork, and press
the centre button. **◀ Games** returns to the list; **◐** switches between the
white and black iPod. In Safari, Share → Add to Home Screen gives it the whole
screen. The page uses port 8080 and its stream 8081: allow both through the
PC's firewall the first time Windows asks.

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
times the guest reaches that PC. `state save|load N` keeps save states in
memory and `statefile save|load PATH` in files: with `FLIWHEEL_VIRTUAL_CLOCK=1`
a run continued from a state repeats the original frame for frame. It works
headed and `--headless`.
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
built from the `.m4a`/`.mp3`/`.aac`/`.wav` files in the folders under
Settings, Music, and the folders inside them, or the title's own bundled songs
when there are none. Titles, artists, albums and genres come from the files'
iTunes or ID3 tags, and video files are left out. On Android, songs copied over
USB to the app's own `Android/data/io.github.fliwheel/files/music` folder are
always used; adding the device's Music folder asks for permission to read audio
files. On iPhone, songs go in fliwheel's Music folder in the Files app (the
Apple Music library itself is not readable as files). Copy-protected `.m4p`
purchases can't play. `FLIWHEEL_MUSIC_DIR` (one or
more folders, separated like `PATH`) adds folders from the command line. The
songs a game picks play through the page's audio. `FLIWHEEL_MUSIC_FORCE_MS=<ms>` reports every track as that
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

## Sync an iPod with a computer

While fliwheel runs, it offers its emulated iPods as USB devices over USB/IP on
`127.0.0.1:3241` (`FLIWHEEL_USBIP` sets another address, `off` turns it off):
the iPod 5.5G on bus `1-2` and the iPod nano 3G on `1-1`, each once its drive
exists. Attached, each is the iPod a computer expects: Apple's USB ids, the
drive in the iPod's own block size, and the SysInfoExtended and serial number
that sync tools read to identify it, with the FireWire GUID its firmware runs
under. The 5.5G is a MA450 on firmware 1.3 (updater family 25), the nano an
8 GB MA980 on 1.1.3 (family 26). An iPod pauses in fliwheel while a computer
has it, and boots afresh after the computer ejects it, as a real one does after
a sync.

- **Windows:** install [usbip-win2](https://github.com/vadimgrn/usbip-win2),
  then run `usbip --tcp-port 3241 attach -r 127.0.0.1 -b 1-2` (`-b 1-1` for the
  nano). The iPod shows up as the removable drive IPOD; eject it with Safely
  Remove.
- **Linux:** `sudo modprobe vhci-hcd`, then
  `sudo usbip --tcp-port 3241 attach -r 127.0.0.1 -b 1-2`; after unmounting,
  eject it (`eject /dev/sdX`) and `sudo usbip detach -p <port>` (`usbip port`
  lists it).

With it attached, [iOpenPod](https://github.com/TheRealSavi/iOpenPod) (2.1 or
later) sees an iPod 5.5th Gen or an iPod nano 3rd Gen, and its Games page
installs the
[Clickwheel Games Preservation Project](https://github.com/Olsro/ipodclickwheelgamespreservationproject)'s
games as they are, still encrypted, together with the authorization store that
unlocks them for this iPod's GUID. Eject, start the iPod Firmware or the iPod
nano Firmware, and the games are under Extras → Games; the emulated iPod
decrypts them with Apple's own FairPlay code, as a real one does. The first
boot after a sync shows a white screen for about a minute while RetailOS sets
up FairPlay for the synced library.

Synced this way from iOpenPod 2.1.4, the 5.5G takes all 56 of the project's
titles for it (the 49 shared with the nano and the 5G-only ones such as LOST,
musika, Royal Solitaire and Vortex), and every one tried plays. The nano takes
its 49, and all of them play.
RetailOS keeps its settings in memory and the app parks it rather than turning
it off, so after a sync the 5.5G asks for its language again.

A game played once this way also plays on its own, without the firmware and
without keys: when the 5.5G's FairPlay decrypts a synced game, fliwheel copies
it off the drive with the decrypted executable into
`imported/From the iPod` in its data folder, and the library lists that copy
in place of any encrypted one.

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
