# Power and heat simulation

`crates/sim` works out DC voltage drop and temperature on the real copper of a board. This page says how, how far the answers can be trusted, and what they leave out.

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
- Filled and capped vias are treated as plain ones. Back-drills are not read.
- Heat meshes stop at about 3 million squares and laminate squares at 0.1 mm, so the estimate for a large board can stay at 2 to 6 %.
