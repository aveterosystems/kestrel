# Power and heat simulation

`crates/sim` works out DC voltage drop and temperature on the real copper of a board. This page says how, how far the answers can be trusted, and what they leave out.

The impedance and loss of tracks have [their own section](#impedance-of-tracks) at the end. The inductance of the loops that converters switch has [its own page](SWITCHING_LOOPS.md). What the board radiates is under [Emissions](#emissions).

## Method

**Power.** Every net and layer gets its own mesh: a quadtree of squares fitted to the copper outline. A square that is partly covered counts only the copper inside it, to the exact outline, so a track narrower than a square, a slanted track or a thermal-relief spoke keeps its true width. Two pieces of copper in one square stay apart. Arcs become lines at most 2 µm away. Bilinear finite elements give the voltage. Holes join the layers through the plating alone, as a tube outside the drill size, and the squeeze of current around a hole is added from its known formula. Pads are joined through the solder, and all pins of a load carry the same current unless you give a pin resistance.

**Heat.** Each copper layer gets a mesh of the same kind. The laminate is cut into slices of at most 0.25 mm, each with its own plane of squares. Copper and hole walls give heat to the laminate where they touch it. Heat that fans out at the edge of narrow copper is added as extra width: 0.55 of the distance to the nearest plane, fitted to the exact answer for a strip over a plane. Faces lose heat by air and by radiation, and edges in the same way. Moving air has [its own section](#moving-air), and is blended with still air by Incropera and DeWitt, 9.64.

**Still air sees the warm part of a face, not the board.** Each face stands in for a plate as large as its warm part: cut the face at every temperature, and add up the areas of what is warmer and the lengths around them. The first sum over the second is the plate's size, and it is exact for an even plate. How much of that length is the board's own rim is kept as well. A board that stands upright has the height of its warm part, measured as the board is drawn.

**The air that a board has warmed lies over the rest of it.** So every face has a film to the air right above it, and that air has a temperature of its own at every place. Over a level board it takes heat from the board, spreads it sideways and passes it on to the room. Along an upright board it carries the heat up, nears the board's temperature on the way and mixes with the air of the room.

**Both were solved, not taken from a textbook.** The textbook formulas are for a plate that is warm all over, and for a level one that is warm on one face only. `tests/air_and_board.py` (level) and `tests/air_upright.py` (upright) solve the flow of air together with the heat in the board, and the figures are fitted to what they give, at the warm part and over the whole board:

| Board | Film to the air above it | The air above it | Fitted to | Off by at the warm part | Elsewhere |
|---|---|---|---|---|---|
| Lying flat, both faces | Nu = (0.554 + 0.093 rim) Ra^⅕ on the patch's size | loses 0.711 of what the film would carry for each kelvin; spreads over 2.39 sizes | 72 boards, tracks and round spots, 10 to 80 K | 2.4 % at worst | 12 % at worst, 20 % on one board |
| Upright | 1.505 times Incropera and DeWitt 9.27 on the patch's height | over one height of the patch, nears the board by a share of 0.955 and the room by 0.30 | 27 boards with level tracks, 10 to 80 K | 2.8 % at worst | 15 % at worst |

`rim` is the share of the warm part's outline that is the board's rim. No measured board was used for the fit. An upright board that is warm all over was not fitted either, and comes out within 4 % of the textbook's plate. With one film for a whole face, as before, the board above a hot part of an upright one came out up to 80 % too cool, and a level board beside a hot part up to 44 %.

**How sure a temperature is.** One more solve tells what weaker cooling does to every place, and by the same step what worse conduction does. The doubts are 20 % on the air, 10 % on the copper, more on [outer copper that may be thicker](#outer-copper), 30 % on the laminate along the board, 20 % on the plating and 5 % on radiation, from the sources named in `heat/doubt.rs`. The air is up to 3 % off at the warm part of the boards it was fitted to, but rooms are seldom still. Where parts give the heat, 20 % more stands for how it gets from the part into the board: that one was the usual error on the measured parts before a part had a body here, not derived, and it was left as it was. A cable falls under the 20 % on the air. When its size was a guess, 35 % more on what it carries stands for the next size up or down. They add up as squares, and the range shown is twice the root (JCGM 100). Both the 20 % for parts and the factor of two were settled with the measured cases in view, so how many of them the range holds is not a test of it by new cases.

**Together.** Copper resistance follows temperature, and its loss is heat. The two are repeated until the loss moves by less than 0.01 %, or by a hundredth of the estimated error on rough meshes. The heat is solved roughly until then.

**Error.** Each answer compares the slope in every square with a smoothed one (Zienkiewicz and Zhu, 1987), times 2.5 for caution. The worst squares are split and the answer is improved until the estimate is below 1 % (for heat 3 % of the likely range, if that is more), two rounds of splitting take less than three tenths off it, or a mesh would pass 3 million squares.

**Solver.** Conjugate gradients with algebraic multigrid, on all processor cores. No code is tied to one make of processor or graphics card. A changed load, power or air keeps the mesh and the multigrid.

**Checked on every run.** Current in must match current out, and heat in must match heat out, to 0.01 %. If not, there is no number, only a message.

### Moving air

Say how fast the air moves and which side of the board it comes from. Without a side every part gets fresh air, which is too kind to parts that stand behind others, and the panel says so.

**Every step in temperature starts a layer of its own.** The board is cut into lines along the wind. Where one cell is warmer than the one before it, a new layer of warm air starts there, and what all the layers in front have given the air is taken off what a cell can still give. That is exact for the equations of a boundary layer, as they are linear in temperature (Kays and Crawford, Convective Heat and Mass Transfer). So a front edge cools best, and what one part warms reaches those behind it.

| Air | What a step at ξ has given by the time it is at x | From |
|---|---|---|
| Smooth | 0.664 k Re^½ Pr^⅓ (1 − (ξ/x)^¾)^⅔ | Incropera and DeWitt, 7.41 with 7.23 |
| Stirred | 0.037 k Re^⅘ Pr^⅓ (1 − (ξ/x)^⁹⁄₁₀)^⁸⁄₉ | the same, 7.42 with 7.37 |

**Parts that stand up stir the air behind them.** A bump does that when Reynolds' number of its height, with the speed of the air at its top, passes 600 ([von Doenhoff and Horton, NACA Report 1349](https://ntrs.nasa.gov/citations/19930092337)). The speed at its top is that of Pohlhausen's profile. The stirred air widens behind it by 10.6° on both sides ([Schubauer and Klebanoff, NACA Report 1289](https://ntrs.nasa.gov/citations/19930092285)). How high a part is comes from its package, from what you give, or is taken as 1 mm.

Nothing here is fitted to a measured board.

**What this gets wrong.** Stirred air counts as if it had been so from the front edge on. A high part does not hold the wind off what lies right behind it. The wind blows straight along the board, and a board in a narrow slot is not the same.

### Outer copper

Plating the holes puts copper on the faces of the board as well. IPC-6012 asks for at least 47.9 µm on the outside when the foil was 1 oz ([NCAB](https://www.ncabgroup.com/faq/how-much-finished-copper-can-be-expected/)), so a stackup that says 35 µm may mean the finished board or the foil. The panel asks which. For the foil, the plating is added to both outer layers.

Until you say, it counts as finished, which is [what a maker reads in it](https://blog.epectec.com/misinterpreting-ipc-6012-standards-for-rigid-printed-circuit-boards) and the warmer answer. The likely range is then wider: the plating may be there in any part, and that is off by its whole thickness over √3 (JCGM 100, 4.3.7).

### A part's body

**Settled before the measured parts were run with it.** Every figure is from a standard, a paper or a solve of its own. None was fitted to the measured cases.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/heat-ways-dark.svg">
  <img src="images/heat-ways-light.svg" alt="A part on a board, cut open. Its heat leaves from the top, from the sides, across the gap under it and through its leads into the copper, and from there through the board to the air.">
</picture>

**The network.** One value for the body, between the chip and the pads. The heat goes from the chip to the body, and from there three ways: through the pads, across the thin gap under the body, and from its top and sides to the air.

- **Why not the usual ones.** The two-resistor model (JESD15-3) has no way from the underside to the board and none from the sides. DELPHI networks (JESD15-4) have both, but need six or more resistances that no data sheet gives. This is the star between them, with no figure a designer has to find.
- **The body lies halfway between chip and pads, unless its metal is known.** Heat that flows from the middle of a slab to its sides leaves the slab half as warm on average as its middle. In an SO-8 solved apart in three dimensions (`tests/so8_package.py`), the underside is at 0.49 and the top at 0.41 of the chip's rise over its pads. That solve sends 10.5 % of the heat across the gap, the network 10.2 %. It repeats its paper's own figures for the package right way up on a cold plate (50 and 58 K/W, they have 48 and 57), but not upside down (100 and 106, they have 75 and 82). That difference is not explained.
- **Metal under the chip makes the whole body warmer.** A slug has the chip's temperature almost up to its edge. With its area as a share s of the body's, and the heat flowing outwards from there as between two cylinders (Incropera and DeWitt, 3.26), the body has (1 − s) / ln(1/s) of the chip's rise over its leads on average.
- **The top** is as warm as the chip less what the resistance from chip to top takes from the heat that leaves that way. Without that figure it is as warm as the body.
- **The junction-to-board figure** counts everything that reaches a board of one temperature, across the gap as well, as JESD51-8 measures it. So the resistance on either side of the body is worked out from both.

| What | Figure | From |
|---|---|---|
| Outline of the body | the largest closed outline on the fabrication layer, or else the courtyard | the footprint |
| Height and stand-off | the middle of the range for the package's name | MS-012, MS-026, MO-153, MO-220, TO-236, TO-252, TO-261, TO-263 |
| Solder under a lead | 0.06 mm | stencils of 0.10 to 0.15 mm ([Analog Devices](https://www.analog.com/en/resources/design-notes/smt-assembly-and-pcb-design-guidelines-for-leaded-packages.html)), of which about half is left after reflow ([EPC, AN029](https://epc-co.com/epc/documents/application-notes/AN029%20Solder%20Stencil%20Design%20Guidelines%20for%20Reliable%20Assembly%20of%20PQFN%20GaN.pdf)) |
| Gap | stand-off, solder, and the copper's thickness where there is none under the body | geometry |
| Air in the gap | 0.0285 W/mK, and radiation between two faces, both at 60 °C | the formula `air` uses; Stefan and Boltzmann |
| Leads without a data sheet figure | 0.9 K·m/W over the length of the body's sides they leave by | the SO-8 solved apart: 89 K/W over 10 mm |
| A tab without one | its solder | geometry |
| Air on the body | Nu = 3.42 + 0.524 Ra^¼ on the root of its area, with the board as a mirror | cuboids, Culham, Yovanovich and Lee, 1995 |
| Air the board has warmed | the board's own film for as warm as the board is, the body's for what it is warmer | superposition, Moffat and Anderson, 1990 |
| Radiation | the top and half of the sides, as the other half of what they see is the board | view factor of a wall on a floor |

A pad at least twice as large as any with another number is a tab, on which the chip sits. Pads with its number are the same piece of metal. Board under a body has no air of its own.

**What this gets wrong.** The body has one temperature. A large thin package is much cooler at its edges than in its middle, so it sends more across the gap here than it does. The chip's place on a tab is not known.

### Heatsinks

A sink sits on the middle of a part's top, across the pad you name. It is described by its fins, or by the K/W of its data sheet. It counts once every figure is there, the pad included, as no pad is usual enough to stand for the others.

**One more value.** The hottest spot of the sink's base, over the part, gets a temperature of its own. The heat comes from the body through the resistance to its top and the pad, spreads in the base and leaves by the fins. Where a base reaches past its part, the board under it loses its open air and is joined to the sink across the still gap between them.

| What | Figure | From |
|---|---|---|
| Fins upright, still air | parallel plates at one temperature | Bar-Cohen and Rohsenow, as in [Kirinčić, Fadiga and Delač, 2025](https://www.mdpi.com/2673-7264/5/4/57), equation 12 |
| Fins up or down on a level board | fits for each | [Tari and Mehrtash, 2013](https://users.metu.edu.tr/itari/TariMehrtashATE2013.pdf), section 3.4 |
| Wind between the fins | developing flow | Teertstra, Yovanovich and Culham, 1999, as in [Simons, 2003](https://www.electronics-cooling.com/?p=256) |
| Wind that goes round the sink instead | what the fins hold back against the speed of the open wind | [Simons and Schmidt](https://www.electronics-cooling.com/?p=20692) with a duct without end; pressure drop by [Culham and Muzychka](https://www.electronics-cooling.com/?p=264) |
| Radiation between the fins | what gets out of the gap | [Shabany, 2008](https://www.electronics-cooling.com/?p=393) |
| Spreading in the base | from a round spot to a round plate | Lee, Song, Au and Moran, 1995, as in [Simons, 2004](https://www.electronics-cooling.com/?p=289) |
| Aluminium | 150 W/mK; radiates 0.03 bare and 0.89 black anodised | [measured by Zhang](https://summit.sfu.ca/_flysystem/fedora/sfu_migrate/19732/etd20527.pdf), page 54 |

**What this gets wrong.**

- **No measured case has a sink on a part on a board.** The formulas were held against sinks heated alone.
- The sink stands in the air of the room, not in what the board has warmed.
- The fits for level boards were made on sinks 250 to 340 mm long and hold down to 127 mm against measurements. For shorter ones, which is most sinks on boards, they are carried on past that.
- Nothing covers fins that run level on an upright board. In still air only the outer faces and the radiation count there, which is too warm, and the panel says so.
- Wind counts only along the fins. From a side that is not known it is taken to blow along them, which is the best case.
- Fins 2 mm apart in slow wind come out much too warm, as the air that leaves by their open tops is not known of.
- A data sheet value is used as it is. In still air it is worse when the sink is cooler than it was at the maker's, and the panel says so when you give that rise.

### Cables

A cable you give to a connector takes heat off its pins, or brings some when its own current makes it warmer than the board. It is one wire at each pin, and pads with the same number are one pin.

**A long fin, summed exactly.** Along a wire the heat flowing in its copper changes by what each metre sheds, less what its current makes there. For a long wire that can be summed once, whatever the film does with temperature: the heat into its end is √(2kA ∫(shed − made) dT), from the wire's temperature far away to that of its end. With an even film and no current it is √(hPkA) for each kelvin, the infinite fin of Incropera and DeWitt, table 3.4. Each end enters the equations of the board as a face with an air temperature of its own, so they stay symmetric and positive, and what goes in must still match what comes out, the cables counted.

**The current** is what the pins deliver in the voltage drop. Where that is not known you can give it, and otherwise it is nothing.

**There is no length to give.** A fin three times as long as √(kA / hP) can no longer be told from an endless one ([Lienhard](https://ahtt.mit.edu/wp-content/uploads/2024/04/AHTTv600.pdf), after equation 4.51). That is about 0.15 m for a wire of 0.5 mm² and 0.5 m for one of 25 mm². For a shorter one what it is plugged into counts more than its length, and nobody has that figure.

| What | Figure | From |
|---|---|---|
| Air on the wire | Nu = (0.60 + 0.387 Ra^⅙ / 1.205)² on its outer diameter, still air even when it moves over the board | Churchill and Chu, 1975 (Lienhard 8.29, Incropera and DeWitt 9.34). [Jaffer](https://people.csail.mit.edu/jaffer/convect/plume.pdf), table 4, has it 20 % off as a root of mean squares against 63 measurements |
| Radiation | 0.9 from insulation, 0.13 from bare copper | Lienhard, table 10.1: rubber 0.86 to 0.94, dull copper 0.12 to 0.15 |
| Insulation | PVC, 0.16 W/mK, 0.6 mm thick at 0.5 mm² and 1.2 mm at 25 mm² | Lienhard, table A.2; EN 50525-2-31, as in the [data sheet of Kabelwerk Eupen](https://www.zajadacz.de/documents/AZ_DB_Eu_Eupen_H05V-K-H07V-K_Eca.pdf) |
| Strands | 1.15 times as wide as a solid wire | the diameters in the same data sheet |
| American gauges | 0.127 mm × 92^((36 − n) / 39) | ASTM B258 |

**What this gets wrong.** The wire starts at the pads: the metal and the contacts of the connector are not between them, so a cable can take off less than it says here. It is taken to be straight, level and alone, and wires in a bundle shed less. Insulation of other kinds is thinner on small wires. The strands of a real cable can have 15 % more resistance than their size says.

### Measured temperatures

A temperature measured on the real board tells more than the place it was taken at. A board that is warmer there than worked out has weaker cooling, thinner copper or a worse laminate, and that warms its other places too.

**How.** The solves behind the range already say how much each of these moves every place, so they also say how places move together. From that follow the likeliest temperature of each and the doubt that is left ([Rasmussen and Williams, Gaussian Processes for Machine Learning, 2006](https://gaussianprocess.org/gpml/), equations 2.25 and 2.26), on the logarithm of the rise. Nothing in the model is fitted to the reading.

- **The reading itself** counts as good to 2 °C or 2 %, whichever is more, [what thermal cameras reach](https://www.flir.com/discover/rd-science/infrared-camera-accuracy-and-uncertainty-in-plain-language/).
- **Cooling, copper, laminate and plating** are taken to be off alike all over the board.
- **What is not known of a part** is shared by two places only as far as its heat takes the same way to both. The way goes from the chip through the board into the air, one resistance after the other, so that is the cooler one's rise over the warmer one's. It fades to nothing half-way to the next part that gives off heat.
- **A reading outside its likely range is not used**, and the panel says so. Then something is wrong that the range does not know of: the power, the air, or the place.

**What it does not do.** The watts through cables and into the air stay as they were worked out. Copper is not made more resistive by a warmer reading. No source we have measured both a chip and the board round it, so what one tells of the other rests on the reasoning above alone.

**What one reading does.** On every board that was measured more than once, the hottest case is taken as the reading. This is how far off the others were before and after it. They are other places on the board, or the same place with another load or other air:

| Source | Other cases | Within 10 % | Mean error | More than 10 % too cool | Inside its likely range | Likely range |
|---|---|---|---|---|---|---|
| Chalmers | 8 | 38 → 38 % | 14.7 → 14.0 % | 62 → 62 % | 88 → 75 % | ±31 → ±8 % |
| Eveloy, large board | 55 | 98 → 95 % | 4.5 → 4.6 % | 2 → 0 % | 100 → 100 % | ±46 → ±43 % |
| Eveloy, small board | 5 | 40 → 80 % | 9.7 → 7.2 % | 60 → 0 % | 100 → 100 % | ±48 → ±12 % |
| IPC-2152 | 12 | 75 → 83 % | 8.0 → 5.6 % | 17 → 8 % | 100 → 100 % | ±37 → ±10 % |
| onsemi | 7 | 57 → 43 % | 16.4 → 16.9 % | 29 → 29 % | 100 → 100 % | ±48 → ±35 % |
| Nokia | 4 | 100 → 100 % | 4.3 → 3.2 % | 0 → 0 % | 100 → 100 % | ±47 → ±10 % |
| Brooks and Adam | 6 | 33 → 83 % | 13.2 → 4.9 % | 17 → 17 % | 100 → 100 % | ±35 → ±11 % |
| Utah State | 21 | 14 → 33 % | 24.6 → 18.0 % | 0 → 0 % | 100 → 100 % | ±48 → ±42 % |
| Semikron | 5 | 40 → 80 % | 14.5 → 4.1 % | 0 → 0 % | 100 → 100 % | ±31 → ±6 % |
| All | 123 | 67 → 75 % | 10.6 → 8.3 % | 11 → 7 % | 99 → 98 % | ±44 → ±32 % |

The onsemi board does not gain, and the large board of Eveloy was close already. A case is inside its range when the two are no further apart than the range and the error of the measurement, 2 °C or 2 %, together. That holds for 121 of the 123. Had they been measured without any error it would hold for 92 %, and for only 3 of the 8 of Chalmers: **there the range after a reading is too narrow.** `crates/sim/tests/after_one_reading.py` works the table out from what the measured tests print.

## Exact cases

`cargo test --release -p ecad-sim --test exact -- --nocapture`

| Case | Here | Exact | Error | Formula |
|---|---|---|---|---|
| Straight strip, 25 squares | 12.301 mΩ | 12.315 mΩ | −0.12 % | ρL / (wt) |
| Right-angled corner | 10.125 mΩ | 10.127 mΩ | −0.02 % | 0.5587 squares at the corner, by conformal mapping (Hall, Thin Solid Films 1, 1967/68) |
| Ring, inner to outer edge | 0.16281 mΩ | 0.16303 mΩ | −0.13 % | ln(b/a) / 2π squares |
| Two round contacts on a disc | 0.47348 mΩ | 0.47424 mΩ | −0.16 % | acosh(d/2a) / π squares, with an image for the disc's edge |
| Via through four layers | 1.9980 mΩ | 1.9998 mΩ | −0.09 % | tube of plating, plus ln(b/a) / 2π on both end layers |
| Strip that warms itself | 77.88 K | 77.83 K | +0.06 % | I²R(T) = hA(T − T₀) |
| Evenly heated plate | 23.903 K | 23.871 K | +0.13 % | P / (hA) |
| Plate that only radiates | 34.977 K | 34.946 K | +0.09 % | Stefan and Boltzmann |
| Fin, at 20, 60 and 115 mm | | | +0.10, +0.08, −0.05 % | cosh m(L − x) / sinh mL (Incropera, table 3.4) |
| Small heater on a large plate, at 0, 5, 20 and 50 mm | | | +0.15, +0.10, −0.01, +0.08 % | Bessel functions I₁ and K₀ |
| Through a layered stack | 3.2212 K | 3.2211 K | +0.00 % | Σ d / k |
| 400 thermal vias | 4.682 K | 4.625 K | +1.2 % | plating and laminate side by side; the gathering around each via is itself an approximation |
| One via in a disc of laminate | 15.19 K | 15.42 K | −1.5 % | fin, with K₀ and K₁ around it; leaves out its thin pads |
| Part's body over a gap on a strip | 35.812 K | 35.832 K | −0.06 % | conduction along the strip, h over the gap |
| Part's body pressed to the board, against a pad of its size | 89.277 K | 89.258 K | +0.02 % | the gap goes to nothing |
| Strip with a 4 mm² cable at its end, at 20, 60 and 112 mm | | | +0.17, +0.05, −0.04 % | fin with a given loss at its end (Incropera, table 3.4), and the cable's equation solved step by step |
| The same with 25 mm² | | | +0.17, +0.05, +0.07 % | the same |
| The same with 4 mm² that carries 12 A | | | +0.16, +0.04, +0.01 % | the same |
| Heat into these three cables | | | −0.17, −0.20, +0.11 % | the same |
| Wire warmed by its own current: 0.5 mm², 9 A | 24.05 K | 23.98 K | +0.32 % | I²R(T) = hP(T − T₀) |
| 2.5 mm², 24 A | 23.99 K | 23.93 K | +0.27 % | the same |
| 25 mm², 80 A | 14.41 K | 14.37 K | +0.23 % | the same |
| Level board, warm spots, air solved apart | | 44.6, 39.5, 26.8, 37.5 K | −0.8, −2.2, −1.8, −1.0 % | `tests/air_and_board.py`; the air was fitted to boards like these |
| Level board, 2.54 mm track, air solved apart | 31.56 K | 31.3 K | +0.8 % | the same |
| The same kind of board 10, 20 and 30 mm from the track | 13.3, 5.0, 2.4 K | 13.4, 5.2, 2.4 K | −1.0, −3.1, +1.1 % | the same |
| Upright board, level tracks, air solved apart | | 27.2, 32.1, 31.2 K | +1.6, +0.2, −1.5 % | `tests/air_upright.py`, likewise |
| The same kind of board 10, 20, 40 and 60 mm above the track | 15.4, 8.8, 4.8, 2.8 K | 17.0, 9.4, 4.6, 3.1 K | −9.4, −6.5, +3.9, −8.7 % | the same |
| Upright board, warm all over, 0.3 m high | | 4.23 W/m²K | within 4 % | Incropera and DeWitt, example 9.3 |
| Strip above a cooled plane, 0.2, 0.5 and 2 mm wide | | | −0.4, −1.4, −0.4 % | 2K(k)/K(k′), k = tanh(πw/4H), as for a strip line; 0.55 was fitted to this formula, so it checks the code and not the constant alone |

For every resistance the true error was below the estimate. For heat it was not always: the estimate is an average over the board, and the middle of the small heater was off by 0.15 % with 0.08 % estimated.

## Halving the squares

Real boards, power and heat together. All squares and laminate slices are halved. Loads are made up.

| Board | Squares | Loss | Hottest listed part | Estimate, loss and heat |
|---|---|---|---|---|
| StickHub, +5V | 179 000 | 22.351 mW | 113.93 °C | 0.6 %, 1.2 % |
| | 328 000 | 22.335 mW | 113.10 °C | 0.7 %, 1.4 % |
| | 568 000 | 22.334 mW | 112.57 °C | 0.6 %, 1.6 % |
| RoyalBlue54L, VDD | 436 000 | 2.0053 mW | 48.05 °C | 0.7 %, 3.2 % |
| | 594 000 | 2.0057 mW | 48.06 °C | 0.6 %, 3.2 % |
| | 944 000 | 2.0046 mW | 47.93 °C | 0.9 %, 3.3 % |

Loss moves by less than 0.1 %. A temperature rise moves by up to 0.9 % at the first halving and 0.6 % at the second, mostly down. The part that moves most sits on small pads, and most of it comes from the slices of laminate.

## What goes in comes out

Measured on six demo boards with power and heat together. The worst mismatch was 4 parts per million for current and 1 part per million for heat.

## ngspice

`tests/ngspice.py` takes KiCad's own outlines, lays an even grid of resistors over them and solves it with ngspice 46. It shares no code with the crate. Both at 20 °C.

| Net | Here | ngspice, finest grid | Difference |
|---|---|---|---|
| StickHub +5V, J8 to U2 | 34.181 mΩ | 34.429 mΩ (6 µm) | −0.7 % |
| StickHub GND, J8 to U1 | 1.061 mΩ | 1.078 mΩ (25 µm) | −1.5 % |
| CM5 Minima +5V, J101 to U702 | 8.282 mΩ | 8.419 mΩ (50 µm) | −1.6 % |

The grid comes down towards our value as it gets finer: 37.46, 35.74, 35.15, 34.86, 34.47 and 34.43 mΩ from 200 to 6 µm on the first net. An even grid gives slanted tracks a ragged edge, which makes them too narrow. Ours moved by less than 0.001 mΩ over three halvings.

## Published and measured cases

`cargo test --release -p ecad-sim --test measured -- --ignored --nocapture --test-threads=1`

It prints the table below, and **fails when any case is further off than the table says**. After a change for the better, paste what it prints.

**The target is a rise within 10 % of what was measured, and never more than 10 % cooler. It is not met.** Of 178 measured cases, 104 are within 10 % and 136 within 20 %. 51 are more than 10 % too hot and 23 more than 10 % too cool. The measured value lies inside our likely range in 173. The seven of Semikron are with [cables of an assumed size](#where-they-come-from).

**Where the source says what the board was like, it does better.** For the large board and the 208 leads of Eveloy, Chalmers, IPC-2152, Nokia, and Brooks and Adam 79 of 95 are within 10 %, for the others 25 of 83. [What stands in the way](#what-stands-in-the-way) goes through it.

**Beside other programs.** Flotherm and TRM as the authors of the measurements ran them; we ran neither. `scripts/heat-diagrams.py` has their figures and where each is from, and draws ours from the table below.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/heat-compared-dark.svg">
  <img src="images/heat-compared-light.svg" alt="The error of every measured case that was also run in Flotherm or TRM, beside ours. On the large board ours is 4 to 5 % on average and Flotherm's 5 to 21 %. On the small board it is 9 against 5 %, on the SO-8 5 against 5 %, on the part with 208 leads 19 against 4 %, and on the tracks of Brooks and Adam 13 against 7 %.">
</picture>

The columns are the rise measured, ours with its likely range, and the error.

| Source | Case | Measured | Here | Error |
|---|---|---|---|---|
| Eveloy, large board | A, 15 on, still air | 81.7 K | 76.8 ± 33.2 K | −6 % |
| Eveloy, large board | B, 15 on, still air | 74.2 K | 73.7 ± 31.8 K | −1 % |
| Eveloy, large board | C, 15 on, still air | 74.7 K | 73.9 ± 31.9 K | −1 % |
| Eveloy, large board | D, 15 on, still air | 74.1 K | 73.8 ± 31.8 K | 0 % |
| Eveloy, large board | E, 15 on, still air | 72.1 K | 72.0 ± 31.1 K | 0 % |
| Eveloy, large board | F, 15 on, still air | 79.8 K | 73.6 ± 31.7 K | −8 % |
| Eveloy, large board | G, 15 on, still air | 82.9 K | 75.3 ± 32.5 K | −9 % |
| Eveloy, large board | H, 15 on, still air | 81.9 K | 75.4 ± 32.5 K | −8 % |
| Eveloy, large board | I, 15 on, still air | 79.7 K | 75.3 ± 32.5 K | −5 % |
| Eveloy, large board | J, 15 on, still air | 79.2 K | 75.0 ± 32.4 K | −5 % |
| Eveloy, large board | K, 15 on, still air | 72.7 K | 64.7 ± 27.9 K | −11 % |
| Eveloy, large board | L, 15 on, still air | 65.1 K | 61.1 ± 26.3 K | −6 % |
| Eveloy, large board | M, 15 on, still air | 63.5 K | 61.1 ± 26.4 K | −4 % |
| Eveloy, large board | N, 15 on, still air | 63.9 K | 61.1 ± 26.4 K | −4 % |
| Eveloy, large board | O, 15 on, still air | 63.5 K | 59.8 ± 25.8 K | −6 % |
| Eveloy, large board | A, 15 on, 4 m/s | 34.4 K | 33.5 ± 16.5 K | −3 % |
| Eveloy, large board | B, 15 on, 4 m/s | 31.6 K | 34.6 ± 17.1 K | +9 % |
| Eveloy, large board | C, 15 on, 4 m/s | 35.4 K | 37.2 ± 18.4 K | +5 % |
| Eveloy, large board | D, 15 on, 4 m/s | 37.1 K | 39.0 ± 19.3 K | +5 % |
| Eveloy, large board | E, 15 on, 4 m/s | 37.8 K | 40.1 ± 19.8 K | +6 % |
| Eveloy, large board | F, 15 on, 4 m/s | 35.2 K | 33.7 ± 16.6 K | −4 % |
| Eveloy, large board | G, 15 on, 4 m/s | 40.0 K | 39.4 ± 19.5 K | −1 % |
| Eveloy, large board | H, 15 on, 4 m/s | 44.2 K | 42.1 ± 20.8 K | −5 % |
| Eveloy, large board | I, 15 on, 4 m/s | 44.6 K | 44.0 ± 21.7 K | −1 % |
| Eveloy, large board | J, 15 on, 4 m/s | 45.8 K | 46.6 ± 23.0 K | +2 % |
| Eveloy, large board | K, 15 on, 4 m/s | 34.3 K | 33.2 ± 16.4 K | −3 % |
| Eveloy, large board | L, 15 on, 4 m/s | 31.9 K | 34.0 ± 16.8 K | +7 % |
| Eveloy, large board | N, 15 on, 4 m/s | 35.2 K | 38.1 ± 18.8 K | +8 % |
| Eveloy, large board | O, 15 on, 4 m/s | 37.1 K | 39.1 ± 19.3 K | +5 % |
| Eveloy, large board | only C of 15 on, still air | 56.9 K | 55.6 ± 24.9 K | −2 % |
| Eveloy, large board | only F of 15 on, still air | 66.0 K | 61.0 ± 26.7 K | −8 % |
| Eveloy, large board | only G of 15 on, still air | 62.1 K | 59.9 ± 26.7 K | −3 % |
| Eveloy, large board | only H of 15 on, still air | 63.6 K | 60.0 ± 26.8 K | −6 % |
| Eveloy, large board | only I of 15 on, still air | 65.0 K | 60.0 ± 26.8 K | −8 % |
| Eveloy, large board | only J of 15 on, still air | 65.7 K | 62.1 ± 27.4 K | −6 % |
| Eveloy, large board | only K of 15 on, still air | 66.2 K | 61.3 ± 26.8 K | −7 % |
| Eveloy, large board | only M of 15 on, still air | 54.5 K | 55.4 ± 24.5 K | +2 % |
| Eveloy, large board | only A of 15 on, 2 m/s | 41.4 K | 38.7 ± 18.0 K | −7 % |
| Eveloy, large board | only F of 15 on, 2 m/s | 41.2 K | 38.3 ± 17.8 K | −7 % |
| Eveloy, large board | only G of 15 on, 2 m/s | 42.6 K | 41.1 ± 19.0 K | −3 % |
| Eveloy, large board | only H of 15 on, 2 m/s | 44.4 K | 42.3 ± 19.6 K | −5 % |
| Eveloy, large board | only I of 15 on, 2 m/s | 44.3 K | 43.1 ± 20.0 K | −3 % |
| Eveloy, large board | only J of 15 on, 2 m/s | 44.9 K | 45.2 ± 21.3 K | +1 % |
| Eveloy, large board | only K of 15 on, 2 m/s | 41.6 K | 38.3 ± 17.8 K | −8 % |
| Eveloy, large board | only A of 15 on, 4 m/s | 33.0 K | 32.6 ± 15.8 K | −1 % |
| Eveloy, large board | only F of 15 on, 4 m/s | 32.9 K | 32.5 ± 15.6 K | −1 % |
| Eveloy, large board | only G of 15 on, 4 m/s | 34.6 K | 34.4 ± 16.5 K | 0 % |
| Eveloy, large board | only H of 15 on, 4 m/s | 36.6 K | 35.1 ± 16.9 K | −4 % |
| Eveloy, large board | only I of 15 on, 4 m/s | 35.6 K | 35.6 ± 17.1 K | 0 % |
| Eveloy, large board | only J of 15 on, 4 m/s | 36.1 K | 37.5 ± 18.2 K | +4 % |
| Eveloy, large board | only K of 15 on, 4 m/s | 32.9 K | 32.4 ± 15.6 K | −1 % |
| Eveloy, large board | only H of 7 on, 2 m/s | 43.0 K | 42.3 ± 19.5 K | −2 % |
| Eveloy, large board | only H of 7 on, 4 m/s | 34.6 K | 35.2 ± 16.9 K | +2 % |
| Eveloy, large board | H alone, still air | 66.0 K | 61.1 ± 26.7 K | −7 % |
| Eveloy, large board | H alone, 2 m/s | 46.0 K | 42.5 ± 19.6 K | −8 % |
| Eveloy, large board | H alone, 4 m/s | 38.6 K | 35.1 ± 16.8 K | −9 % |
| Eveloy, small board | design II, still air | 63.6 K | 58.3 ± 26.1 K | −8 % |
| Eveloy, small board | design II, 1 m/s | 50.3 K | 42.6 ± 19.9 K | −15 % |
| Eveloy, small board | design II, 2 m/s | 41.8 K | 37.1 ± 17.6 K | −11 % |
| Eveloy, small board | design II, 4 m/s | 31.2 K | 31.6 ± 15.3 K | +1 % |
| Eveloy, small board | design III, still air | 57.4 K | 52.3 ± 23.4 K | −9 % |
| Eveloy, small board | design III, 2 m/s | 37.8 K | 31.4 ± 14.9 K | −17 % |
| Eveloy, small board | design III, 4 m/s | 27.0 K | 26.0 ± 12.6 K | −4 % |
| Eveloy, 208 leads | 208 leads, 2 m/s | 26.4 K | 21.5 ± 9.8 K | −19 % |
| Chalmers | DC1, 2 A | 28.6 K | 27.7 ± 8.7 K | −3 % |
| Chalmers | DC2, 2 A | 21.4 K | 18.8 ± 5.2 K | −12 % |
| Chalmers | DC3, 2 A | 54.5 K | 56.5 ± 17.2 K | +4 % |
| Chalmers | DC4, 2 A | 29.5 K | 29.6 ± 8.7 K | 0 % |
| Chalmers | DC6, 2 A | 57.6 K | 56.3 ± 18.5 K | −2 % |
| Chalmers | DC7, 2 A | 8.60 K | 5.96 ± 1.93 K | −31 % |
| Chalmers | DC7, 3 A | 15.4 K | 13.2 ± 4.3 K | −14 % |
| Chalmers | DC9, 2 A | 6.70 K | 3.96 ± 1.22 K | −41 % |
| Chalmers | DC9, 3 A | 9.90 K | 8.68 ± 2.68 K | −12 % |
| IPC-2152 | 48 mil outside, 4 A | 14.6 K | 13.8 ± 4.7 K | −5 % |
| IPC-2152 | 48 mil outside, 5 A | 22.7 K | 21.6 ± 7.3 K | −5 % |
| IPC-2152 | 48 mil outside, 6 A | 33.0 K | 31.5 ± 11.1 K | −4 % |
| IPC-2152 | 48 mil outside, 7 A | 45.0 K | 43.6 ± 15.3 K | −3 % |
| IPC-2152 | 48 mil outside, 8.5 A | 66.8 K | 66.8 ± 24.8 K | 0 % |
| IPC-2152 | 48 mil outside, vacuum, 3 A | 13.1 K | 10.5 ± 3.7 K | −20 % |
| IPC-2152 | 48 mil outside, vacuum, 4 A | 21.5 K | 19.1 ± 6.7 K | −11 % |
| IPC-2152 | 48 mil outside, vacuum, 5 A | 34.0 K | 30.6 ± 10.6 K | −10 % |
| IPC-2152 | 48 mil outside, vacuum, 6 A | 49.2 K | 45.4 ± 15.5 K | −8 % |
| IPC-2152 | 48 mil outside, vacuum, 7 A | 68.4 K | 64.0 ± 21.3 K | −6 % |
| IPC-2152 | 3.7 mil inside, 0.68 A | 5.10 K | 5.97 ± 2.46 K | +17 % |
| IPC-2152 | 3.7 mil inside, 0.93 A | 12.0 K | 11.1 ± 4.6 K | −8 % |
| IPC-2152 | 3.7 mil inside, 1.1 A | 16.2 K | 15.5 ± 6.4 K | −4 % |
| IPC-2152 | 3.7 mil inside, 1.26 A | 21.1 K | 20.4 ± 8.5 K | −3 % |
| Brooks and Adam | 27 mil, track, 4.75 A | 41.0 K | 50.9 ± 17.6 K | +24 % |
| Brooks and Adam | 27 mil, via, 4.75 A | 39.5 K | 46.7 ± 16.2 K | +18 % |
| Brooks and Adam | 27 mil, track, 6.65 A | 89.0 K | 110.5 ± 37.6 K | +24 % |
| Brooks and Adam | 27 mil, via, 6.65 A | 84.0 K | 100.3 ± 34.1 K | +19 % |
| Brooks and Adam | 200 mil, track, 4.75 A | 5.50 K | 4.86 ± 1.71 K | −12 % |
| Brooks and Adam | 200 mil, via, 4.75 A | 6.50 K | 6.16 ± 2.16 K | −5 % |
| Brooks and Adam | 200 mil, track, 8.55 A | 15.5 K | 15.4 ± 5.4 K | −1 % |
| Brooks and Adam | 200 mil, via, 8.55 A | 19.5 K | 19.8 ± 6.9 K | +1 % |
| Nokia | SO-8, 1 layer, 0.5 W | 104.3 K | 91.8 ± 42.2 K | −12 % |
| Nokia | SO-8, 1 layer, 0.5 W, 2 m/s | 80.2 K | 72.9 ± 34.0 K | −9 % |
| Nokia | SO-8, 1 layer, 0.5 W, 5 m/s | 68.6 K | 65.5 ± 30.8 K | −5 % |
| Nokia | SO-8, 4 layers, 0.5 W | 64.9 K | 65.6 ± 31.1 K | +1 % |
| Nokia | SO-8, 4 layers, 0.5 W, 2 m/s | 57.2 K | 58.4 ± 27.9 K | +2 % |
| Nokia | SO-8, 4 layers, 0.5 W, 5 m/s | 54.3 K | 55.1 ± 26.2 K | +1 % |
| Nokia | SO-8, 8 layers, 0.5 W | 63.3 K | 61.7 ± 29.5 K | −2 % |
| onsemi AND8222 | centre line, 3.9 mm, 1 W | 43.1 K | 41.1 ± 19.8 K | −5 % |
| onsemi AND8222 | centre line, 10.2 mm, 1 W | 31.8 K | 33.2 ± 16.0 K | +4 % |
| onsemi AND8222 | centre line, 23.7 mm, 1 W | 9.30 K | 6.88 ± 3.31 K | −26 % |
| onsemi AND8222 | centre line, 34.4 mm, 1 W | 3.60 K | 2.66 ± 1.28 K | −26 % |
| onsemi AND8222 | diagonal, 4 mm, 1 W | 40.4 K | 42.7 ± 20.6 K | +6 % |
| onsemi AND8222 | diagonal, 17.9 mm, 1 W | 31.4 K | 29.5 ± 14.2 K | −6 % |
| onsemi AND8222 | diagonal, 30.8 mm, 1 W | 3.70 K | 3.63 ± 1.75 K | −2 % |
| onsemi AND8222 | diagonal, 40.8 mm, 1 W | 1.10 K | 1.59 ± 0.76 K | +44 % |
| TI SLVAE85A | WSON, tracks only, 0.51 W | 87.0 K | 110.3 ± 56.3 K | +27 % |
| TI SLVAE85A | WSON, planes not joined, 1.14 W | 95.0 K | 118.8 ± 57.2 K | +25 % |
| TI SLVAE85A | WSON, one plane joined, 1.49 W | 91.0 K | 112.3 ± 50.0 K | +23 % |
| TI SLVAE85A | WSON, copper around the part, 1.73 W | 81.0 K | 83.4 ± 36.8 K | +3 % |
| TI SLVAE85A | WSON, copper everywhere, 1.64 W | 71.0 K | 73.2 ± 32.7 K | +3 % |
| TI SLVAE85A | TO-252, tracks only, 1 W | 92.0 K | 85.4 ± 40.4 K | −7 % |
| TI SLVAE85A | TO-252, planes not joined, 1.95 W | 90.0 K | 68.2 ± 33.5 K | −24 % |
| TI SLVAE85A | TO-252, one plane joined, 3.01 W | 96.0 K | 53.6 ± 22.5 K | −44 % |
| TI SLVAE85A | TO-252, copper around the part, 3.51 W | 94.0 K | 57.7 ± 24.2 K | −39 % |
| TI SLVAE85A | TO-252, copper everywhere, 3.62 W | 95.0 K | 50.0 ± 21.0 K | −47 % |
| TI SLVAE85A | SOT-23, tracks only, 0.39 W | 85.0 K | 82.1 ± 40.6 K | −3 % |
| TI SLVAE85A | SOT-23, planes not joined, 0.49 W | 76.0 K | 68.5 ± 35.9 K | −10 % |
| TI SLVAE85A | SOT-23, one plane joined, 0.53 W | 82.0 K | 71.0 ± 36.6 K | −13 % |
| TI SLVAE85A | SOT-23, copper around the part, 0.69 W | 75.0 K | 79.2 ± 39.4 K | +6 % |
| TI SLVAE85A | SOT-23, copper everywhere, 0.76 W | 79.0 K | 74.2 ± 35.2 K | −6 % |
| TI LM1117 | SOT-223, 0.0123 sq in, 0.74 W | 100.0 K | 139.7 ± 73.3 K | +40 % |
| TI LM1117 | TO-252, 0.0123 sq in, 0.97 W | 100.0 K | 132.0 ± 66.2 K | +32 % |
| TI LM1117 | SOT-223, 0.066 sq in, 0.81 W | 100.0 K | 124.0 ± 64.7 K | +24 % |
| TI LM1117 | TO-252, 0.066 sq in, 1.15 W | 100.0 K | 144.8 ± 74.1 K | +45 % |
| TI LM1117 | SOT-223, 0.3 sq in, 1.19 W | 100.0 K | 113.5 ± 54.5 K | +14 % |
| TI LM1117 | TO-252, 0.3 sq in, 1.67 W | 100.0 K | 109.9 ± 51.2 K | +10 % |
| TI LM1117 | SOT-223, 0.53 sq in, 1.33 W | 100.0 K | 110.3 ± 53.9 K | +10 % |
| TI LM1117 | TO-252, 0.53 sq in, 1.85 W | 100.0 K | 95.8 ± 43.2 K | −4 % |
| TI LM1117 | SOT-223, 0.76 sq in, 1.45 W | 100.0 K | 112.3 ± 55.9 K | +12 % |
| TI LM1117 | TO-252, 0.76 sq in, 1.92 W | 100.0 K | 88.4 ± 38.9 K | −12 % |
| TI LM1117 | SOT-223, 1 sq in, 1.52 W | 100.0 K | 105.7 ± 53.0 K | +6 % |
| TI LM1117 | TO-252, 1 sq in, 2.13 W | 100.0 K | 88.1 ± 38.4 K | −12 % |
| Utah State | resistor on one pad, 1 A | 63.2 K | 70.0 ± 33.7 K | +11 % |
| Utah State | resistor on one pad, 1.5 A | 122.5 K | 142.7 ± 67.4 K | +16 % |
| Utah State | resistor on two pads, 1 A | 47.0 K | 52.1 ± 23.7 K | +11 % |
| Utah State | resistor on two pads, 1.5 A | 93.2 K | 107.4 ± 48.3 K | +15 % |
| Utah State | 50 mil, 4 A | 10.9 K | 12.8 ± 6.4 K | +17 % |
| Utah State | 50 mil, 6 A | 24.7 K | 29.1 ± 14.4 K | +18 % |
| Utah State | 50 mil, 8 A | 43.5 K | 53.8 ± 26.2 K | +24 % |
| Utah State | 50 mil, 10 A | 69.8 K | 89.1 ± 42.5 K | +28 % |
| Utah State | 100 mil, 6 A | 12.0 K | 12.3 ± 6.0 K | +3 % |
| Utah State | 100 mil, 8 A | 20.1 K | 21.9 ± 10.7 K | +9 % |
| Utah State | 100 mil, 10 A | 30.9 K | 34.7 ± 16.7 K | +12 % |
| Utah State | 50 mil and back, 4 A | 15.2 K | 16.2 ± 8.0 K | +7 % |
| Utah State | 50 mil and back, 6 A | 28.1 K | 37.1 ± 17.9 K | +32 % |
| Utah State | 50 mil and back, 8 A | 49.6 K | 68.9 ± 32.2 K | +39 % |
| Utah State | 50 mil and back, 10 A | 80.0 K | 114.6 ± 51.2 K | +43 % |
| Utah State | 50 mil over copper, 6 A | 17.5 K | 23.5 ± 12.0 K | +34 % |
| Utah State | 50 mil over copper, 8 A | 30.6 K | 43.1 ± 21.8 K | +41 % |
| Utah State | 50 mil over copper, 10 A | 49.0 K | 71.1 ± 35.4 K | +45 % |
| Utah State | 50 mil by six vias, 4 A | 12.5 K | 14.5 ± 6.9 K | +16 % |
| Utah State | 50 mil by six vias, 6 A | 24.2 K | 33.2 ± 15.6 K | +37 % |
| Utah State | 50 mil by six vias, 8 A | 45.8 K | 61.9 ± 28.1 K | +35 % |
| Utah State | 50 mil by six vias, 10 A | 73.6 K | 103.5 ± 45.2 K | +41 % |
| Semikron | 5 mm, 10 A | 8.50 K | 10.86 ± 3.48 K | +28 % |
| Semikron | 5 mm, 20 A | 37.5 K | 44.4 ± 14.0 K | +18 % |
| Semikron | 5 mm, 30 A | 92.5 K | 109.5 ± 33.3 K | +18 % |
| Semikron | 10 mm, 20 A | 14.0 K | 16.1 ± 4.9 K | +15 % |
| Semikron | 10 mm, 30 A | 34.5 K | 36.6 ± 11.0 K | +6 % |
| Semikron | 10 mm, 40 A | 64.0 K | 67.4 ± 19.8 K | +5 % |
| Semikron | 10 mm, 50 A | 106.5 K | 111.1 ± 31.8 K | +4 % |
| TI SNVA036 | SOT-223, 0.0123 sq in, 1 W | 112.0 K | 186.9 ± 96.7 K | +67 % |
| TI SNVA036 | SOT-223, 0.0123 sq in, to 150 °C | 125.0 K | 205.4 ± 105.7 K | +64 % |
| TI SNVA036 | SOT-223, 0.066 sq in, 1 W | 87.0 K | 150.0 ± 77.9 K | +72 % |
| TI SNVA036 | SOT-223, 0.066 sq in, to 150 °C | 125.0 K | 205.4 ± 105.1 K | +64 % |
| TI SNVA036 | SOT-223, 0.3 sq in, 1 W | 60.0 K | 89.2 ± 41.9 K | +49 % |
| TI SNVA036 | SOT-223, 0.3 sq in, to 150 °C | 125.0 K | 172.5 ± 79.9 K | +38 % |
| TI SNVA036 | SOT-223, 0.53 sq in, 1 W | 50.5 K | 74.6 ± 34.1 K | +48 % |
| TI SNVA036 | SOT-223, 0.53 sq in, to 150 °C | 125.0 K | 170.6 ± 77.1 K | +36 % |
| TI SNVA036 | SOT-223, 0.76 sq in, 1 W | 44.0 K | 68.6 ± 30.7 K | +56 % |
| TI SNVA036 | SOT-223, 0.76 sq in, to 150 °C | 125.0 K | 178.7 ± 79.5 K | +43 % |
| TI SNVA036 | SOT-223, 1 sq in, 1 W | 39.0 K | 60.9 ± 26.8 K | +56 % |
| TI SNVA036 | SOT-223, 1 sq in, to 150 °C | 125.0 K | 177.3 ± 77.7 K | +42 % |

What others have computed is listed apart, since it proves less. Of these 33 cases, 24 are within 10 % and 32 within 20 %.

| Source | Case | Theirs | Here | Error |
|---|---|---|---|---|
| ROHM 64AN140E | TO-252, 1 layer of 49 mm², 1 W | 132.2 K | 109.7 ± 55.1 K | −17 % |
| ROHM 64AN140E | TO-252, 2 layers of 49 mm², 1 W | 97.2 K | 99.7 ± 48.9 K | +3 % |
| ROHM 64AN140E | TO-252, 1 layer of 300 mm², 1 W | 62.0 K | 56.0 ± 25.7 K | −10 % |
| ROHM 64AN140E | TO-252, 2 layers of 300 mm², 1 W | 51.0 K | 51.8 ± 23.6 K | +2 % |
| ROHM 64AN140E | TO-252, 1 layer of 600 mm², 1 W | 46.7 K | 42.9 ± 19.0 K | −8 % |
| ROHM 64AN140E | TO-252, 2 layers of 600 mm², 1 W | 39.9 K | 38.7 ± 17.1 K | −3 % |
| ROHM 64AN140E | TO-252, 1 layer of 1200 mm², 1 W | 35.1 K | 34.1 ± 14.9 K | −3 % |
| ROHM 64AN140E | TO-252, 2 layers of 1200 mm², 1 W | 31.2 K | 29.6 ± 12.8 K | −5 % |
| ROHM 64AN140E | TO-252, 4 layers, whole planes, 1 W | 23.2 K | 18.4 ± 7.8 K | −21 % |
| IPC-2152 charts | 20 mil, 2 oz, 2.0 A | 10.0 K | 9.9 ± 3.3 K | −1 % |
| IPC-2152 charts | 20 mil, 2 oz, 3.5 A | 30.0 K | 30.3 ± 10.0 K | +1 % |
| IPC-2152 charts | 20 mil, 2 oz, 4.9 A | 60.0 K | 64.4 ± 20.9 K | +7 % |
| IPC-2152 charts | 100 mil, 2 oz, 5.1 A | 10.0 K | 9.1 ± 3.2 K | −9 % |
| IPC-2152 charts | 100 mil, 2 oz, 8.8 A | 30.0 K | 27.1 ± 9.3 K | −10 % |
| IPC-2152 charts | 100 mil, 2 oz, 12.4 A | 60.0 K | 55.6 ± 18.8 K | −7 % |
| IPC-2152 charts | 200 mil, 3 oz, 9.2 A | 10.0 K | 8.3 ± 2.6 K | −17 % |
| IPC-2152 charts | 200 mil, 3 oz, 16.0 A | 30.0 K | 24.2 ± 7.6 K | −19 % |
| IPC-2152 charts | 200 mil, 3 oz, 22.6 A | 60.0 K | 48.8 ± 14.9 K | −19 % |
| Adam, flow simulation | 2 mm, no plane | 20.0 K | 18.7 ± 6.4 K | −7 % |
| Adam, flow simulation | 10 mm, no plane | 20.0 K | 19.5 ± 5.3 K | −2 % |
| Adam, flow simulation | 2 mm, 35 µm on the back | 20.0 K | 20.4 ± 8.5 K | +2 % |
| Adam, flow simulation | 10 mm, 35 µm on the back | 20.0 K | 22.2 ± 6.9 K | +11 % |
| Adam, flow simulation | 2 mm, 17 µm on the back | 20.0 K | 21.1 ± 8.2 K | +5 % |
| Adam, flow simulation | 10 mm, 17 µm on the back | 20.0 K | 21.4 ± 6.3 K | +7 % |
| Adam, flow simulation | 2 mm, 17 µm at 0.25 mm | 20.0 K | 20.7 ± 6.7 K | +4 % |
| Adam, flow simulation | 10 mm, 17 µm at 0.25 mm | 20.0 K | 22.7 ± 6.4 K | +13 % |
| Adam, flow simulation | 2 mm, 35 µm at 0.25 mm | 20.0 K | 21.8 ± 7.3 K | +9 % |
| Adam, flow simulation | 10 mm, 35 µm at 0.25 mm | 20.0 K | 22.7 ± 6.5 K | +14 % |
| Adam, flow simulation | 2 mm, 17 µm at 0.5 mm | 20.0 K | 21.9 ± 7.8 K | +9 % |
| Adam, flow simulation | 10 mm, 17 µm at 0.5 mm | 20.0 K | 21.8 ± 6.2 K | +9 % |
| Adam, flow simulation | 2 mm, 35 µm at 0.5 mm | 20.0 K | 19.8 ± 7.5 K | −1 % |
| Adam, flow simulation | 10 mm, 35 µm at 0.5 mm | 20.0 K | 22.1 ± 6.4 K | +11 % |
| Shen, flow simulation | 144 vias, top to bottom, 1 W | 1.86 K | 1.89 ± 0.76 K | +2 % |

### Where they come from

- **Eveloy**: [thesis, 2003](https://doras.dcu.ie/17432/), a diode on each chip. A PQFP of 28 mm with a copper slug, alone on a small board and up to fifteen together on a large one, in still air and in wind. Also a PQFP with 208 leads on a board of JESD51-3, in wind. Copper is the 35 and 70 µm of its drawings. The way from chip to board is solved in three dimensions (`tests/pqfp_package.py`) from the cross sections and materials it gives. On the large board every chip had come loose from its slug, by its author's own finding, and 1.48 K/W stands for that. How much copper the small board has is inferred: its text says that the printed figures were halved, the figure has them whole, and only half or less fits what the camera saw along the board. That board counts among those of which not all is known.
- **Chalmers**: [master's thesis, 2025](https://odr.chalmers.se/bitstreams/feaba1a8-7ebe-425c-ac44-2707e5485e9a/download). 35 µm copper, seen by a thermal camera, shapes read from its drawings. The only source that measured cold resistance, so the copper is set from the mean of seven, 6 % thicker than drawn. DC1 is the mean of five equal boards, which differ by 6 K. The air is not stated and taken as 23 °C. The board lay on a table, and we have its underside free.
- **IPC-2152**: points measured for the standard, in air and in vacuum, from [Adam, 2004](https://web.ics.purdue.edu/~gblack/Trace%20Temp%20Study.pdf), on the polyimide board of [IPC-TM-650 2.5.4.1a](https://www.ipc.org/sites/default/files/test_methods_docs/2.5.4.1a.pdf). **IPC-2152 charts**: the equation [Brooks and Adam](https://mathscinotes.com/wp-content/uploads/2016/06/pcbtempr.pdf) fitted to its charts.
- **Utah State**: [thesis, 2022](https://engineering.usu.edu/ece/files/pdfs/student-papers/thesis/2022/ziegenfelder-paul-thesis.pdf). 2 oz copper on both sides, thermal camera. The hottest place of each picture is used, from the readings that are still inside the pictures, not the number printed beside it. Two pictures at 4 A have a screw as their hottest place and are left out. The air is 22.5 °C, which the author takes off every reading in the charts. The copper was not measured. The camera sees the top of the resistor, and so do we. The thesis does not name its package. It is taken as TO-263, whose pads and tracks fit the drawing.
- **Brooks and Adam**: [case study](https://www.adam-research.de/pdfs/TRM_CaseStudy2.pdf), thermocouples. Air, copper (53 and 74 µm) and laminate (0.512 and 0.679 W/mK) were measured. The board's outline is not stated.
- **onsemi**: [AND8222](https://www.onsemi.com/pub/Collateral/AND8222-D.PDF), eight thermocouples across a board with a diode on one square inch of copper. The thickness of the board is not stated and taken as 1.6 mm.
- **TI SLVAE85A**: [three regulators on five layouts each](https://www.ti.com/lit/pdf/slvae85), heated until they shut down. The copper is drawn in full. The laminate and its thicknesses are not stated.
- **Semikron**: [Lese and Scheuermann](https://pselectro.ru/file-storage/1604047374-2010-01-90.pdf), 2004, thermocouples on tracks of 5 and 10 mm. The top copper was measured. The cables at both ends are heavy and are not described. **We assume 25 mm²**, the smallest that IEC 60204-1, table 6 ([a free copy of the text](https://dnaop.com/html/61446_10.html)), allows for the 80 A that was the largest current they used: 84 to 88 A in air of 40 °C, where 16 mm² may carry 66 to 70 A. They are entered as a guess.
- **Nokia**: Lohan and others, THERMINIC 1999. An SO-8 on boards of one, four and eight layers, measured by a diode on the chip. The cases in wind are from Eveloy's thesis, table 5.5, and were run once, with nothing changed for them. Its laminate, 0.81 and 0.29 W/mK, is what the authors took from others, not measured.
- **ROHM**: [application note 64AN140E](https://fscdn.rohm.com/en/products/databook/applinote/ic/power/linear_regulator/to252_thermal_resistance_information_an-e.pdf). It says neither the power nor whether the curves were measured or simulated. Its 2 K/W from the chip to the top on four layers (page 2) stands for the way to the tab.
- **TI LM1117**: [data sheet](https://www.ti.com/lit/ds/symlink/lm1117.pdf), table 9-2, the same board and copper as SNVA036 with SOT-223 on 1 oz and TO-252 on 2 oz, at the power that brings the chip to 125 °C.
- **TI SNVA036**: [note](https://www.ti.com/lit/pdf/snva036), measured by a diode, on laminate of 0.29 W/mK, 0.062 inch thick. That figure is taken for the way through, as every laminate that was measured carries 0.49 or more along the board. The board was in a box of one cubic foot. The power is not stated, so each case is worked out twice: at 1 W, and at the power that brings the chip to 150 °C, as in its figure 4. The second is not another measurement and is not counted. Fine tracks lead to a connector and carry no heat to speak of, says page 9, so they are left out.
- **Simulations by others**, for what nobody has measured in the open: Adam, 2004, table 2, with the air solved as well; and a block of 144 vias by [Shen and others, 2019](https://vbn.aau.dk/ws/files/335464153/Thermal_Modeling_and_Design_Optimization_of_PCB_Vias_and_Pads.pdf), who checked theirs by test.

The film of still air, the laminate and the way of heat through a part's body were each settled before they were run on measured boards. onsemi, TI SLVAE85A and Semikron were drawn after that, and none of these was changed for them. Cables came later, because Semikron was 31 to 51 % too hot without them. Their figures are all from the sources above, and the first run is the one in the table. The inputs of Utah State, Chalmers, Brooks and Adam and TI SNVA036 were corrected from their sources, after earlier versions of this table had been seen.

### What was wrong

- **The air cooled too well.** The formulas for level plates were used for a warm part of a board. With the film solved together with the board, Nokia's one-layer board went from −15 to −11 %. Nokia's own camera had pointed the same way: its profile fits a weaker film than the textbook's.
- **Brooks and Adam were run with the wrong board.** Copper, laminate and air had been guessed, and the narrow track came out 46 to 70 % too hot. With what they measured it is 18 to 24 %.
- **Laminate.** The default was the figure of one laminate. It is now the middle of four that were measured:

| Laminate | Through, W/mK | Along, W/mK |
|---|---|---|
| Azar and Graebner, SEMI-THERM 1996 | 0.29 | 0.81 |
| Sarvar and others, 1990 | 0.343 | 1.059 |
| Brooks and Adam, case study | 0.512 | 0.679 |
| IPC-2152, table A-3 | 0.30 | 0.49 |
| Default | 0.35 | 0.75 |

**What it made worse.** TI's SOT-223 comes out hotter, as weaker air makes every part hotter. So do the resistors of Utah State. The DC9 net of Chalmers at 2 A went from −37 to −41 %.

### What stands in the way

- **A part alone on a small upright board comes out up to 17 % too cool in wind, and 8 to 9 % in still air.** It is not the air. For the temperatures we give this board, air solved in three dimensions around the part takes 6 % more heat at 1 m/s and 19 % more at 2 m/s than ours, so ours is not too strong. The heat divides between part and board as in the author's own model. What is left grows with the watts that go into the board, which points at its copper. That is the figure the source contradicts itself on.
- **The part with 208 leads comes out 19 % too cool, and so does a full solution.** `tests/air_over_part.py` solves the air in three dimensions together with the board and the chip, and shares no code with the crate, though it has the same resistances for the part. On the same drawing it gives 20.0 K, ours is 21.5 K and 26.4 K was measured. In the test the temperature fell away from the part more slowly than either of them says. Neither half the wind nor thinner tracks account for that, and we do not know what does. The author's own Flotherm model comes within 4 % of the test, so something in it is not in the drawing we work from, or is not in ours.
- **A tall part and the board around it: two errors that cancel.** With the part of 208 leads at 2 m/s and the same temperatures given to both, air solved in three dimensions takes 0.47 W from the part's top and sides and 0.25 W from the face of the board around it. Ours takes 0.39 W and 0.32 W. The sums are 1 % apart, but we have the part itself a sixth too weak, and leave out that it shelters the board just ahead of it and beside it. On a board where one counts more than the other, it will show.
- **Copper is most likely thicker than its name.** The tracks of Utah State are 13 to 50 % too hot with the 70 µm that "2 oz" means. With 95 µm, which is 2 oz with the plating of the holes on top, all 18 lie between −16 and +14 %, and 13 of them within 10 %. The thesis does not say which it was, so the table keeps 70.
- **Cables carry heat off, and nobody writes down which.** The two tracks of Semikron are 87 mm long between bolts with heavy cables. Without cables they came out 31 to 51 % too hot. With the 25 mm² we assume it is 5 to 28 %. The size matters less than that there is a cable:

| Case | Measured | No cable | 16 mm² | 25 mm² | 35 mm² |
|---|---|---|---|---|---|
| 5 mm, 10 A | 8.50 K | 12.85 K | 11.0 K | 10.85 K | 10.8 K |
| 5 mm, 20 A | 37.5 K | 52.1 K | 45.0 K | 44.4 K | 44.0 K |
| 5 mm, 30 A | 92.5 K | 128.1 K | 110.9 K | 109.4 K | 108.6 K |
| 10 mm, 20 A | 14.0 K | 20.7 K | 16.8 K | 16.2 K | 15.9 K |
| 10 mm, 30 A | 34.5 K | 46.5 K | 38.0 K | 36.8 K | 36.1 K |
| 10 mm, 40 A | 64.0 K | 85.0 K | 69.8 K | 67.6 K | 66.5 K |
| 10 mm, 50 A | 106.5 K | 139.3 K | 115.0 K | 111.6 K | 109.8 K |

All seven stay too hot, the narrow track more so. What is left is not explained. **A cable of a known size was never held against a measurement**, and the panel says so.

- **TI's two notes, and TI and onsemi, do not agree with each other.** The SOT-223 of SNVA036 has 27 K/W from one square inch of 2 oz copper to the air. onsemi measured 32 to 43 K/W on the same area of 1 oz, and there we are within 8 % on the pad. We cannot explain the difference.
- **TO-252 with planes comes out 24 to 47 % too cool, all by much the same 10 to 14 K/W.** The small WSON on the same boards does not, so it is not the board or the air. That leaves the 2.8 K/W from the chip to the pad, which TI's data sheet has from a simulation.
- **The WSON is 23 to 28 % too hot where only two vias and thin tracks take its heat**, and within 3 % with copper around it.
- **Far from a part the board comes out too cool**: by 2 to 3 K/W at 24 and 34 mm from the diode of onsemi, where 4 to 9 K/W are left. One film for each face cools the far parts too well.
- **Wide tracks come out cool against the charts of IPC-2152**, by 9 to 20 % at 100 and 200 mil. Our solution of the air and Adam's flow simulations side with us. The points measured for the standard itself, at 48 mil in air, are within 6 %.
- **Small rises on the Chalmers board** are 2 to 3 K too cool. The air was not measured, and 2 to 3 K is what it may be off.
- **Nokia's data sheet figure was not for a part on a board.** The 51.4 K/W were measured on a cold plate with paste under the body, where 69 to 70 % of the heat leaves by the underside, by the solve of its own. Soldered over air, that solve gives the package 89 K/W. **A data sheet's junction-to-board figure can be far too kind for a part with leads and no pad.**
- **ROHM's four layers stay 20 % too cool.** The note does not say whether it was measured, nor at what power.

We found no public voltage-drop example with a full board file.


## Speed

On an M4 Pro with 14 cores, using all of them, best of two or three runs. **Other work was using 3 to 7 of the cores**, so a quiet machine should do better, and a run at a busier moment took up to three times as long. Run it with `cargo run --release -p ecad-sim --example boards power` (or `heat`, `both`).

Voltage drop alone:

| Board and net | Parts, vias | First answer | Final answer | Estimate, first and final | After a changed load |
|---|---|---|---|---|---|
| StickHub, +5V | 94, 87 | 0.03 s | 0.16 s | 20, 0.6 % | 0.03 s |
| RoyalBlue54L, VDD | 71, 183 | 0.10 s | 0.71 s | 32, 0.7 % | 0.15 s |
| CM5 Minima, +5V | 112, 444 | 0.16 s | 1.2 s | 28, 0.7 % | 0.26 s |
| Video, +5V | 189, 808 | 0.15 s | 2.3 s | 26, 0.5 % | 0.48 s |
| Jetson baseboard, +3V3 | 1125, 3235 | 0.55 s | 3.6 s | 10, 0.7 % | 0.53 s |
| VME WREN, P1V8 | 1508, 4374 | 0.42 s | 3.8 s | 21, 0.9 % | 0.38 s |

Voltage drop and heat together:

| Board and net | First answer | Final answer | Final estimate, loss and heat | After a changed load |
|---|---|---|---|---|
| StickHub, +5V | 0.23 s | 1.2 s | 0.6, 1.0 % | 0.35 s |
| RoyalBlue54L, VDD | 1.0 s | 4.7 s | 0.7, 2.6 % | 0.88 s |
| CM5 Minima, +5V | 1.5 s | 10 s | 0.7, 1.9 % | 2.8 s |
| Video, +5V | 3.7 s | 24 s | 0.5, 1.0 % | 6.6 s |
| Jetson baseboard, +3V3 | 14 s | 48 s | 0.7, 1.9 % | 5.8 s |
| VME WREN, P1V8 | 13 s | 30 s | 0.9, 6.3 % | 12 s |

Accuracy against time, StickHub, both together: 0.23 s for 20 % on the loss and 6 % on the heat, 0.44 s for 9 and 3 %, 0.70 s for 3 and 1.4 %, 1.2 s for 0.6 and 1.0 %.

A stop took at most 36 ms on the three smaller boards, 0.25 s on Video and 2.1 s on the Jetson board, measured at twelve moments each.

## In the app

- The Simulate view asks again by itself when a figure changes. Old figures are dimmed until the new ones arrive.
- What feeds and draws from each net is guessed from pin types, net names and reference letters, and every guess can be changed. Nothing is solved until you give at least one part a current or a power.
- A coil, jumper or bead has no ground pin, so its return goes to the regulator behind it.
- The setup is saved beside the project as `<project>.simulation.json`. KiCad's own files are never written.
- Supplies, loads and powers belong to the board: each change of them is a step you can undo, there or in the Board view, and they are saved when you save the board. The rest of the setup, such as the air, is saved by itself.
- Under each of them stands its source: you, with a note if you like, a document with its page and how the figure follows from it, or an assumption with its reason. Click it to change it. A figure you type is yours, whatever the last one was from. The assistant can set them too, and doesn't change yours without asking.
- The Drop view takes copper at the temperature of the air. A proposal of the assistant takes it as warm as the parts make it, so its drop is a little larger where parts have a power.
- A net may lose 3 % of its voltage, there and back, which is fixed for now. The board may reach 85 °C until you set your own limit under Surroundings. No standard sets that figure. It is our own default, so check it against your laminate and parts. When the limit lies inside the likely range, the verdict is "Unsure".
- Under Measured you type what you measured: the top of a part, its chip, the board under it, or any place you click. Turn off "Measured with these settings" and the readings still count while you try another power, other air or another layout.
- Beside each temperature stands its likely range. The panel says so when the board is smaller, larger, hotter or has more layers than any that was measured, and when the air is faster or comes from a side that is not known.
- Under Chips, each part that gives off heat takes what its data sheet says: the resistance to the board and to the top, the metal under the chip, and its height. It then shows the chip and the top as well.
- Under Heatsinks, any part with a power can be given one. It shows how warm the sink gets and the watts it takes off.
- A connector gets its cable under Heat: its size in mm² or AWG, the pins that have a wire, insulated or bare, and whether the size is a guess. Pads that only hold a part to the board, which KiCad calls MP, have none unless you name them.
- Vias whose hole in the file cannot be real (under 0.05 mm, or wider than the via) stop the solve until you say what size to take for them.

## What you must know

- The stackup and the plating are taken as given. Real copper is often 10 % off, and resistance with it.
- **Take temperatures as a guide.** The range beside each says how far it may be off, and it does not hold for every case above.
- Copper is 1.7241 × 10⁻⁸ Ωm at 20 °C and gains 0.393 % per kelvin. Plating is 20 µm, the average for IPC-6012 class 2.
- FR-4 conducts 0.35 W/mK through the board and 0.75 along it, the middle of [four that were measured](#what-was-wrong). They reach from 0.29 to 0.51 through and 0.49 to 1.06 along, and temperature follows.
- **The thickness of outer copper matters most.** "2 oz" can mean 70 µm finished, or 70 µm with the plating of the holes on top, so [say which](#outer-copper). A third more copper makes a third less heat.
- The board is in open air with both faces free. On a table it gets warmer. Each face has one film, for all its warm parts together, so two hot places far apart share it. The air over them does not.
- Surface pads are soldered over their whole area. A part's heat enters evenly over its pads. It also leaves through its body, whose height and stand-off come from the name of its package, or else are taken as 1 mm and 0.1 mm. A part with holes for its leads and a name we do not know has no body until you give its height.
- The estimated error covers the mesh alone. The likely range covers the board and the air as well. Laminate slices can add about 2 % to the rise of a part on small pads.

## What is missing

- Steady current only: no switching, ripple, start-up or short overloads.
- Etching, which makes tracks narrower at the top, copper roughness and solder mask are left out.
- Enclosures and parts that block the air are left out. Heatsinks are plate fins of aluminium or a data sheet value: no pins, no fans on them, no sink across several parts. Cables are left out, unless you give a connector its own, and then short cables, bundles and the metal of the connector are. Tall parts stir the air behind them but do not shade their neighbours.
- Filled and capped vias are treated as plain ones.
- Heat meshes stop at about 3 million squares and laminate squares at 0.1 mm, so the estimate for a large board can stay at 2 to 6 %.

## Impedance of tracks

`crates/sim/src/impedance` works out impedance, delay, coupling and loss of tracks from their cross-section, finds the width or gap for a wanted impedance, and follows a net along a real board.

### How it works

**Method.** Boundary elements: the unknowns are the charge on the faces of the copper and the charge that shows on the faces between insulation (Wei, Harrington, Mautz and Sarkar, IEEE Trans. MTT 32, 1984). Every face is cut into short straight panels, finest at the corners of copper, and the pull of each panel on each other one is an exact formula. One small full matrix gives every figure at once.

**Why this one.** Only faces need cutting, so there is no grid of the space around the track and no made-up wall where that grid would have to end. Faces can lie at any angle, so etched sides, mask that follows the copper and planes that stop short cost nothing extra. Finite differences or finite elements need a far larger grid for the same error, because the field is steepest at the sharp edges of thin copper.

**Loss.** At high frequency the current in the skin of the copper lies as the charge does without insulation, which gives the copper's resistance. Roughness follows Huray's spheres, sized from the Rz of each face by the cannonball stack (Simonovich, 2015), in its causal form, so it raises inductance too (Dmitriev-Zdorov, Simonovich and Kochikov, 2018). The sides of a track take the roughness of its top. At low frequency the resistance goes over to that of the whole cross-section. Loss in the insulation is the exact slope of the same matrix.

**What comes with each answer.** How far the impedance moved between a coarse and the used grid, the range of frequencies in which it holds within about 1 %, and in words what was assumed.

### In the app

- Two nets are a pair when their names say so, by KiCad's rule: `+`/`-` or `P`/`N` near the end.
- A line passes when it has a return path all along, the impedance that half of its length is above and half below is within the tolerance, and so is all that an edge of its signal meets. Without a target it gets figures and no verdict.
- What an edge meets: an edge cannot tell apart what it passes within half its rise time (IPC-TM-650 2.5.5.7a, 4.1.2), so over each such stretch the line counts as one with the inductance and capacitance of all that is in it. 5 ps of 170 Ω, which is about 0.8 mm, in a line of 90 Ω is 103 Ω to an edge of 50 ps and 92 Ω to one of 300 ps. Against the exact solution for waves that bounce at every change, on 6 lines with 3 edges each, this is within 1 %.
- Every signal has a rise time of its own: the one typed for it, or that of the protocol set on its net or net class. Where neither is there, the protocol is guessed from names and pins and marked with a question mark. [RETURN_PATHS.md](RETURN_PATHS.md) lists the figure for each kind of link and where it was read. Beyond its ends the line is taken to be matched, and the inside of vias and pads is left out.
- The whole board is reviewed as soon as signals are shown, the fastest signals first: what each loses where it changes layer. Places that may lose 1 % or more are listed and ringed on the board, and those that nothing can be said of are counted with the reason. There is no pass or fail, as no standard sets a limit.
- The target, tolerance and typed rise time of each line and the frequency for loss are kept in `<project>.simulation.json` with the rest of the setup.
- Crosstalk is worked out at the place whose cross-section is shown, with the nearest neighbour on the same layer. Below it are listed the nets the crosstalk check finds over its limit for the whole line, on any layer with no plane between; a click chooses the finding and lights both nets on the board.
- Rz of each face of each copper layer is typed on the layer stack page and kept in the `.kestrel` file. Where it isn't, that copper is taken as smooth, the answer says so, and loss reads low.
- Delay and loss cover the tracks, not the vias and pads between them.

- **Speed.** Cuts are solved on 0.4 of the usual grid, which moves the noise by under 0.1 % of the step against NGSolve, but for a cut of two tracks that gives the figure, which gets the usual grids. Solved cuts and their noise are kept from one check to the next, so a check after an edit solves only what the edit changed.

### Exact cases

`cargo test --release -p ecad-sim --lib impedance:: -- --nocapture --test-threads=1`

| Case | Error | Truth |
|---|---|---|
| Coaxial line: impedance, dielectric constant | 0.000, 0.000 % | ln(b/a) / 2π |
| Coaxial line at 1 GHz: loss in copper, in insulation | −0.01, −0.001 % | skin resistance, loss tangent |
| Djordjevic-Sarkar laminates: constant, loss tangent, 3 laminates from 1 kHz to 1 THz | under 1e-10 % | scikit-rf 1.9.0 (`tests/laminate.py`) |
| The same: constant from its loss | under 0.001 % | Kramers and Kronig, by numbers |
| Coaxial line with two layers of insulation: constant, loss | +0.07, +0.5 % | two capacitors in a row. Our flat panels cut the corners of the round border |
| Square in a square, 2:1 | +0.079, +0.013, +0.003 % | 10.2341 ε₀, on half, usual and double grid |
| Stripline without thickness, w/b 0.1 to 3 | +0.02 to +0.05 % | elliptic integrals (Cohn, 1954) |
| Pairs of the same, odd and even | +0.025 to +0.086 % | Cohn, 1955 |
| Narrow stripline off centre | +0.03 to +0.04 % | narrow wire between planes |
| Coplanar line in air | +0.02 to +0.06 % | elliptic integrals |
| Coplanar line on a very thick slab | up to 0.13 % | half of the field in the slab |
| Parallel plates, two insulations | +0.18 % | ε / d, from the difference of two wide tracks |
| Two tracks, one over the other | −0.024 % | one track over its mirror |

Without thickness means copper of 0.2 µm here. Copper under 0.1 µm is refused, because the split of charge between its two faces gets lost in rounding.

### Published formulas

| Formula | Our difference | What it claims for itself |
|---|---|---|
| Microstrip, Hammerstad and Jensen, 1980 (constant 2.2 to 10, w/h 0.1 to 5) | impedance up to 0.12 %, constant up to 0.33 % | 0.01 % in air, constant 0.2 % |
| Pair of microstrips, Kirschning and Jansen, 1984 | impedance up to 0.75 %, constant up to 0.85 % | 0.6 and 0.7 % |
| Stripline of thick copper, Wheeler, 1978 | +0.02 to +0.39 % | 0.5 % |
| Coplanar line on a thin slab, Veyres and Fouad Hanna, 1980 | impedance −0.6 %, constant +1.1 % | an approximation |
| Microstrip, IPC-2141 | +1.6 to +4.6 % | a rule of thumb. Do not use it to order boards |

### Other solvers, and one measurement

| Source | Our difference |
|---|---|
| Nine differential pairs by Polar's field solver ([Staniforth and Gaudion, IPC Expo 2002](https://www.electronics.org/system/files/technical_resource/E24%2600018.pdf), tables 1 to 3) | +0.022 to +0.090 % |
| Three lines on two layers of insulation (Delbare and De Zutter, 1989, as quoted by [Musa and Sadiku, 2008](https://tiij.org/issues/issues/spring2008/70_Musa/Musa-Transmission%20Lines.pdf), table 4) | inductance within 0.07 %, capacitance within 0.4 % |
| Microstrip 3.2 mm wide by Si9000 ([Simonovich](https://signalintegrityjournal.com/articles/1726-use-a-2d-field-solver-to-accurately-predict-characteristic-impedance)): 45.18 Ω, constant 3.349 | +0.18 %, −0.2 % |
| **The same line, measured**: 45.5 ± 0.5 Ω | −0.5 % |
| **CMP-28 stripline, measured** (Simonovich 2015, fig. 10; inputs from Simonovich 2019, table 1; Rz 3.05 and 4.45 µm), 5 to 40 GHz | loss −3.0 to +2.5 %, delay −1.0 to −1.1 % |

Huray's factor matches `crates/sim/tests/roughness.py`, written apart from the crate, to 1e-9 %, and its reactance to 1e-5 %. The rise in inductance follows from the loss by Kramers and Kronig within 0.01 %. Sphere radii from Rz match Polar's worked example (AP8195).

In Polar's tables the height over the core includes the track. The text does not say so, but the other reading is 8 % off.

`crates/sim/tests/skin_effect.py` cuts the copper into small bars that pull on each other, so it assumes nothing about the skin. It shares no code and no method with the crate. On four lines:

| Frequency | Resistance | Inductance |
|---|---|---|
| 1 to 30 MHz | −6.7 to +3.8 % | −2.3 to +3.4 % (from 10 MHz) |
| 100 MHz | up to 2.3 % | up to 1.1 % |
| from 300 MHz | up to 1.3 % | up to 0.22 % |

The highest trusted frequency is where delay is said to have drifted by 1 %. By the formula of Kirschning and Jansen (1982) it has then drifted by 0.9 to 1.7 %, on eight microstrips.

### Halving the grid

Eleven usual lines on a board of four layers. Halving the panels moves impedance by at most 0.114 %, the dielectric constant by 0.17 %, copper loss by 0.5 % and insulation loss by 0.31 %. The grid error given with each answer was 0.17 to 0.51 %, never below the true one. Copper of 5 to 70 µm at heights of 60 to 1500 µm, against a grid three times as fine: at most 0.13, 0.18, 0.6 and 0.75 %. Copper of 1 µm and 3 to 15 mm wide is worse: up to 0.3 % on impedance and about 1 % on loss.

### On a real board

A `Follower` cuts the board across each track every 0.25 mm and solves what the cut meets: copper areas and tracks above, below and beside, and the nearest track on each side. Each piece says how its current gets back: under a whole plane, a partial one, beside the track, not at all, or open only for the net's own hole.

Three pairs of CM5 Minima, mean over the length where the pair runs together over a plane:

| Pair | Here | Length |
|---|---|---|
| USB2P | 94.0 Ω | 10.3 mm |
| ETH TRD0 | 102.4 Ω | 39.3 mm |
| PCIe TX | 92.9 Ω | 48.3 mm |

Nobody has measured these for us, so they show only that the figures are sensible.

**Which nets.** A net whose filled areas hold more copper than its tracks, such as GND, is turned down at once: its tracks only join areas and pads, and are no lines. An area that was never filled counts by its outline. `is_line` tells this beforehand. It leaves 93 of 96 nets with tracks on CM5 Minima and 834 of 865 on the Jetson baseboard. A power net drawn with tracks alone is still followed, though its figure means little.

**What is left out.** Most cuts differ by a hair, so each is brought to its simplest form and solved once:

- Copper hidden behind nearer copper does nothing, so what lies there is taken as filled.
- The field over a plane fades with the square of the distance. Openings and pieces of copper that are too small for what is left of it are left out, and places are rounded to steps that grow alike.
- On the track's own layer nothing counts beyond four times the way to the plane, or behind other copper.
- Mirror images are the same section.
- The grid is coarser, at 0.6 of the usual fineness. That alone moves the figures by up to 0.26 %.

**What that gives away.** Twelve nets of the two boards, 754 mm of figures, against a look with everything much closer (`tests/care.rs`): half within 0.15 %, 99 % within 0.27 %, and 0.07 mm of the length off by more than 0.5 %. The worst is 2.0 %, over 0.05 mm at one of the net's own holes. The first version of this code, which did not weigh by the field, was up to 6 % off beside holes, and 31 % at one.

### Speed

On an M4 Pro with 14 cores. **The machine was never quiet**: its load was 19 to 46, and these runs were held to two threads at low priority. So the counts and the processor time say more than the clock.

| Work | Time by the clock |
|---|---|
| One line, the eleven usual ones | 0.6 to 10 ms |
| Width for an impedance | 5 to 93 ms |
| Chart of 50 widths of a pair | 108 ms |
| One pair of CM5 Minima, the three above | 0.08 to 0.19 s |
| One of seven signal nets of the Jetson baseboard | 0.35 to 2 s |
| The same net again, with nothing new to solve | 0.03 to 0.18 s |

Nearly all of the time goes on solving full matrices, which grows with the cube of their size. Before and after, for the twelve nets above:

| | Before | After |
|---|---|---|
| Cuts | 2654 | 2654 |
| Different sections, net by net | 1012 | 1002 |
| Unknowns in one, Jetson | 940 to 1060 | about 500 |
| Processor time, eight Jetson nets | 122 s | 12.4 s |

The gain comes from smaller sections, from working on the matrix in blocks of eight columns, and from sharing one matrix between the board's insulation and air. **The number of different sections hardly fell**: those left are cuts through the holes in the planes, and each really is different.

Every signal net of a board, one after the other with one `Follower`:

| Board | Nets | Different sections | Time by the clock, two threads |
|---|---|---|---|
| CM5 Minima | 93 | 3 515 | 11 s |
| Jetson baseboard | 834 | 41 155 | 6 min 54 s |

Both together took 719 s of processor time. The net with the most new sections took 5.1 s by the clock. **Shared evenly by 14 cores**, that would be under a minute for both boards, and a quarter of a second for the largest of the eight nets above. That is a sum and not a measurement.

A `Follower` can be stopped between two sections, keeps what it has solved, and says which step it is at. It has to be made anew when the stackup changes.

### Over made boards

`spread` gives the range of impedance, delay and loss of a cut over boards made to published tolerances. In *Signals* it is *As made*, at the cut A: the range, the worst case, the input that moves it most, the spread of delay and loss, and Pass or Fail against the target band, as a bar over that band.

**Inputs and their tolerances.** Each is taken either way by a share of what the stackup or the track says.

| Input | Usual tolerance | Source |
|---|---|---|
| Dielectric height, every sheet together | ±10 % | [Eurocircuits](https://www.eurocircuits.com/finished-pcb-thickness-tolerances/): "the typical thickness tolerance for FR4 is ±10 %", prepreg "similar to base material" |
| Dielectric constant, every sheet together | ±1 % | Isola's [370HR Dk/Df tables](https://www.isola-group.com/wp-content/uploads/data-sheets/370HR__Dk_Df_Tables.pdf) (revision E, 2020): at 1 GHz the constant falls by 0.018 to 0.021 for each per cent more resin in 1080, 2116 and 7628 (2116 cores: 4.26 at 47 %, 4.17 at 51 %, 4.11 at 54 %), which is about 0.5 % of it. Aismalibar's FR-4 prepreg sheet [DS_47](https://www.aismalibar.com/wp-content/uploads/2024/07/DS_47_FR4-iGAV-FR95-HTG-Tg-%E2%89%A5155oC.pdf) holds resin content to ±2 % (IPC-TM-650 2.3.16.1C), for 7628 and 2116. Together ±0.04, or ±1 %. Rogers states ±0.05 on 3.48 (±1.4 %) for RO4350B. Two makers' figures put together, and only the spread of resin; the constant a maker states for a sheet can be off by more than that |
| Track width after etching | ±20 % | [JLCPCB capabilities](https://jlcpcb.com/capabilities/pcb-capabilities): "±20 %". [AdvancedPCB's capabilities](https://www.advancedpcb.com/getmedia/6c0a8498-98c6-46f5-98c3-897a1d259dd0/AdvancedPCB_Aurora-Facility-Capabilities-2026-Final.pdf) quote IPC-6012: "max conductor width reduction of 20 %" |
| Copper thickness, plating included | ±10 % | IPC-4562, as [Eurocircuits](https://www.eurocircuits.com/tolerances-on-copper-thickness/) quotes it: foil "up to a maximum of 10 % reduction". The spread of plating on outer layers is not published; IPC-A-600J sets a least thickness only |
| Solder mask thickness | ±50 % | JLCPCB gives 0.5 or 0.6 mil over tracks and 0.8 or 1.2 mil over bare board on two of its pages. Kestrel takes one mask thickness everywhere, and half of it either way holds both |

Every sheet of insulation moves together, and so does every copper layer. Where two sheets push the same way, as on both sides of a stripline, that is the wider of the two choices. Width is changed at both edges alike, so the pitch of a pair stays (as Polar's solvers do it), and copper beside the track on the same layer grows by the same etch. The target band is the line's own target and tolerance; makers' usual impedance tolerance is ±10 % ([JLCPCB](https://jlcpcb.com/capabilities/pcb-capabilities); AdvancedPCB: "10 % or 5 Ω, whichever is greater"; [Polar AP521](https://www.polarinstruments.com/support/stackup/AP521.html): "more often specified with a tolerance of ±10 %").

**Method.** Each input is solved at both ends of its tolerance with the others as drawn: half the difference is how far it moves the figure, the rest its bend. A stated tolerance is taken as three standard deviations of a normal spread. The variance is the sum over the inputs (JCGM 100:2008, the GUM, 5.1.2), with the second-order term of its note, and the mean moves by the bends. The range is three standard deviations either side, moved for the skew of the bends by the expansion of Cornish and Fisher (1937): 99.7 % of a normal spread, which leaves room for what this misses and still holds 99 %. The worst case is solved in full, with every input at the end that pushes the figure that way. The solver's error, how far the figure moves between the usual grid and one half as fine, is added to both ends. 18 solves in all, side by side.

**Checks** (`cargo test --release -p ecad-sim --lib impedance::tests::spread -- --include-ignored --nocapture`):

- In one insulation, impedance goes with 1/√εr and delay with √εr. The effect of the dielectric constant agrees with that to the four figures printed.
- Against 1,000 boards each, with every input drawn at random from the same normal spreads and solved in full, on the usual four-layer board:

| Line | Figure | Quick range | 1,000 boards, 0.5 to 99.5 % | Boards inside | As wide |
|---|---|---|---|---|---|
| Microstrip, 180 µm | Impedance | 43.1 to 55.0 Ω | 44.1 to 53.9 Ω | 99.8 % | 1.22 times |
| | Delay | 5.815 to 5.981 ns/m | 5.820 to 5.966 ns/m | 99.8 % | 1.14 times |
| | Loss at 1 GHz | 6.56 to 7.30 dB/m | 6.57 to 7.22 dB/m | 99.5 % | 1.13 times |
| Pair on the top, 130/150 µm | Impedance | 87.3 to 111.9 Ω | 89.3 to 109.0 Ω | 99.7 % | 1.25 times |
| | Delay | | | 99.7 % | 1.25 times |
| | Loss | | | 99.5 % | 1.11 times |
| Inner pair, 100/150 µm | Impedance | 85.7 to 106.0 Ω | 87.3 to 103.6 Ω | 99.8 % | 1.24 times |
| | Delay | | | 99.7 % | 1.13 times |
| | Loss | | | 99.3 % | 1.10 times |

The target of [SIGNALS.md](SIGNALS.md#step-9-the-range-over-the-made-board-medium), at least 99 % inside and under 1.5 times as wide, holds on all nine. Track width moves impedance most on all three lines and dielectric height moves loss most. Delay moves most with the mask on the outer lines and with the dielectric constant on the inner pair. With 2.576 standard deviations, as for 99 % of a normal spread, the microstrip held only 98.9 % (with ±5 % on the constant, an earlier trial), as the spread of impedance leans towards high values.

On a pair of CM5 Minima (`PCIE_PI.TX`, 140/154 µm on F.Cu over In1.Cu), 92.5 Ω as drawn comes to 80.8 to 105.4 Ω, 76.2 to 111.7 Ω at worst, and track width moves it by ±11.4 Ω. That fails a target of 85 Ω ± 10 % on some boards, as a maker without impedance control would make it. A maker who controls impedance tunes the width by test coupons, which these tolerances do not know.

**What it leaves out.** The random boards use the same spreads as the quick range, so the check proves the sums, not the tolerances. No board was measured. Sheets that vary each on their own, glass weave, and mask that thins at track edges are not in it. Tolerances can't be set yet.

### What you must know

- A finished board differs from its stackup by several per cent, which moves impedance far more than any error above. *As made* gives the range that follows from that ([below](#over-made-boards)); every other figure is for the stackup as given.
- Widths are at the foot of the track. Each side gets narrower towards the top by 20 % of the copper's thickness, unless `Stackup::taper` says otherwise.
- **Copper is taken as smooth where no Rz is typed**, as KiCad files have no word for roughness. Loss then reads low: on the CMP-28 stripline smooth copper loses 16 to 30 % less than was measured.
- Dielectric constants are the same at every frequency unless a sheet of the stackup follows the Djordjevic-Sarkar model, as KiCad 11 lets it say. KiCad takes a constant where the board says nothing, and so does Kestrel. In truth they fall by about 3 % for each tenfold in frequency at a loss tangent of 0.02.
- With the model, the figures of a mode are at 1 GHz, the frequency KiCad gives a laminate that names none, and `Mode::at` gives impedance, delay and dielectric loss at any frequency. The field is solved once, and the change from 1 GHz comes from the exact slope of the capacitance against each laminate. Against solving again at each frequency, from 10 MHz to 50 GHz: impedance and delay within 0.001 %, dielectric loss within 0.11 %.
- Below some hundred MHz to a few GHz the field inside the copper raises impedance by more than 1 %. `Mode::at` gives the figure at one frequency. A bare 150 µm line of 53.4 Ω is 55.3 Ω at 100 MHz and 54.0 Ω at 1 GHz.
- A net followed along a board also gives each stretch its resistance in series at 10 MHz, 100 MHz, 1 GHz and 10 GHz, for the edge along the track, which takes it at the knee of its edge ([SIGNALS.md](SIGNALS.md#ibis-models)).
- Mask is the same thickness over copper and bare board. If the board gives no constant for it, 3.3 is used, and the answer says so.

### What is missing

- Losses were checked against formulas and our own filament model, not against measurements.
- Laminates are either constant or Djordjevic-Sarkar. A table of figures by frequency, for laminates with little loss, is not taken. Vias and planes (`signals`) still use one dielectric constant for every frequency.
- Resin without glass between inner tracks is not told apart. It raises a pair by 1 to 1.5 Ω in the paper by Polar cited above. The weave of the glass is not seen.
- Crosstalk at the section is given as coefficients for weakly coupled, matched lines. The check works strongly coupled lines out exactly (below), but shows no waveforms.
- On a board, bends, vias, pads and connectors are not lines, and figures close to them are only a hint. Tracks on other layers and tracks that cross are not looked at.
- Every filled area of another net counts as return copper, even if nothing joins it to ground there.
- An opening shorter than 0.25 mm along the track can be missed.

## Return paths and crosstalk as checks

`crates/check/src/drc/signals` adds three checks to the design rule check. They are off until switched on in Board setup, Signal checks, and look only at the net classes chosen there. The settings are kept in `<name>.kestrel`. Nets that are mostly copper area, such as GND, are left out. Findings go in the Checks table with the others and follow every edit.

### How they work

- **Which layers are planes.** A copper layer whose KiCad type is power, or whose filled areas cover at least half the box round the board's edge. A signal layer's reference is the nearest plane above or below it in the stack, or both when they are as near.
- **A track over a gap in its plane.** The return current of a fast signal runs in the plane right under the track (Bogatin, *Signal and Power Integrity — Simplified*, 3rd ed., 2018, on the return path; Johnson and Graham, *High-Speed Digital Design*, 1993, on ground planes). Neither gives a length that is safe, so any gap is found. Each track is followed in steps of 25 µm, and the ends of a bare stretch are found to within 1 µm. The finding gives the plane, whether the track crosses a split between two nets, runs over a gap or runs beyond the plane's edge, and how long it runs bare. The clear ring round the net's own via or plated hole at a track's end does not count.
- **A change of plane with no return near.** Where a via takes a signal from one reference to another, the return current needs a way between the two planes beside it, or it spreads between them as noise (Bogatin, on return paths that switch reference planes). Planes of one net need a via of that net, or a plated hole, that joins both. Planes of two nets need a capacitor between them, a part named C and a number (IEEE 315, IEC 81346-2). The usual distance is 200 mil, 5.08 mm, which TI asks for between stitching and signal vias ("Place these stitching vias symmetrically within 200 mils…", *High-Speed Interface Layout Guidelines*, SPRAAR7J, §2.4). The finding gives the distance to the nearest return, or "> 20.3 mm" when there is none within four times the distance.
- **Crosstalk.** For each pair of nets, each stretch where their tracks run along each other is found: side by side on one layer, where a track between still screens what is beyond, and on any other layer that no plane parts from the checked one, right over it or offset. Each stretch is first solved with nothing but the two tracks and the planes. Pairs of nets under a quarter of the limit by that figure stop there. For the others the strongest stretch is cut across with everything in the cut up to the planes: other lines, copper of another net as return (a grounded pour beside or between shields), and copper of no net as a floating conductor, which the solver holds at no charge by the Schur complement of its capacitance. The other stretches of the pair take on how much the full cut changed the figure. Weakly coupled stretches with two lines in their cut are added up following Bogatin (*Signal and Power Integrity — Simplified*, 3rd ed., 2018, ch. 10): near end = Kb · min(1, 2·Σ length · delay / rise time), and far end = |Σ kf · length| / rise time. Where a stretch couples more than 3 % at the near end, or its cut holds a third line, Bogatin's pairwise coefficients do not hold, and the lines are worked out exactly by modes after Paul (*Analysis of Multiconductor Transmission Lines*, 2nd ed., 2008, ch. 7): L = UUᵀ, UᵀCU = QΛQᵀ, each line held at both ends by its own impedance, the step response by FFT of the analytic spectrum of the ramp. The larger end is held against the limit. The usual limit is 1 %, from Intel's *AN 672, Transceiver Link Design Guidelines for High-Gbps Data Rate Transmission*, "Crosstalk control". The usual rise time is 50 ps, as for impedance.
- **How far apart is too far to matter.** Tracks more than 80 times the height above their plane are not paired. At that gap the solver gives near-end crosstalk below 0.01 % and far-end below 0.1 % over 10 cm, and both fall about as the square of the gap (3.8 to 4.0 times less for each doubling, measured).

### Exact cases

| Case | Truth | Found |
|---|---|---|
| Track over a 1 mm gap in its plane | 1 mm bare | within 2 µm |
| Track running 8 mm beyond its plane's edge | 8 mm bare | within 2 µm |
| Capacitor between the two planes 3 mm from the via, then 12 mm | passes, then 12 mm | passes, then 12.000 mm |
| Via of GND 4 mm from the via, then 10 mm; a capacitor does not count | passes, then 10 mm | passes, then 10.000 mm |
| Long stripline pair, near end saturated | Cohn 1955, (Ze − Zo) / 2(Ze + Zo), from elliptic integrals | within 0.2 % |
| The same pair 2 mm long, below saturation | the long figure × 2·length·delay / rise time | within 0.3 % |
| Microstrip pair | the impedance solver called directly | within 10⁻⁶ |
| Strongly coupled stripline pair, 0.2 mm apart | the exact answer by modes | within 10⁻⁶; Bogatin's coefficient would be 1.6 % low |
| Track on the layer below with no plane between | the solver called directly | within 10⁻⁶; nothing found beyond a plane |
| A track under the loud one, grounded, signal, floating | grounded shields, floating passes on more | 6.3 %, 8.3 %, 10.4 % |

The solver beneath is checked in `crates/sim/src/impedance/tests`: broadside striplines against Cohn's closed form (*Characteristic Impedances of Broadside-Coupled Strip Transmission Lines*, IRE Trans. MTT, 1960) within 0.19 %, and broadside, offset, three in a row, a grounded track between and a floating one between against finite elements in NGSolve (`crates/sim/tests/coupled_lines.py`) within 0.13 % for the large cells and 1.5 % for cells a hundredth of them. The exact answer by modes is checked against a ladder of 2000 coupled pieces in ngspice (`crates/sim/tests/coupled_noise.py`) on the three-line case of Delbare and De Zutter (1989) and two broadside pairs, within 0.3 % of the step, and the ladder moves towards it as its steps get finer.

These are in `crates/check/tests/drc_signals.rs`, with tests that the checks are off by default, only touch the chosen classes, and give after each edit what a check from scratch gives.

### On real boards

Every net class checked, release build, on KiCad's demo boards (`crates/check/tests/drc_signals_corpus.rs`). There is nothing to compare the counts with, as KiCad has no such checks. The notes were read by eye and looked right.

| Board | Tracks | Over a gap | Change of plane | Crosstalk | Of them from another layer | Whole check | After moving one track |
|---|---|---|---|---|---|---|---|
| CM5 Minima | 2 084 | 109 | 35 | 39 | 0 | 0.64 s | 0.04 s |
| Jetson AGX Thor baseboard | 22 151 | 831 | 240 | 827 | 55 | 1.9 s | 0.25 s |
| VME Wren | 26 650 | 284 | 614 | 1 465 | 5 | 2.5 s | 0.22 s |
| Video | 7 932 | 2 602 | 485 | 1 807 | 297 | 5.4 s | 0.26 s |
| StickHub | 1 293 | 355 | 0 | 26 | 0 | 0.17 s | 0.03 s |

Before every conductor was put in the cut the counts were 61, 984, 1 668, 1 565 and 25, with whole checks of 2.6, 5.6, 5.7, 1.3 and 0.36 s and the same again after an edit. On CM5 Minima most changes come from copper of GND between or beside the tracks: /IO/SDA from /IO/SCL went from 6.4 % to 2.3 % with a GND pour between them, and the Ethernet pairs on B.Cu fell under 1 %.

### What you must know

- A plane is a layer that is mostly filled. A layer filled less than half that still carries returns is not taken as one.
- Each track is judged on its own. A gap shorter than 25 µm along a track can be missed.
- On one layer a track between two others still screens them from each other entirely, as before; only copper areas and what lies beside are weighed by the solver.
- The strongest stretch's cut stands for the other stretches of the same two nets, and stretches alike are worked out as one run as long as all of them.
- Pairs under a quarter of the limit with nothing else in the cut are not cut in full. That bound was found on test boards, not proven.
- Two-layer boards with a plane far away show high near-end crosstalk. That is what the physics gives, not a fault.

### What is missing

- Nets are chosen by class only. There is no mark on a single net.
- Tracks that cross on another layer are not looked at: that needs a 3D field solution or a cited approximation, and we have neither checked.
- Emission from a crossing or a return path that goes round is estimated only for the fastest signals, under [Emissions](#emissions).

## How whole the ground is

`crates/check/src/ground` says what cuts the ground of a board and how much further the return currents go for it. The checks above judge one piece of track at a time, on the net classes that somebody chose. This looks at the whole board, needs nothing set, and runs by itself after each change. It is under Simulation, Ground, and the assistant gets it with `simulate` and with every answer of `route_nets`.

### What it measures

- **Ground layers.** `ecad_connect::ground_layers` takes a board and gives them. Ground areas have to cover half of the box round the board's edge. On four layers and more it is every such inner layer with no more track of other nets than the layers have on average. Else it is the one with the least other copper: on two layers usually the one without the parts, even if both have a ground area. It goes by the outlines of the areas, so it can be asked before a board is routed or filled.
- **Tracks on the ground layer.** Tracks of one net that meet end to end are one run.
- **Cuts.** The board is laid out in squares of 0.1 mm, larger above 200 cm². Each opening in the ground with nothing but ground round it is one cut, however many tracks, vias and pads made it. So tracks side by side with no ground between them are one wide cut, and so are rows of vias whose clear rings touch. Its length is from one end to the other. The strip that ground keeps from the edge is no cut.
- **Ways back.** The return current of a fast edge runs in the ground right under its track. Where a signal has no ground beneath, the shortest way through the ground from one side to the other is looked for, on every layer that vias and plated holes join, pulled straight round corners. Going round two cuts at once counts where that makes the loop shorter. A supply's current often runs in an area, so it is followed from the ground pad of each part to that of the nearest one, straight against the shortest way.
- **One figure to compare layouts by:** how much longer the ways through the ground are than straight ones, on average between neighbouring places in 12 columns and 10 rows. It doesn't depend on what the nets are. The sum of all detours is given too, and says what the nets as they lie now pay. It is small for a badly cut ground that few tracks happen to cross.
- **The area's own clearance.** An area that keeps 0.5 mm from other nets joins the clear rings of neighbouring vias to slots. Where currents go round and a ground area keeps more than 0.25 mm, that is said, with 0.2 mm as the thing to try. On four finished layouts of one four-layer board, that change alone cut the mean detour from 13.1 to 1.1 mm, from 13.0 to 1.1 mm and from 20.6 to 6.8 mm. The fourth had 0.4 mm before and after.

### Why length, and why there is no limit

A slot adds inductance by its length and hardly by its width. Johnson and Graham (*High-Speed Digital Design*, 1993, ch. 5) give about 5 · D · ln(D/W) nH for a slot of D inches and a track of W inches, as quoted in lecture notes of the University of Utah (ECE 5320, lecture 39). We haven't checked it against the book. The area of the loop is given as well, but a thin slot encloses next to none.

Texas Instruments asks for a whole ground in several notes:

- *PCB Design Guidelines for Reduced EMI*, SZZA009, §2.1.5: avoid tracks buried in the ground plane; one round the edge is better than one across, and none is best. A row of holes is much better than a long slot.
- *Best Practices for Board Layout of Motor Drivers*, SLVA959B, §1.2: one layer as a continuous ground gives each signal the shortest return path, and vias are kept apart so that they don't break the plane.
- *High-Speed Layout Guidelines*, SCAA082A: a slot sends the return current round it, and the larger the loop, the more it radiates.

None of them gives a length that is still safe, and neither does anything else we could read. So nothing here passes or fails.

### Exact cases

| Case | Truth | Found |
|---|---|---|
| Slot of 20 × 1 mm, crossed in the middle | 20 mm further | within 0.3 mm |
| The same, 5 mm from its end | 10 mm further | within 0.3 mm |
| Slot of 30 mm in from the edge, crossed in the middle | 30 mm further | within 0.3 mm |
| Slot bridged by ground on the other side with a via at each end | 10.7 mm and twice through the board | within 0.3 mm |
| The same with a via at one end only | no bridge, 20 mm further | within 0.3 mm |
| Supply between two parts 40 mm apart, across the slot | 4.8 mm further | within 0.3 mm |
| Two tracks side by side with no ground between | one cut, 30.1 mm | within 0.3 mm |
| Ground in two halves | no way back | none |
| Whole ground | nothing | nothing |

These are in `crates/check/tests/ground.rs`, those of the ground layers in `crates/connect/tests/ground.rs`.

### On real boards

Four layouts of one two-layer motor driver board of 60 × 45 mm, from tidy to badly cut:

| Layout | Tracks on B.Cu | Longest | Longest cut | Ways longer | Detours of all nets |
|---|---|---|---|---|---|
| A | 35 mm | 13 mm | 10 mm | 2.2 % | 26 mm |
| B | 65 mm | 18 mm | 19 mm | 5.6 % | 39 mm |
| C | 99 mm | 18 mm | 18 mm | 10.3 % | 29 mm |
| D | 123 mm | 36 mm | 27 mm | 13.4 % | 38 mm |

A rough script of our own gave the same tracks and nearly the same cuts. With other numbers of places the figures for C and D change by up to 13 points, and with fewer than 12 × 10 places they can swap. A and B keep their order throughout. So a small difference between two layouts says nothing.

Boards from KiCad's demo and test projects, on an M-series Mac with 14 cores that was busy with other builds (load about 60). The four layouts above took 68 to 75 ms.

| Board | Ground layers | Tracks on them | Longest cut | Ways longer | Detours of all nets | Time |
|---|---|---|---|---|---|---|
| CM5 Minima | In1, In4 | none | 15 mm | 1.2 % | 6 mm | 41 ms |
| StickHub | F | 267 mm | 26 mm | 86 % | 150 mm | 78 ms |
| One Air Max | In2 | 238 mm | 96 mm | 26 % | 447 mm, 4 nets with no way back | 146 ms |
| Tiny Tapeout demo | In1, In2 | 3 mm | 7 mm | 3.8 % | 137 mm | 195 ms |
| Video | In1 | 608 mm | 231 mm | 6.0 % | 2066 mm | 198 ms |
| VME WREN | In1, In3, In8, In10 | 13 mm | 22 mm | 0.2 % | 79 mm | 402 ms |
| Jetson Thor baseboard | In1, In3, In6, In8 | none | 7 mm | 0.2 % | 72 mm | 410 ms |
| Multichannel mixer | F | 192 mm | 99 mm | 31 % | 510 mm | 576 ms |
| ColdFire kit | In1 | 2591 mm | 101 mm | 26 % | 1709 mm, 2 nets with no way back | 944 ms |
| pic_programmer | B | 1391 mm | 163 mm | 182 % | 225 mm | 1 s |
| interf_u | B | 2682 mm | 110 mm | 89 % | 1802 mm | 1 s |
| issue6284 | B | 3807 mm | 114 mm | 112 % | 2525 mm | 10 s |

The last one is too slow. It has two layers and 90 nets that go round cuts in a ground with nearly 4 m of track in it. The time goes into ways round many cuts at once. In the window that work runs beside the drawing, and a second look waits for the first.

### What you must know

- Copper and gaps narrower than a square can be lost, and lengths are good to about 0.3 mm.
- Only the way along the ground is compared. Where a signal changes layer, its return is for the [checks above](#return-paths-and-crosstalk-as-checks) and the review of signals.
- Supply planes don't count as ground, so a signal over one is held against the nearest ground layer.
- Neither how strong nor how quick a current is counts.
- A supply is followed from part to part. What it really does with its current is for the voltage drop.

## Decoupling

`crates/sim/src/decoupling` answers whether a supply has enough capacitors, in the right places: the impedance each load sees into its supply from 10 kHz to 1 GHz, against the most it may have. `crates/needs/src/decoupling` finds the capacitors of a load and their figures. It is under Simulation, Decoupling, and the assistant gets it with `simulate` and `what: decoupling`, with the same figures.

### How it works

- **Target.** Z = V · ripple / ΔI, after Smith, Anderson, Forehand, Pelc and Roy, *Power distribution system design methodology and capacitor selection for modern CMOS technology*, IEEE Trans. Advanced Packaging 22(3), 1999. The voltage is the one typed, else the power setup's, else the net's name. The step is the one typed, else from nothing to all the loads set for the power simulation draw. Ripple is 2 % until the user says: AMD's *Versal PCB Design Guide* (UG863), Target Impedance, takes 2 % as the ripple of a ±3 % rail and leaves 1 % to the regulator.
- **Network.** Smith et al.'s lumped network: each capacitor is ESR, ESL and C in series with the inductance of its own copper, the regulator is R and L with its copper, and all of them sit in parallel at the load, behind an inductance they share.
- **Copper.** The inductance from the load's pins to each capacitor and to the regulator is solved on the real layout by the [switching loop solver](SWITCHING_LOOPS.md): the load takes the place of the switches, the capacitors that of the input capacitors. Paths side by side share the load's own pins and vias, so they give less together than in parallel: on the Feather's VDD at U1, 1.08 nH together against 0.58 nH as plain parallel paths. The shared inductance is chosen so that the network gives the solver's figure for all paths at once, and each path keeps the rest of its own.
- **Capacitors.** C from the part's value. ESR and ESL from fields named ESR and ESL, else ESL by case from Cain, *Parasitic inductance of multilayer ceramic capacitors* (KYOCERA AVX): measured figures of table 1 (0603 870 pH, 0805 1050 pH, 1206 1200 pH, 1210 980 pH, ±7.4 %) and table 2 (0612 610 pH, 0508 600 pH), and eq. 6, L = 394.727 · 1.052^L · 1.317^(L/W) pH, for other cases (0402: 839 pH). An unknown case takes 1.2 nH. ESR is 10 mΩ from the worked example in Novak, *How to read the ESR curve*, PCB Design Magazine, November 2012; a real one depends on value and maker, so it is marked as assumed. Electrolytic and tantalum parts without an ESR field are left out and named, since 10 mΩ would flatter them.
- **Up to where it is judged.** Until the user says, up to where the inductance in front of every capacitor, the load's own pins and vias, reaches the target by itself: f = Z / (2π L_shared). Above that no number of capacitors on the board brings the impedance under the target. UG863 says that beyond the frequencies where they work, the internal and mounting inductance of capacitors makes them ineffective, and Intel's PDN Tool 2.0 guide (683293) asks for board decoupling only up to its cut-off, FEFFECTIVE, leaving the rest to the package and die. Without a target nothing is judged: the heading says what to type, no load is marked worst, and the curve and what each capacitor carries are still shown.
- **Regulator.** 1 mΩ and 20 nH until the user says, the default for one phase in Intel's *PDN Tool 2.0 User Guide* (683293).
- **Planes.** Copper of the supply and of ground on neighbouring layers is laid over each other; C = ε · A / d through the insulation between them, with the stackup's permittivity and loss tangent, else FR-4 as KiCad takes it (4.5, 0.02). Where the overlap is one piece within 0.5 % of the area of its box, with an outer edge no more than 2 % longer than the box's and no hole wider than 1 mm, it is a rectangular cavity (see [Planes that aren't quite a rectangle](#planes-that-arent-quite-a-rectangle)): Xu, Wang and Hubing, *Fast computation of the power-ground plane impedance*, IEEE Trans. Advanced Packaging 26(2), 2003, eq. 1 and 2, after Lei, Techentin and Gilbert, 1999, with loss from the dielectric and from the copper's skin depth, and a square port of side √π · r for a via of radius r. The double sum is split, exactly, into a part that doesn't depend on frequency, summed once over many modes, and a part that falls as 1/k⁴, summed up to 40 times the highest wave number.
- **What carries most.** At each frequency the share of each branch is |Z_parallel / Z_branch|. Near an anti-resonance current goes round between two branches, so a share can pass 100 %. The board rings the capacitors by their share at the pointer, and marks the worst load of the supply.

### Exact cases and other solvers

In `crates/sim/src/decoupling/tests.rs`, `tests_cavity.rs` and `tests_shape.rs`. `cargo test -p ecad-sim --release --lib decoupling -- --include-ignored` runs all, including those that need ngspice.

| Case | Truth | Found |
|---|---|---|
| Target | 3.3 V · 3 % / 0.5 A = 198 mΩ | exact |
| One capacitor | dips to its ESR at 1/(2π√(LC)) | exact |
| Two capacitors, 10 µF and 100 nF | lossless anti-resonance 7.997 MHz, peak height from the closed form 0.7643 Ω | 7.974 MHz (0.29 %, within (R/X)²), 0.7706 Ω (within R/X) |
| The same network with the shared inductance, in ngspice 45 (`.ac dec 40`) | ngspice | at most 4.9 · 10⁻¹⁵ Ω apart over 201 points |
| Cavity resonances of a 150 × 100 mm pair | f_mn = c / (2√εr) · √((m/a)² + (n/b)²) | exact; (1,0) 481.9 MHz against 483 MHz in Xu et al.'s table and 488 MHz measured |
| Cavity peaks | at the modes the port sees | (1,0), (2,0), (1,2), (3,0), (2,2) |
| Split sum against the plain double sum, numpy, written apart (`crates/sim/tests/cavity.py`) | the plain sum | within 10⁻⁹ |

### Published figures

The first series resonance of Xu et al.'s board (150 × 100 mm, 55 mil, εr 4.3, port at 40, 50 mm), against the number of modes in their table 1:

| Modes | Xu et al. | Ours |
|---|---|---|
| 10 | 268 MHz | 266.8 MHz |
| 30 | 233 MHz | 232.9 MHz |
| 300 | 191 MHz | 195.8 MHz |
| 1000 | 189 MHz | 194.6 MHz |
| Converged | | 194.6 MHz; measured 198 MHz |

At 300 and 1000 modes ours is 2.5 and 3 % above theirs, and nearer the measurement. Most of that is the port. Ours is a square of the probe's area, side √π · r. With a square of side r, 300 modes give 191.1 MHz, as in their table, and 1000 give 186.1 MHz, 1.5 % under theirs, which we can't explain. The paper doesn't state its port as far as we read, and we keep the square of equal area, which is nearer the measurement. With few modes the port hardly counts, which is why 10 and 30 modes agree either way.

The inductance of a via pair through planes, against Fan et al. (*Quantifying decoupling capacitor location*, IEEE EMC Symposium 2000), measured on their board, from the cavity at low frequency:

| Apart | Measured | Found |
|---|---|---|
| 2.5 mm | 1.396 nH | 1.546 nH (+10.7 %) |
| 10 mm | 2.346 nH | 2.399 nH (+2.3 %) |
| 25 mm | 3.066 nH | 3.001 nH (−2.1 %) |
| 50 mm | 3.390 nH | 3.567 nH (+5.2 %) |

The copper's figures carry the error of the [switching loop solver](SWITCHING_LOOPS.md), which the panel states for each load.

### Planes that aren't quite a rectangle

The cavity is exact for a rectangle. How far a real plane may differ was found by solving the wave equation on the real shape by finite differences (Neumann problem, squares of 1 and 0.5 mm, `tests_shape.rs`), against the rectangle on the same squares. On the rectangle itself the squares give the exact resonances to 0.002 %. On Xu et al.'s 150 × 100 mm board, at what the rule lets through:

| Shape | (1,0) moves | (0,1) moves |
|---|---|---|
| 0.5 % of the area cut from a corner | +0.45 % | +0.45 % |
| Slot 2 mm wide, 5 mm in from the middle of the long edge (2 % more edge) | −0.40 % | +0.07 % |
| Holes of 1 mm, 0.5 % of the area | −0.43 to −0.57 % | −0.42 to −0.56 % |
| All three together, each at half | −0.41 to −0.54 % | +0.02 to +0.14 % |

Where two figures are given they are the two sizes of square. Each stays under 0.6 %, below the 2.5 % between the cavity and Xu et al.'s table. Larger cuts move more: 2 % from a corner moves (1,0) by 1.6 %, and holes of 3 mm across the current, 1 % of the area, by 2.2 %. Planes outside the rule count only as their capacitance, and nothing is judged above their box's first resonance.

### Halving the grid

Twice as many cavity modes move the impedance by at most 0.003 %. The copper's grid is the loop solver's, which is checked there.

### On real boards

On an M-series Mac with 14 cores, busy with other builds:

| Board, supply, load | Capacitors | Copper together | Shared | Time |
|---|---|---|---|---|
| Feather, VDD, U1 | 4 | 1.08 nH | 0.67 nH | 47 s |
| Feather, VDD, U2 | 4 | 0.77 nH | 0.53 nH | 23 s |
| Feather, nRF52_VDD, U6 | 5 | 4.33 nH | | 33 s |
| CM5 Minima, +5V, U405 | 7 | 0.44 nH | | 22 s |
| CM5 Minima, M2_3V3, U703 | 5 | 0.47 nH | | 13 s |

The Feather's VDD at 3.3 V, 3 % and 0.5 A has a target of 198 mΩ, judged at U1 up to 47 MHz, where its 0.67 nH reach it. U1 sees 372 mΩ at 501 kHz, where the regulator's 20 nH meets C9's 4.7 µF. At CM5 Minima's +5V U702 the copper solver finds no capacitor joined to the load, which is said as "No capacitor is joined to this load by copper". No real plane pair we tried was a rectangle, so the cavity hasn't been used on a real board yet.

### What you must know

- Above where the load's pins and vias reach the target, the chip's package and die decide, and they aren't on the board.
- Planes that aren't within the rule above count only as their capacitance, and nothing is judged above the first resonance of their box. The chart greys that out.
- Capacitors don't damp the cavity's modes here; their branches sit beside the planes.
- Coupling between the copper of two capacitors counts only through the shared inductance.
- A capacitor's capacitance falls with DC bias. We found no curve to cite that covers parts in general, so it is left out, and a 10 µF part in 0402 may have half of that at its voltage.
- ESR is 10 mΩ unless a field says otherwise.

### What is missing

- Planes of any outline, by a cavity model on their real shape.
- DC bias from the maker's own curves.
- The chip's package and die capacitance, from its data sheet.

## Emissions

`crates/sim/src/emissions` estimates what the board radiates from 30 MHz to 1 GHz and how far that is from the limit a product is tested to. It is a first step, the estimates of EMC textbooks and not a full-wave solution: use it to find which loops and nets radiate most and roughly how far from the limit they are. It is under Simulation, Signals, Emissions, and the assistant gets it with `simulate` and `what: emissions`, with the same figures.

### How it works

- **Sources.** The loop of each converter, from the layout needs as for [switching loops](SWITCHING_LOOPS.md). The eight fastest single-ended signals whose speed something names (a protocol, the user, or their names), each between the two parts on its net furthest apart that share a ground (`crates/needs/src/signal_loop.rs`). And the cable at each connector.
- **Area.** The switching loop solver finds how the current spreads over all the copper, planes beneath included. The area a loop radiates with is the magnetic moment of that current for one ampere, m = ½ ∮ r × I dl (C. R. Paul, *Introduction to Electromagnetic Compatibility*, 2nd ed., Wiley 2006, §7.1.2), summed over every piece, vias with their height. Return current under a track takes away from it, so a track over a whole plane radiates with its length times its height, and one whose return goes round a slot with much more. The error is found as for the inductance, from squares twice as large.
- **Field of a loop.** The exact field of a small loop broadside, E = η β² A I / (4π r) · √(1 + 1/(βr)²) (C. A. Balanis, *Antenna Theory*, 3rd ed., Wiley 2005, §5.2). Far away it is Paul's 1.316·10⁻¹⁴ f² A I / r (§8.1.1). At 30 MHz and 3 m the near-field term adds 1.1 dB.
- **Floor.** An open-area test site or a semi-anechoic room has a metal floor, and the antenna is raised to where the direct and the reflected field add. That is up to twice the field in free space, and the estimate takes all of it (H. W. Ott, *Electromagnetic Compatibility Engineering*, Wiley 2009, §12.1, who writes 2.63·10⁻¹⁴ for this reason).
- **Spectrum.** The current is a trapezoid: frequency, rise time from 10 to 90 %, duty cycle and height. Its harmonics are c_n = 2Aτ/T · |sinc(nπτ/T)| · |sinc(nπτr/T)|, with τr the whole ramp, 1.25 times the 10–90 % time of a straight ramp (Paul, §3.2). Each harmonic is taken as high as the envelope over them, flat to 1/(πτ), −20 dB a decade to 1/(πτr), −40 dB after. A duty cycle over 50 % has the harmonics of its complement, so the narrower of the two sets the envelope.
- **Margin.** The limit less the field at every harmonic from 30 MHz to 1 GHz. The worst one is the source's margin, and the sources are ranked by it.
- **Small.** Judged only up to where the source's longest side is a 25th of a wavelength, c / (25 · size); the spectrum is drawn above that but not judged. NEC-2 finds the formula 0.8 dB under the field there, and 8 dB at a tenth of a wavelength (below).
- **Cables.** Common-mode current on a cable radiates as a short wire, E = 1.257·10⁻⁶ f L I / r with I the current of the whole cable, as a current probe round it reads (Paul, §8.1.2; Ott, §12.2). What drives that current isn't known from the layout here, so it **isn't estimated**: the window says so, and gives the current the limit allows at 30 MHz on a cable of the length set, 1 m until the user says. A cable a quarter wavelength or longer isn't a short wire, and nothing is given.
- **Detector.** The limits are quasi-peak. A periodic current gives lines that don't change, which a quasi-peak, peak and average detector read alike, so the estimate stands for all three. Data that isn't periodic spreads its energy, and reads lower on a quasi-peak detector than the estimate.

### Near field and radiation pattern

With a loop chosen, the board shows the magnetic field its current makes over or under it, in 2D and in 3D, and in 3D also the way it radiates. Each has a switch in the panel. Both come from the current the loop solver found, at the harmonic closest to the limit.

- **Near field.** The law of Biot and Savart added up over every piece of the solved current, H = 1/(4π) ∫ I dl × r / r³ (J. D. Jackson, *Classical Electrodynamics*, 3rd ed., Wiley 1999, §5.2). Vias have the exact field of a straight wire. It is the size of the field, whichever way it points, in dBµA/m. A probe reads one direction at a time, and less.
- **How far it holds.** It is the field of a steady current. A small loop's true field is √(1 + x²) of that along its axis and √(1 − x² + x⁴) across it, with x = 2πr/λ (Balanis, §5.2). At x = ½, a distance of λ/4π, that is +0.97 and −0.90 dB, and nothing is shown further out. At 51 MHz that is 47 cm, at 1 GHz 24 mm.
- **Height.** Measured from the copper of the side it is on. At least 1 mm, as parts are taken as metal 0.2 mm over the board and nearer than that this choice would decide the field, and at least two of the coarser squares. At most twice as far as copper round the loop was looked at. The 5 mm it starts at are our own choice: IEC TS 61967-3 sets no height, and asks for it to be told with the result.
- **Under a plane** the figure is the most it can be. Copper is only followed near the loop, and what gets round the edge of that copper isn't there on a board whose plane goes on.
- **Grid error** compares the strongest place with the same from squares twice as large. It isn't the whole error.
- **Colours** go 20 dB down from the strongest place, with a line each 5 dB.
- **Radiation pattern.** A small loop radiates with sin² of the angle from its moment (Balanis, §5.2), a doughnut round it. Only the shape and the way it lies mean something, not its size. The figure at it is the panel's, with the floor of the test site doubling it. "Without floor" is 6 dB less. The shape is that in free space: a floor changes it.
- **Cables** show neither, as their current isn't known.

### Current until the user says

Each figure the user hasn't typed is guessed, and the window says from where:

| Source | Clock | Rise, 10–90 % | Duty | Current |
|---|---|---|---|---|
| Converter | 500 kHz, a guess | 5 ns, a guess | 50 %, the cautious guess: the highest envelope | what the loads of its output draw, or 1 A, a guess |
| Signal | a clock with edges a tenth of its period, a guess | from its protocol or its name | 50 % | 3.3 V into its target impedance or 50 Ω, a guess |

No part's switching frequency is read from its data sheet yet. The guesses for a converter are not cautious ones, apart from the duty: well above the corners of the envelope the field grows with the frequency and with one over the rise time, so 2.2 MHz and 1 ns come out up to 27 dB above 500 kHz and 5 ns. The heading says when any of it is guessed, and that cables aren't estimated.

### Limits

| Standard | Class | 3 m | 10 m |
|---|---|---|---|
| CISPR 32:2015 (EN 55032), Annex A | A | 50 dBµV/m to 230 MHz, 57 to 1 GHz | 40, 47 |
| | B | 40, 47 | 30, 37 |
| FCC 47 CFR §15.109 | A | 10.5 dB above 10 m | 39.1 dBµV/m to 88 MHz, 43.5 to 216, 46.4 to 960, 49.5 to 1 GHz |
| | B | 40.0 to 88 MHz, 43.5 to 216, 46.0 to 960, 54.0 to 1 GHz | 10.5 dB below 3 m |

FCC's figures are given in µV/m (90, 150, 210, 300 for A at 10 m; 100, 150, 200, 500 for B at 3 m), and §15.31(f)(1) scales them by the inverse of the distance. Where two bands meet the lower limit holds. Above 1 GHz both standards use other detectors and are not included.

### Exact cases and other solvers

In `crates/sim/src/emissions/tests.rs` and `crates/sim/src/loops/tests_area.rs`.

| Case | Truth | Found |
|---|---|---|
| 399 harmonics of a trapezoid, 1 MHz, 30 % duty, 8 ns rise | FFT of 65 536 samples of the waveform | within 10⁻⁴ of the height; none above the envelope |
| Loop and wire far away | 1.316·10⁻¹⁴ f² A I / r and 6.28·10⁻⁷ f L I / r | within 0.1 % |
| Square loop of 10 mm, 3 m away, at 30 MHz, 100 MHz and 1 GHz | 200 short pieces, each with the exact field of a short current, added | within 0.2 % |
| The same with the same current all round, a tenth and a quarter of a wavelength across | added from pieces | 0.14 dB and 0.91 dB above the pieces |
| Ring of strip 20 × 10 mm in the air, by the loop solver | 200 mm² | 199.6 mm² (−0.2 %) |
| Strip 0.4 mm wide 1.5 mm over a plane, vias at both ends | its length times its height: 1.5 mm² a mm | 1.500 mm² a mm (0.00 %) |
| A metre of cable at 48 MHz, FCC Class B | Ott, §12.2: about 5 µA | 5.24 µA (+4.7 %, from the near-field term; far field alone gives 4.97 µA) |

NEC-2 (`crates/sim/tests/emissions_nec.py`, with `necpp`), a square loop of 0.1 mm wire driven at the middle of one side, the field 3 m broadside, against the formula given the current NEC-2 finds at the feed:

| Side | 30 MHz | 100 MHz | 300 MHz | 1 GHz |
|---|---|---|---|---|
| 10 mm | 0.00 dB | −0.01 dB | −0.05 dB | −0.60 dB |
| 30 mm | −0.01 dB | −0.05 dB | −0.46 dB | −8.21 dB |
| 100 mm | −0.08 dB | −0.60 dB | −8.07 dB | +7.60 dB |

Below 0 the formula is under NEC-2. A 30 mm side at 400 MHz, a 25th of a wavelength, is −0.84 dB, which is where judging stops. Past that the current along the wire isn't the same all round: it grows away from the feed towards the loop's own resonance, and the formula falls far short. With the same current all round it would be within a dB up to a quarter of a wavelength, so the difference is the current, not the formula.

The near field and the pattern, in `crates/sim/src/emissions/tests_near_field.rs` and `crates/sim/src/loops/tests_field.rs`:

| Case | Truth | Off by at most |
|---|---|---|
| Ring of wire, 10 mm across, 1 to 50 mm up, on and off its axis | elliptic integrals (W. R. Smythe, *Static and Dynamic Electricity*, 3rd ed., 1968, §7.10) | 0.04 dB |
| Solved strip of 20 mm, 1.5 mm over a plane that goes on 30 mm past it, 1, 2, 5 and 10 mm up | the strip, its vias and their image as exact wires (J. D. Hanson and S. P. Hirshman, Physics of Plasmas 9, 2002) | 0.11, 0.06, 0.06 and 0.02 dB |
| The same, 5 mm long, with the plane cut 5 mm past it as the solver cuts it | the same wires, over a plane that goes on | **0.47, 0.68, 1.36 and 2.35 dB** |
| Solved strip of 10 mm, from 60 mm to 960 mm away | the field of its moment alone (Jackson, §5.6) | 1.34 dB, falling to 0.09 dB |
| Square loop of 10 mm at 1 GHz, out to λ/4π | short pieces with their whole field (Balanis, §4.2) | 0.84 dB |
| Loop of 10 mm at 30 and 300 MHz, 30 mm at 30 MHz, 2 to 60 mm away | NEC-2 (`crates/sim/tests/near_field_nec.py`) | 0.03, 0.15 and 0.01 dB |
| Power the pattern sends out | the radiation resistance of a small loop (Balanis, §5.2.3) | 0.003 dB |

Under the plane of the 20 mm strip, 2, 5 and 10 mm off, the field is 22.5, 12.9 and 7.6 dB less than over it with the plane cut 5 mm past it, and 59, 50 and 68 dB less with 30 mm. So under a plane the figure can be tens of dB too high.

### Against measurements

**Not checked against a measured board.** We looked for a published measurement that gives a loop's area, its current and the field at a distance, so that the estimate could be compared without fitting, and found none that gives all four.

The nearest is H. Shim and T. Hubing, *Model for estimating radiated emissions from a printed circuit board with attached cables driven by voltage-driven sources*, IEEE Trans. EMC 47(4), 2005, Fig. 3, the board without cables: a trace 1 mm wide and 102 mm long, 1.5 mm over a plane, driven by a 10 MHz oscillator and ended in 50 Ω, measured at 3 m in a semi-anechoic room. The paper doesn't give the oscillator's voltage or rise time. With 3.3 V or 5 V, 1 or 3 ns, 50 Ω with the trace's 43 nH, and the area 153 mm², the estimate is 12 to 20 dB above the field read off their figure (about ±1 dB) at the odd harmonics from 50 to 150 MHz. The antenna was horizontal in the plane of the board, where a loop standing upright in the board radiates little, so this says only that the estimate stayed above what was measured. It isn't a check of how close it is.

**The near field isn't checked against a measured scan either.** We found no published scan that gives the layout, the current and the field in figures. Clemson's scan (report EMCS02-589, 2002) is relative, and its offset was fitted by eye. X. Su and others (IEEE EMC+SIPI 2023) scan a solid-state drive 2.1 mm up, with its current unknown. The probe in arXiv 2509.24944 is calibrated with the same formula it would check.

### On real boards

The RoyalBlue54L Feather (eight copper layers), tried by hand in the window on a copy. Its one converter, the nPM1300 (U2), has its switching loop found around C2, C3 and L1:

- Radiating area 0.542 mm² ± 7 %, solved in 13 to 54 s on this Mac (the loop solver's time; longer while other work ran).
- With the guesses (500 kHz, 5 ns, 50 %, 1 A) the field peaks at −21.9 dBµV/m at 51 MHz, 62 dB under CISPR 32 Class B at 3 m. Duty 30 % changes nothing above the first corner of the envelope, as it shouldn't.
- No signal on it has a protocol or a name that gives a rise time, so no signal source is listed. Its eight connectors are listed as cables, not estimated; the limit allows 8.9 µA of common-mode current on 1 m at 30 MHz.

- Near field at 5 mm: 72.5 dBµA/m over the top (grid error 1.6 dB), 57.4 dBµA/m under the bottom (7.1 dB). At 1 mm 104.8 and 80.1, at 23.1 mm 32.8 dBµA/m.
- The field is worked out in 12 to 25 ms at 5 mm and up. At 1 mm it takes 0.35 to 0.66 s. Both are away from the window, which keeps the picture before it until the new one is there.

One-Air-Max (four copper layers) has four converter loops. The worst, at U2, has 1.59 mm² ± 11 %, −12.5 dBµV/m at 3 m, and 65.8 dBµA/m at 5 mm (grid error 1.3 dB, 19 ms).

The margin is large because the loop is small and tight on a board with planes next to it. Its real switching frequency and rise time aren't read from its data sheet, so the figure is only as good as those guesses: type them in under Source.

### What you must know

- It is an estimate to rank sources and see roughly how far from the limit they are. It hasn't been compared with a measured board, so don't take a margin of a few dB as a pass.
- Every source is seen broadside, at its worst, with the floor doubling it, and every harmonic as high as the envelope. Harmonics are given by their peak, and a receiver shows the r.m.s. value of a steady one, 3 dB less. That leans high.
- What it leaves out can make a real board louder: common-mode current on cables, which is often the largest source on a real product; the board's own resonances and those of its planes; parts' insides and heatsinks; and sources adding up at the same frequency.
- Only the copper near a loop takes part, as for the [switching loop](SWITCHING_LOOPS.md) inductance, and only the parts of a signal's net that are furthest apart.
- The current is guessed unless typed, and the guess is said beside each figure.

### What is missing

- Common-mode current on cables, from the ground's voltage between connectors (the voltage-driven mechanism) or from current-driven coupling (Hockanson, Drewniak, Hubing and others, IEEE Trans. EMC 38(4), 1996).
- Conducted emissions from 150 kHz to 30 MHz.
- Differential pairs and their imbalance.
- The switching frequency and edges of parts from their data sheets.
- The electric near field, and the field of all sources together.
- A full-wave solution, with the board's own resonances.
- A check against a measured board, and of the near field against a measured scan.
