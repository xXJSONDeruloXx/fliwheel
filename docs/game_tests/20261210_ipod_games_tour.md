# Headed tour of the "iPod Games Decrypted" set, 2026-12-10

Corpus: `C:\Users\kurt\Desktop\iPod Games Decrypted` (67 folders, 64 distinct bundles after dropping the three `copy 2`
duplicates; 63 launched below, one folder is the zip). Every title was launched **headed** (real window, audio on) with
`eapp <bundle> --control 127.0.0.1:PORT` and the keys in `%APPDATA%\fliwheel\keys.txt`, driven by
[`scripts/control/tour.py`](../../scripts/control/tour.py). Two passes, three games at a time:

1. **tour** (`TOUR_MODE=tour`): wait 450 frames, then 10 rounds of Action, a wheel nudge and a Down press, one screenshot
   per round. Shows the boot path and name entry. [`20261210_tour`](../evidence/20261210_tour) (`overview_N.png`, one
   `<ID>/sheet.png` per game).
2. **play** (`TOUR_MODE=play`): the same boot, then the wheel back to the tick, Action to confirm the name, and Action
   through the menus into the game. [`20261210_play`](../evidence/20261210_play).

`20261210_tour_livegl` re-runs six titles with the live-GL environment (`FLIWHEEL_EXPERIMENTAL_GL_HLE`, `GL_GATE_B`,
`GL_LIVE_CONTINUOUS`, `GL_PRESENT_VFLIP`), which Vortex 1.0, Tetris 1.0 and PAC-MAN 1.0 need (all-green frames without it).
The individual frames were dropped to keep the repository small; the sheets hold every captured frame.

## Fixes made for this run

- Headed audio crashed Bomberman: rodio's symphonia decoder panics ("Seek errors should not occur during
  initialization") on its `.m4a` music and the release profile aborted on panic. `decode_audio` in
  `desktop/src/bin/eapp.rs` now catches that and skips the asset, and `[profile.release]` uses `panic = "unwind"` so the
  catch can work. Bomberman now boots, confirms its name and plays.

## Results

"Played" = reached real gameplay in the play pass. "Menus" = past name entry into menus or tutorials.
"Name entry" = the generic input did not get past the name screen (a limit of the generic driver, not evidence of a fault).

| ID | Title | Result |
| --- | --- | --- |
| 11002 | iQuiz | Played (questions, scoring, last score) |
| 11070 / 11071 / 11072 | SAT Prep Reading / Writing / Math | Played (timed sections, overview, results) |
| 11800 | Reversi | Played (board, timer, scores) |
| 11802 | Chinese Checkers | Played |
| 12100 / 55555 | Bejeweled 1.1 / 1.0 | Played (hint, gem selector) |
| 12102 / 44444 | Zuma 1.1 / 1.0 | Played (level 1-1, combo score) |
| 12104 | Peggle 1.1 | **Fault in rendering**: name-entry layer visible only as a dark-blue tint, no board reached (retail and live GL) |
| 12345 / 12346 | Vortex / Vortex Demo | Played (tunnel, lives, score) under live GL |
| 13100 | Cubis 2 | Played (level brief "Remove 52 cubes") |
| 14003 | Pole Position Remix | Played (race, timer, lap) |
| 14005 / 14024 | Ms. PAC-MAN Demo / 1.2 | Played (maze, ghosts, score) |
| 14006 | Star Trigon | Played (trigon hopping) |
| 14008 | Tamagotchi Round the World | Played (Mission 1); some rendering corruption in the mission scene |
| 14020 / AAAAA | PAC-MAN 1.1 / 1.0 | Played (stage 1, "Player One Ready") |
| 15010 | Spore Origins | Gameplay seen in the first pass (cell arena, health hearts); main menu text is garbled; stuck on name entry in the play pass |
| 15012 | Scrabble | Played (board, rack) |
| 15014 | Yahtzee | Played (dice, scorecard) |
| 15032 / 15035 | The Sims Bowling / Pool | Played (lane, table) |
| 15036 | The Sims DJ | Menus and name entry in the first pass; **guest fault** after confirming the name (`FatalMemException`, byte write to `0x00000001` at pc `0x18014be4`, reproducible with the play pass) |
| 15038 | Tiger Woods PGA TOUR | **Blank** (flat dark-blue clear colour), nothing drawn after boot, live GL and retail |
| 15040 | Monopoly | Name entry only |
| 15042 | Trivial Pursuit | Menus (name entry, wheel board "Did You Know?") |
| 18000 | Sonic The Hedgehog | **Garbled** (scanline noise over the title, name entry text readable) |
| 1B200 | LOST | Menus/name entry; the first pass reached chapter 1 and the touch-walking tutorial |
| 1C300 | musika | Intro, name entry, tutorial; after that the play pass shows empty purple panels (inputs do not match its flow) |
| 1D000 | Phase | Played (soundtrack, highway, hearts) |
| 20000 | Bomberman | Played (NORMAL MODE levels) |
| 20002 | Lode Runner | Played (stage select, level) |
| 21000 | Brain Challenge | Name entry |
| 21002 | Chess and Backgammon Classics | **Stuck on its title logo** through both passes |
| 21004 | Block Breaker Deluxe | Menus, then a mostly black frame with only timer/score and dialogue art: **rendering incomplete** |
| 21006 | Naval Battle | Name entry |
| 21008 | Bubble Bash | Menus (Bubble Island map) |
| 22000 | Pirates Of The Caribbean | Title menu only; the generic input does not leave it |
| 22010 | Mystery Mansion Pinball | Name entry |
| 22012 | UNO | **Blank** (flat dark-blue clear colour), live GL and retail |
| 22014 | CSI Miami | Played (menu, dialogue, tutorial) |
| 22018 | Real Soccer 2009 | **White-washed** title art, never advances |
| 22020 | Asphalt 4 | Played (menu, race with HUD) |
| 22022 | Wonder Blocks | Played (levels, score, stars) |
| 23000 | Chalkboard Sports Baseball | Played (lineup, field, at-bat) |
| 24000 | SONG SUMMONER | **"Updating Settings…" with grey placeholder panels**, no progress |
| 24002 | CRYSTAL DEFENDERS | **Blank gradient** with only the status icons |
| 25000 | Slyder Adventures | Name entry |
| 25002 | Cake Mania 3 | Played (story, baking tutorial) |
| 33333 / 33353 | Texas Hold'em 1.0 / 1.1 | Played (table, flop) |
| 50514 | Royal Solitaire | Played (Aces Up) |
| 50533 | Sudoku | Played (tutorial, board) |
| 66666 | Tetris 1.0 | Name entry under live GL (garbled letter strip, a known state) |
| 66686 | Tetris 1.2 | Menus (controls screen) |
| 77770 / 77777 | Mahjong 1.1 / 1.0 | Menus (play menu) |
| 88888 / 88908 | Mini Golf 1.0 / 1.1 | Menus (game modes) |

## Open problems found

1. Blank or stuck at boot: Tiger Woods (15038), UNO (22012), Peggle (12104), Song Summoner (24000), Crystal Defenders
   (24002), Chess and Backgammon Classics (21002), Real Soccer 2009 (22018).
2. Corrupt rendering: Sonic (18000), Spore Origins menu (15010), Block Breaker Deluxe (21004), Tamagotchi mission scene.
3. Guest fault: The Sims DJ (15036) after name entry.
4. Name entry in several titles needs a title-specific confirm (wheel to the tick), so the generic play pass does not
   show their gameplay: Monopoly, Brain Challenge, Naval Battle, Pinball, Slyder, Mahjong, Mini Golf, LOST, Spore.
