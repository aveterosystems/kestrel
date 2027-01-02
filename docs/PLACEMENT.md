# Placement

Kestrel places the parts of a board by itself: the ones you choose, those off the board, or all that aren't locked. The same engine serves the designer (**Place parts automatically** in the Route menu) and the [assistant](ASSISTANT.md) (`place_parts`). It lives in `crates/place`.

## How it works

1. **The board.** Each part becomes a few boxes: its courtyard, the pads and marks that reach out of it, and the areas where it forbids others. A part without a courtyard gets 0.25 mm round its pads and its body, and a small one up to the size 0603 gets 0.15 mm (IPC-7351B, level B). Holes, areas and copper that stay are in the way. A part whose body is drawn past its courtyard gives a second box that others keep off wherever they can.
2. **Rows and circuits.** Small parts take their places [in front of their connector](#in-front-of-connectors), and each [circuit](#circuits) is laid out by itself. From then on each is one body.
3. **The floor plan.** Where the schematic has [blocks](#blocks), each is laid out by itself first. Then the blocks are placed as wholes, once to see which way circuits that are the same should face and once for good. The parts start from the best four of sixteen such plans. Chips are planned the same way ([Kahng, Varadarajan and Wang, *RTL-MP*, ISPD 2022](https://doi.org/10.1145/3505170.3506731)).
4. **All at once.** Without blocks, and in a quarter of the tries with them, parts spread like charges that push each other away while the nets pull them together: ePlace ([Lu et al., ACM TODAES 20(2), 2015](https://doi.org/10.1145/2699873)), carried over to boards with turns and crossings as in Cypress (Zhang et al., ISPD 2025).
5. **One by one.** Simulated annealing then moves, turns and swaps one or two parts at a time, on the exact measures. A connector that goes to an edge pushes another one there aside. A [block](#blocks) is also moved, turned and swapped as a whole.
6. **Settling.** The last overlaps are taken out, each part going to the closest free place.
7. **Many tries.** Sixteen of these run on all cores, each with other settings. The best quarter goes on for longer, and the best of all counts.
8. **[Comparing](#comparing-layouts).** The router has a short go at up to six layouts, and the best to route counts.

The same board and choices give the same layout on every computer, unless comparing runs into its time limit. It can be stopped at any time.

## What a layout costs

All is in millimetres of track, so that one can be weighed against the other:

| What | Cost |
|---|---|
| Length of a net | Half the way round its pins, from 1.5 mm outside a chip with 8 pins or more. So a chip turns its pins to what they lead to |
| Two nets that cross | 3.75 |
| A part away from where a [need](#needs) wants it | 2.5 times its distance, times the weight of the need |
| A limit that is missed | 1 more while it searches, and 30 when layouts are compared, each times the weight |
| A block that is wider or taller than a square with room for its parts | 12 for each millimetre |
| A protector that isn't between its connector and what it guards | 30 more times the weight when layouts are compared |
| A connector more than 0.3 mm from the edge it belongs at | 30 more times the weight, also while it searches |
| Two parts closer than their share of the free room | Up to 4 with nothing between them |
| The same for parts of two blocks | 60 at 1.3 mm less than their share, growing with the square |
| Two parts with less than the [room for their tracks](#the-room-for-tracks) between them | For each millimetre, 0.5 and 1 more for each track |
| A part [in front of a pin](#the-room-for-tracks) that it doesn't serve, on a chip with 16 signals or more | 10 for each millimetre of its way out |
| Pads less than 0.6 mm in front of such a pin of a smaller chip with 8 pins or more | 15, as no track gets out between them |
| A part inside the drawn body of another | 20 for each millimetre |
| A part on a text of the silkscreen, or where the names of the pins of a connector are to go | 5 for each millimetre, up to 5 |
| A chip of a [kind](#chips-in-line) that the board has more of, turned another way than most of them | 100, or 40 when it's turned right round |
| The same out of line with the two of its kind that are nearest to that | 20 for each millimetre, up to 3 mm for each of them |
| Small parts nearly in line | Up to 2, and alike ones side by side get something back |
| Tracks that need more of the room than there is | The share above 40 %, times the length of all nets (RUDY, [Spindler and Johannes, DATE 2007](https://doi.org/10.1109/DATE.2007.364463)) |

## Comparing layouts

No estimate says well which layout routes best. On five crowded boards the length of the nets said nothing, and crossings and crowding only a little. A short go of the router says it: of six layouts of each board, any one left 34 connections open on average after routing in full, over all five boards, and the one chosen by a short go 15. The best that could have been chosen left 12.

- **A short go** looks at 75 million places before it settles, a tenth of what a whole go may do. With 25 million it chose worse, 20.5 open instead of 15, and took nearly as long.
- **Three searches, and two layouts of each.** The best of a search is often only its second to route. On 22 runs with four of each, the best of these six was 0.5 % worse on average than the best of all twelve, and four of one search were 5.4 % worse.
- **The shortest tracks and fewest vias count,** and each connection that stays open costs as much as ten average ones. So does a need that isn't met. A whole go joins most of what a short one leaves open, but by longer ways.
- **One at a time**, as a go of the router uses all the cores and as much memory as it may have. After five minutes none is begun any more, and the best so far counts.
- **Can be left out:** turn off **Compare layouts by routing**. Parts that are selected or named are placed without it.

On the 18 boards of [the measure](#the-measure):

| | First layout | Up to six compared |
|---|---|---|
| Connections left open | 135 | 125 |
| The same without `video`, where the first layout stays the best | 20 | 10 |
| Nets routed, of 1872 | 1768 | 1776 |
| KiCad errors, copper and holes | 92 | 91 |
| Layout needs met | 390 | 392 |
| Placing, all boards | 3 min | 27 min |
| Routing, all boards | 71 min | 61 min |

Twelve of the boards route fully in the first short go and take seconds longer. The six others take one to seven minutes in all. StickHub came out worse, with 2 open instead of 0.

## Blocks

A tidy board shows its circuits, so each one gets a place of its own. The rules behind this are in [LAYOUT_STYLE.md](LAYOUT_STYLE.md).

- **A block is a frame in the schematic.** What the assistant draws has them. By hand, select parts and choose **Frame as block**. Without frames nothing here applies.
- **Its parts stay together, apart from other blocks.** Parts in a block get up to 0.8 mm of room, and what's left of the free area goes round the blocks: as much as half their side, at least 1.3 mm and at most 8 mm. Where that doesn't fit, all get the same smaller share of it.
- **Capacitors drawn in a block of their own** go with the chip they serve.
- **Circuits that are the same look the same.** Blocks with the same footprints, joined in the same way, get one shape and one direction. Parts that belong at the edge aren't in it, and neither are those that stay where they are in one of them. One may have a fifth more parts than another, such as the resistor that gives the second chip another address. Where the shapes don't fit, the blocks may be turned.
- **Channels along a row of connectors.** Where a circuit is there three times or more, each time at the next connector of a row or the next pin of a strip, it's laid out once, no wider than the row has room for, and repeated at every connector. Then the channels stay there and everything else goes round them. The connectors have to be the same, turned the same way, in one line and in their places. If one channel has something in its way, all of them are placed like other blocks. Sheets and frames of the schematic say which circuits are the same. Where they don't, the connections do: `crates/place/src/steps/channels.rs` compares the groups of parts that small nets join.
- **Several shapes of a circuit.** A chip with its small parts gets up to three shapes: the most compact one, and those that are no wider than the long and the short side of its largest part. A circuit that fits in no gap otherwise can go beside its connector that way. Being less compact costs 5 mm of wire for each millimetre. Circuits that are there several times all keep the best shape, so that they look alike. That's `crates/place/src/steps/circuits.rs`.

### Chips in line

A board with many chips of one kind, such as logic gates or drivers, has them in straight lines and all turned the same way. It's easier to check and to solder, and the tracks between them run straight. Chips are of one kind when they have the same footprint, or two rows of pins with the same pitch, so SOIC-14 and SOIC-20 go together. Connectors, parts at the edge, the main chip and circuits that have to look the same aren't counted. Coils of one kind stand in line too, at a quarter of the price, as those of an amplifier's outputs do. The chips may stand in rows, columns or both.

**The grid is 0.5 mm,** and 0.1 mm inside a [circuit](#circuits). A part that has to be close to a pin is on 0.25 mm, and a connector at an edge on 0.1 mm. Where parts don't fit that way, or would have less than 0.25 mm of room between them, all are placed on 0.1 mm.

## Circuits

A designer lays out a chip with its small parts first, and then puts it on the board as a whole. So does placing, also without frames in the schematic. The steps are in `crates/place/src/steps`, and what belongs to a circuit is in `crates/needs/src/modules.rs`:

- **A chip and what serves it:** its capacitors, the resistors that set it, its coil or bead. So are a crystal with its capacitors, and a light with its resistor.
- **The main chip** has only what must be at its pins with it, as the rest of the board leads there. It's drawn to the middle of the board. It's the one with the most pins, from 32 on. With 16 or more it's also the main one when no other chip has as many and it doesn't make a supply. A radio chip or module isn't drawn to the middle, but to its antenna.
- **What the supply comes in through** is one circuit from the plug to the converter. From there on, each part follows the one before it, such as the fuse, the converter, the shunt and the filter coil, up to the connector that a supply leaves at. The circuits of the supply go along one edge of the board, one after the other, and leave the middle to signals.
- **Circuits that are the same get one shape,** such as two converters: the same footprints, joined to each other in the same way. What leads out of them may differ. The values may as well.
- **Not in any:** connectors, what stands in front of them, and parts that stay.

**How close things stand** goes by what they are to each other:

| What | Room | Where in the code |
|---|---|---|
| 1. A part and the pin it serves | As close as the outlines let it | The [needs](#needs), 2.5 times the distance |
| 2. Parts of one circuit | None is added, on a grid of 0.1 mm, so outlines may touch | `steps/circuits.rs` |
| 3. Parts of one block | Up to 0.8 mm, so a track fits between them | `scene/spare.rs` |
| 4. Circuits and blocks | Up to half their side, 8 mm at most, and room for the tracks that come out | `scene/spare.rs`, `scene/channels.rs` |

## The room between parts

Short nets alone pack the parts as tightly as their courtyards let them and leave the rest of the board empty. Such a layout is hard to route, and there is no room for names. So the free area is shared out between the parts, as chip placers do it (Li, Xie, Koh, Cong and Madden, *Routability-Driven Placement and White Space Allocation*, IEEE TCAD 26(5), 2007). Wider gaps between parts also joined more nets in a study of boards ([Cheng, Ho and Holtz, 2022](https://arxiv.org/abs/2210.14259)).

- **How much:** the largest room round every part with which all parts and their room still fill no more than 80 % of the free area on their side.
- **At most 1.3 mm.** That is the height of a name with its line and as much again on both sides (KiCad Library Convention F5.1: 1 mm high, 0.15 mm wide). It's also more than the 0.5 mm that IPC-7351B adds between two parts from its nominal courtyards (level B) to its most generous ones (level A).
- **None between parts that belong together,** such as a capacitor and the chip whose pin it's for.

**Room for the names of pins.** Along the inner side of a connector with one row of pins, the other parts leave a strip free, so that the silkscreen can name each pin beside it ([SILKSCREEN.md](SILKSCREEN.md)). It's as deep as the names at 1 mm, and 0.25 mm from the connector: 1.25 mm where they fit between the pins, or the longest name where they have to be turned. A need wins, and so do much shorter nets. A connector whose nets have no names gets none.

### The room for tracks

A chip with many pins needs space beside it for the tracks that lead away. Otherwise the pull of its nets pushes it right against the connector that its bus goes to.

- **How wide:** on each side of a part, a quarter of its pins with a net, times the pitch of the tracks, shared out among the signal layers. Pins joined by a copper area don't count.
- **Never more than there is room for.** Where all parts with their full width would fill more than 80 % of the free area, all get the same smaller share of it. One in four tries leaves no such room at all, as the parts may not fit on a full board otherwise.
- **None between parts that belong together.**
- **1.5 mm straight out of each signal pin**, on chips with 16 of them or more. Only a part on the same net may stand there, such as a capacitor at its supply pin. It has its own end to the pin, also on chips with 8 pins or more, as the other end would shut the pin in, which counts three times as much. So the signals leave the chip side by side, with no via right at the pad.
- **The same for vias to the other side.** A connector whose pins lead to the other side needs a via at each, and so do its ground and supply pins to reach their areas. So parts there keep 1.5 mm clear at both ends of its pads and over the pads themselves, from 6 such pins on.
- **The room for the head of a screw.** A mounting hole that keeps the solder mask off the copper round it keeps parts off it too.

These widths and the prices of crossings and needs are the mix that routed five crowded boards best. On the 18 boards of [the measure](#the-measure) they leave 135 connections open instead of 199. Most of that is one board of 189 parts, from 175 to 115. Of the others three got better, by one to six connections, and three worse, by one to four.

"Extra room between parts" comes on top. It's a distance that is always kept.

## Needs

What the circuit needs of its layout is under **Checks → Layout needs**: capacitors at their pins, small loops, crystals, connectors and antennas at the edge. Each names its source. Placing goes by that list, so a need you add or mark as not needed counts the next time.

**Checks → Finish** lists what looks unfinished though no rule forbids it: small parts that are the wrong way round, chips and relays that don't face what they go to, and parts that just miss one line. Each says what to do and how much it saves. A turn that costs the layout needs more than it saves isn't listed: a capacitor keeps its supply at the pin it's there for, and a connector faces out of the board. Click a row to select the parts.

If a connector finds no room at the edge, the message after placing names it. Tracks between other parts are the usual reason, as only copper of the pad's own net may lie under a pad.

**Tracks go with the parts.** When parts get a new place, by placing, by `move_parts` or by repeating a layout, the tracks and vias that led to them are taken out, up to where something else joins them. So is what lies too close to a pad now. Locked tracks stay. It's one step to undo together with the move. A part dragged by hand keeps its tracks, as before.

- **A limit is the furthest a part may be.** Up to a centimetre it's also what placing aims at. A longer one says what no layout may pass, and the part is drawn closer than that.
- **Some have no limit, as no source gives a figure.** They never count as not met. The answer says how many there are and which part is the furthest from its pin.
- **An antenna is at the edge itself**, not the courtyard that keeps the room round it clear.
- **The line to an antenna is short.** A chip that leads to an antenna or a coaxial connector is drawn to it, or to the last part of the matching in between (Espressif's hardware design guidelines, RF layout). The chip and its small parts are one body, so where that doesn't fit beside the antenna, the chip is further off.
- **The antenna of a module has room.** No copper on any layer beside it or in front of it for 15 mm, by the figure of the keepout zone in Espressif's hardware design guidelines. Where the board ends sooner, that is enough. Placing doesn't draw the rule area for it, and doesn't keep other parts out of it.

## Rooms

A room is an area of the board kept for the parts of one circuit, as in Altium. Select the parts, choose **Place → Room for selected parts** and click two corners. Placing then puts them in it.

- **It's a layout need** like the others, so it's listed under **Checks → Layout needs**, saved in the `.kestrel` file, and taken by the assistant as `within` in `set_layout_needs`.
- **Whole bodies are inside**, courtyards included, while parts are placed. The list measures the parts themselves, without the courtyard.
- **"Allow outside"** makes a room a preference. Its sides are dashed, and parts outside it don't count as a fault.
- **Drawing again for the same parts moves the room.** A part can be in one room only.
- **Refused:** a room smaller than the courtyards of its parts, or one off the board.
- Rooms are boxes. Other parts may still be placed in them, and moving a part out by hand is only reported in the list.

## In front of connectors

Small parts at the pins of a connector have one good place each, so they aren't searched for. They stand in rows in front of their pins, and connectors that are the same look the same.

- **Which.** Parts with two pads up to 4 mm long, on a net of the connector that has five pads or fewer and is no supply. A part that belongs at a pin of something else, such as a capacitor of a chip, isn't one of them.
- **Up to three rows.** Those to ground come first, such as ESD diodes, so that a pulse meets them before anything else. Behind them stand those to a supply, and then those that the lines go through.
- **What goes to ground or a supply stands beside its line**, with its other pad off to one side, so that the line runs on straight past it. End-on, that pad would be in the line's way. The two diodes of a pair face each other, with the pair between them. Where one would be more than 2.5 mm from its line, all of that row stand end-on instead, as more fit so.
- **Along the row** each is as near to its line as the others let it, in the order of the pins. The room before a row grows with how far its parts are off, as tracks turn by 45°.
- **At the end of the pins.** Some card sockets have their body or the edge of the board in front of their pins. Then the rows stand at both ends of the pins, and each line goes to the end that its pin is nearer to, as on Phil's Lab's Little Brain++. With three lines or fewer, or room at one end only, all go to the end nearer to the middle of the board.
- **There the lines turn one after the other,** the nearest pin first, so none crosses another. Each has a column of its own, as wide as a part and 0.9 mm for a via beside it. So it runs on straight past the parts of every row, and their other pads are all on the same side. What a line goes through stands in the second row where the line has no pull-up there.
- **On the side that has the room.** Not every drawing says which side of a connector opens. Where one stands at the edge with that side to the board, its parts go to the other.
- **They move with the connector.** What has something in its way is placed like any other part.

## Supplies

A supply is best joined by one short, wide piece of copper, so the parts on it are turned for that:

- **Its pads face each other.** Between the pads of each net that carries current, every millimetre counts half as much as one of wire, and a pad of another net in between counts as 3 mm, as the copper has to go round it. From 10 mm on a track or another layer joins them, so further is no worse. Nets with more than 60 pads have a layer of their own and aren't counted. That's `crates/place/src/scene/one_area.rs`.
- **Capacitors in parallel stand in a row** and are turned the same way, such as those at the output of a converter. They have the same footprint, are on the same two nets and in the same circuit, and serve the same pin or none.
- **Alike parts side by side** get something back only if their closest pads are on one net, or they share none.

## The way of a pair

A differential pair can't go round things as one track can, and each change of layer costs it two vias. So parts leave its way free, for the pairs that routing lays side by side: straight out of the chip, one turn of 45°, and straight into what it leads to. A part in the way costs 5 for each millimetre of it, up to 5 mm in all: a pair that can't get past goes under everything at once, so more in its way is no worse. While a circuit is laid out by itself, the first 4 mm in front of the pins count. A way that leads back under its own chip counts as well, so a chip is turned to face what its pairs go to. It runs from chip to chip, through the coupling capacitors and the protection on its way, which may stand in it.

## High voltage

Courtyards keep parts apart, but by less than a clearance of several millimetres between two nets. Where the rules ask for more than 0.5 mm between two nets, their pads keep that distance from each other as well. It goes by the nets, so a rule for one area or one layer of the board isn't seen.

## Limits

- Areas that relax a rule, and rules for one layer, only count in the check afterwards.
- Copper that is already on the board stays, and parts keep off it.
- It estimates tracks and doesn't lay them. The room for tracks goes by the number of pins, not by where each bus runs, so a full board can still be too tight between a chip and its connector. Place such a chip yourself, then place the rest with **Off the board**.
- A block that has to keep a part where it is starts without a floor plan of its own, unless others are like it.
- Circuits that are the same are found by the frames of the schematic, or by a sheet that is used more than once. Two channels in one frame aren't lined up with each other, and neither is one whose parts are partly locked.
- Small parts next to each other are only drawn into line, for two millimetres of track each. A short net or a need wins, so a group of resistors can still be uneven.
- Buttons and pin headers that stand upright aren't taken to the edge, and buttons aren't lined up. Mark them under **Checks → Layout needs → Add** if they belong there.
- Placing never changes the outline or adds layers. If the parts don't fit, it says how much room they need.

## The measure

`cargo test --release -p ecad-actions --test placing_kicad -- --ignored --nocapture` takes 18 real boards of 25 to 309 parts from KiCad's corpus, places all their parts anew, and routes the designer's layout and ours with the same router. KiCad checks both. It prints the nets joined, the length, the vias, the faults, the gaps between parts, how evenly they lie, the needs that are met and the time. `WHO=start` saves each board with its parts beside it, for somebody else to place, and `WHO=saved:<name>` judges what they made of it in the same way.
