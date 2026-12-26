# Power and heat simulation

`crates/sim` works out DC voltage drop and temperature on the real copper of a board. This page says how, how far the answers can be trusted, and what they leave out.

The impedance and loss of tracks have [their own section](#impedance-of-tracks) at the end.

## Method

**Power.** Every net and layer gets its own mesh: a quadtree of squares fitted to the copper outline. A square that is partly covered counts only the copper inside it, to the exact outline, so a track narrower than a square, a slanted track or a thermal-relief spoke keeps its true width. Two pieces of copper in one square stay apart. Arcs become lines at most 2 µm away. Bilinear finite elements give the voltage. Holes join the layers through the plating alone, as a tube outside the drill size, and the squeeze of current around a hole is added from its known formula. Pads are joined through the solder, and all pins of a load carry the same current unless you give a pin resistance.

**Heat.** Each copper layer gets a mesh of the same kind. The laminate is cut into slices of at most 0.25 mm, each with its own plane of squares. Copper and hole walls give heat to the laminate where they touch it. Heat that fans out at the edge of narrow copper is added as extra width: 0.55 of the distance to the nearest plane, fitted to the exact answer for a strip over a plane. Faces lose heat by air (Incropera and DeWitt, equations 9.27, 9.30, 9.32 and 7.30, blended by 9.64) and by radiation, and edges in the same way.

**Together.** Copper resistance follows temperature, and its loss is heat. The two are repeated until the loss moves by less than 0.01 %, or by a hundredth of the estimated error on rough meshes.

**Error.** Each answer compares the slope in every square with a smoothed one (Zienkiewicz and Zhu, 1987), times 2.5 for caution. The worst squares are split and the answer is improved until the estimate is below 1 %, two rounds of splitting take less than three tenths off it, or a mesh would pass 3 million squares.

**Solver.** Conjugate gradients with algebraic multigrid, on all processor cores. No code is tied to one make of processor or graphics card. A changed load, power or air keeps the mesh and the multigrid.

**Checked on every run.** Current in must match current out, and heat in must match heat out, to 0.01 %. If not, there is no number, only a message.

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
| Strip above a cooled plane, 0.2, 0.5 and 2 mm wide | | | −0.4, −1.4, −0.4 % | 2K(k)/K(k′), k = tanh(πw/4H), as for a strip line; 0.55 was fitted to this formula, so it checks the code and not the constant alone |

For every resistance the true error was below the estimate. For heat it was not always: the estimate is an average over the board, and the middle of the small heater was off by 0.15 % with 0.08 % estimated.

## Halving the squares

Real boards, power and heat together. All squares and laminate slices are halved. Loads are made up.

| Board | Squares | Loss | Hottest listed part | Estimate, loss and heat |
|---|---|---|---|---|
| StickHub, +5V | 189 000 | 22.441 mW | 110.51 °C | 0.6 %, 1.0 % |
| | 344 000 | 22.436 mW | 109.63 °C | 0.7 %, 1.1 % |
| | 593 000 | 22.441 mW | 109.16 °C | 0.6 %, 1.3 % |
| RoyalBlue54L, VDD | 502 000 | 2.0055 mW | 47.63 °C | 0.7 %, 2.6 % |
| | 627 000 | 2.0060 mW | 47.60 °C | 0.6 %, 2.6 % |
| | 991 000 | 2.0051 mW | 47.50 °C | 0.9 %, 2.8 % |

Loss moves by less than 0.05 %. A temperature rise moves by up to 1.0 % at the first halving and 0.6 % at the second, always down. The part that moves most sits on small pads, and most of it comes from the slices of laminate.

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

`cargo test --release -p ecad-sim --test published -- --ignored --nocapture`

**A test board made to be measured** ([Chalmers thesis, 2025](https://odr.chalmers.se/bitstreams/feaba1a8-7ebe-425c-ac44-2707e5485e9a/download)): 35 µm copper, tracks, areas and vias, shapes read from the thesis's drawings. The copper's thickness was not measured, so for the tests at 2 and 3 A it is set from the cold resistance. The air is taken as 23 °C, because it is not stated.

| Net | Cold resistance | Drop when hot | Hottest rise, measured | Error |
|---|---|---|---|---|
| DC1 | −2.1 % | −0.3 % | 32.4 K | −8 % |
| DC2 | +5.6 % | −3.6 % | 21.4 K | −9 % |
| DC3 | +9.8 % | +1.0 % | 54.5 K | +2 % |
| DC4 | +8.8 % | +1.0 % | 29.5 K | +4 % |
| DC6 | +10.4 % | −7.2 % | 57.6 K | −7 % |
| DC7, 2 and 3 A | +4.4 % | +0.9, +0.4 % | 8.6, 15.4 K | −2.6, −2.2 K |
| DC9, 2 and 3 A | +3.6 % | −0.1, 0.0 % | 6.7, 9.9 K | −2.7, −1.0 K |

The cold errors are within the usual spread of finished copper thickness. The thesis itself calls DC6 an outlier.

**IPC-2152** outer tracks, through the equation [Brooks and Adam](https://mathscinotes.com/wp-content/uploads/2016/06/pcbtempr.pdf) fitted to its charts, for rises of 10, 30 and 60 K:

| Track | With our usual FR-4 (0.81 and 0.29 W/mK) | With 0.5 and 0.3 W/mK |
|---|---|---|
| 20 mil, 2 oz | −7, −8, −3 % | +13, +16, +26 % |
| 100 mil, 2 oz | −12, −12, −9 % | +6, +6, +11 % |
| 200 mil, 3 oz | −17, −19, −18 % | −3, −5, −3 % |

The answer depends on the laminate as much as on anything else. The standard's own laminate figures were not to be had for free, so we cannot say which column is the right one. **With the usual figures, wide tracks read up to 19 % cooler than the standard.**

**Tracks and vias with thermocouples** ([Brooks and Adam, 2019](https://www.signalintegrityjournal.com/articles/1459-vias-are-cooler-than-we-think)). The air's temperature and the board's size are not stated. We took 22 °C, and the size from a photograph.

| Track | Current | Track rise, here and measured | Via rise, here and measured |
|---|---|---|---|
| 27 mil | 4.75 A | 53.8, 44.0 K | 55.5, 42.5 K |
| 27 mil | 6.65 A | 118.9, 92.0 K | 122.9, 87.0 K |
| 200 mil | 4.75 A | 4.7, 8.5 K | 6.8, 9.5 K |
| 200 mil | 8.55 A | 14.6, 18.5 K | 22.0, 22.5 K |

**This one does not agree well**: up to 41 % hot and 45 % cool. No single air temperature explains both. We also have the via 3 % hotter than the narrow track where it was measured 3 to 5 % cooler. We have not found out why.

**A block of 144 thermal vias** ([Shen and others, IEEE TPEL, 2019](https://vbn.aau.dk/ws/files/335464153/Thermal_Modeling_and_Design_Optimization_of_PCB_Vias_and_Pads.pdf)): 1.90 K/W here, 1.86 K/W there, +2 %. Theirs is a simulation that they checked by test. The number of vias is inferred from the pattern in the paper.

We found no free set of measurements that varies the number of vias on one board, and no public voltage-drop example with a full board file.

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
- The limits are fixed for now: 3 % of a net's voltage, there and back, and 85 °C.
- Vias whose hole in the file cannot be real (under 0.05 mm, or wider than the via) stop the solve until you say what size to take for them.

## What you must know

- The stackup, finished copper thickness and plating are taken as given. Real copper is often 10 % off, and resistance with it.
- Copper is 1.7241 × 10⁻⁸ Ωm at 20 °C and gains 0.393 % per kelvin. Plating is 20 µm, the average for IPC-6012 class 2.
- FR-4 conducts 0.29 W/mK through the board and 0.81 along it (Azar and Graebner, 1996). Other grades differ a lot, and temperature with them.
- The board hangs in open air with both faces free. Each face has one air film for its mean temperature, so a single hot spot on a cool board can read hot.
- Surface pads are soldered over their whole area. A part's heat enters evenly over its pads.
- The estimated error covers the mesh alone. Laminate slices can add about 2 % to the rise of a part on small pads.

## What is missing

- Steady current only: no switching, ripple, start-up or short overloads.
- Etching, which makes tracks narrower at the top, copper roughness and solder mask are left out.
- Enclosures, heatsinks, cables and parts that block the air are left out. A part sheds heat from its top only with a junction-to-case figure.
- Filled and capped vias are treated as plain ones.
- Heat meshes stop at about 3 million squares and laminate squares at 0.1 mm, so the estimate for a large board can stay at 2 to 6 %.

## Impedance of tracks

`crates/sim/src/impedance` works out impedance, delay, coupling and loss of tracks from their cross-section, finds the width or gap for a wanted impedance, and follows a net along a real board.

### How it works

**Method.** Boundary elements: the unknowns are the charge on the faces of the copper and the charge that shows on the faces between insulation (Wei, Harrington, Mautz and Sarkar, IEEE Trans. MTT 32, 1984). Every face is cut into short straight panels, finest at the corners of copper, and the pull of each panel on each other one is an exact formula. One small full matrix gives every figure at once.

**Why this one.** Only faces need cutting, so there is no grid of the space around the track and no made-up wall where that grid would have to end. Faces can lie at any angle, so etched sides, mask that follows the copper and planes that stop short cost nothing extra. Finite differences or finite elements need a far larger grid for the same error, because the field is steepest at the sharp edges of thin copper.

**Loss.** At high frequency the current in the skin of the copper lies as the charge does without insulation, which gives the copper's resistance. Roughness follows Hammerstad and at most doubles it. At low frequency the resistance goes over to that of the whole cross-section. Loss in the insulation is the exact slope of the same matrix.

**What comes with each answer.** How far the impedance moved between a coarse and the used grid, the range of frequencies in which it holds within about 1 %, and in words what was assumed.

### In the app

- Two nets are a pair when their names say so, by KiCad's rule: `+`/`-` or `P`/`N` near the end.
- A line passes when it has a return path all along, the impedance that half of its length is above and half below is within the tolerance, and so is all that an edge of its signal meets. Without a target it gets figures and no verdict.
- What an edge meets: an edge cannot tell apart what it passes within half its rise time (IPC-TM-650 2.5.5.7a, 4.1.2), so over each such stretch the line counts as one with the inductance and capacitance of all that is in it. 5 ps of 170 Ω, which is about 0.8 mm, in a line of 90 Ω is 103 Ω to an edge of 50 ps and 92 Ω to one of 300 ps. Against the exact solution for waves that bounce at every change, on 6 lines with 3 edges each, this is within 1 %.
- Every signal has a rise time of its own: the one typed for it, or that of the protocol set on its net or net class. Where neither is there, the protocol is guessed from names and pins and marked with a question mark. [RETURN_PATHS.md](RETURN_PATHS.md) lists the figure for each kind of link and where it was read. Beyond its ends the line is taken to be matched, and the inside of vias and pads is left out.
- The whole board is reviewed as soon as signals are shown, the fastest signals first: what each loses where it changes layer. Places that may lose 1 % or more are listed and ringed on the board, and those that nothing can be said of are counted with the reason. There is no pass or fail, as no standard sets a limit.
- The target, tolerance and typed rise time of each line and the frequency for loss are kept in `<project>.simulation.json` with the rest of the setup.
- Crosstalk is worked out at the place whose cross-section is shown, with the nearest neighbour on the same layer. Neighbours on other layers are not looked at.
- Copper is taken as smooth, as its roughness is not read from the board yet. Real loss is higher.
- Delay and loss cover the tracks, not the vias and pads between them.

### Exact cases

`cargo test --release -p ecad-sim --lib impedance:: -- --nocapture --test-threads=1`

| Case | Error | Truth |
|---|---|---|
| Coaxial line: impedance, dielectric constant | 0.000, 0.000 % | ln(b/a) / 2π |
| Coaxial line at 1 GHz: loss in copper, in insulation | −0.01, −0.001 % | skin resistance, loss tangent |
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

### What you must know

- The stackup is taken as given. A finished board differs from it by several per cent, which moves impedance far more than any error above.
- Widths are at the foot of the track. Each side gets narrower towards the top by 20 % of the copper's thickness, unless `Stackup::taper` says otherwise.
- **Copper is taken as smooth where the stackup gives no roughness, and our KiCad reader never passes one on yet.** Loss then reads low: 2 µm of roughness adds 58 % to copper loss at 1 GHz.
- Dielectric constants are the same at every frequency. In truth they fall by about 3 % for each tenfold in frequency at a loss tangent of 0.02.
- Below some hundred MHz to a few GHz the field inside the copper raises impedance by more than 1 %. `Mode::at` gives the figure at one frequency. A bare 150 µm line of 53.4 Ω is 55.3 Ω at 100 MHz and 54.0 Ω at 1 GHz.
- Mask is the same thickness over copper and bare board. If the board gives no constant for it, 3.3 is used, and the answer says so.

### What is missing

- Losses were checked against formulas and our own filament model, not against measurements.
- Resin without glass between inner tracks is not told apart. It raises a pair by 1 to 1.5 Ω in the paper by Polar cited above. The weave of the glass is not seen.
- Crosstalk is given as coefficients for weakly coupled, matched lines. There are no waveforms.
- On a board, bends, vias, pads and connectors are not lines, and figures close to them are only a hint. Tracks on other layers and tracks that cross are not looked at.
- Every filled area of another net counts as return copper, even if nothing joins it to ground there.
- An opening shorter than 0.25 mm along the track can be missed.

## Return paths and crosstalk as checks

`crates/check/src/drc/signals` adds three checks to the design rule check. They are off until switched on in Board setup, Signal checks, and look only at the net classes chosen there. The settings are kept in `<name>.kestrel`. Nets that are mostly copper area, such as GND, are left out. Findings go in the Checks table with the others and follow every edit.

### How they work

- **Which layers are planes.** A copper layer whose KiCad type is power, or whose filled areas cover at least half the box round the board's edge. A signal layer's reference is the nearest plane above or below it in the stack, or both when they are as near.
- **A track over a gap in its plane.** The return current of a fast signal runs in the plane right under the track (Bogatin, *Signal and Power Integrity — Simplified*, 3rd ed., 2018, on the return path; Johnson and Graham, *High-Speed Digital Design*, 1993, on ground planes). Neither gives a length that is safe, so any gap is found. Each track is followed in steps of 25 µm, and the ends of a bare stretch are found to within 1 µm. The finding gives the plane, whether the track crosses a split between two nets, runs over a gap or runs beyond the plane's edge, and how long it runs bare. The clear ring round the net's own via or plated hole at a track's end does not count.
- **A change of plane with no return near.** Where a via takes a signal from one reference to another, the return current needs a way between the two planes beside it, or it spreads between them as noise (Bogatin, on return paths that switch reference planes). Planes of one net need a via of that net, or a plated hole, that joins both. Planes of two nets need a capacitor between them, a part named C and a number (IEEE 315, IEC 81346-2). The usual distance is 200 mil, 5.08 mm, which TI asks for between stitching and signal vias ("Place these stitching vias symmetrically within 200 mils…", *High-Speed Interface Layout Guidelines*, SPRAAR7J, §2.4). The finding gives the distance to the nearest return, or "> 20.3 mm" when there is none within four times the distance.
- **Crosstalk.** For each pair of nets, each stretch where their tracks run side by side on one layer gets its cross-section solved by the impedance solver above, so the figures match the Simulate view. Over all stretches, following Bogatin (*Signal and Power Integrity — Simplified*, 3rd ed., 2018, ch. 10): near end = Kb · min(1, 2·Σ length · delay / rise time), and far end = |Σ kf · length| / rise time. The larger of the two is held against the limit. The usual limit is 1 %, from Intel's *AN 672, Transceiver Link Design Guidelines for High-Gbps Data Rate Transmission*, "Crosstalk control". The usual rise time is 50 ps, as for impedance.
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

These are in `crates/check/tests/drc_signals.rs`, with tests that the checks are off by default, only touch the chosen classes, and give after each edit what a check from scratch gives.

### On real boards

Every net class checked, release build, on KiCad's demo boards (`crates/check/tests/drc_signals_corpus.rs`). There is nothing to compare the counts with, as KiCad has no such checks. The notes were read by eye and looked right.

| Board | Tracks | Over a gap | Change of plane | Crosstalk | Whole check |
|---|---|---|---|---|---|
| Jetson AGX Thor baseboard | 22 151 | 831 | 240 | 984 | 5.9 s |
| VME Wren | 26 650 | 284 | 614 | 1 668 | 5.4 s |
| Video | 7 932 | 2 602 | 485 | 1 565 | 1.2 s |
| StickHub | 1 293 | 355 | 0 | 25 | 0.38 s |

On CM5 Minima, with its 100 Ω, 90 Ω and 50 Ω classes checked, there are 8 changes of plane, all between +5V, M2_3V3 and GND, and 31 crosstalk findings, mostly between Ethernet pairs on B.Cu at 1.0 to 1.4 %.

### What you must know

- A plane is a layer that is mostly filled. A layer filled less than half that still carries returns is not taken as one.
- Each track is judged on its own. A gap shorter than 25 µm along a track can be missed.
- Copper areas between two tracks are not taken to shield one from the other, so crosstalk next to a pour reads high.
- Two-layer boards with a plane far away show high near-end crosstalk. That is what the physics gives, not a fault.

### What is missing

- Nets are chosen by class only. There is no mark on a single net.
- Crosstalk between layers, and from tracks that cross, is not looked at.
- Electromagnetic emission is not checked.
