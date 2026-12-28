# Placement

Kestrel places the parts of a board by itself: the ones you choose, those off the board, or all that aren't locked. The same engine serves the designer (**Place parts automatically** in the Route menu) and the [assistant](ASSISTANT.md) (`place_parts`). It lives in `crates/place`.

## How it works

1. **The board.** Each part becomes a few boxes: its courtyard, the pads and marks that reach out of it, and the areas where it forbids others. Holes, areas and copper that stay are in the way. A part whose body is drawn past its courtyard gives a second box that others keep off wherever they can.
2. **All at once.** Parts spread like charges that push each other away while the nets pull them together: ePlace ([Lu et al., ACM TODAES 20(2), 2015](https://doi.org/10.1145/2699873)), carried over to boards with turns and crossings as in Cypress (Zhang et al., ISPD 2025).
3. **One by one.** Simulated annealing then moves, turns and swaps one or two parts at a time, on the exact measures. A connector that goes to an edge pushes another one there aside.
4. **Settling.** The last overlaps are taken out, each part going to the closest free place.
5. **Many tries.** Sixteen of these run on all cores, each with other settings. The best quarter goes on for longer, and the best of all counts.

The same board and choices give the same layout on every computer. It can be stopped at any time.

## What a layout costs

All is in millimetres of track, so that one can be weighed against the other:

| What | Cost |
|---|---|
| Length of a net | Half the way round its pins |
| Two nets that cross | 1.5 |
| A part away from where a [need](#needs) wants it | Its distance times the weight of the need |
| A limit that is missed | 1 more while it searches, and 30 when layouts are compared, each times the weight |
| A connector more than 0.3 mm from the edge it belongs at | 30 more times the weight, also while it searches |
| Two parts closer than their share of the free room | Up to 4 |
| Two parts closer than the tracks of their pins need, a pitch of 0.4 mm for eight pins on a side | 0.5 for each millimetre |
| A part inside the drawn body of another | 20 for each millimetre |
| A part on a text of the silkscreen, or where the names of the pins of a connector are to go | 5 for each millimetre, up to 5 |
| Small parts nearly in line | Up to 0.5, and alike ones side by side get something back |
| Tracks that need more of the room than there is | The share above 40 %, times the length of all nets (RUDY, [Spindler and Johannes, DATE 2007](https://doi.org/10.1109/DATE.2007.364463)) |

## The room between parts

Short nets alone pack the parts as tightly as their courtyards let them and leave the rest of the board empty. Such a layout is hard to route, and there is no room for names. So the free area is shared out between the parts, as chip placers do it (Li, Xie, Koh, Cong and Madden, *Routability-Driven Placement and White Space Allocation*, IEEE TCAD 26(5), 2007). Wider gaps between parts also joined more nets in a study of boards ([Cheng, Ho and Holtz, 2022](https://arxiv.org/abs/2210.14259)).

- **How much:** the largest room round every part with which all parts and their room still fill no more than 80 % of the free area on their side.
- **At most 1.3 mm.** That is the height of a name with its line and as much again on both sides (KiCad Library Convention F5.1: 1 mm high, 0.15 mm wide). It's also more than the 0.5 mm that IPC-7351B adds between two parts from its nominal courtyards (level B) to its most generous ones (level A).
- **None between parts that belong together,** such as a capacitor and the chip whose pin it's for.

**Room for the names of pins.** Along the inner side of a connector with one row of pins, the other parts leave a strip free, so that the silkscreen can name each pin beside it ([SILKSCREEN.md](SILKSCREEN.md)). It's as deep as the names at 1 mm, and 0.25 mm from the connector: 1.25 mm where they fit between the pins, or the longest name where they have to be turned. A need wins, and so do much shorter nets. A connector whose nets have no names gets none.

"Extra room between parts" comes on top. It's a distance that is always kept.

## Needs

What the circuit needs of its layout is under **Checks → Layout needs**: capacitors at their pins, small loops, crystals, connectors and antennas at the edge. Each names its source. Placing goes by that list, so a need you add or mark as not needed counts the next time.

If a connector finds no room at the edge, the message after placing names it. Tracks between other parts are the usual reason, as only copper of the pad's own net may lie under a pad.

**Tracks go with the parts.** When parts get a new place, by placing, by `move_parts` or by repeating a layout, the tracks and vias that led to them are taken out, up to where something else joins them. So is what lies too close to a pad now. Locked tracks stay. It's one step to undo together with the move. A part dragged by hand keeps its tracks, as before.

- **A limit is the furthest a part may be.** Up to a centimetre it's also what placing aims at. A longer one says what no layout may pass, and the part is drawn closer than that.
- **Some have no limit, as no source gives a figure.** They never count as not met. The answer says how many there are and which part is the furthest from its pin.
- **An antenna is at the edge itself**, not the courtyard that keeps the room round it clear.
- **The antenna of a module has room.** No copper on any layer beside it or in front of it for 15 mm, by the figure of the keepout zone in Espressif's hardware design guidelines. Where the board ends sooner, that is enough. Placing doesn't draw the rule area for it, and doesn't keep other parts out of it.

## High voltage

Courtyards keep parts apart, but by less than a clearance of several millimetres between two nets. Where the rules ask for more than 0.5 mm between two nets, their pads keep that distance from each other as well. It goes by the nets, so a rule for one area or one layer of the board isn't seen.

## Limits

- Areas that relax a rule, and rules for one layer, only count in the check afterwards.
- Copper that is already on the board stays, and parts keep off it.
- It estimates tracks and doesn't lay them. A chip with many pins can end up right next to the connector its bus goes to, with too little room for the bus. Place such a chip yourself, then place the rest with **Off the board**.
- Circuits that are on the board several times, such as two pump channels, aren't laid out alike. Copying the layout of one to the other as a block was tried on a board of 34 parts with two channels of five. The shape of one channel gave 13 crossings instead of 9 and tracks 7% longer. That of the other gave 7 crossings, also 7% longer, but one terminal block ended up 11 mm from the edge. Moving the parts of all channels together while it searches, as chip placers keep pairs symmetric (Lin, Chang and Lin, *Analog Placement Based on Symmetry-Island Formulation*, IEEE TCAD 28(6), 2009), hasn't been tried. Until then, line up the channels by hand.
- Small parts next to each other are only drawn into line, for half a millimetre of track each. A short net or a need wins, so a group of resistors can still be uneven.
- Buttons and pin headers that stand upright aren't taken to the edge, and buttons aren't lined up. Mark them under **Checks → Layout needs → Add** if they belong there.
- Placing never changes the outline or adds layers. If the parts don't fit, it says how much room they need.

## The measure

`cargo test --release -p ecad-actions --test placing_kicad -- --ignored --nocapture` takes ten real boards of 81 to 309 parts from KiCad's corpus, places all their parts anew, and routes the designer's layout and ours with the same router. KiCad checks both. It prints the nets joined, the length, the vias, the faults, the gaps between parts, how evenly they lie, the needs that are met and the time. `WHO=start` saves each board with its parts beside it, for somebody else to place, and `WHO=saved:<name>` judges what they made of it in the same way.
