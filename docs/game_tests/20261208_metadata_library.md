# 2026-12-08: Metadata framework and the music player (musika)

musika (`1C300`) is the one title that plays the device's own songs. With
Metadata answered as an empty library it stops at "music required to play
musika"; it now plays from a synthetic library (`core/src/sys/eapp/music.rs`).

## What the calls are

From musika's wrappers at `0x18006040..0x18006f70` (Metadata stubs at
`0x1800096c + 4 * ordinal`) and the values its callers use:

| Ordinal | Call | Evidence |
| --- | --- | --- |
| 0 / 2 | create music / artwork library, returns a handle | stored in the library object |
| 29-34, 46-48, 51, 52 | browse filters and modes | void; the model ignores them |
| 40 / 41 / 42 | artist / album / genre count | paired with 54 / 53 / 55 |
| 54 / 53 / 55 + 118 | name at index, then copy `(handle, buf, &len)` | wrapper zeroes `buf[0]`, returns `*len` |
| 43, 108, 114 | playlist count, playlist at index, name | |
| 45 | track count | "music required" when 0 |
| 58 | track at index, `-50` out of range | |
| 59 | track by 64-bit persistent ID (`r2:r3`) | the high word arrives as whatever `#64` left in r1 |
| 63 | track is valid | |
| 64 | persistent ID, 64-bit in r0:r1 | |
| 66 / 67 / 68 / 69 / 74 | title / album / artist / genre / a fifth display string | copied into the HUD ticker |
| 84 | duration in seconds | songs of 50 or less are "too short to play" |
| 85 | duration in milliseconds | divisor of the song clock |
| 88 | year | formatted only when 1001..9999 |
| 149 | length in samples, 64-bit | multiplier of the song clock |
| 62 | now-playing playlist | handed back only |
| 119 / 127 | clear now-playing / append a track | |
| 125 | now-playing index, -1 for none | |
| 133 | now-playing track at index | `(playlist, index, 0)` |
| 134 | now-playing count | grows with each `Audio:40` |

The music player sits in Audio: `miscTBD:14` resolves a bundle name, `Audio:40`
registers it as a now-playing stream, `#43` plays an index, `#45` stops, `#46`
toggles pause, `#47`/`#56` report 0 stopped, 1 playing, 2 paused (musika's pause
menu toggles only when it reads 1) and `#48` sets repeat.

## Why the characters did not appear

musika builds its beat map from the title and length (`0x1802a954`, no file
I/O) and plays it against a song clock at `game + 0xb48`:
`position = elapsed_ms * samples / duration_ms`, one beat per 576 samples.
With `#149` answering 0 the clock never left the first beat, so the HUD ran
but no character was ever spawned. Answering the sample count (duration times
the `mdhd` sample rate) starts the characters on the beat.

Found with two new control commands, `trace ADDR` (registers at a PC) and
`peek ADDR LEN`, plus `FLIWHEEL_PC_HIST` (a guest PC histogram per 150 frames).

## Other titles

Nineteen of the twenty bundles register their soundtrack with
`miscTBD:14`/`Audio:40`/`#43`; those now reach the desktop audio output as a
music voice that loops when the game set a repeat mode.

A/B of every bundle against `035b85a` (headless lockstep, no input, frames
600/1200/1800, pixel compare) after this change and the realloc and retail GL
fixes in the same commit:

| Result | Bundles |
| --- | --- |
| identical | 12345, 14004, 1500C, 1500E, 1B200, 1C300, 33333, 44444, 50513, 55555, 66666, 77777, 99999 |
| clock digits only (wall time differs between runs) | 88888, AAAAA |
| one animation frame of the title screen, identical after | 50514 |
| improved: iQuiz past its logo, SAT name-entry letters drawn | 11002, 11050, 11051, 11052 |
