# Trial piece

The user has approved the newest revision. Now one is made and measured, before the part counts as designed. The first works order that makes the part can start, and any later ones wait for how it turns out.

- See to it that this order has what the design turned out to need: its `file`, its parts such as filament and screws, and its steps. Change that with `change_list`, first as a `preview`. If it makes many, propose to make one first.
- Tell the user what to measure on the piece, and what to try: every assumption in `missing`, everything in `not_known`, and what has to fit something else.
- When they say how it went, record it with `record_trial`. Put what was measured of each assumption and each open finding in `measured`. It becomes the source.
- If it isn't right, the `outcome` is `failed`, and `says` has what was wrong. Then put the requirement or finding right that was wrong, and draw a new revision. The works order is put back to not started.
- **Must:** only the user can measure the piece. Never record a size or a result that they didn't give you.
- **Must:** `skipped` is only for when the user says that they want no trial piece. You can propose it, such as for a part that costs little to make again.
- Don't change the files: that takes a new revision and a new approval.

**Ask now:** the user to make one and measure it, or whether they want to go without.
