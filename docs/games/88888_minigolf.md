# Mini Golf (Bundle 88888)

**Status:** 🟡 MENUS + HOLE 1 RENDER | **Evidence:** [retail AsyncFileIO report](../game_tests/20261208_retail_async_io.md) reaches name entry, main menu and hole 1 | **Engine:** RetailOS AsyncFileIO model

## Quick Start
```bash
./scripts/games/minigolf.sh
./scripts/games/minigolf.sh --timeout 15
./scripts/games/minigolf.sh --headless
```

## Bundle Info
- **Executable:** `Minigolf_1_1_2563296.bin` (eapp format)
- **Asset Format:** `.wav` (30 files) + `.da` course data

## Assets
- **Audio:** 30 `.wav` sound effect files
- **Courses:** `c00/` with localized course data (.da, .de, .en, .es, etc.)
- **Music:** `.m4a` background tracks

## Notable
- Multiple course directories with localization support
- Uses `.da` course data files (likely per-course layout)
- Save files: `game.sav`, `prefs.sav` with MGCT/RPCT headers

## Environment
```bash
FLIWHEEL_EXPERIMENTAL_GL_HLE=1
FLIWHEEL_GL_GATE_B=1
FLIWHEEL_GL_LIVE_CONTINUOUS=1
FLIWHEEL_GL_PRESENT_VFLIP=1
```
