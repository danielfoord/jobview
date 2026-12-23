# JobView

Parts lists, buying and works orders for a build. A desktop app: Tauri, Rust, SQLite and Vite. It comes loaded with the [CJ4 console](https://github.com/danielfoord/cj4). It is the companion of [StepView](https://github.com/danielfoord/stepview): it looks the same, reads models with the same code, and opens them there.

| Page | Shows |
|---|---|
| What's next | Orders you can start, orders that only wait for shopping, and the money |
| Works orders | Every job in order. Each has a page: its steps, what it waits for, its parts, its model and your notes |
| Buying | Everything to buy, by kind or shop. Tick several to record them together; mark a whole delivery as arrived |
| Bill of materials | What goes into what, and what each part of the station costs |

**It never orders anything.** You buy the part, then record it here. A part without a price says so, and so does one that isn't designed yet. Totals say how many are missing.

## Running it

Needs Node 24, Rust and Xcode's command-line tools.

```sh
npm install
npm run app       # run it
npm run bundle    # build JobView.app, in src-tauri/target/release/bundle/macos
```

Needs macOS 14.5 or later. Your data is in `~/Library/Application Support/io.github.danielfoord.jobview`: the file `jobview.db`, and the folder `jobview.models` with the model files you added. Back up both. To try things without touching it, set `JOBVIEW_DB` to another file. If you used it when it was called Jobcard, the first start copies your data over and leaves the old file alone.

## Models

Any part can show a STEP, STL, OBJ or 3MF file, to turn and zoom.

- **The project's own files** are read from your copy of its repository, so they are always as new as that. Choose the folder once, on What's next.
- **Your own**, for any part: "Add a file…", or drop it on the window. JobView keeps a copy.
- A part that sits in a bigger assembly is shown in orange, with the rest see-through.
- **Open in StepView** opens the file there and selects the part. That needs a StepView that knows `stepview://` links; an older one just opens the file.

## How it decides

- **Ready** means every order it follows is done and every part is here.
- Starting an order takes its parts out of stock. "Back to not started" returns them.
- An order finishes once every step is ticked. What it made can then be used by the next one.
- A change that would use a part twice is refused.

## Updating it from the CJ4 repository

```sh
npm run snapshot -- ../cj4
```

This reads [`projects/cj4/plan.toml`](projects/cj4/plan.toml) and the files it names, and writes `projects/cj4/snapshot.json`, which is built into the app. The app takes on the new plan when it next starts. Purchases, prices, ticks and notes stay, and order numbers never change. An order you have started keeps the parts and steps it had. A price you saved wins over the plan's.

| From the CJ4 repository | From `plan.toml` |
|---|---|
| Board parts lists, the frame's cut list and hardware, the panels' tables of bought parts, assembly steps, plastic by volume of the print files | How things nest, prices, what waits for what, what isn't designed yet, which model file shows a part |

It fails if the plan names something that doesn't exist, if nothing uses a part, or if two orders wait for each other.

Filament weights are for solid parts, without supports or waste from colour changes.

## Working on it

```sh
npm run ci        # everything: types, build, tests, formatting, lints
npm run browser   # the back end for a browser; then `npm run dev` and http://127.0.0.1:1430
```

`npm run browser` forgets everything when it stops, unless `JOBVIEW_DB` is set. Adding models needs it set. A browser can't tell where a file is, so give the paths in the address: `?folder=/path/to/cj4&model=/path/to/part.step`. `PORT=1440` for both commands runs a second pair next to the first.

The model loader is StepView's, at the commit named in `src-tauri/Cargo.toml` (three times, all the same).

| File | Holds |
|---|---|
| `src-tauri/src/plan.rs` | Reading a project into a snapshot |
| `src-tauri/src/store.rs` | The database and all the rules |
| `src-tauri/src/stepview.rs` | Reading a model, and opening it in StepView |
| `src-tauri/tests/project.rs` | The CJ4 plan checked against its design, and built to the end |
| `src/main.ts` | The pages |
| `src/viewer.ts`, `src/model.ts` | The 3D view, and reading what the loader packs |
| `src/thumbs.ts` | The small pictures in lists |
| `src/styles.css`, `src/theme.ts` | The look, which is StepView's |
