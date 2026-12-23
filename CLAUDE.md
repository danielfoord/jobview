# JobView

Read [README.md](README.md) first.

- Tools come from Devbox: `devbox run test`, `dev`, `build`, `snapshot`, `browser`.
- Run `CI=true devbox run test` before committing.
- All rules live in `src-tauri/src/store.rs`. The pages only show what it sends.
- A project is a folder of TOML files: README, "The files". `project.rs` reads and writes them.
- Try things on a copy, with `JOBVIEW_PROJECT` and `JOBVIEW_DATA` set. Never run a development build on the user's own project.
- Never change a migration in `import.rs`: it reads databases that people still have.
- Quantities come from the CJ4 repository. Don't type into `plan.toml` what a file there already says.
- Never invent a price. Leave it out, and the app counts it as unknown.
- `snapshot.json` is generated. Commit it together with `plan.toml`.
- Commits follow Conventional Commits.
