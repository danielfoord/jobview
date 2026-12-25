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
10. What it makes has the KiCad board as a design file, or a STEP file that was exported from it. *New:* each component on it is known as a part, or is listed as unknown.

**`decide`, `design`, `check`**

11. They make nothing and use nothing up. A check may need something, such as what it checks.

The files are only asked for once nothing holds the order up: before that there is no design.

**The same thing twice.** If both can be made together, that is one order with a quantity. If the first has to be tried before the second is made, there are two orders, and the second comes after the first.

## How a file leads to a part

Each program knows its own names. A design file connects them to a part.

| Program | What you click | How it finds the part |
|---|---|---|
| StepView | A body with a name, in a STEP file | The part whose design file is this file and names this body. If a print and an assembly both do, the print: the smallest wins. Between others, the one with the longer name |
| BoardView | A component such as `U3`, on a KiCad board | Its `MPN` field is the `mpn` of a part. *New:* a component without one, such as a resistor, goes by value and footprint, which the part lists under `fits`. Who made a resistor doesn't matter |
| Printer | A print file | The order whose `file` it is |

## Who does what

- **JobView** is the only program that writes. It holds the data, checks the rules and works out the states.
- **StepView and BoardView** read. *New:* for what you click they show the part, its state and the order that makes or takes it, and open it in JobView with a [`jobview://` link](../README.md#links-from-other-apps). They find the project as JobView does: in the repository that the file is in.
- Without a project, both work as they do now.
- The words and the rules are written once, in [the domain](../src-tauri/domain/src/lib.rs), and the format of the files in [a library around it](../src-tauri/project/src/lib.rs). Reading and writing are apart, and only JobView takes the writing. *New:* the others use it at a fixed commit, as JobView does with StepView's model loader.

## Not in the model yet

Printers, spools and what is left on them, and the result of a print. They belong to [taking a print order to a printer](https://github.com/danielfoord/jobview/issues/41).
