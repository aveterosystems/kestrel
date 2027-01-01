# Switching loops

While a converter switches, the current of its input leaps from one switch to the other within nanoseconds. It runs from the input capacitors through the switches and back. The inductance of that loop rings with the capacitance of the switches, and the loop radiates. The layout decides how large it is.

Kestrel works out that inductance on the real copper. It is under **Simulation → Current → Switching loops**, and the assistant gets it with `simulate` and `loops`. `crates/sim/src/loops` does the work, and `switching_loops` in `crates/needs` says which loops a board has.

## What it is good for

**Use it to compare layouts of the same circuit.** The figure is the copper's part. The inside of the chip and of the capacitors comes on top, is often larger, and is the same for every layout with the same parts. So 1.3 nH against 2.0 nH says which copper is better, not that the whole loop is 35 % smaller.

**There is no limit, and nothing passes or fails.** Datasheets say to keep the loop small, and we found no standard or note that says how small.

**A measured board can differ by more than the error in the panel.** That error covers the grid and the formulas. Against published measurements most figures are 0.3 to 0.5 nH low, and one is 32 % high ([below](#against-measurements)). Two layouts that are closer than their errors are equal.

## What the panel shows

- The inductance of the loop, with all its input capacitors at once.
- For each capacitor, its share of the switched current and the inductance with it alone. The share shows which one does the work. A capacitor that isn't joined to the switches says so.
- The current density for 1 A in the loop, over the board in 2D and 3D. It also shows the current that the loop makes in planes beneath. Copper below 4 % of the top colour has none. The top colour is where denser copper carries 30 % of the current.

It is worked out again after each change to the board.

**Which loops.** They come from the layout needs, under Checks: a chip with a switch pin, its supply and ground pins and the capacitors at them, or several switches one after the other. Capacitors at the same switches are one loop. If a loop is missing, add a small current loop there.

## Method

- **The edge is fast, so inductance alone decides.** The current spreads so that its magnetic energy is the least there is. Resistance and the thickness of the copper are left out. The skin of copper is 21 µm at 10 MHz and 7 µm at 100 MHz, and an edge of 10 ns reaches to about 35 MHz. Slower edges spread a little more evenly than this says.
- **Partial inductances** (A. E. Ruehli, "Inductance calculations in a complex integrated circuit environment", IBM J. Res. Dev. 16, 1972). Each copper layer is a sheet of squares. What two squares do to each other is exact for flat rectangles (C. Hoer and C. Love, J. Res. NBS 69C, 1965). Vias are tubes (E. B. Rosa, Bulletin of the Bureau of Standards 4, 1908).
- **All copper takes part**, of every net and on every layer, in a box around the loop: 5 mm further than its pads, or as far as the loop is long if that is more.
- **Squares of 0.1 mm**, or larger where 400 of them in a row don't cover the box. Sums over all pairs use the fast Fourier transform (A. C. Yücel and others, "VoxHenry", IEEE Trans. Microw. Theory Techn. 66, 2018). The currents are found with conjugate gradients that keep to what goes in and out of each place (N. Gould, M. Hribar and J. Nocedal, SIAM J. Sci. Comput. 23, 2001).
- **A part is a flat piece of metal** over the pads that the current uses, 0.2 mm above the copper.
- **A capacitor alone** is solved with squares of twice the side, and scaled by what those were off for the whole loop. On the four layouts below and the example that comes with Kestrel it was at most 4 % off the finer squares, and within the error of its loop each time.
- **Error**: each loop is solved with squares of twice the side too. The difference between the two is the error, and never less than 3 %, which is how well the formulas below are met.

## Checks

### Against formulas

| Case | Truth | 0.2 mm squares | 0.1 mm squares |
|---|---|---|---|
| Rectangle of 20 × 10 mm, strip of 0.4 mm | F. W. Grover, *Inductance Calculations*, 1946, ch. 8 | +2.6 % | +1.2 % |
| Strip of 1 mm, 0.2 mm over a plane | E. Hammerstad and O. Jensen, IEEE MTT-S 1980 | −4.1 % | +2.1 % |
| Strip of 1 mm, 0.5 mm over a plane | the same | −3.4 % | +1.8 % |
| Strip of 0.4 mm, 1.5 mm over a plane | the same | +3.9 % | +2.2 % |
| Strip of 4 mm, 1.5 mm over a plane | the same | +1.9 % | +1.5 % |

At 0.05 mm the rectangle is off by 0.5 %, so the error halves with the squares.

### Against measurements

**A post at four distances from a probe, between two plates** (J. Fan and others, "Quantifying decoupling capacitor location", IEEE EMC Symposium 2000, table 1). Measured: 1.396, 2.346, 3.066 and 3.390 nH. Found: 1.480, 2.326, 2.918 and 3.500 nH, within 7 %. The paper doesn't say how thick the post is. We took a radius of 0.25 mm because it fits, so only the change with distance is a check.

**Pads for a capacitor over planes** (H. Shi and others, "An experimental procedure for characterizing interconnects to the DC power bus on a multilayer printed circuit board", IEEE Trans. EMC 39, 1997, table 1):

| Pads | Measured | Found | Difference |
|---|---|---|---|
| P2 | 0.64 nH | 0.32 nH | −0.32 nH |
| P3 | 1.44 nH | 1.04 nH | −0.40 nH |
| P4 | 2.15 nH | 1.69 nH | −0.46 nH |
| P5 | 7.13 nH | 6.66 nH | −0.47 nH |
| P6 | 15.6 nH | 15.24 nH | −0.36 nH |
| P7 | 10.4 nH | 13.78 nH | **+3.4 nH, 32 % too high** |

- **P2 to P6** are all low by about the same. Our planes are held together everywhere and the strip that shorts the pads lies flat, which leaves out some tenths of a nanohenry. The step from one layout to the next is right to 0.15 nH.
- **P7 comes out 32 % too high.** It has long, narrow tracks to its vias. The paper doesn't give their width. We read 0.375 mm from its drawing, and 0.53 mm would match. The formula for a strip over a plane, with 0.375 mm, is above the measured value too. That points to the width, but we can't prove it, so P7 isn't among the tests.

**What this means for you.** Don't take a figure for what a meter would show on the finished board. The 0.3 to 0.5 nH that are left out are a quarter or more of a loop of 1 to 2 nH. Take most care where the loop runs through long narrow tracks. The width that is made counts there, and etching changes it. Such a loop may be reported a third too large, so be careful when you compare a layout with long narrow tracks to one with wide copper. The order of the measured layouts came out right in both papers, P7 included.

### Four layouts of one board

A 12 V motor board on two layers with a buck converter, U1, and its input capacitors C3 (100 nF) and C2 (10 µF), laid out four times:

| Layout | Loop | C3 | C2 | Ground of C3 to that of U1 |
|---|---|---|---|---|
| 1 | 1.30 nH ± 6 % | 74 %, 1.49 nH alone | 26 %, 2.83 nH alone | Thin track on top |
| 2 | **2.04 nH** ± 3 % | 62 %, 2.52 nH alone | 38 %, 3.44 nH alone | Through a via to the bottom and back |
| 3 | 1.28 nH ± 3 % | 82 %, 1.39 nH alone | 18 %, 3.52 nH alone | Short track on top |
| 4 | 1.30 nH ± 3 % | 80 %, 1.34 nH alone | 20 %, 2.07 nH alone | Wide copper on top, C2 too |

A designer would say the same from the picture. In layout 2 the capacitor sits as close as in the others, but its ground goes down 1.5 mm of board and up again, so the loop is opened up to the height of the board. The other three close it on the top layer, and are too close to call.

- **Finer squares** of 0.05 mm: 1.31 nH for layout 1 and 2.05 nH for layout 2.
- **10 mm of copper around the loop** instead of 5 mm: at most 2 % different.
- **Parts 0.05 to 0.4 mm above the copper**: the good layouts move from 1.18 to 1.42 nH and layout 2 from 1.97 to 2.14 nH. The order stays.

## Time

On an Apple M4 Pro that was busy with other work:

| Board | Loops | Time for each |
|---|---|---|
| The motor board above, two layers | 1 | 1 to 3 s |
| The example that comes with Kestrel, eight layers | 1 | 13 to 16 s |
| VME-WREN, twelve layers, a file of 70 MB | 5 | 3 to 31 s, 86 s in all |
| A baseboard for a Jetson module | 8 | 4 to 114 s, for the five that were timed |

The slow ones have input capacitors far from the chip, or thousands of vias around it. A loop among more than 20,000 pieces of via isn't solved, and says so.

It runs in the background, and each loop shows as soon as it is done. A change to the board starts it anew.

## What it leaves out

- **The inside of parts.** The chip's leads and bond wires, the layers of a capacitor and its height above the board. They are the same for each layout with the same parts, but a part swapped for one of another package changes them, and this doesn't show it.
- **Resistance, and how the current spreads later.** This is the first moment of an edge. What a capacitor's value and losses do after that isn't looked at, so a 100 nF and a 10 µF capacitor count alike.
- **Ringing in volts.** Only the inductance is given. The area the loop radiates with comes from the same solve, and what it radiates is estimated under [Emissions](SIMULATION.md#emissions).
- **Fine copper in a loop longer than about 13 mm.** Its squares get larger, up to 0.5 mm on a loop of 65 mm, and its error grows with them. One loop of the baseboard has a capacitor that far away, and its error is 28 %.
- **Gaps narrower than a square.** The edges of copper are only as sharp as the grid, so the figure can't tell a gap of 0.1 mm from a smaller one.
- **Vias against the short pieces under a part's pads.** What those two do to each other is left out, as both are short.
- **A capacitor shared by two converters** counts for one of them.
- **Copper areas of other nets that aren't filled.** The panel asks for a fill of areas that the loop runs on. An empty area of another net is taken as no copper.
