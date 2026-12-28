![JobView: Know what’s next.](docs/banner.png)

# JobView

Parts lists, buying and works orders for a build, for macOS, Windows and Linux. Built with Rust, Tauri 2 and
three.js. It is the companion of [StepView](https://github.com/danielfoord/stepview): it looks the same, reads models
with the same code, and opens them there.

**A project is a folder of plain text files**, like that of an editor. Keep it in git, and commit and push it like code.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/jobview-dark.png">
  <img alt="JobView's first page: orders done, money spent and still to spend, progress by stage, and what to start and buy next" src="docs/jobview-light.png">
</picture>

| Page | Shows |
|---|---|
| What's next | Orders you can start, what to buy so that more can, and the money |
| Works orders | Every job in order. Each has a page: its steps, what it waits for, its parts, its model and your comments |
| Buying | Everything to buy, by kind or shop. Tick several to record them together; mark a whole delivery as arrived |
| Bill of materials | What goes into what, and what each costs |
| Changes | What isn't committed to git yet, Commit, Push, and what was committed before |

Everything works from the keyboard too: ⌘1 to ⌘5 for the pages, arrow keys in the lists, ⌘F to search, ⌘[ to go back. The rest is in the menu bar; on Windows and Linux use Ctrl.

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

## A project

At the first start, choose **New Project…** or **Open Folder…**. JobView opens the last one again by itself.

```
garden-shed/
  jobview.toml        its name, its stages, and what is made in the end
  parts.toml          every part, and where it can be bought
  purchases.toml      what was bought
  orders/WO-001.toml  a works order: its steps, its parts and how far it is
  models/bracket/     model files that you added to the part `bracket`
  design-rules.md     if you want: what holds for every part you design
```

Each change writes only the files that it concerns. You, an editor, Claude Code and git can change them too: an open window shows that within a second or two. If a file has a mistake, JobView names the file, the line and what is wrong, and changes nothing until it is right.

Which projects were open lately isn't in the project. It is in `settings.json` in JobView's own folder, next to the error log: `~/Library/Application Support/io.github.danielfoord.jobview` on macOS, in `%APPDATA%` on Windows and in `~/.local/share` on Linux.

### Beside the design

A project can have a repository of its own, or be a folder inside another, such as `workshop/` in the repository of the design that it is for:

```
garden-shed/          the repository
  frame/frame.step    the design
  workshop/           the project: open this folder
    jobview.toml
```

One pull request can then change the design and the list together, and every version of the design has the list that belongs to it. Paths of design files start at the root of the repository, wherever the project is in it: `frame/frame.step`. Without a repository they start at the project's own folder. They can't lead out of it.

### Git

**Changes** and the status bar say what isn't committed and what isn't pushed. JobView uses the `git` on your computer, with its settings, hooks and sign-in, and any remote that git can reach. It commits only the files above, whatever else is in the repository or staged. It never pulls, merges, forces or resets. In a repository that has more than the project, Changes shows only what concerns the project. A push always sends the whole branch, though, so it names the branch and says how many of the commits aren't JobView's. If a push is refused, it shows what git says: pull in a terminal, and push again.

To see an older version or go back to it, use git: `git log -p orders/WO-002.toml`, `git restore --source=HEAD~1 parts.toml`.

**The folder is the only copy until you push it.** JobView keeps no other backup.

### Coming from JobView 0.3 or older

Those kept everything in a database. The start screen offers **Move your data into a project folder…**. It writes a new folder, reads it back and compares it with the database: every part, source, price, quantity, works order, step, date, note, purchase, total and model file. If anything differs, it takes the folder away again and says what. The database is only read, and stays where it is.

- Notes become [comments](#comments), and the number of an issue becomes a link at their end.
- The history of changes and the backups don't come along. They stay in the old folder, but nothing updates them any more.

### The files

Everything is [TOML](https://toml.io). What is empty, false or the usual is left out. JobView writes a file in its own order, and **comments with `#` are lost when it does**: use `comments`. A field it doesn't know is an error, so that a slip of the pen doesn't go unnoticed.

`jobview.toml`

| Field | |
|---|---|
| `format` | `6` once a revision has a `trial`, `5` once the project has a `printer` or a revision has `checks`, and `4` once a part has a [design](#designs), which JobView 0.7 and older can't read. `3` once a part has `fits`, which JobView 0.6 and older can't read. `2` once a works order has a `kind` or a part a `material` or `bare_board`, which 0.5 and older can't. `1` before that |
| `name`, `stages` | What it is called, and the stages of the work in their order |
| `root` | The key of the part that the whole project makes |
| `last_order` | The highest number that a works order ever had, so that none is used again |
| `printer` | What prints are made on, to [test](#checks) whether they fit: `{ name = "Large one", size = [250, 210, 220] }`, the width, depth and height that it can print in mm |

`parts.toml`, a `[[parts]]` for each

| Field | |
|---|---|
| `key` | Its name in the other files, and that of its folder in `models`. It never changes. No `/ \ : * ? " < > \|` |
| `name`, `category` | For what is made, the category is its stage |
| `made` | `true` if a works order makes it. Otherwise it is bought |
| `mpn`, `unit`, `pack` | Part number, unit if not pieces, and how many are in a pack if not 1 |
| `do_not_order_before` | A works order that has to be done first |
| `retired`, `replaced_by` | Not needed any more, and the part that took its place |
| `trial`, `shared` | A trial piece. One that is enough for every order, like a roll of tape |
| `material` | Of filament: `"PLA"`, `"PETG"`. All that one print takes has the same |
| `bare_board` | `true` for a circuit board without its components |
| `fits` | `[{ value = "10k", footprint = "Resistor_SMD:R_0603_1608Metric" }]`: which components on a KiCad board it is, if they have no `MPN` there. Without `value`, any value will do, as for a connector |
| `comments` | Markdown |
| `sources` | `[[parts.sources]]` with `shop`, `url`, `price` of a pack, `currency` if not `GBP`, and `checked_on`. The first is the one you buy from. Leave out a price you don't know |
| `searched` | `{ on = "2026-12-20", note = "Two shops" }`: looked for, and found nothing |
| `design_files` | `[{ file = "frame.step", parts = ["Rail"] }]`: model files of the design, by their paths [in the repository](#beside-the-design) |

`orders/WO-001.toml`

| Field | |
|---|---|
| `name`, `stage` | |
| `kind` | `"decide"`, `"design"`, `"print"`, `"solder"`, `"assemble"` or `"check"`: [what they mean](docs/domain-model.md#kinds-of-works-order). Left out if none fits |
| `makes`, `quantity` | The part it makes, and how many if not 1 |
| `after` | Works orders that have to be done first: `["WO-001"]` |
| `hold` | Why it can't start yet |
| `status`, `started_on`, `done_on` | `"started"` or `"done"`. Left out before that |
| `file` | The design's file that it is about |
| `comments` | Markdown |
| `[parts]` | What it uses up for all that it makes: `screws = 48` |
| `[needs]` | What it needs and doesn't use up |
| `[[steps]]` | `text`, and `done = true` once ticked |

<a id="designs"></a>`designs/lid.toml`, one for each made part that is being designed, named after the part's `key`

| Field | |
|---|---|
| `[[requirements]]` | What the part has to do: `key` (`"R1"`), `text`, and the `source` it comes from. Without a source it is an assumption |
| `[[findings]]` | What the design depends on: `key` (`"F1"`), `question`, `answer`, and the `source` of the answer. `not_known = true` if somebody looked and it can't be found |
| `[[decisions]]` | `key` (`"D1"`), `question`, `[[decisions.options]]` with `name` and `about`, then the option that was `chosen`, `why`, and `decided_on` |
| `[[revisions]]` | The versions of the design files: `number` (from 1), `made_on`, `what` changed and why, `[[revisions.files]]` with `file` and its `digest`, `[[revisions.checks]]` with the `test`, its `outcome` (`"passed"`, `"failed"` or `"assumed"`), `by` whom (`"jobview"` or `"claude"`) and what that one `says`, then the `verdict` (`"approved"` or `"sent_back"`), `reviewed_on` and `comment`, and `[revisions.trial]` with the `outcome` of the trial piece (`"passed"`, `"failed"` or `"skipped"`), `on` which day, and what it `says` |

<a id="design-rules"></a>`design-rules.md` is yours to write, in plain Markdown. JobView never changes it, but commits it with the rest. It has what holds for the design of every part, such as:

```markdown
- Walls are at least 1.6 mm thick.
- Parts that go into each other have a gap of 0.3 mm on each side.
- Labels are in the font DIN, 4 mm high.
```

Claude Code gets it together with JobView's own guide, whenever it works on a design. Where your rules are stricter, they count, but JobView still refuses what it always does.

How far the design is isn't in the file: JobView [works it out](docs/domain-model.md#phases) from what is there.

`purchases.toml`, a `[[purchases]]` for each: `part`, `quantity` in pieces (not packs), `paid` in pounds for all of it, `shop`, `ordered_on` and `arrived_on`. Dates are text like `"2026-12-23"`.

For example, `orders/WO-002.toml`:

```toml
name = "Make the frame"
stage = "Make the parts"
makes = "frame"
after = ["WO-001"]
status = "started"
started_on = "2026-12-21"
comments = """
The yard cuts to length for free, so **ask for it**.
Discussed [here](https://example.com/issues/12)."""

[parts]
timber = 9
screws = 48

[[steps]]
text = "Cut the timber to length."
done = true

[[steps]]
text = "Screw it together."
```

### If something is wrong

A file that can be read can still contradict another: a part that isn't there, works orders that wait for each other, more needed than is made, a model file that is missing. JobView names each at the top of every page, and the rest goes on working.

It also points out what is unfinished or breaks a [rule of the model](docs/domain-model.md#rules): a print that takes a screw, a part that no works order takes, a name that isn't in the STEP file. That never stops you. It is named at the top, on the part or works order, and before a change that would bring it about. Help ▸ Open Error Log has the details of anything that failed.

## Updates

JobView looks for a new version on GitHub when it starts and then once a day, and shows a button when there is one. It installs nothing until you say so. Restart Claude Code afterwards, so that it uses the new version too. For that look, it asks GitHub for one public file, which tells GitHub your address on the internet and nothing else. To turn it off, choose JobView ▸ Check for Updates… (in the status bar on Windows and Linux) and untick it there.

An update is only installed if it is signed with JobView's own key. On Linux, a `.deb` or `.rpm` asks for your password. After an update macOS may ask again whether JobView may use what you allowed it before, since the app has no Apple certificate.

## Models

Any part can show a STEP, STL, OBJ or 3MF file, to turn and zoom.

- **The design's files** are read where they are [in the repository](#beside-the-design), so they always match what is checked out.
- **Your own**, for any part: "Add a file…", or drop it on the window. A file from the design's repository is linked: it stays where it is. Any other is copied into the project.
- **A copy that isn't what the design has** is pointed out: a file of the same name in the repository has other contents. Replace the copy with that file, and JobView links it.
- A part that sits in a bigger assembly is shown in orange, with the rest see-through.
- **Open in StepView** opens the file there and selects the part. That needs a StepView that knows `stepview://` links; an older one just opens the file. On Windows and Linux the file opens in the app that your system has for it, without selecting.
- **Open in BoardView** shows the circuit board that a STEP file was exported from, in [BoardView](https://github.com/danielfoord/boardview). It is there if a `.kicad_pcb` with the same name is in the same folder or the one above, inside the repository. There is nothing to set up. A part or a works order whose own file is a KiCad file (`.kicad_pcb`, `.kicad_sch` or `.kicad_pro`) has it too. On Windows and Linux it opens in the app that your system has for such files.

- **Open in Bambu Studio** opens a print file, 3MF or STL, in Bambu Lab's slicer: that of a works order on the order's page, that of a part you make beside its model, and that of a design's trial piece. What was sliced there isn't read back. On Windows and Linux the file opens in the app that your system has for it.

### What is on a circuit board

For a part with a KiCad board, JobView lists the components on it and which part each is. A component is found by its `MPN` field, which is the part number here. One without, such as a resistor, goes by its value and footprint: "Change…" at the part has a field for those, and Claude Code can fill them in. What is marked in KiCad as not in the bill of materials or not to be populated is left out.

It points out components that it doesn't know, those that could be two parts, and a works order that takes another number than its boards have.

### Links from other apps

`jobview://open?project=/full/path/workshop&part=mouse` shows a part, and `…&order=WO-012` a works order. `project` is the folder with `jobview.toml`. `part` is the part's `key`. Without either, the link just opens the project. As in any link, spaces and signs such as `/`, `+` and `&` in names are written as `%20`, `%2F`, `%2B` and `%26`.

A link only shows, and changes nothing in a project. If another project is open, JobView asks before it leaves that one. It says so if the folder isn't a project, or if the part or works order isn't in it. macOS only, and only once the app has been opened.

## Changing the list

When the design changes, change the list: in the window, or by asking Claude Code. Both do the same, and both show what would happen, in words and in money, before anything does.

- **Parts:** "Add…" on Buying, or "Change…" and "Retire…" beside a part. A part you retire is not needed, or another takes its place in every works order. It leaves the buying list and the totals, and what you bought of it stays recorded. Another pack size makes the price unknown until you set the new one.
- **Works orders:** "Add…", "Change…" and "Remove…" on Works orders. "Change…" at its parts says which parts it takes, and how many for all that it makes. An order that would wait for itself is refused. One you have started keeps its parts until you put it back to not started.
- **Several at once:** "Add to a set…" puts a change aside. The status bar says how many there are; click that to see what they do together and to make them. If one can't be made, none is.

## Designs in the window

Designs has every part that is being designed, and how far each is. One design shows its revisions, requirements, findings and questions, each with where it comes from, and what it still needs. Begin one with "Start a design" beside a part that is made and has no model yet, or with Claude Code.

What only you can say is counted beside Designs, and is on What's next as "Waits for you":

- **A question with options:** "Choose…" at an option, and write why. "Open again" takes that back.
- **An assumption**, which is a requirement without a source. "Accept" makes you its source. If it isn't right, "Change…" it.
- **What the part has to do**, if there is no requirement yet. "Add…" one.
- **A revision:** look at its model, next to the one before, then "Approve" it or "Send back…" with what has to be different.
- **A trial piece:** make the first one, measure it, and say how it is.

A revision is the design's files as they were at one time, with what changed and why. Claude Code adds one once no question is open, and only with all the files that the part needs: for a print, what it is drawn from, a STEP file and a 3MF file. **Only you can approve it, and only here.** Until then no works order that makes the part can start, and after that only the first. If one of the files changes afterwards, the approval no longer counts, and it takes a new revision. Works orders for parts without a design are as before.

<a id="checks"></a>**Each revision is tested before you see it as waiting for you.** What is tested [follows from how the part is made](docs/domain-model.md#what-each-kind-needs). The page lists every test, how it went and who says so:

- **Tested by JobView:** that the STEP file opens, that its bodies are closed and have names, that what is in the 3MF file fits the printer, and that each component on a board has a part number or a value. With [KiCad](https://www.kicad.org) 8 or newer on the computer, its electrical and design rules too: errors fail, warnings are only told.
- **Reported:** Claude says that it passed. JobView can't test it here, such as whether two parts run into each other.
- **Assumed:** nobody tested it, or it failed and there is a reason to go on. The reason is there, and so is what JobView found.

You can't approve a revision while a test has failed or wasn't done. Whether a print fits can only be tested once JobView knows your printer: tell Claude Code which one you have.

<a id="trial-pieces"></a>**Then the first one is made, and measured.** That is the trial piece. A works order that makes several can begin with one. Any other order for the part waits until you say how it is, here or to Claude Code:

- **It is right:** give what you measured for each assumption, which settles it. The design is released: its STEP, 3MF or KiCad files become the part's design files, in place of those of the revision before, and a print order that has no file gets its print file. All the orders can start.
- **It isn't right:** say what is wrong. The order goes back to not started with its steps unticked, unless what it made was used already, and the design needs a new revision.
- **None needed:** say why. The design is released as it is, and what was assumed stays in sight.

JobView keeps copies of the models of the last two revisions of each design on this computer, not in the project, so on another computer the one before may not be there to look at.

A works order of the kind Design shows the designs of the parts whose making waits for it. A design shows those orders, and the ones that make the part.

## Comments

Every part and every works order has comments: one text in [Markdown](https://commonmark.org/help/), for measurements, decisions, warnings and links to wherever you discuss things. A line break stays one. HTML in them is shown as text, pictures aren't loaded, and only `https` and `mailto` links work.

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

- "What can I start this weekend, and what is still missing for the rest?"
- "The panel screws arrived. Record it."
- "The panels use M3 × 12 screws now instead of M3 × 10. Change the list."
- "Which parts have no source? Find me a shop for each, and note those that you can't find."
- "Let's design the lid. It has to close without screws. What do you need to know?"
- "The first hook is printed. It is 32 mm wide and holds, but the hole is too tight."
- "I finished step 3 of WO-019. The regulator gives 3.31 V: note that."

A design is kept as you talk: what the part has to do, what was found out, and what was decided, each with where it comes from. Claude Code sees what is still missing, and the window shows it on [Designs](#designs-in-the-window). With it comes a guide for the phase that the design is in and for the way the part is made: what to ask you, which files to make and how they are tested. What holds for all your parts goes into [`design-rules.md`](#design-rules).

You don't have to explain any of that. Start with what you want.

It has the app's rules: an order that isn't ready can't be started, and nothing is ever ordered. An open window shows a change within a second; it doesn't have to be open.

It works on the project of the folder that Claude Code was started in, or the one directly in that repository, such as `workshop/`. You can make that project while Claude Code runs. Until there is one, it reads the project that JobView opened last, and changes one only if Claude Code names it. So say which you mean, by its name or its folder: "Add these screws to the garden shed." That works for any other project too. `JOBVIEW_PROJECT` sets the project for good. Claude Code can edit the files by hand too. The tools are safer, since they check the rules first and change every file that belongs to a change.

## How it decides

- **Ready** means every order it follows is done and every part is here.
- Starting an order takes its parts out of stock. "Back to not started" returns them.
- An order finishes once every step is ticked. What it made can then be used by the next one.
- A change that would use a part twice is refused.

## Working on it

```sh
devbox run dev    # the app, reloading as you edit
devbox run test   # everything: types, build, tests, formatting, lints
devbox run browser   # the back end for a browser; then `devbox run npm run dev` and http://127.0.0.1:1430
```

With Node 24 and Rust of your own, `npm run app` and `npm run ci` do the same. [CONTRIBUTING.md](CONTRIBUTING.md) has the rules and how to release.

`devbox run browser` starts without a project. `JOBVIEW_PROJECT` names one, and `JOBVIEW_DATA` a folder for the settings, which are otherwise forgotten when it stops. Set both for the app too, to try things without touching your own. A browser can't tell where a file is, so give the paths in the address: `?folder=/path/to/project&model=/path/to/part.step`. `?link=` takes a `jobview://` link, itself written as in any address. `PORT=1440` for both commands runs a second pair next to the first.

The code has three layers, and each only knows the ones above it:

| Layer | Does |
|---|---|
| `src-tauri/domain` | The words and rules of [the model](docs/domain-model.md): parts, works orders, how far each is, what it costs, what is wrong, and which changes are allowed. No files, no TOML, no window |
| `src-tauri/project` | Reads and writes a project's files, and looks up the design's |
| `src-tauri/src`, `src` | The app: the window, the MCP server, git, and the pages |

`src-tauri/project`, with the domain in it, reads a project without the app. `devbox run -- cargo run --manifest-path src-tauri/Cargo.toml -p jobview-project --example parts -- /path/to/project` prints all that it comes to. Another program takes it at a fixed commit:

```toml
jobview-project = { git = "https://github.com/danielfoord/jobview", rev = "…" }
```

The model loader is StepView's, at the commit named in `src-tauri/Cargo.toml` (three times, all the same).

| File | Holds |
|---|---|
| `src-tauri/domain/src/part.rs`, `order.rs`, `purchase.rs`, `project.rs` | What a part, a works order, a purchase and a project are, and how far each is |
| `src-tauri/domain/src/stock.rs`, `bill.rs`, `costs.rs` | How much is needed and here, what goes into what, and what it costs |
| `src-tauri/domain/src/rules/` | The rules: `faults` are refused, `gaps` pointed out |
| `src-tauri/domain/src/state.rs` | All of that together, which is what the pages and the MCP server show |
| `src-tauri/project/src/files.rs`, `files/write.rs` | The files of a project: reading, checking and writing |
| `src-tauri/src/checks.rs` | The tests of a revision that JobView runs itself |
| `src-tauri/src/guide.rs`, `guide/*.md` | What Claude Code is told in each phase of a design, and for each way to make a part |
| `src-tauri/project/src/disk.rs`, `step.rs` | What is known of the design's files, and the names in a STEP file |
| `src-tauri/project/src/kicad.rs`, `src-tauri/domain/src/component.rs` | The components on a KiCad board, and which part each is |
| `src-tauri/project/src/find.rs` | From a file that is open in another program to its part |
| `src-tauri/domain/src/changes/` | Every change, and whether it is allowed: `parts`, `orders`, `work`, `buying`, `models` and `comments` |
| `src-tauri/src/store.rs` | Locking, reading and writing the project around a change |
| `src-tauri/src/spreadsheets.rs` | The lists as CSV |
| `src-tauri/src/git.rs`, `src/changes.ts` | The Changes page: status, commit, push and log |
| `src-tauri/src/import.rs` | Moving the database of 0.3 and older into a project |
| `src-tauri/src/settings.rs` | The last project, and the recent ones |
| `src/work.ts` | What the pages say about works orders, ticked parts and recent projects |
| `src-tauri/src/log.rs`, `src/screen.ts` | The error log, and what a page shows when it can't be drawn |
| `src-tauri/domain/src/source.rs` | Where to buy a part |
| `src-tauri/src/git/run.rs`, `src-tauri/src/process.rs` | Running git and other programs |
| `src-tauri/src/link.rs`, `src-tauri/Info.plist`, `src/links.ts` | `jobview://` links |
| `src-tauri/src/stepview.rs` | Reading a model, and opening it in StepView |
| `src-tauri/project/src/boards.rs`, `src-tauri/src/boardview.rs` | Which circuit board belongs to a file, and opening it in BoardView |
| `src-tauri/src/bambustudio.rs` | Opening a print file in Bambu Studio |
| `src-tauri/src/mcp.rs`, `src-tauri/src/mcp/edits.rs` | The MCP server for Claude Code |
| `src-tauri/src/mcp/projects.rs` | Which project a call to it is about |
| `src-tauri/src/claude.rs` | Adding JobView to Claude Code, and removing it |
| `src-tauri/tests/project.rs` | A made-up project, `src-tauri/tests/observatory`, built to the end |
| `src/project.ts`, `src/ui.ts` | The project as it was last read, and what the user is looking at |
| `src/pages/`, `src/pieces.ts` | What each page shows, and what several of them are made of |
| `src/frame.ts`, `src/draw.ts` | What is around the pages, and drawing all of it |
| `src/input.ts`, `src/commands.ts`, `src/act.ts` | Clicks and writing, the menu bar and the keyboard, and what they do |
| `src/edit.ts`, `src/record.ts`, `src/problems.ts`, `src/claude.ts` | The dialogs |
| `src/main.ts`, `src/session.ts`, `src/start.ts` | Starting, opening a project and keeping up with it, and the start screen |
| `src/markdown.ts` | Showing comments |
| `src/edit.ts`, `src/edits.ts` | The dialogs that change the list |
| `src/viewer.ts`, `src/model.ts` | The 3D view, and reading what the loader packs |
| `src/thumbs.ts` | The small pictures in lists |
| `src-tauri/src/updates.rs`, `src/updates.ts`, `scripts/updates.mjs` | Updating the app, which is the same in StepView |
| `src-tauri/src/menu.rs` | The menu bar. `src/commands.ts` carries out what is chosen |
| `src/styles.css`, `src/theme.ts`, `src-tauri/src/theme.rs` | The look, which is StepView's |

## Licence

[MIT](LICENSE)
