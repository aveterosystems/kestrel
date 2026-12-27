# Making parts

When no library has a part, Kestrel makes its footprint from the drawing in the datasheet. `crates/make` does it, and knows nothing of the window.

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
