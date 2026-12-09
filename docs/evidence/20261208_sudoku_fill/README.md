# Sudoku, solving a whole puzzle through the control channel (2026-12-08)

`01_puzzle.png` is the Easy board; its givens were read off the screenshot and solved in Python (unique solution
`274165389 / 591378426 / 863294175 / 312856947 / 948721653 / 657439812 / 439587261 / 125643798 / 786912534`).
`04_solved.png` is the finished grid (the completion wave is in `03_last_cell_entered.png`). With error checking on,
every wrong digit I tried was refused and every correct one was accepted and drawn red.

How the controls behave (found the hard way; `scripts/control/sudoku_solve.py` encodes it):

- The board cursor visits **only the editable cells** (the empties, then any digit you have entered); the givens are skipped.
- A wheel burst of 7 or more units in one frame moves it one editable cell (a smaller one does nothing). The first burst
  after the palette's long negative clamp is sometimes absorbed, so a driver must confirm where the cursor really is.
- Select opens the 1 to 9 palette, which clamps at both ends: `wheel -10 12` returns to 1 and each `wheel 6 1` is one digit,
  again with an occasional absorbed burst, so check the highlighted digit before confirming.
- The cursor is a solid red block on an empty cell and a red tile with a white digit on a filled one.

`sudoku_solve.py` tracks the cursor by differencing screenshots and entered about 36 of the 41 cells on its own. The last
five (plus a few retries) were finished by hand with a screenshot after every move, because of the absorbed bursts.
