# How it is made isn't known yet

No works order of the kind `print`, `solder` or `assemble` makes this part, so JobView can't say yet which files and checks it needs.

- Ask the user how it will be made. If they don't know, propose one and say why.
- Add the works order with `change_list`, first as a `preview`: `add_order` with that `kind` and with the part in `makes`.
