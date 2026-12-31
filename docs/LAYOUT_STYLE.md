# How a layout should look

The rules that Kestrel lays boards out by, where each comes from, and whether it keeps them yet. They apply to placing, routing and pouring, whoever asks for it: a person in the window or the assistant. A board has to work first. What it looks like comes right after that, as a tidy board is also easier to check, make, test and repair.

- **Held** means that no layout breaks it, or it is refused.
- **Scored** means that every layout is weighed by it, against the others.
- **Checked** means that a check finds where it is broken.
- **Tool** means that a command does it when asked, by a person or the assistant.
- **Not yet** means just that.

Letters in brackets are the [sources](#sources). *Own* means that we chose the figure by looking at boards.

## Order

| Rule | From | How |
|---|---|---|
| Function, signals and interference come first, then looks | [A] | Scored: what a circuit needs weighs more than anything here |
| Each circuit of the schematic is a group of its own on the board, with a gap round it of up to half its side | [A], the gap is own | Scored, for blocks in frames |
| Circuits that are the same look the same | [A] | Held where they fit, for blocks in frames and for sheets that are used more than once. Channels along a row of connectors stand in one row, each at its connector |
| Chips of one kind stand in straight lines, all turned the same way | own, from boards with many of them | Scored |
| Every pin of a chip has room for a track in front of it | own | Scored |
| What guards or serves a pin of a connector stands in front of that pin, in a row with the others | own, from the boards of [A] | Held where there is room |
| What goes from a line to ground or a supply stands beside the line, and the two of a pair face each other | own, from the boards of [A] | Held in front of connectors |
| Nothing stands in the way of a differential pair | own, from the boards of [A] | Scored |
| Parts are on a grid no finer than 0.25 mm | [A] | Held at 0.5 mm between circuits. Inside a circuit it's 0.1 mm, so that outlines can touch, and so it is for connectors at an edge and boards too full for more |
| Small parts stand in rows, with their middles or edges in line | [A] | Scored |
| Capacitors in parallel stand in one row | own, from the boards of [A] | Scored |
| The pads of a supply face each other, with no other net in between | own, from the boards of [A] | Scored |
| A chip faces what its pairs go to | own, from the boards of [A] | Scored |
| Gaps between parts are alike, neither tight nor wide | [A] | Scored: 0.8 mm in a block where there is room |
| High speed, analogue and power each have a part of the board, and their connectors are at its edge | [A], [E] | Not yet as such. Circuits stay together, and connectors go to the edge |
| Connectors and holes are symmetric, at round distances | [A] | Not yet |
| Corners of the board are rounded | [A] | Tool |

## Tracks

| Rule | From | How |
|---|---|---|
| Tracks side by side have the same gaps, wider than the least where there is room | [A], [R] | Not yet |
| A signal stays on one layer where it can, and changes twice at most: down and back up | own | Scored: a via counts as much as 2 mm of track. Not held yet, some nets change more often |
| Tracks run level and upright, and slant only where they are led round something | own, from 34 boards that people laid out | Scored: a slant costs a little more than going across and then down |
| A corner is cut by some 3.5 widths of the track, never left square | own, from 31 boards that people laid out | Held where there is room |
| A track enters a pad at its middle and along it, not between two pads | [A] | Scored in part |
| A wide track is as wide as the pad where it comes to it | own, from the boards of [A] | Held |
| Teardrops at pads and vias | [A] | Tool |
| A layer stack from the maker comes before the first track, with the widths for each impedance | [R] | Tool. The assistant does it first |
| Limits are a good margin above what the maker can just build: 0.127 mm for tracks and gaps where 0.09 mm can be made, 0.5 mm to the edge | [R] | Not yet: the maker's own limits are taken as they are |
| Finer rules only in the area round the part that needs them | [R] | Not yet. Such rules are kept to when KiCad wrote them |
| Holes of 0.25 mm or more, as smaller ones cost more | [R] | Tool |

## Copper areas

| Rule | From | How |
|---|---|---|
| An area is there for current, heat or a return path, never as decoration | [P] | Tool: **Add supply areas**, for supplies of 0.25 A or more. The assistant decides on others |
| Supplies that cross the board run in areas on the inner layer for power, if there is one, and the outer layers are left to signals | own | Tool: Route nets does it first where a layer is marked for power |
| The way of the whole current, from the plug over fuses, diodes and transistors to the converter and out of it, is an area with cut corners that stays close to its pads | own, from the boards of [A] | Tool: Route nets does it first |
| With the ground inside the board, supplies that many parts take run as a few broad tracks on the side without parts, with a via at each part | own, from the boards of [A] | Held: Route nets does it |
| A pad under a chip has a grid of vias | own, from the boards of [A] | Held on more than two layers |
| Vias stand in rows | own, from the boards of [A] | Scored |
| Tracks of supplies are 0.5 mm wide where there is room, and signals as wide as their class | own, from the boards of [A] | Tool: **Supply track width** when routing nets |
| Small supply areas come first, ground fills what is left | [P] | Tool |
| Pads have spokes, vias are joined solidly | [P], [R] | Tool |
| More room to tracks with an impedance than the rule asks for | [P], [R] | Not yet |
| Pieces that are joined to nothing are taken out | [P] | Held |
| A via to ground at each ground pad, and more over the whole area | [P] | Tool |

## On the silkscreen

[SILKSCREEN.md](SILKSCREEN.md) has the rules for names, marks and sizes.

| Rule | From | How |
|---|---|---|
| Pin 1 and cathodes are marked, and nothing is on copper or vias | [A] | Held, but for vias where there is no other room |
| Name, revision and date | [A] | Tool |
| References are hidden, texts about use are shown | own, from the boards of [A] | Tool: **Mark up silkscreen** hides them unless asked not to |
| Each circuit has its name beside it where there is room | [A] | Not yet |

## Sources

- **[A]** P. Salmony, [Aesthetic PCB Design Tips](https://www.youtube.com/watch?v=D2UaRPkRExw), Phil's Lab 84
- **[P]** P. Salmony, [a video on copper pours](https://www.youtube.com/watch?v=Ao2HUjjhlmQ), Phil's Lab
- **[R]** P. Salmony, [a video on the basics of design rules](https://www.youtube.com/watch?v=zeH3WbMWvdg), Phil's Lab
- **[E]** H. W. Ott, *Electromagnetic Compatibility Engineering*, Wiley 2009, on dividing a board into parts by what they do
