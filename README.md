# JobView

Parts lists, buying and works orders for a build, for macOS, Windows and Linux. Built with Rust, Tauri 2, SQLite and
three.js. It is the companion of [StepView](https://github.com/danielfoord/stepview): it looks the same, reads models
with the same code, and opens them there.

It comes loaded with one project, the CJ4 console: a home cockpit. That project's own repository, with the
designs, is private, so links to its issues don't open for others and its models show only with a copy of it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/jobview-dark.png">
  <img alt="JobView's first page: orders done, money spent and still to spend, progress by stage, and what to start and buy next" src="docs/jobview-light.png">
</picture>

| Page | Shows |
|---|---|
| What's next | Orders you can start, orders that only wait for shopping, and the money |
| Works orders | Every job in order. Each has a page: its steps, what it waits for, its parts, its model and your notes |
| Buying | Everything to buy, by kind or shop. Tick several to record them together; mark a whole delivery as arrived |
| Bill of materials | What goes into what, and what each part of the station costs |

Everything works from the keyboard too: ⌘1 to ⌘4 for the pages, arrow keys in the lists, ⌘F to search, ⌘[ to go back. The rest is in the menu bar; on Windows and Linux use Ctrl.

**It never orders anything.** You buy the part, then record it here. A part without a price says so, and so does one that isn't designed yet. A total that lacks any of those reads "at least", with how many are missing.

**It says which parts nobody knows where to buy.** Those still to buy without a shop or a link are flagged in Buying and on the works orders that need them, counted on What's next, and listed under No source. If you searched and found nothing, note where: the part then shows that, with the date.

## Install

Download JobView from [Releases](https://github.com/danielfoord/jobview/releases):

| System | File |
| --- | --- |
| macOS 14.5 or later, Apple silicon and Intel | `.dmg` |
| Windows 10 or later, 64-bit | `-setup.exe` |
| Linux, 64-bit | `.AppImage` (make it executable, then run it), `.deb` or `.rpm` |

The files are not signed by a registered developer, so the first start needs your permission:

- **macOS**: open JobView once, then choose Open Anyway under System Settings ▸ Privacy & Security.
- **Windows**: in the SmartScreen window, choose More info, then Run anyway.

`SHA256SUMS` in each release has the checksums. `LICENSES.txt`, installed with the app, has the licences of
everything in it.

It is made and used on macOS. On Windows and Linux it is only tested automatically: the tests run, and the app starts.

### Build it yourself

On macOS, with the Xcode command line tools (`xcode-select --install`) and
[Devbox](https://www.jetify.com/devbox), which brings the right versions of Node and Rust:

```sh
git clone https://github.com/danielfoord/jobview.git
cd jobview
CI=true devbox run build
open src-tauri/target/release/bundle/macos
```

On Windows and Linux: Node 24, Rust and [what Tauri needs](https://v2.tauri.app/start/prerequisites/), then
`npm ci` and `npm run tauri build`.

## Your data

On macOS it is in `~/Library/Application Support/io.github.danielfoord.jobview`: the file `jobview.db`, and the folder `jobview.models` with the model files you added. On Windows the folder is in `%APPDATA%`, on Linux in `~/.local/share`.

The parts list is there once: every page, the spreadsheets and Claude Code read the same one. The plan that comes with the app only fills a new database. After that the list is yours, and a start or an update never replaces it.

### History

File ▸ History… (in the status bar on Windows and Linux) shows what changed, when, and by what: the window, Claude Code or a newer plan. **Go back to before this** takes the parts list and the works orders back to how they were. Purchases, prices, progress and notes stay, a part you bought stays on the list, and an order you started keeps its parts and steps. Going back is in the history as well, so you can undo it. The database is copied to the folder `backups` first.

### If something is wrong

JobView checks the list each time it reads it: lines to parts that aren't there, works orders that wait for each other or need more than is made, parts that contain themselves, and missing model files. It names each at the top of every page, and the rest goes on working. A page that can't be drawn says what failed and where. Help ▸ Open Error Log has the details: `jobview.log`, next to the database.

### Backup

On a Mac with iCloud Drive, JobView saves a copy of everything to the folder `JobView` there, within seconds of each change, whether you made it in the window or Claude Code did. macOS uploads it to your own iCloud account. Or let it save to [Google Drive](#google-drive), on any system. Or choose a folder that something else copies off the computer, such as Dropbox's. It is one of them at a time. The status bar says when it was last saved, and warns if iCloud isn't taking it, for example because it is full; click it, or File ▸ Backup and Restore…, to restore, to choose another folder or to turn it off. Apart from Google Drive, if you choose it, JobView sends what you record nowhere.

- **After losing the database or the computer:** install JobView and start it. It finds a backup in iCloud Drive by itself and offers to restore it. For Google Drive or a folder of your own, choose that in Backup and Restore… first.
- **Older versions:** the last copy of each day for 30 days, then one a month.
- **It never overwrites a backup it didn't write.** With a new database, or after another computer saved to the same folder, it saves nothing until you choose which to keep. The other one is kept too.
- Restoring first puts what is here in the folder `backups`, next to the database.

It is a backup, not a way to work on two computers at once.

By hand, from a folder: `jobview.db` and `jobview.models` in the backup folder are the same as those above. Quit JobView and copy them back.

### Google Drive

File ▸ Backup and Restore… ▸ Use Google Drive… opens Google's sign-in in your browser. JobView then saves to the folder `JobView` in your Drive. It asks only for the permission `drive.file`: it can see the files it made there, and nothing else of yours. What keeps it signed in is in the system's keychain. "Sign out of Google" takes the permission back; the backup stays in your Drive.

Google has to know the app first, as a "client" in a Google Cloud project. That is done once. GitHub Actions keeps the project as [OpenTofu](infra/google/main.tf) says: a pull request shows what would change, the merge applies it, and every Monday it checks that nobody changed it by hand ([tofu.yml](.github/workflows/tofu.yml)). There is no key to keep: Google trusts that workflow in this repository. Someone has to tell it to, once, and again whenever [infra/bootstrap](infra/bootstrap/main.tf) changes:

```sh
gcloud auth login
gcloud auth application-default login
devbox run bootstrap <billing account>   # without one, it lists yours
gh workflow run tofu.yml
```

That makes the project, a bucket for OpenTofu's state, and the two identities of the workflow: one that only reads, and one, for `main` only, that can switch APIs on and off. The state holds no secrets, but it does have the number of the billing account. For a fork, change the names under `locals` in both `main.tf` files, and the identities in `tofu.yml`.

Google lets nobody automate the rest, so open the three links in the summary of that run:

1. **Sign-in page:** the app's name `JobView`, your email address, and the audience External.
2. **Publish app**, under Audience. Left on Testing, Google signs you out every 7 days and the backups stop.
3. **Client** of the type Desktop app. Download its JSON file at once, since Google shows the secret only then.

Then choose that file in JobView: Backup and Restore… ▸ Set up Google Drive…. Keep it somewhere other than this computer too: after losing the computer you need it, or a new secret for the same client, to reach the backup. A client of another project can't see these files, though you still can, in your Drive.

To build the client into the app, so that nobody has to choose a file, set `JOBVIEW_GOOGLE_CLIENT_ID` and `JOBVIEW_GOOGLE_CLIENT_SECRET` when building. Releases take them from the repository's secrets of the same names.

To try things without touching it, set `JOBVIEW_DB` to another file. That one has no backup, unless `JOBVIEW_BACKUP` names a folder for it.

## Updates

JobView looks for a new version on GitHub when it starts and then once a day, and shows a button when there is one. It installs nothing until you say so. First it puts a copy of the database in the folder `backups`, next to it. Restart Claude Code afterwards, so that it uses the new version too. For that look, it asks GitHub for one public file, which tells GitHub your address on the internet and nothing else. To turn it off, choose JobView ▸ Check for Updates… (in the status bar on Windows and Linux) and untick it there.

An update is only installed if it is signed with JobView's own key. On Linux, a `.deb` or `.rpm` asks for your password. After an update macOS may ask again whether JobView may use what you allowed it before, since the app has no Apple certificate.

## The project's repository

Choose the project's folder once, on What's next or with File ▸ Project… (in the status bar on Windows and Linux). If it is a clone of a git repository, JobView shows the commits since the one that the list was made from, on What's next and in the status bar.

- It asks the server when it starts and every 15 minutes, with the `git` on your computer and the sign-in that git already has. It never asks for a password: if git can't get in, File ▸ Project… says so.
- It changes none of your files or branches, nor `origin/main`. What it fetches is kept under `refs/jobview/head`.
- The list doesn't change by itself. Claude Code sees the same commits in `overview`, and can propose what they change.

## Models

Any part can show a STEP, STL, OBJ or 3MF file, to turn and zoom.

- **The project's own files** are read from your copy of its repository, so they are always as new as that. Choose the folder once, on What's next.
- **Your own**, for any part: "Add a file…", or drop it on the window. JobView keeps a copy.
- A part that sits in a bigger assembly is shown in orange, with the rest see-through.
- **Open in StepView** opens the file there and selects the part. That needs a StepView that knows `stepview://` links; an older one just opens the file. On Windows and Linux the file opens in the app that your system has for it, without selecting.

## Changing the list

When the design changes, change the list: in the window, or by asking Claude Code. Both do the same, and both show what would happen, in words and in money, before anything does.

- **Parts:** "Add…" on Buying, or "Change…" and "Retire…" beside a part. A part you retire is not needed, or another takes its place in every works order. It leaves the buying list and the totals, and what you bought of it stays recorded. Another pack size makes the price unknown until you set the new one.
- **Works orders:** "Add…", "Change…" and "Remove…" on Works orders. "Change…" at its parts says which parts it takes, and how many for all that it makes. An order that would wait for itself is refused. One you have started keeps its parts until you put it back to not started.
- **Several at once:** "Add to a set…" puts a change aside. The status bar says how many there are; click that to see what they do together and to make them. If one can't be made, none is.

Your changes outlive a new version of the built-in plan.

## Where to buy a part

A part can have several sources, each with a shop, a link and a price. All but one of those may be missing: a shop and a link can be saved while the price is still unknown. The first source is the one you buy from. "Buy from this one" puts another one first, for when a shop runs out.

A price can be in another currency. It is shown as quoted and never converted, so it is in no total: the totals are in pounds, and say how many parts aren't priced in pounds. What you paid is always in pounds.

## Claude Code

JobView is also an MCP server, so that Claude Code can read and record what the app shows. Choose JobView ▸ Claude Code… (in the status bar on Windows and Linux) and add it. The same window removes it. It is then there in every project, from the next start of Claude Code. JobView lets Claude Code's own command change the settings, so you can do the same in a terminal. On macOS, with JobView in Applications:

```sh
claude mcp add --scope user jobview -- /Applications/JobView.app/Contents/MacOS/jobview mcp
claude mcp remove --scope user jobview
```

Then, while working on the project, ask for example:

- "Which CJ4 issues are settled in JobView but still open on GitHub?"
- "The panel screws arrived. Record it."
- "The panels use M3 × 12 screws now instead of M3 × 10. Change the list."
- "Which parts have no source? Find me a shop for each, and note those that you can't find."
- "I finished step 3 of WO-019. The regulator gives 3.31 V: note that."

It has the app's rules: an order that isn't ready can't be started, and nothing is ever ordered. An open window shows a change within a second; it doesn't have to be open. JobView itself never talks to GitHub: it says what belongs to which issue, and Claude Code uses `gh`.

## How it decides

- **Ready** means every order it follows is done and every part is here.
- Starting an order takes its parts out of stock. "Back to not started" returns them.
- An order finishes once every step is ticked. What it made can then be used by the next one.
- A change that would use a part twice is refused.

## Updating it from the CJ4 repository

```sh
devbox run snapshot ../cj4
```

This reads [`projects/cj4/plan.toml`](projects/cj4/plan.toml) and the files it names, and writes `projects/cj4/snapshot.json`, which is built into the app. A new database starts with it. With a list that is there already, the app shows what the new plan would change and asks:

- **Take it on**: what you changed yourself stays as you have it, and the window says which those are. What goes into a part and the works orders that make it belong together: if you changed one of them, all of them stay. Purchases, prices, ticks and notes stay, and order numbers never change. An order you have started keeps the parts and steps it had. A price you saved wins over the plan's. A copy of the database is made first.
- **Keep my list**: nothing changes, and it doesn't ask again about this plan. What's next still has the button to look at it.

| From the CJ4 repository | From `plan.toml` |
|---|---|
| Board parts lists, the frame's cut list and hardware, the panels' tables of bought parts, assembly steps, plastic by volume of the print files | How things nest, prices, what waits for what, what isn't designed yet, which model file shows a part |

It fails if the plan names something that doesn't exist, if nothing uses a part, or if two orders wait for each other.

Filament weights are for solid parts, without supports or waste from colour changes.

## Working on it

```sh
devbox run dev    # the app, reloading as you edit
devbox run test   # everything: types, build, tests, formatting, lints
devbox run browser   # the back end for a browser; then `devbox run npm run dev` and http://127.0.0.1:1430
```

With Node 24 and Rust of your own, `npm run app` and `npm run ci` do the same. [CONTRIBUTING.md](CONTRIBUTING.md) has the rules and how to release.

`devbox run browser` forgets everything when it stops, unless `JOBVIEW_DB` is set. Adding models needs it set. A browser can't tell where a file is, so give the paths in the address: `?folder=/path/to/cj4&model=/path/to/part.step`. `JOBVIEW_PLAN=/path/to/snapshot.json` takes that in place of the built-in plan, to see what a newer one does. `PORT=1440` for both commands runs a second pair next to the first.

The model loader is StepView's, at the commit named in `src-tauri/Cargo.toml` (three times, all the same).

| File | Holds |
|---|---|
| `src-tauri/src/plan.rs` | Reading a project into a snapshot |
| `src-tauri/src/store.rs` | The database and all the rules |
| `src-tauri/src/log.rs`, `src/screen.ts` | The error log, and what a page shows when it can't be drawn |
| `src-tauri/src/store/edit.rs` | Changing the list: its parts, what each works order takes, and the works orders |
| `src-tauri/src/store/sources.rs` | The part of the rules about where to buy a part |
| `src-tauri/src/repo.rs`, `src-tauri/src/process.rs` | The project's repository, and running git |
| `src-tauri/src/stepview.rs` | Reading a model, and opening it in StepView |
| `src-tauri/src/backup.rs` | The backup, and restoring it |
| `src-tauri/src/place.rs`, `src-tauri/src/google.rs` | Where the backup is kept: a folder, or Google Drive |
| `infra/google` | The Google Cloud side of signing in, in OpenTofu. `tofu.yml` applies it |
| `infra/bootstrap`, `scripts/bootstrap.sh` | What that needs first: the project, the state and who may do what |
| `src-tauri/src/cloud.rs` | Whether iCloud has a file yet |
| `src-tauri/src/mcp.rs`, `src-tauri/src/mcp/edits.rs` | The MCP server for Claude Code |
| `src-tauri/src/claude.rs` | Adding JobView to Claude Code, and removing it |
| `src-tauri/tests/project.rs` | The CJ4 plan checked against its design, and built to the end |
| `src/main.ts` | The pages |
| `src/edit.ts`, `src/edits.ts` | The dialogs that change the list |
| `src/viewer.ts`, `src/model.ts` | The 3D view, and reading what the loader packs |
| `src/thumbs.ts` | The small pictures in lists |
| `src-tauri/src/updates.rs`, `src/updates.ts`, `scripts/updates.mjs` | Updating the app, which is the same in StepView |
| `src-tauri/src/menu.rs` | The menu bar. `src/main.ts` carries out what is chosen |
| `src/styles.css`, `src/theme.ts`, `src-tauri/src/theme.rs` | The look, which is StepView's |

## Licence

[MIT](LICENSE)
