# Kestrel, now and next

Open `index.html` in a browser. It needs a connection for three.js and the fonts.

A mockup of a possible next look, beside the app as it is. It is a design to react to: nothing here is in the app, and nothing is agreed. **Today**, **Compare** and **Proposed** switch the whole picture, and every difference has its own switch.

"Today" is redrawn from the app's own colours, labels and rules. It is not a screenshot, and in 3D it is only close.

## What it shows

| Part | Proposed |
|---|---|
| Routing | Clearance shading, what holds the track and by how much, look-ahead, a heads-up display, a length gauge |
| Checks | Stripes on the objects at fault, the gap as a dimension, errors grouped when zoomed out, the rule beside the error |
| Nets | The whole net outlined, the rest greyed or faded, grey and single-tone layers |
| Board | Flat copper on charcoal, solid areas, square pads, layers on vias, net colours by group |
| 3D | A pale backdrop, copper that shows through the mask, bright gold, references |
| Schematic | Wavy underlines, wires that hop, where a label goes, rules on the wire, power in its own colours |
| Rules | A list beside the board, a clearance grid, which rule holds between two objects |
| Settings | All 18 pages of Settings and Board setup in one window, with drawings that follow the values |

## To do, if it is built

- **Net colour style is the user's choice**: solid, checks, stripes, an outline or a centre line. A second choice says whether it turns solid when zoomed out or keeps its style. Always solid has to be possible.
- **Pad corners** change the copper and the paste, not only the picture. They have to be a setting of the board, or square on the screen only.
- Clearance shading needs its outlines from `crates/rules`, so that it and the checks can't disagree.

## Where it comes from

- `data.js` and `parts3d.js` are links to those of the [approved mockup](../mockup/), whose README names their sources and licences.
- Net groups, length limits, custom rules and the Power and RF classes are samples.
- The ideas come from looking at how Altium Designer and KiCad present a board. No code, artwork or text was copied from either.
