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
