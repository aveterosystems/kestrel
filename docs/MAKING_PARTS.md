# Making parts

When no library has a part, Kestrel makes its symbol from the list of pins in the datasheet, and its footprint and 3D model from the drawings. `crates/make` does it, and knows nothing of the window.

In the app it's **New footprint from package** and **New symbol from pins**, in the File menu, in the search and in the two editors. The drawing follows each letter that is typed. What is made opens in the editor, not saved yet, to be corrected by hand.

The [assistant](ASSISTANT.md) makes parts with the same engine when no library has one. They go to the library `Project_parts` in the project's folder once the user accepts, with a line in the project's own tables, so that KiCad finds them too. The description of a footprint names the document and page of its figures.

## Footprints

There are two ways in:

- **From a land pattern** that the datasheet draws. Its pads are taken as they are, one by one or by their size and how far they are apart. A drawing from below is turned over. A hole can be a slot, such as 0.6x1.7. One without a pad number has no copper, as for a locating peg. Two numbers in one place, as A1 and B12 of a USB-C socket, are taken with a note, and so are pegs nearer to the pads than the board's limit.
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

A connector drawn from its land pattern can say where the edge of the board is, straight out from the middle of its body. The footprint then has that line and the words "PCB Edge" on the drawings layer, as KiCad's USB sockets do, and nothing is printed past it. Placing puts the line on the edge of the board, so the opening faces out. Without it, the side on which the body reaches furthest past the pads is taken for the front, which is wrong for some sockets.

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

## 3D models

### How a model looks

The same holds for the general shapes, for models made from a drawing and for those you build by hand. The look was agreed in `design/mockup/generic-models.html`.

- **Real sizes.** Length, width, height and pins are those of the part. A size that isn't known is assumed and said to be.
- **Detail that tells you something**: what the part is, whether it fits, and which way round it goes. So openings for wires and plugs, notches, polarity bands, levers, shafts and the mark of pin 1 are drawn.
- **Nothing for show.** No logos, printing, marks of the mould, or rounding that the drawing doesn't have. The edges of a moulded body are cut back a little, and no more.
- **Colours from a fixed list**, one plain colour for each material, never a texture. Made models take theirs from the general shapes (`solid.rs`) wherever these have the colour, so that both look alike on one board.
- **Leads are metal**: tinned, gold or copper. A pin in another colour is refused.

### General shapes

A part whose 3D model cannot be found gets one of Kestrel's own, in the 3D view and in the STEP export. `crates/render/src/three/generic` builds it from sizes. No model of KiCad or of a maker is copied.

| Families | Sizes from |
|---|---|
| Chips, power inductors, diodes, crystals, SOT, SOIC, SSOP, QFP, QFN, BGA, electrolytics, LEDs, tactile switches, pin headers and sockets, USB-C sockets | The name of the footprint or of the model, then the standard of the package, then the pads |
| All others: connectors, jacks, card and USB sockets, sockets, transistors with a tab, metal cans, switches, potentiometers, relays, power modules, transformers, chokes, batteries, radio modules, displays, sensors, shields, heatsinks, valves and more | The body drawn on the fabrication layer, or the sizes in the name where none is drawn. Pins stand where the pads are |

`kinds.rs` says which family a footprint belongs to, by how its name or its library begins. An opening, a shaft, a window or a digit stands where the footprint draws it. Openings face the way they do in KiCad's model of a relative, where it has one.

A footprint does not hold the height of a part. For the second row it comes from the first of these that has it, and Properties says which:

1. The name or the description of the footprint, such as `H7mm`, "height 25mm" or `22.61x23.11x14.19mm`.
2. The maker's datasheet, by series. `series.rs`, `series_connectors.rs`, `series_controls.rs` and `series_modules.rs` hold the heights and whose datasheet each is from: 15.7 mm for Omron's G2RL.
3. The usual height of the kind, in `usual.rs`, for a series that isn't in those tables. Properties says that it is assumed.

A part of another kind, or with no size to be found, is shown as a plain grey block, through which its pads can just be made out.

### Counted over KiCad's library

KiCad 10 does not ship the 3D model that 7,324 of its 15,428 footprints name. 6 of those are still a block. The test `parts_of_kicad_without_a_model` counts them:

`cargo test --release -p ecad-render --lib parts_of_kicad -- --ignored --nocapture`

| Library | No model | Still a block |
|---|---|---|
| Connectors | 3,830 | 5 |
| Packages | 1,387 | 0 |
| Terminal blocks | 575 | 0 |
| Inductors | 295 | 0 |
| RF modules, antennas and shields | 156 | 0 |
| Potentiometers | 111 | 0 |
| Converters, AC and DC | 95 | 0 |
| Fuses | 90 | 0 |
| Buttons and switches | 75 | 1 |
| Transformers | 72 | 0 |
| All others | 638 | 0 |

The 6 are four Molex EdgeLock footprints, which are only pads on the edge of the board as the part is on the cable, one where the board itself is the SD card, and one switch whose drawing has no body.

Of the 7,318 models, 4,344 have an assumed height. Most makers of connectors don't give their datasheets to a program, and many links in the library are dead. Length, width and pins are those of the footprint in all of them.

50 models reach outside the courtyard, and 6 have a lead off its pad. Most are light pipes and connectors whose courtyard in the library is smaller than the body it draws.

### Not covered

- Vertical USB-C sockets are drawn lying down.
- A push button with its plunger at the side is drawn with it on top.
- What a footprint doesn't draw is left out: ribs, printing, and the shape of a latch beyond its kind.

### Made from a drawing

A model for a single part is made from the sizes in a datasheet, by the assistant or by hand. `crates/make/src/body` does it, beside what makes footprints and symbols from the same drawings, and shapes the solids with those of `generic`.

By hand it's the **3D** view of the footprint editor. Start from the general shape or from nothing, add boxes, cylinders and outlines, cut into them, copy them in a row, and type each size with where it's from. Or choose a STEP file that you have, and move, turn or scale it. The model is saved with the footprint.

The body is kept as lines of text, in the head of its STEP file, so that it opens again with its sizes and sources. This is the slide switch below, as the assistant wrote it:

```
[1] EG.pdf, page 5, EG 1271 drawing
[2] assumed: standoff feet height from the 0.30 figure under the body ends, front view
[3] assumed: split of black base and metal cover measured in the picture and photo
[4] assumed: actuator drawn at the pin 1 end of the 4.20 slot, as in the top view
total 8.5,3.5,5.5 [1]
box black at -1.35,1.6,0 size 0.8,3.5,0.3 [2]
box black at 6.35,1.6,0 size 0.8,3.5,0.3 [2]
box black at 2.5[1],1.6[1],0.3[1] size 8.5[1],3.5[1],1 [3]
box metal at 2.5[1],1.6[1],1.3[1] size 8.5[1],3.5[1],2.2 round 0.3 [3]
cut box at 2.5[1],1.6[1],3.3[1] size 4.2[1],2,0.3 [3]
box black at 1.4[4],1.6,3 size 2,2,2.5 [1]
pins metal straight size 0.7,0.3 below 3 up 0.5[2] pads 1-6 [1]
```

| Part of it | What there is |
|---|---|
| Solids | Box, cylinder, and an outline raised to a height, along x, y or z. Each can have a chamfer or rounded edges, cuts, and copies at a pitch |
| Pins | Straight through the board, gull wing, J, flat, or none. They stand where the pads are |
| Colours | Fourteen, named: black, grey, white, beige, brown, red, orange, yellow, green, blue, metal, gold, copper, clear |
| Sources | A document and page, the user, or assumed with the reason. One for a line, or for a single size |

A body from the assistant is taken only if all of this holds. By hand the same is listed as problems, and doesn't stop you from saving:

- Every pad has a pin, or is said to have none, and at least 70 % of each foot is on its pad. What goes into the board has a hole there.
- The body is within 0.25 mm of the one on the fabrication layer, or the line `differs` says why not.
- It stays inside the courtyard, but for the sides that it's said to go over the board's edge.
- Length, width and height are those of the drawing within its tolerance, and 0.05 mm for rounding.
- Nothing floats, and nothing is wholly inside something else.

The model is a STEP file in `Project_parts.3dshapes`, linked from the footprint as KiCad does it. A footprint of another library is copied to `Project_parts` first, as the libraries of others aren't changed.

#### Tried on five parts

The assistant made these on 2026-12-27 from the makers' datasheets. The sizes are length, width and height in mm. KiCad 10 opened all five and drew them on their pads.

| Part | In the drawing | Made | Off by |
|---|---|---|---|
| Omron G2RL-1, relay | 28.8 × 12.5 × 15.5 on average, at most 29 × 12.7 × 15.7 | 28.8 × 12.5 × 15.5 | 0 |
| JST B4B-PH-K-S, header | 9.9 × 4.5 × 6.0 | 9.9 × 4.5 × 6.0 | 0 |
| Traco TEL 12, DC/DC module | 23.8 × 13.7 × 10.2 | 23.8 × 13.7 × 10.2 | 0 |
| E-Switch EG1271, slide switch | 8.5 × 3.5 × 5.5 | 8.5 × 3.5 × 5.5 | 0 |
| Bourns PEC12R-3x17F, encoder | 13.4 × 12.4 × 17.5 without its lugs | 15.3 × 12.4 × 17.5 with them | 0 for the body |

That says the total sizes are right, as the check asks for them. Whether a detail in between looks like the part is for you to judge: the proposal shows each model beside its drawing.

#### Starting from the general shape

`crates/make/tests/bodies_from_generic.rs` turns the general shape of every footprint of KiCad's library that has one into a body to go on from. Of 13,355, 10 can't be built. Another 5,065 are built but have problems to correct first. Over a third of those are pin headers, sockets and socket strips, whose general shape isn't always the size of the body on the fabrication layer.

#### Not covered

- WRL files are linked, and KiCad shows them. Kestrel shows its general shape instead.
- Surfaces that are curved in two directions, such as the dome of an LED, and letters on the body.
- Threads, springs and bent levers are drawn as plain cylinders and boxes.

### Makers' STEP files

Kestrel doesn't download them. You can choose one that you have. For the program to fetch them itself, this would have to be settled first:

- **The terms of each maker.** They differ, and there's no one licence. What we could read on 2026-12-27:

| Whose | What its terms say |
|---|---|
| [Würth Elektronik](https://github.com/WurthElektronik/KiCad-Library), KiCad library with 3D models | [May be downloaded and changed, and designs with them shared](https://raw.githubusercontent.com/WurthElektronik/KiCad-Library/master/License_Terms_WE_KiCad_library.pdf). Changed models must be marked, with Würth named. The licence can't be passed on, so we couldn't ship them |
| [DigiKey's interface for programs](https://developer.digikey.com/api-user-agreement) | No bulk download, no database made from it, nothing passed to others. It says nothing of 3D models |
| DigiKey's model pages, Mouser, TE Connectivity, Molex | Not read: the pages refused our program, didn't answer or weren't found |

- **Who agrees to them.** Some makers want an account, or a click to accept. That's for the user to do, not for a program.
- **How the file gets here.** Opening the maker's page in the browser and dropping the file on the footprint needs no new terms, and is what we'd build first. Fetching it would be only for makers whose terms allow programs, one part at a time.
- **What's kept with it.** The address, the date and the terms, as a project in Git passes the file on. Würth's terms allow sharing designs, but don't say whether that covers the file of a model by itself.
- **Checking it.** The file may have another origin, or be turned. The checks above can be run on it too, but aren't yet.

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
