# Checks

The newest revision was tested, and something failed or isn't tested yet. `checks` has what, and who said so.

- If a test failed, put the files right and `add_revision`. Don't argue with the test.
- What JobView can test it tests by itself, and `run_checks` does it again. It needs to know the printer to say whether a print fits: ask the user which one they have, and give it with `set_printer` in `change_list`. It needs KiCad on this computer to test a board.
- Test what is left yourself, and say how it went with `report_check`: how you tested it, and what came of it.
- **Must:** never report a test that you didn't do. `assumed` is for what can't be tested, or what failed for a reason that doesn't matter here. Say why. The user sees it.

**Ask before you go on:** before you mark anything as assumed that could spoil the part.
