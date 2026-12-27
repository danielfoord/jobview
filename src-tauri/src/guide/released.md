# Released

The design is done: the approved files are the part's design files, and all the works orders that make it can start once nothing else holds them up.

- Tell the user which works orders can start now, and what is still to be bought for them.
- Don't change the files without a reason: that takes a new revision, a new approval and a new trial piece.
- If the user finds later that it isn't right, record that with `record_trial` as `failed`. If something new comes up, use `add_requirement`, `add_finding` or `add_decision`. The design then goes back to the phase that it belongs to.
