# Approved

The user has approved the newest revision, so the works orders that make the part can start once nothing else holds them up.

- Don't change its files without a reason: that takes a new revision and a new approval.
- Check that the works order that makes the part has what the design turned out to need, such as its material and screws. Change that with `change_list`, first as a `preview`.
- If something new comes up, record it with `add_requirement`, `add_finding` or `add_decision`. The design then goes back to the phase that it belongs to.
