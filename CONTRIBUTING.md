# Contributing

Bug reports, ideas and pull requests are welcome. For anything bigger than a fix, open an
issue first, so that we can agree on the approach before you put work into it.

## Reporting a bug

Say what you did, what you expected and what happened, with your system and its version. Issues
are public: don't attach files that you may not share. If a model file doesn't open here nor in
[StepView](https://github.com/danielfoord/stepview), report it there: the code that reads it is StepView's.

Security problems: see [SECURITY.md](SECURITY.md).

## Set-up

You need macOS with the Xcode command line tools and [Devbox](https://www.jetify.com/devbox),
which brings the right versions of Node and Rust.

```sh
git clone https://github.com/danielfoord/jobview.git
cd jobview
devbox run test     # the first run also installs everything
devbox run dev      # the app, reloading as you edit
```

The [README](README.md#working-on-it) has the way to run it in a browser and a map of the source.

## Pull requests

- Branch off `main`, and keep to one change per pull request.
- Run `devbox run test` before you push. GitHub only runs the tests, on Linux: macOS and Windows have their turn
  every Monday and at a release. After a change to how releases are made, start the Release workflow by hand on your branch.
- Add tests for logic. Tests sit next to the code: `*.test.ts` for the page, `mod tests` in Rust.
  `src-tauri/tests/project.rs` builds a made-up project, `src-tauri/tests/observatory`, to the end.
- For changes to the interface, add screenshots in the light and the dark theme.
- Colours are variables at the top of `src/styles.css`. The greys are StepView's, the orange is JobView's own, and
  amber only means "selected".
- What a project comes to, and what is wrong with it, is worked out in `src-tauri/domain`, which touches no files.
  `src-tauri/project` reads and writes them. Which changes are allowed is in `src-tauri/src/store.rs`. The pages only show what they send. [docs/domain-model.md](docs/domain-model.md) has the rules.
- The files of a project have to stay readable. If their format changes, raise `FORMAT` in
  `src-tauri/project/src/files.rs`,
  still read the older one, and say it in the README. Never change the migrations in `src-tauri/src/import.rs`.
- Titles follow [Conventional Commits](https://www.conventionalcommits.org), such as
  `feat: export the parts list` or `fix: keep the zoom when a file reloads`. Pull requests are
  squashed, so the title becomes the commit.
- No model files, board designs or real projects in the repository. The made-up project only names its models.

## Releasing

For maintainers. Versions follow [Semantic Versioning](https://semver.org).

Once, before the first release: `devbox run update-key`. It makes the key that updates are signed with, gives it to
GitHub as a secret, and writes its public half to `src-tauri/tauri.conf.json`, to be merged. **Keep the key and its
password somewhere safe outside GitHub.** Installed apps accept nothing else, so if it is lost, everyone has to
install the next version by hand. Without a key no release is made.

If a release fails with "Wrong password for that key", run `devbox run update-password`. It tries the password on the
key, then gives GitHub both again.

To release, press **Run workflow** on [the Release page](https://github.com/danielfoord/jobview/actions/workflows/release.yml),
or run `devbox run release`. That is all. GitHub then:

1. takes the next version from the titles of the merged pull requests: a `feat` makes 0.3.0 of 0.2.0, a `fix` makes
   0.2.1. `devbox run changelog` shows beforehand which version that is, and what is new in it;
2. tests and builds the app for macOS, Windows and Linux, and starts each one;
3. publishes the release with its tag, files, checksums and what is new. Installed apps then offer it.

If anything fails, nothing is published. Run the failed jobs again, or fix the problem and press the button again.

For another version, such as 1.0.0, fill it in, or run `devbox run release 1.0.0`. **Only try it** builds everything
and publishes nothing: use that for a change to how releases are made. The version in the repository stays 0.0.0.

By contributing you agree that your work is under the [MIT licence](LICENSE) of the project.
