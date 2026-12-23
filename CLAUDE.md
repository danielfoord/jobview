# JobView

Read [README.md](README.md) first.

- Tools come from Devbox: `devbox run test`, `dev`, `build`, `snapshot`, `browser`.
- Run `CI=true devbox run test` before committing.
- All rules live in `src-tauri/src/store.rs`. The pages only show what it sends.
- Never change a migration that has been used. Add another.
- Quantities come from the CJ4 repository. Don't type into `plan.toml` what a file there already says.
- Never invent a price. Leave it out, and the app counts it as unknown.
- `snapshot.json` is generated. Commit it together with `plan.toml`.
- Commits follow Conventional Commits.
