# Making parts

When no library has a part, Kestrel makes its symbol from the list of pins in the datasheet, and its footprint from the drawing. `crates/make` does it, and knows nothing of the window.

In the app it's **New footprint from package** and **New symbol from pins**, in the File menu, in the search and in the two editors. The drawing follows each letter that is typed. What is made opens in the editor, not saved yet, to be corrected by hand.

The [assistant](ASSISTANT.md) makes parts with the same engine when no library has one. They go to the library `Project_parts` in the project's folder once the user accepts, with a line in the project's own tables, so that KiCad finds them too. The description of a footprint names the document and page of its figures.

## Footprints

There are two ways in:

- **From a land pattern** that the datasheet draws. Its pads are taken as they are, one by one or by their size and how far they are apart. A drawing from below is turned over.
- **From the sizes of the package** with their tolerances. The pads follow from these by the published method.

| Packages | Method |
|---|---|
| Chips, MELF, moulded bodies, SOT, SOIC, TSSOP, QFP, QFN, DFN | IPC-7351B: least span + 2 toes + √(C² + F² + P²) and so on, with its fillets for levels A, B and C. F is 0.1 mm and P 0.05 mm, as in KiCad's footprint generator, which most of this is ported from |
| Leads folded under the body | IPC-7351 table 3-11 |
| MELF | IPC-7351 table 3-7 |
| Balls and lands in a grid | IPC-7352 table 3-11 |
| Pins through the board | Holes by IPC-2222, pads by IPC-2221 |

What gives way is said in a note: leads that would come within 0.2 mm of the exposed pad, corners of a QFN that would come closer than the board's clearance, and pads of pins that are close together.

An exposed pad gets paste on 65 % of it, in several openings. It has thermal vias only when they are asked for, and never with a hole or ring smaller than the board allows.

Courtyard, fabrication outline, silkscreen and the mark of pin 1 follow KiCad's library convention: F5.1 to F5.4, F6.1 to F6.3, F7.2, F7.3, F7.5 and F9.1.

### Checked against KiCad's library

KiCad's footprint generator holds the published sizes that its library is made from. `crates/make/tests/against_kicad.rs` makes the footprints again from those sizes, and compares place and size of every pad with the library of KiCad 10.0.0. Pads are the same when nothing differs by more than 0.01 mm.

| Family | Footprints the same | Pads the same | What differs |
|---|---|---|---|
| BGA, CSP | 233 of 233 | 58,055 of 58,055 | |
| QFP | 57 of 57 | 5,689 of 5,689 | |
| SOIC, SSOP, TSSOP | 168 of 168 | 4,341 of 4,341 | |
| TSOP | 19 of 19 | 744 of 744 | |
| DFN, SON | 80 of 80 | 763 of 763 | |
| QFN | 240 of 259 | 8,269 of 8,699 | 18 have corners closer than 0.2 mm. KiCad cuts those corners off or leaves them, and we shorten the pads by up to 0.14 mm. In one, `Texas_RUM0016E`, KiCad has pads 13 to 16 in the middle of the part |
| LGA and others without leads | 19 of 21 | 144 of 172 | The same corners |
| SOT-23 and alike | 20 of 21 | 154 of 157 | SOT-23 by 0.025 mm. Not explained |
| Chips | 46 of 47 | 92 of 94 | R_0508 is shorter than 1.6 mm, for which IPC has smaller fillets. KiCad takes the larger |
| Tantalum | 0 of 22 | 0 of 44 | KiCad has smaller fillets than the table of IPC. Up to 0.31 mm |
| Pin headers | 0 of 234 | 0 of 7,371 | Places are the same. KiCad has sizes of its own, which no standard gives: 1.7 mm for our 1.75 at a pitch of 2.54, and up to 0.4 mm less at finer ones |
| DIP | 0 of 30 | 0 of 634 | Places are the same. KiCad has 1.6 mm for our 1.4 |

Of 1,504 entries 1,191 are compared. Of the rest, 170 have another name in the library, and 143 have something that was set by hand in the generator, such as single pads, heels or numbers. The test prints each reason.

KiCad opens all 1,191 files. The checker of KiCad's library convention has nothing to say of them but this: there is no link to a datasheet and no 3D model, the mask of through-hole pads is written as two layers instead of `*.Mask`, and exposed pads have their paste in separate openings, for which it reports KiCad's own QFN too.

### Not covered

- Leads bent under the body (PLCC, SOJ), and tabs as of a DPAK. Give their land pattern.
- Grids with two pitches or shifted rows.
- Pins that keep their number when another is absent. Correct those in the editor, or give the land pattern.
- The courtyard is a rectangle, where KiCad follows body and pads.

## Symbols

A symbol is made from a list of pins: number, name, kind, and if wanted group, unit and side. The list can be typed or pasted, from a datasheet or a spreadsheet, with a line of titles or without.

- Inputs go left and outputs right. Pins that go either way fill the shorter side. Supplies go up and grounds down. In a part that gives power, its input is at the left.
- Pins of a group stay together, and buses count up.
- The pads of one supply are one pin with several numbers, as KiCad 10 has them. Pins that join nothing are hidden on the edge of the body, and never stacked.
- Without a kind the name decides, as `VDD` or `SCK` do. What can't be told is left unspecified and said.
- Each unit has a drawing of its own. What belongs to no unit, such as the supplies, is the last.

These are the rules S3.1 to S3.3, S3.6, S4.1 to S4.4, S4.6, S5.2 and S6.2 of KiCad's library convention.

A symbol that nearly fits can be **copied with changes**: a pin more, such as that of the pad under the body, or pins on other pads. Everything else in the copy is as it was.

### Checked against KiCad's library

`crates/make/tests/kicad_symbols.rs` takes the pins of every symbol of KiCad 10.0.0 with three or more, and draws 21,519 symbols from them. All have the same pins, all on the grid, none over another. Another 63 are refused, as one number is there twice. A pin for the pad under the body could be added to a copy of 21,211 of them, with every other pin unchanged. It goes to another side if its name would run into others at the bottom.

The checker of KiCad's convention was run on every 15th of these, 1,434 in all. It finds fault with kinds of pins (100), which are those of the library, and with what this test leaves out: datasheet, keywords and footprint. Two have a ground pin at the side, as the library doesn't say it is one.
