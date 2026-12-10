# RetailOS AsyncFileIO model and Mini Golf gameplay

Date: 2026-12-08  
Host: Windows 11, `target-dev/release/eapp` (headless captures)  
Corpus: `20 iPod games/Games_RO` (decrypted set)

## Hypothesis

Mini Golf (`88888`) stopped on its loading bar because fliwheel's
`AsyncFileIO` was a set of title-specific completion shims, and none of them
covered this title. RetailOS accepts each file operation, returns non-zero, and
calls the game's `callback(request, context)` later from the frame pump. The
measured contract is documented in siggifly's `eapp-loader`
(`Stub::AsyncOpen/AsyncOp/AsyncRead`) and refined by the DogParty recomps'
`async_file.cpp`, both checked against Apple's `osos` implementations.

## Change

`core/src/sys/eapp/retail_io.rs` implements that contract once:

| ordinal | behaviour | request register |
| --- | --- | --- |
| `#0`, `#3` | open by leaf name (case-insensitive, anywhere in the bundle); load when the request carries a buffer, otherwise report the size in `[obj+8]`; handle in `+0x2c`; status `+0x20` | r3, r2 |
| `#1`, `#4` | generic operation: status 0, queue completion | r0, r2 |
| `#2` | perform by op byte: 5 seek (`+0x0c`/`+0x10`), transfers by the file's open mode, result in `+0x24`, `[obj+8]`, position in `+0x28` | r0 |
| `#12/#16/#14` | synchronous save store (open/write/close commits) | — |

Correction (2026-12-10): the transfer direction is the op byte's (3 read,
4 write), open mode 1 is the user area rather than a write, and `#4`/`#5`
have path forms; see [`20261210_retail_path_ops.md`](20261210_retail_path_ops.md).

Every operation queues exactly one completion through the existing
between-frame guest-callback dispatcher. Saves (`*.sav`, `*.savN`,
`savefile.dat`) live in the bundle's `.fliwheel-saves/` directory and are always
opened to be read; only a transfer replaces their bytes.

The model is on by default for titles with no legacy completion contract:
`88888`, `11002`, `11050`–`11052`, `1C300`. `FLIWHEEL_EAPP_ASYNC_MODEL=retail`
or `legacy` overrides the choice for any title, so the remaining titles can be
migrated and compared one at a time.

## Result: Mini Golf

Before (Windows baseline, same corpus, 30M cycles): two frame hashes, black
screen with a loading outline.

After: the game issues the same 34-file sequence the reference records
(`jdmgp.sav`, `jdmgsheets0/…`, `jdmg*`, `c00*`, and the ten `c00bank/*.wav`
header + body opens), then:

| guest frame | screen |
| ---: | --- |
| 31 | loading bar |
| 54 | animated jungle title |
| 273 | name entry with letter strip, `A_` entered |
| 585 | "Is this the name you want?" Yes/No |
| 696 | main menu: New Game / Volume / Options / Statistics / Help / Exit |
| 804 | Game Modes: Single Player / Pass 'n Play / Practice Hole |
| 948 | Controls card (pause/undo, action, aim) |
| 1117–1352 | hole 1 of course 00 with par panel, stroke count and ball |

Input script for that route:

```text
action:260-262,action:290-292,wheel=3:320-520,action:560-562,
action:650-652,action:740-742,action:830-832,action:920-922,
action:1010-1012,action:1100-1102
```

Frames are in [`docs/evidence/20261208_minigolf_retail_async/`](../evidence/20261208_minigolf_retail_async/).

## Open

- Shot aim/power and hole completion still need a scripted route.
- SAT Prep (`11050`–`11052`) now loads `rserver.bin`, `fontinfo.txt` and the
  font blob through this model, then idles in state 6 drawing the splash and
  spinner; that handoff is the next investigation.
- Wall-clock speed on this host was measured under heavy unrelated CPU load
  and is not yet a valid performance number.

## Follow-up: list delivery, request-only results (same day)

Royal Solitaire showed the model was still answering in the wrong place.
Its frame vector (`0x1802bb48`) loads `[ctx+0x2c]` and walks that list
(`0x18025a24`, link at `op+0`) through its own trampoline `0x1802596c`, which
clears the op's state byte, copies `req+0x28` into `[stream+8]` when the status
is 0 and the value is not -1, and only then calls `op+0x34(op, op+0x38)`. This
matches the RetailOS frame pump storing the AsyncFileIO query result at
`ctx+0x2c` (`0x0024dacc`). So:

- completions are now published as the `ctx+0x2c` list before each frame
  (`FLIWHEEL_EAPP_ASYNC_DELIVERY=call` restores direct calls);
- the host writes request fields only: status `+0x20`, transfer count / size
  `+0x24`, the open's result (bytes loaded, or the file size for a bufferless
  open) and the op-4/op-5 position in `+0x28`, handle `+0x2c`. The RLB library
  reads the file size back from `[stream+8]` (`0x1801f0c8`);
- later operations resolve their stream through `+0x2c` (the RLB library
  copies `[stream]` there in `0x180259a8`) because titles reuse one stream
  object for several files;
- `AsyncFileIO:2` returns non-zero for an accepted request. Royal's seek
  wrapper marks the op in flight only on a non-zero answer and otherwise
  re-submitted the same seek every frame.

Results with list delivery (headless, scripted):

| title | before | now |
| --- | --- | --- |
| Mini Golf `88888` | — | unchanged route still works; a later run resumes the saved game from `.fliwheel-saves/jdmgp.sav`, raises the power meter and takes a stroke (0 -> 1) |
| Royal Solitaire `50514` | character splash | animated title, main menu, Select Game list (`Aces Up` ... `Peaks`) |
| Sudoku `50513` | black screen (default path) | title, main menu, Game Setup, Player Name |
| SAT Prep Reading `11050` | splash + spinner | loads fonts and `Data/*.txt`, reaches Name Entry |
| Mahjong `77777` | title (opt-in flags) | menus and name entry, but drawn upside down with atlas-wide sprite errors |
| The Sims Bowling `1500C` (`=retail`) | title | streams `gameLib.rlb` with a progress bar, then draws only fragments |

`50513`, `50514` and `77777` are now on the retail model by default. Frames:
[`docs/evidence/20261208_retail_async_list/`](../evidence/20261208_retail_async_list/).

The remaining failures in this table (Mahjong orientation and atlas UVs, the
Sims scene, the SAT name-entry box) are in the live GL renderer, not file I/O.
