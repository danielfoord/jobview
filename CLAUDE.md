# JobView

Read [README.md](README.md) first.

- Tools come from Devbox: `devbox run test`, `dev`, `build`, `browser`.
- Run `CI=true devbox run test` before committing.
- What the words mean, and which rules hold, is in [docs/domain-model.md](docs/domain-model.md).
- The words, the states, the rules and every change to a project are in `src-tauri/domain`, one file for each word of the model. It knows no files, no TOML and no Tauri, and `domain/tests/alone.rs` sees to that. What it has to know of the disk it is told, as a `Disk`, or asks through the trait `World`.
- `src-tauri/project` reads and writes the files and looks up the design's. StepView and BoardView read with it too, so it stays without Tauri and without the model loader, and writes only with the feature `write`.
- Which changes are allowed is in `src-tauri/domain/src/changes`. `src-tauri/src/store.rs` only locks, reads and writes around it, and the pages only show what it sends.
- A project is a folder of TOML files: README, "The files". `src-tauri/project/src/files.rs` reads them, and `files/write.rs` writes them.
- The page has a file for each page in `src/pages`. They only show: what the user does is in `src/input.ts`, `commands.ts` and `act.ts`. `src/layers.test.ts` sees to that.
- Try things on a copy, with `JOBVIEW_PROJECT` and `JOBVIEW_DATA` set. Never run a development build on the user's own project.
- Never change a migration in `import.rs`: it reads databases that people still have.
- Never invent a price. Leave it out, and the app counts it as unknown.
- Nobody's real project or design belongs in this repository, which is public. Tests use the made-up one in `src-tauri/tests/observatory`.
- Commits follow Conventional Commits.
