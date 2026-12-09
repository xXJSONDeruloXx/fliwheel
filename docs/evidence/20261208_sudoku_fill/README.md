# Sudoku, solving a puzzle through the control channel (2026-12-08)

`01_puzzle.png` is the Easy board; the givens read off it were solved in Python
(`274165389 / 591378426 / ...`, unique). `02_partial_solve.png` shows row 1
filled and part of rows 2 to 4, each digit entered by Select, a palette
clamped to 1 with `wheel -10 12`, `wheel 6 1` per digit, Select. With error
checking on every correct digit was accepted and drawn red.

Findings for whoever finishes it: a burst of 7 or more units moves the board
cursor, but the number of cells per burst is not constant (the cursor tracks
accumulated wheel position and the palette shares it), so dead reckoning drifts.
Detect the cursor on every cell (a red block on an empty cell, a white tile with
a red border on a given) and step one burst at a time.
