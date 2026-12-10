# AsyncFileIO #4/#5, op bytes and the user area: Song Summoner, Crystal Defenders, Tiger Woods

Date: 2026-12-10
Host: Windows 11, `target/release/eapp` (headless, lockstep control channel)
Corpus: `iPod Games Decrypted` (63 bundles)

## Symptoms

| title | before |
| --- | --- |
| SONG SUMMONER `24000` | "Updating Settings..." over grey placeholder panels, forever |
| CRYSTAL DEFENDERS `24002` | Square Enix logo, then a blank gradient with only the status icons |
| Tiger Woods PGA TOUR `15038` | blank dark-blue screen after boot |

## Cause

All three call `AsyncFileIO #5`, which the retail model did not implement, so
no completion was ever queued and the games waited on it forever.

Song Summoner's file layer (decrypted image dumped through the control
channel's `peek`) makes the contract plain:

- `0x1806e70c` allocates the usual 0x3c-byte request (`0x1806fe0c`), sets op
  byte `+0x04` = 8, tags it with its own request id (`+0x30`), submits
  `#5(area, path, req)` and, on completion, hands only the status `+0x20`
  (and the id) to the caller's callback (`0x1806e7b8`).
- Song Summoner and Crystal Defenders ask it of `/userdata`, Bubble Bash of
  `save.dat`/`option.dat`, Tiger Woods of `options.dat`/`saves.dat`: it is
  "does this file exist".

Once #5 completed, Song Summoner reached User ID entry, but a relaunch asked
for the User ID again: nothing had been saved. The save goes through
`#4(area, path, req)` with op byte 7 and the data at `+0x14`/`+0x18`
(`/userdata` 156 bytes, `S0000000001.bin` and `S0100000001.bin` 40152 bytes
each). The model treated #4 as a no-op.

## Two wrong assumptions in the model

1. **Open mode 1 is the user area, not a write.** 57 of the 63 titles open
   their saves and settings with mode 1 (list in the sweep below), and read
   them back through it. The model made every mode-1 file that did not look
   like a save (`*.sav`, `savefile.dat`, ...) a write target: a later read
   wrote the game's empty buffer over the file, and an open carrying a
   buffer wrote it out at once. That is what left 21 all-zero "saves" in the
   test library (Tamagotchi's `settings.bin` and `game.bin` are 523264 zero
   bytes, the size of its load buffer).
2. **Op 3 is the read.** The model called op 4 `OP_READ` and chose the
   direction by open mode. In a sweep of all 63 titles (900 frames, then a
   play pass) every resource load is op 3 (4517 transfers), op 5 is seek
   (1909), and op 4 never appears. Song Summoner's own layer picks op
   3 for a file opened to read (that path alone checks position against size,
   `0x1806efe0`) and op 4 otherwise (`0x1806f06c`), and its read API
   (`0x1806e8f0`) builds op 3. siggifly's machine reads the RetailOS table as
   op 3 = write, but keeps that behind `EAPP_OP3_WRITES` (off) because the
   titles read with op 3.

## Change (`core/src/sys/eapp/retail_io.rs`)

| entry | now |
| --- | --- |
| `#5(area, path, req)` | status 0 when the file exists (save area or bundle), otherwise failure; completion queued |
| `#4(area, path, req)`, op 7 | writes `[+0x14]`/`[+0x18]` as the whole file in the save area, size at `+0x24`; other ops stay the generic operation |
| `#2` | direction by op byte: 4 writes, 5 seeks, anything else reads |
| open, mode 1 | the save area copy if the game wrote one, else the bundle's file (shipped defaults), else an empty file; never written at open |
| any write | lands in the save area, never in the bundle (copy on first write) |

`FLIWHEEL_IO_TRACE=1` now also prints the path, the request bytes and, for
`#2`, the file name and area.

## Results

| title | now |
| --- | --- |
| SONG SUMMONER `24000` | User ID entry, title menu, New Game, story, isometric battlefield with dialogue; the User ID and save slots persist, a relaunch goes straight to the menu |
| CRYSTAL DEFENDERS `24002` | User ID, title, W1 menu, stage select, map, unit menu, a Soldier placed on the field |
| Tiger Woods PGA TOUR `15038` | main menu (Quick Start ... Records), then a course with the swing meter |
| Bubble Bash `21008` | unchanged (title, Bubble Island map) |

Frames: [`docs/evidence/20261210_square_enix_io/`](../evidence/20261210_square_enix_io/).

Regression check: all 63 titles run 600 frames headless without a fault, and
every screen matches the previous build except Ms. PAC-MAN (both builds),
PAC-MAN 1.1 and Tamagotchi. Those four had all-zero "saves" left by the old
write-at-open; read back correctly, Tamagotchi reported "could not load the
settings file" and the PAC-MAN titles offered Resume. With the zero files
moved out of the save area all four match the previous screens. The play pass
reaches a null read in Pirates of the Caribbean (`pc 0x1805407c`); the
previous build faults at the same place with the same input, so it is not
from this change.

## Open

- No title wrote through `#2` op 4 in these runs (Pirates, for one, saves
  through the synchronous store `#12/#16/#14`), so op 4 as the write rests on
  Song Summoner's code rather than on an observed transfer.
- Save areas written by earlier builds may still hold buffer-sized junk that
  is not all zero (Bomberman `gamedata.bin` 512000 bytes, Hold'em 1.1
  `en.lproj/data.txt` 327680 bytes). Deleting a title's `.fliwheel-saves`
  starts it fresh.
