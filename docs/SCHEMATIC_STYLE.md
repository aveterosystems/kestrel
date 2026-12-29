# How a schematic should look

The rules that Kestrel draws schematics by, where each comes from, and how firmly it is held. They apply to **Arrange sheet** and to everything the assistant draws with `draw_circuit`. The engine is `crates/arrange`.

- **Held** means that no drawing breaks it, or it is refused.
- **Scored** means that every drawing is weighed by it, against the others.
- **Assistant** means that the program can't know it. The assistant is told to do it, and a person does it by hand.

Letters in brackets are the [sources](#sources). *Own* means that nobody publishes a figure for it and we chose one by looking at drawings.

A block is a frame with a bold title at its upper left, and a note at its lower left if it has one. The assistant's groups become blocks by themselves. By hand, select the parts and choose **Frame as block**: the first line is the title, and the lines below it are the note. The same command changes both later. Blocks are plain rectangles and texts in the file, so KiCad shows and edits them.

## On the sheet

| Rule | From | How |
|---|---|---|
| Every connection is exactly as asked. The nets are built again from the drawing and compared | Own | Held |
| Nothing lies on anything else: no text, symbol, wire or label | [L], [G] | Scored above all else, and drawn a second way if it fails. No trial circuit has one, but very crowded sheets can: see [Known limits](#known-limits) |
| Each function is a block in a frame, with its title at the upper left | [I] 7.1.5, [G] | Held where the parts have a group |
| Frames stand on one grid, in rows and columns 2.54 mm apart, with their upper edges in line | Own, [O] | Held |
| Lower edges are in line too, unless a frame would get more than twice as high as it needs to be | Own | Held |
| What comes in stands at the left and the top. Signals and supplies lead to the right and down | [I] 7.1.1, [N], [L] | Scored |
| Blocks that share signals stand near each other | [L] | Scored |
| Blocks that are alike have frames of one size, side by side | Own | Scored |
| The paper is filled evenly, without gaps between frames | Own | Scored |
| Mounting holes and other things without signals come last | Own | Scored |
| The paper is as small as has room for all of it: the sheet's own size first, then A3, A2 and on, or Ledger, C and on | [I] 5.7, [L] | Held |
| Above A3, or from about three functions with a chip each, every function gets a sheet of its own | [L], [B] | Assistant |
| Blocks that a person has moved stay where they are | Own | Held |

## Several sheets

`draw_block_diagram` makes a hierarchy of them. The first sheet has a box for each of the others, with a line on what it does, and wires for the signals between them. The labels that joined the sheets by a global name become hierarchical ones. It can be drawn again whenever sheets or signals come in.

| Rule | From | How |
|---|---|---|
| Signals go from sheet to sheet through the pins of their boxes. Only supplies hold everywhere by their names | [I], Own | Held |
| The same pins are joined as before. The nets are built again and compared, but for names that the diagram brings together | Own | Held |
| The sheet that most signals meet at stands in the middle, what feeds it at its left, and what it feeds at its right | [I] 7.1.1 | Scored, against sides of the same height |
| Signals to the middle run straight. No two wires lie on each other | [P] | Held |
| Pins say which way the signal goes, by what the pins of the parts do. A way that somebody chose stays | Own | Held |
| A box has the colour of what its sheet is for: power, control, memory, interface, analogue, radio, drive or other. So does its line on the cover | Own | Held, by what the assistant says of each |
| Wires hop over those they cross. The first diagram switches that on for the project | Own | Held. Later ones leave the setting alone |
| The first sheet has no parts | Own | Held. Those that are there can go to a sheet of their own |
| The cover is page 1 and the diagram page 2. The cover has the title, what the board does, its key figures, and a list of the sheets with their pages | Own | Held where one is asked for |

## In a block

| Rule | From | How |
|---|---|---|
| Positive supplies point up, and grounds and negative supplies down | [G], [L] | Held for their symbols; scored for the parts between them |
| Supplies and grounds have their symbols, not a label in a box | [K] | Scored so high that a label comes only where no symbol has room |
| Parts in a block are joined by wires. Labels are for what leaves it | [L] | Scored |
| Few crossings first, then few bends, then short wires | [P], [W] | Scored |
| Symbols, wires and labels are on the 1.27 mm grid | [K] S4.1 | Held, but for pins whose library has them off it |
| Chips stand as their library draws them, with inputs at the left | [N] | Held for more than five pins, scored for less |
| The connector of an input stands at the left end of its block, that of an output at the right | [N], [L] | Held |
| Current through a part runs from left to right, or from top to bottom | [I] 7.1.1 | Scored |
| Decoupling capacitors stand in a row at the supply pin that they serve | [L] | Held where the request gives them one group |
| A pull-up, a strap or a capacitor that serves one pin of one chip stands in the block of that chip | [L] | Held where the chip is drawn with it |
| Pin 1 of a connector is at the top | Own | Scored |
| References and values are level where there is room, and beside their part | [L] | Scored |
| References have the usual letters: R, C, L, D, Q, U, J, K | [Y], [I] 7.1.6 | The library has them |

## In words

| Rule | From | How |
|---|---|---|
| Every net has a name that says what it does | [I] 7.1.8 for those that leave their block, Own for the others | Assistant. Each answer lists those without one |
| Where a wire shows the net already, its name only takes room that is left: beside the wire, or at the end of a short one | Own | Held |
| Notes say what can't be seen: voltage and current of a supply, rating of a contact, I2C address, what a strap selects | [S], [I] 5.19 | Assistant. The note stands at the bottom of the frame |
| Every chosen value says why: what it sets, the calculation with its numbers, the value taken, and the page of the datasheet. What is assumed says so | [S] | Assistant. By hand, in the notes of **Frame as block** |
| Pins that stay open have a mark that says so | KiCad's own check | Assistant, and the electrical rule check finds the others |
| Connectors say what goes there, with voltage and current | [G] | Assistant, by the value and the note |
| The title block has a title, a revision and a date | [I] 5.7.2 | Assistant |

## How it is measured

`cargo test --release -p ecad-arrange --test circuits -- --ignored --nocapture` draws ten boards that the assistant has made, each as it was asked for step by step and all at once, and prints a line for each. None may have an overlap.

| Figure | What it counts |
|---|---|
| Overlaps | Pairs of things that lie on each other, among texts, bodies, wires and marks |
| Crossings, bends, wire | As a reader sees them, with the wire in millimetres |
| Labels within | Names that join two pins of one block, where a wire could |
| Boxed supplies | Supplies and grounds with a label for a symbol |
| In line | Blocks whose title stands level with, or right below, that of another one |
| Largest gap | The largest empty rectangle, as a part of the sheet |
| Backwards | Nets that lead from one block back to another one at its left |

`MEASURE=folder` measures schematics that are there already, for a comparison.

## Known limits

- The program finds repeated blocks by their parts, so two channels look alike because the same search gives the same drawing. Channels inside one block aren't compared.
- Until the block diagram is drawn, sheets are joined by global labels. A sheet added after it is too, until it's drawn again. `draw_circuit` says so.
- Only sheets that stand on the first one are joined by pins. A signal that goes on on a sheet further down keeps its global label.
- A signal between boxes that don't stand side by side is joined by a label on the diagram.
- The diagram is drawn anew each time. Boxes that a person has moved don't stay there. Drawings and pictures on that sheet do.
- The colours of a box can't be changed in the window yet, only by the assistant and in KiCad.
- Buses are not drawn. Eight data lines are eight labels, and eight pins on a box.
- Between many parts, names come sooner than long wires, which cross and are slow to find. Of 79 sheets of KiCad's demos drawn anew in one piece, the slowest took 12 s and half took well under a second. 10 pairs of things still overlapped; as their authors drew them it was 189.
- Blocks are never drawn across two frames, so a very large block needs large paper.
- Arranging a sheet with only some of its blocks framed is refused when the loose parts have no room beside the frames. Frame them all, or none.

## Sources

- **[I]** IEC 61082-1:2014, *Preparation of documents used in electrotechnology – Part 1: Rules*. Only its published preview with the contents was at hand, so we go by its headings and by what others report of it, and not by its wording.
- **[N]** IEC 60617, application note A00269, on symbols drawn for a flow from left to right. As others report it.
- **[Y]** ASME Y14.44-2008 (R2024), *Reference Designations for Electrical and Electronics Parts and Equipment*, and IEEE 315-1975, clause 22. As KiCad's library convention applies them.
- **[K]** [KiCad Library Convention](https://klc.kicad.org/), S4.1 for the grid. S4.2 and later could not be read when this was written.
- **[G]** A. Greenberg, [Checklist for Schematics](https://docs.google.com/document/d/1gCPILcrdGZJjRzIDSL-b3ezVReeK5S-7raeub1RohyE), version of 2026-02-15.
- **[L]** O. Lathrop, [Rules and guidelines for drawing good schematics](https://electronics.stackexchange.com/a/28255), Electrical Engineering Stack Exchange.
- **[B]** [A further answer](https://electronics.stackexchange.com/a/447623) to the same question: 17 × 11 inches for most things, and larger only if it has to be.
- **[S]** [A second answer](https://electronics.stackexchange.com/a/153720) to the same question, on showing how values were worked out.
- **[P]** H. C. Purchase, "Which aesthetic has the greatest effect on human understanding?", Graph Drawing 1997.
- **[W]** M. Wybrow, K. Marriott and P. J. Stuckey, "Orthogonal connector routing", Graph Drawing 2009.
- **[O]** R. H. J. M. Otten, "Automatic floorplan design", Design Automation Conference 1982, for frames in rows and columns; D. F. Wong and C. L. Liu, "A new algorithm for floorplan design", Design Automation Conference 1986, for the search.
