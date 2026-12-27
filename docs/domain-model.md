# Domain model

What JobView, [StepView](https://github.com/danielfoord/stepview) and [BoardView](https://github.com/danielfoord/boardview) mean by a part, a print, a board and a works order, and which rules hold.

What isn't built yet is marked *new*. [The epic](https://github.com/danielfoord/jobview/issues/50) has the work.

## Things

```mermaid
erDiagram
    PROJECT ||--|{ STAGE : "is done in"
    STAGE ||--o{ WORKS_ORDER : groups
    WORKS_ORDER }o--o| PART : makes
    WORKS_ORDER }o--o{ PART : takes
    WORKS_ORDER }o--o{ WORKS_ORDER : "comes after"
    WORKS_ORDER ||--o{ STEP : has
    PART ||--o{ SOURCE : "is sold by"
    PART ||--o{ PURCHASE : "was bought in"
    PART ||--o{ DESIGN_FILE : "is drawn in"
    PART |o--o| DESIGN : "is worked out in"
```

| Thing | What it is | Example |
|---|---|---|
| **Project** | A folder with everything below, and the one part that it all leads to | Garden shed |
| **Stage** | A group of works orders, in the order the work is done | Make the parts |
| **Part** | Anything that is bought or made. It is one or the other, never both | Screw, door |
| **Works order** | One job. It makes a number of one part, or nothing | WO-012 Assemble the door |
| **Step** | One thing to do in a works order, to be ticked | Screw on the hinges |
| **Source** | A shop that sells a bought part, and its price | |
| **Purchase** | What was bought, for how much, and when it came | |
| **Design file** | A file that shows a part, and the names inside it that are this part | `door.step`, `Hinge` |

**The bill of materials isn't stored.** It is worked out: start at a part, list what the order that makes it takes, and do the same for each of those. So its rows are parts, never works orders.

## Kinds of part

| Kind | What it is | Told by |
|---|---|---|
| **Bought** | Comes from a shop. Taken in pieces, or by weight or length | No works order makes it |
| **Shared** | Bought, and one is enough for all, like a roll of tape. Orders need it but don't use it up | `shared` |
| **Print** | What one print job makes | A *print* order makes it |
| **Board** | A bare circuit board with its components soldered on | A *solder* order makes it |
| **Assembly** | Other parts put together | An *assemble* order makes it |
| **Trial piece** | Any made part that proves a design and doesn't go into the project's own part | `trial` |

The kind of a made part is never stored: it follows from the works order. So the two can't contradict each other.

## Kinds of works order

Stored with the order, as `kind`.

| Kind | Makes | Takes |
|---|---|---|
| `decide` | Nothing | Nothing |
| `design` | Nothing. Its result is a design file | Nothing |
| `print` | A print | Filament, which says its `material` |
| `solder` | A board | A bare board and components |
| `assemble` | An assembly | Any parts |
| `check` | Nothing | Nothing |

An order without a kind still works, and only the rules for every order apply to it. That is also the place for work that none of these fit, such as sawing: there is no kind for work by hand until a project needs one.

## Designing a part

A user designs parts together with Claude: they talk in Claude Code, and JobView shows how far each design is and what it waits for. Claude writes through JobView's MCP server. JobView stays the only program that writes the project.

| Thing | What it is | Example |
|---|---|---|
| **Design** | The work of designing one made part. A `design` order asks for it: one that the making of the part waits for | Lit button |
| **Phase** | How far a design is. Not a *stage*, which groups works orders | Checks |
| **Requirement** | What the part has to do, with its source. Without a source it is an assumption | Cap 15.2 mm wide, from the panel's photo |
| **Finding** | What was learned, and from where | The switch needs a hole of 14 mm |
| **Decision** | A question, its options, the one chosen, and why | One gap or three |
| **Revision** | One version of the design files, with what changed and why. Approved, sent back, or waiting | Revision 2 |
| **Trial** | How the first one made from an approved revision turned out: passed, failed, or not needed | The hole is too tight |
| **Check** | One thing tested on one revision: passed, failed or assumed, and who says so | Opens without errors, says JobView |

### Phases

| Phase | Done when |
|---|---|
| Requirements | There is one. Without a source it counts as an assumption |
| Research | What the design depends on is listed, and each has an answer with its source, or is marked as not known |
| Decisions | No question is open. There may be none |
| Model | There is a revision, with the files that its kind needs |
| Checks | Every check that its kind needs has passed on this revision, or is marked as assumed |
| Review | The user has approved this revision |
| Trial piece | It was made and measured, it is right, and each assumption was settled. Skipped if the user says that none is needed |
| Released | The approved revision's files are the part's design files |

The phase is worked out, not stored, so it can go back: a new question makes a design wait for its answer again, and so does a file that changes after the approval. A failed trial leads to a new revision, which starts again at Model.

**The trial piece** is the first one that is made. The first works order that makes the part does that, so it needs no order or part of its own. If an order was done before the revision was approved, the next one does it. If it fails, that order goes back to not started. One that was used already stays done, since undoing it would undo what it went into. A part marked `trial` is something else: a piece that only proves something and never goes into the project. What was measured on that can be written down in the same way.

**The release** makes the revision's STEP, 3MF and `.kicad_pcb` files the part's design files. Those of earlier revisions go, and any other that somebody linked stays. For a print, the names in the STEP file come with it, and the order gets its print file. So nothing has to be linked by hand.

**What waits for the user** is worked out too: each revision to approve, each trial piece, each open question that has options, each assumption, and what the part has to do while there is no requirement. A question without options, or a finding without an answer, waits for whoever researches it.

### Rules

13. **Must:** only the user approves or sends back a revision, in JobView's window. The MCP server has no tool for it.
14. **Must:** an approval is for the files as they were. If one changes, that is a new revision. Two things don't count as a change: how the lines of a text end, and the header of a STEP file that has the time of the export.
15. **Must:** a revision has the files that its kind needs, see below, or it can't go to review. The kind is that of the orders that make the part. While none does, it needs something to look at.
16. An assumption stays in sight until it is measured or the user accepts it.
17. A print, solder or assemble order for a part with a design is held up until a revision is approved. After that the first one can start, which makes the trial piece. The others wait for the release.
18. **Must:** each check says who ran it. What JobView tested itself and what Claude reports are never shown as the same. Claude can't report what JobView can test. If that failed, Claude can only mark it as assumed, with the reason, and what JobView found stays beside it.

### What each kind needs

| Kind | Files | Checks |
|---|---|---|
| **Print** | The source it is drawn from, a STEP file with a name for each body, and a 3MF print file | The STEP file opens without errors, its bodies are closed and named, it fits the printer |
| **Board** | A KiCad project with its schematic and board, and the files for the board's maker | KiCad's electrical and design rules hold, an `MPN` or value for each component |
| **Assembly** | The source and a STEP file of the whole, with a name for each part | Nothing runs into anything else, each name leads to a part |

While no order makes the part, a STEP file has to open without errors, with closed bodies that have names.

**Who runs a check.** JobView runs all of them but the two of an assembly that aren't about the STEP file itself: that nothing runs into anything else, and that each name leads to a part. It needs to know the printer for whether a print fits, and KiCad on the computer for its rules. What it can't run, Claude tests and reports.

- **Closed:** each edge of a body has a face on both sides.
- **A name:** one that a person gave, not one that a program made up, such as `Body001`. Several bodies of one product may share its name, unless that product is the whole file.
- **Fits the printer:** each thing in the 3MF file, as it lies there or turned by a quarter. Where it goes on the plate is up to the slicer.

The source is what gets edited: a script or a CAD file. The STEP file is exported from it, and both are kept. An STL file is no design file, since it has no names and no true curves.

### How Claude knows

The table above is data in the domain. Claude is told what it says, and JobView checks the result against it, so the two can't differ.

1. **[Guides](../src-tauri/src/guide) come with JobView**, one for each phase and one for each kind: what to produce, in which format, and what to ask the user. For example: never guess a size, take it from the maker's drawing or list it as not known.
2. **Claude gets the right one when it needs it.** Each answer from the MCP server about one design has the phase, what is missing, and the guide for it, with the files and checks from the table. So it doesn't depend on Claude remembering a long text from the start.
3. **A project adds its own rules** in `design-rules.md` in the project folder, such as its wall thickness, colours and font. JobView passes them on as they are, and never writes them. The printer is in the project itself, since a check needs it. They come with the guide, and win where they are stricter. They can't switch off a rule marked **must**.
4. **JobView refuses what doesn't fit**, and says why. A guide can be ignored, a refusal can't.

### Open

- How Claude Code learns that the user chose or approved something. At first the user says "continue".

## State

Worked out by JobView, the same in all three programs.

- **Works order:** waiting, ready, started or done. It is ready when every order it comes after is done and everything it takes is here.
- **Bought part:** to buy, on the way, or here.
- **Made part:** to make, being made, or made.

## Rules

JobView refuses a change that breaks a rule marked **must**. For the others, such as a print that takes a screw, it says what is wrong and goes on working, since a list is often unfinished. The same goes for a file that was edited by hand.

**Every order and part**

1. **Must:** everything that is named exists: parts, orders, stages.
2. **Must:** no order waits for itself, also not through others.
3. A made part has an order that makes it. A bought part has none.
4. A part is taken by some order, or is a trial piece or the project's own part. A retired part is taken by none.
5. An order that takes something made in the same stage is listed after the order that makes it. This follows from what it takes, without `after`.

**Files**

12. A file of the design is linked, not copied, so that a part always shows what the design has. A file from elsewhere is copied into the project. A copy with the name of a file of the design, but other contents, is pointed out.

**`print`**

6. One order is one print file, and one print file has one order. To print it twice, the order has a quantity. The exception is a first one that has to be tried before the second: see below.
7. It uses up filament only, and all of it of one `material`. Several colours are fine. It may need other things without using them up, such as a screen to try it on.
8. What it makes has two design files: the print file, and the STEP file of the whole with the names of what is printed.

**`solder`**

9. It takes one kind of bare board (`bare_board`), and components. Nothing in it is made.
10. What it makes has the KiCad board as a design file, or a STEP file that was exported from it. Each component on it is known as a part, or is listed as unknown, and the order takes as many of each as its boards have.

**`decide`, `design`, `check`**

11. They make nothing and use nothing up. A check may need something, such as what it checks.

The files are only asked for once nothing holds the order up, and the design is released if there is one: before that they aren't settled.

**The same thing twice.** If both can be made together, that is one order with a quantity. If the first has to be tried before the second is made, there are two orders, and the second comes after the first. For a part with a design that follows from the trial piece, without `after`.

## How a file leads to a part

Each program knows its own names. A design file connects them to a part.

| Program | What you click | How it finds the part |
|---|---|---|
| StepView | A body with a name, in a STEP file | The part whose design file is this file and names this body. If a print and an assembly both do, the print: the smallest wins. Between others, the one with the longer name |
| BoardView | A component such as `U3`, on a KiCad board | Its `MPN` field is the `mpn` of a part. A component without one, such as a resistor, goes by value and footprint, which the part lists under `fits`. Who made a resistor doesn't matter. If the value only says what a connector is for, the part lists the footprint alone |
| Printer | A print file | The order whose `file` it is |

## Who does what

- **JobView** is the only program that writes. It holds the data, checks the rules and works out the states.
- **StepView and BoardView** read. *New:* for what you click they show the part, its state and the order that makes or takes it, and open it in JobView with a [`jobview://` link](../README.md#links-from-other-apps). They find the project as JobView does: in the repository that the file is in.
- Without a project, both work as they do now.
- The words and the rules are written once, in [the domain](../src-tauri/domain/src/lib.rs), and the format of the files in [a library around it](../src-tauri/project/src/lib.rs). Reading and writing are apart, and only JobView takes the writing. *New:* the others use it at a fixed commit, as JobView does with StepView's model loader.

## Not in the model yet

More than one printer, spools and what is left on them, and the result of a print. They belong to [taking a print order to a printer](https://github.com/danielfoord/jobview/issues/41).
