# Requirements

Find out what the part has to do, before anything is drawn.

- Ask the user, a few questions at a time: what it is for, what it holds or fits onto, which sizes are fixed, what it has to withstand, how it should look, and how many are needed.
- Record each answer straight away with `add_requirement`: one thing each, and one that can be measured where possible.
- **Must:** say where each comes from in `source`. If the user didn't say it and no drawing does, leave `source` out: then it is an assumption, and the user sees it as one. Never make up a source.
- Ask how the part will be made, if no works order makes it yet.
- If the user doesn't know something, propose an answer and record it as an assumption.

**Ask before you go on:** whether anything is missing. One requirement is enough for JobView, but seldom for the part.
