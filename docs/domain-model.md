# Domain model

What JobView, [StepView](https://github.com/danielfoord/stepview) and [BoardView](https://github.com/danielfoord/boardview) mean by a part, a print, a board and a works order, and which rules hold.

**Status: a proposal.** What isn't built yet is marked *new*.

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

*New.* Stored with the order, as `kind`.

| Kind | Makes | Takes |
|---|---|---|
| `decide` | Nothing | Nothing |
| `design` | Nothing. Its result is a design file | Nothing |
| `print` | A print | Filament |
| `solder` | A board | A bare board and components |
| `assemble` | An assembly | Any parts |
| `check` | Nothing | Nothing |

An order without a kind still works, and only the rules for every order apply to it. That is also the place for work that none of these fit, such as sawing.

## State

Worked out by JobView, the same in all three programs.

- **Works order:** waiting, ready, started or done. It is ready when every order it comes after is done and everything it takes is here.
- **Bought part:** to buy, on the way, or here.
- **Made part:** to make, being made, or made.

## Rules

JobView refuses a change that breaks a rule marked **must**. For the others it says what is wrong and goes on working, since a list is often unfinished. The same goes for a file that was edited by hand.

**Every order and part**

1. **Must:** everything that is named exists: parts, orders, stages.
2. **Must:** no order waits for itself, also not through others.
3. A made part has an order that makes it. A bought part has none.
4. A part is taken by some order, or is a trial piece or the project's own part. A retired part is taken by none.
5. *New.* An assembly that takes something made in the same stage is listed after the order that makes it. This follows from what it takes, without `after`.

**`print`** *(new)*

6. One order is one print file, and one print file has one order. To print it twice, the order has a quantity.
7. It takes filament only, and all of it of one material. Several colours are fine.
8. What it makes has two design files: the print file, and the STEP file of the whole with the names of what is printed.

**`solder`** *(new)*

9. It takes one kind of bare board, and components.
10. What it makes has the KiCad board as a design file. Each component on it is known as a part, or is listed as unknown.

**`decide`, `design`, `check`** *(new)*

11. They make nothing and take nothing.

**The same thing twice.** If both can be made together, that is one order with a quantity. If the first has to be tried before the second is made, there are two orders, and the second comes after the first.

## How a file leads to a part

Each program knows its own names. A design file connects them to a part.

| Program | What you click | How it finds the part |
|---|---|---|
| StepView | A body with a name, in a STEP file | The part whose design file is this file and names this body. If a print and an assembly both do, the print: the smallest wins |
| BoardView | A component such as `U3`, on a KiCad board | Its `MPN` field is the `mpn` of a part. *New:* a component without one, such as a resistor, goes by value and footprint, which the part lists under `fits` |
| Printer | A print file | The order whose `file` it is |

## Who does what

- **JobView** is the only program that writes. It holds the data, checks the rules and works out the states.
- **StepView and BoardView** read. *New:* for what you click they show the part, its state and the order that makes or takes it, and open it in JobView with a `jobview://` link. They find the project as JobView does: in the repository that the file is in.
- Without a project, both work as they do now.
- The names, the format of the files and the rules are written once, in a library in this repository. *New:* the others use it at a fixed commit, as JobView does with StepView's model loader.

## Not in the model yet

Printers, spools and what is left on them, and the result of a print. They belong to [taking a print order to a printer](https://github.com/danielfoord/jobview/issues/41).

## To decide

1. **`fits` for resistors and capacitors**, or give every component in KiCad an MPN? Suggested: `fits`, since the maker of a resistor doesn't matter.
2. **Should a wrong print be refused, or only pointed out?** Suggested: pointed out, so that an unfinished order can be saved.
3. **Is a kind needed for work by hand**, such as sawing or drilling? Suggested: not until a project needs it.
