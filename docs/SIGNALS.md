# Signal integrity: plan

Written 2026-12-24. This is the whole way from today's impedance solver to a channel that Kestrel can pass or fail. How the solvers that exist work, and how good they are, is in [SIMULATION.md](SIMULATION.md). Figures marked **target** are goals and not measurements. Items marked **[open]** are not decided.

- [What it is for](#what-it-is-for)
- [What we promise](#what-we-promise)
- [Where we are](#where-we-are)
- [How it works](#how-it-works)
- [What has to be known](#what-has-to-be-known)
- [The order](#the-order)
- [The steps](#the-steps)
- [How we prove it](#how-we-prove-it)
- [In the window](#in-the-window)
- [The edge along the track](#the-edge-along-the-track)
- [Where the code goes](#where-the-code-goes)
- [Risks](#risks)
- [Decisions](#decisions)
- [Sources](#sources)

## What it is for

**The question is: will this link work, and if not, what do I change?** A designer who has to sign off a channel needs numbers held against limits. Pictures of fields and waveforms explain those numbers and never replace them.

| Kind of signal | What people need to know | Step |
|---|---|---|
| Any line or pair | Loss, reflection, crosstalk, skew and mode conversion against frequency; impedance along the way | 6 |
| Fast serial links (Ethernet, PCIe, USB) | Pass or fail by the standard's own method, with the margin | 7 |
| Slower lines (clocks, SPI, memory control) | Ringing, overshoot, edge timing, and which resistor mends it | 8 |
| Memory buses (DDR4 and later) | Eye and timing of each byte lane | Later |

A review of the layout comes before all of these, as it needs no driver, no standard and no 3D solver: see [the order](#the-order).

**Not in this plan:** radiated emissions, antennas, and what happens inside a chip.

## What we promise

"Not an approximation" cannot mean "exact", for any tool. The best published work shows where the limit is. Marin and Shlepnev (2018) built a 20-layer board, measured it, cut it open and compared:

- With the shape **as drawn**, impedance was about 3 Ω off for single microstrips and 6 Ω for pairs. They call that not good enough even below 10 GHz.
- With the **laminate maker's table values**, loss was useless above about 3 GHz.
- With the **real shape and identified materials**, it agreed up to about 30 GHz, and the height of a 30 Gbps eye was 7 % off.

So the maths is only half of it. These are the rules:

1. **Field equations, no rules of thumb.** Even stretches of line are solved in 2D, and everything else in 3D. A formula may be used where a test shows how far it is from the field solution.
2. **Every figure has a range.** It holds the error of the solver, which we measure, and the spread of the made board, which its maker states.
3. **No silent guess.** A missing input is named. If it could change the verdict, there is no verdict.
4. **A stated top frequency.** Each result says how high it holds, and why.
5. **The standard's own method, checked against the standard's own code.** We do not make up a score.
6. **Everything can be taken elsewhere.** Any result goes out as a Touchstone file, so that an engineer can check it in a tool they trust.

**The three verdicts:** *passes*, *fails*, and *cannot tell* with what is missing. A channel passes only if the worst end of its range passes.

## Where we are

Working and tested: impedance, delay, loss and coupling of any cross-section, and a net followed along a real board. Against Polar's solver it is within 0.09 % on nine pairs, and 0.5 % off the one line we have a measurement of. The range of a line over boards as made, from published tolerances, is there too (step 9, for lines only).

What the code takes for granted today, and what replaces it:

| Today | Why it is not good enough | Step |
|---|---|---|
| Dielectric constant is the same at every frequency, unless the stackup asks for the Djordjevic-Sarkar model | KiCad does the same where a board says nothing, so most boards still get a constant. It falls about 3 % for each tenfold. A constant with loss also breaks cause and effect, so an answer can come before its signal | 1 |
| Copper is smooth unless Rz is typed on the layer stack page, as KiCad has no word for it | Loss reads low where nobody types it, and the answer says so | 1 |
| The crosstalk check takes every conductor in the cut and other layers with no plane between, but the Simulate view's own figure is still the nearest neighbour at the section | The two can disagree; tracks that cross are in neither | 3 |
| Every filled area counts as a way back, joined to ground or not | Hides a broken return path | 3 |
| Vias, pads, bends and gaps in planes are left out | They reflect and leak, and nothing shows it | 5 |
| A pin without an IBIS model drives through a resistance with a straight rise, and loads as a resistance and a capacitance ([the edge along the track](#the-edge-along-the-track)) | Real ones are not that simple, and an IBIS file says how they are. Pins with a model use it | 8 |
| KiCad 11's `net_chains` are not used | The board already says it, and we do not listen | 4 |

## How it works

```
board + stackup + setup
        │
   the path (4) ── pin to pin, through series parts
        │
     cutting it ───────────────┐
        │                      │
  even stretches          everything else
  2D solver (1, 3)        3D solver (5)
        │                      │
        └──── S-parameters (2) ┴──── files of parts, connectors, packages
                    │
             the whole channel (6) ───→ Touchstone file
              │              │
       limits, COM,      drivers and
       eye (7)           waveforms (8)
              │              │
              └─ range over the made board (9) ─→ verdict
```

The numbers are the steps below.

### Why it is cut in pieces

Solving a whole 200 mm link in 3D wastes most of the work on straight track, which the 2D solver answers better and in milliseconds. Cutting is sound **as long as nothing but the wave on the line crosses the cut**. That holds when the field around a via stays near it, and stops holding when it leaks between the planes. In the published boards this set the limit: about 30 GHz, with ground vias 1.35 mm away, which is a quarter of a wavelength there.

So Kestrel does not assume it. For each block it checks:

1. **Leak.** The power that goes in and neither comes out at a port nor turns to heat has escaped into the planes. The frequency where this passes a set share is the block's top frequency.
2. **Size.** The block is solved again, larger. If the answer moves by more than the error allowed, it was too small.
3. **Neighbours.** Two blocks whose fields meet become one.

A via whose return current has no ground via near it is not local at any useful frequency. Kestrel then says so, points at the place, and gives no verdict above that frequency. This finding is worth more to a designer than a number.

### The 3D solver

**Choice: [NGSolve](https://ngsolve.org), run as a separate program.** It was only our referee at first. The trial of step 0 made it the choice. We do not write our own.

| | NGSolve 6.2 | Palace 0.20 | openEMS 0.37 |
|---|---|---|---|
| Method | Finite elements, by frequency | Finite elements, by frequency | Finite differences, over time |
| Ready-made for macOS, Linux and Windows | **Yes, by its makers** | Only a package by one person | Windows only |
| Download on macOS, with its mesher | about 75 MB, and Python | 58 MB | Built from source |
| Elements that shrink towards edges | **Yes, and it needs them** | Refines its own mesh by estimated error | By hand |
| Ports, causal laminate, rough copper, sweep over frequency | We write them | Mostly built in. Rough copper not found | In part |
| Licence | LGPL-2.1, with a GPL solver built in | Apache-2.0 | GPL-3.0 |

What speaks for Palace is that more of it is ready. What speaks for NGSolve is that its makers build it for all three systems (we have run it on macOS only), that it meshes by itself, and has been held against the truth by us. A small own solver by Yee's method, in our tests, is the second opinion.

### From frequency to time

- **A linear channel** (serial links): S-parameters give the answer to one bit, and from that come the worst case and the odds of an error (Casper, 2002). That reaches errors far too rare to find by running bits one by one.
- **Real drivers** (slower lines): the channel stays linear and only its ends are not. At each time step the waves coming back are known from the past, so what is left is one small equation for each pin. This is far smaller than a circuit simulator, and ngspice is the check on it.

Both need data that is **causal, passive and reciprocal**. Triverio and others (2007) trace failures of such simulations back to data that is not. So each block's S-parameters are fitted with a rational function that has these properties by construction, and the misfit is part of the stated error.

## What has to be known

| Input | Where from | Without it |
|---|---|---|
| Layer thickness, dielectric constant, loss | KiCad's stackup | Nothing can be solved, as today |
| The frequency those two were given at | KiCad 11's `spec_frequency`, else asked | Range covers 1 to 10 GHz |
| Roughness (Rz) of both sides of each foil | The foil's data sheet, typed once for each stackup | Range covers smooth to standard foil |
| Real track shape: etch, copper after plating | The board maker | Today's 20 % taper, marked as assumed |
| Spread of width, thickness, constant and drill | The board maker's stated tolerance | No verdict, only the middle figure |
| Chip package | IBIS file, or S-parameters from the maker | Channel ends at the pads, and says so |
| Drivers and receivers | IBIS file | Loss and reflection only, no waveform |
| Connectors, capacitors, chokes | Touchstone file from their maker | A capacitor in the path is asked for; a connector gives *cannot tell* |
| Which standard, which speed | Net class or pair, set by the designer | Figures without a verdict |

**A guess only stops a verdict if it could change it.** Kestrel tries both ends of what a missing input could be. On a short, slow link the roughness of the copper hardly moves the result, and then nobody is asked. On a long, fast one it can decide, and then it is asked for by name.

KiCad files hold the stackup, the signal chains and the `Sim.*` fields that point at IBIS files. Roughness, tolerances and standards have no place there, so they go in the project's setup file beside the ones for power and heat. Stackups with these figures filled in can be saved and used again, since a designer uses the same maker for years.

## The order

Three releases, each useful by itself:

| | Release | What a designer gets | Steps |
|---|---|---|---|
| 1 | **Signal review** | A list of places on the board where a signal is harmed, with what to do: no way back for its current, a layer change that loses power between the planes, impedance off its target, skew, crosstalk | R, 1, 3 |
| 2 | **Waveforms** | Ringing, overshoot and which resistor mends it | 2, 4, 8 |
| 3 | **Channel sign-off** | Vias in 3D, the whole channel, and the verdict of the standard | 0, 5, 6, 7, 9, 10 |

**The rule for stopping.** If a result cannot be shown to be right against something outside Kestrel, it does not go in the window. If that holds for a whole step, the step stops and we say so. A review never says that a link passes.

## The steps

Each ends with a test against something outside Kestrel, and nothing shows in the window before its test passes. Sizes compare the steps with each other and are a judgement.

### Step R: signal review (medium): first release

1. **Layer changes.** What a signal's edge loses between two planes where its ground vias are missing or too far. The method, its proof and where it ends are in [RETURN_PATHS.md](RETURN_PATHS.md). *Built and checked. Signals in the Simulate view lists the findings and rings them on the board. Still to come: ways back from one supply to another through capacitors, which is why it cannot tell of about four in ten changes on dense boards, and what would mend each finding.*
2. **Broken ways back** along a track: planes that end, slots, and copper that is joined to nothing. *Built as lengths: Ground in the Simulate view lists the cuts of the ground layer and how much further each return current goes round them ([SIMULATION.md](SIMULATION.md#how-whole-the-ground-is)). Still to come: what a detour does to the edge.*
3. **Impedance, skew and crosstalk** from the 2D solver that exists, as findings instead of tables.
4. **Which signals are fast** is set as a protocol on a net or a net class, from the built-in list or the user's own. Where nothing is set it is guessed from names and pins, and marked as a guess. *Built. The figure for each kind of link and its source are in [RETURN_PATHS.md](RETURN_PATHS.md).*
5. Each finding says where, how much, how sure, and what would mend it. The figure decides the order, and never a fixed distance.

**Outside truth:** NGSolve in 3D for every kind of layer change that a finding may speak of.
**Done when:** on the seven demo boards an experienced designer agrees with nine of ten findings (**target**). A finding that nobody would act on counts as wrong.

### Step 0: prove the 3D solver (done but for the last list)

The trial of 24 and 25 December 2026, on a MacBook held to four cores. The scripts are in `crates/sim/tests/return_path`.

| Case | Against | Target | Found |
|---|---|---|---|
| Coaxial line with a lossy plug, to 40 GHz | The exact answer | 0.1 % | **0.002 %** |
| Real via, single and as a pair, 2 to 20 GHz: what gets through | Yee's method | 0.1 dB | **0.016 dB** |
| The same: what is reflected | Yee's method | 1 dB | **0.15 dB** |
| Vias between two planes, eight layouts | Our series | None set | **0.0005** in any S-parameter |
| Microstrip, impedance in a box | 2D electrostatics | 0.5 % | **0.25 %**, before the cure for edges |
| Kestrel's own 2D solver, the same line without a box | 2D electrostatics | None set | **0.15 %**, and 0.12 % in delay |

A real via takes about 25 to 50 seconds for each frequency, with 0.6 to 1.4 million unknowns.

What it taught:

1. **A mesh that no longer moves is not yet right.** With elements of one size the answer looked settled and was up to 2 dB off. Each kind of block needs a second method once.
2. **The box must be large.** Walls 1.6 mm from a microstrip 0.2 mm high moved its impedance by 1.2 % and its delay by 0.8 %.
3. **The area of the metal in the mesh is checked against the drawing**, on every run. Twice a sheet had lost its name, and nothing else said so.

**Still to do:** the thin stripline was only within 0.4 % of its exact answer, with the old elements. Run it on Linux and Windows. Rough copper in the full-wave solver. Reach DC. A sweep over frequency from a few solved points. Whether it ships with its own Python or as a program built from its C++ library.

### Step 1: true materials (small)

1. **Done.** Read `spec_frequency` and `dielectric_model` from KiCad 11 boards, keep them when saving, and set them on the page of the layer stack.
2. **Done.** The Djordjevic-Sarkar model for laminates, ported from KiCad's `dielectric_djordjevic_sarkar.cpp` into `sim/src/impedance/laminate.rs`, with KiCad's band of 1 kHz to 1 THz. It matches scikit-rf to 1e-12, its real part follows from its loss by Kramers and Kronig within 0.001 %, and lines on it are within 0.001 % in impedance and delay and 0.11 % in dielectric loss of the same line solved again at each frequency, from 10 MHz to 50 GHz. Still open: a table of figures by frequency for laminates with a loss tangent below about 0.01, which the model does not fit well.
3. **Done.** Rough copper by Huray's spheres, with their size from Rz by the cannonball stack (Simonovich, 2015), for each face of the foil by itself. Rz of the upper and lower face of each copper layer is typed on the layer stack page and kept in the `.kestrel` file. The factor matches `crates/sim/tests/roughness.py`, written apart from the crate, to 1e-9 %, and the sphere sizes match Polar's worked example (AP8195). No foil presets yet: none had a source we could check.
4. **Done.** The matching rise in inductance, from the causal form of Huray's model (Dmitriev-Zdorov, Simonovich and Kochikov, 2018, eqs 10 and 14). The inductance follows from the loss by Kramers and Kronig within 0.01 %.
5. Loss from below the skin effect up to 50 GHz in one piece, instead of today's joining formula, which is up to 7 % off below 100 MHz.

**Outside truth:** KiCad's and scikit-rf's figures for the laminate; the published CMP-28 stripline (Isola FR408HR, Rz of both sides given, measured to 50 GHz); our filament model.
**Done when:** loss of that stripline is within 5 % and delay within 0.5 % of the published measurement, from the published inputs alone (**target**).
**Where it stands:** with the laminate figures of Simonovich 2019 (table 1) loss is within −3.0 to +2.5 % from 5 to 40 GHz, but delay is 1.0 to 1.1 % short. With those of 2018 loss is 1.1 to 6.7 % low and delay 1.2 to 1.3 % short. The measured curves were read off the published figures, to about ±0.15 dB. The delay target is not met. The likely cause is the laminate's constant, which Simonovich corrects for in his DesignCon 2017 paper; that correction is not built, and nothing was tuned to fit.
**Shows at once:** the loss and delay figures that are in the window now get better.

### Step 2: networks (medium)

The language that all later steps speak.

1. S-parameters with any number of ports, and joining them in any arrangement, so that branches and stubs work and not only chains.
2. Between single lines and pairs (mixed mode), and to another reference impedance.
3. Reading and writing Touchstone 1 and 2. Files from outside are often damaged or mislabelled, so each gets a report and never a crash.
4. The quality checks of IEEE 370: passive, reciprocal, causal.
5. The rational fit, and the way from there to steps and pulses.

**Outside truth:** the IEEE 370 code and its test files (BSD-3-Clause), and scikit-rf (BSD-3-Clause).
**Done when:** joining and converting agree with scikit-rf to 9 digits, and the quality figures with the IEEE code to 3, on all of the test files we may use.

### Step 3: lines as they really run (medium)

1. A stretch of track as S-parameters, with every conductor in the cut as a line of its own, instead of the pair and one neighbour.
2. Neighbours on other layers, wherever no plane lies between.
3. A line beside itself. In a tuning meander the next bend couples to the last one and the signal takes a short cut, so the delay is less than the length says.
4. True return paths. A plane only counts if it is joined to the ground of the driver and the receiver. A power plane counts through its capacitors. Crossing a gap makes a block for step 5.

**Outside truth:** three coupled lines from the literature, already in our tests; a meander and a pair of crossing layers in NGSolve and by Yee's method.
**Done when:** S-parameters of four test lines agree with the 3D solvers within 0.05 dB and 0.5° for each 10 mm up to 20 GHz (**target**).

### Step 4: the path from pin to pin (medium)

1. A signal as its own thing in `model`: from one pad to another, through series parts, with branches. [PLAN.md](PLAN.md#what-the-model-must-hold-from-the-start) asked for this from the start, and length rules need it too.
2. Read KiCad 11's `net_chains`. Where there are none, find the path through parts with two pins, and let the designer correct it.
3. Series parts as a file from their maker, or as resistance, inductance and capacitance.
4. Where each piece begins and ends: which stretch is a line, and which place needs a block.

**Outside truth:** paths of the PCIe, USB and Ethernet links on the demo boards, checked by eye against the schematic.
**Done when:** every pair on CM5 Minima and the Jetson baseboard is followed from chip to connector, or Kestrel says at which pad it stopped and why.

### Step 5: vias and the like in 3D (large, the hardest)

1. Cut the block out of the board: real pads, holes, plating, openings in planes, ground vias, solder mask. Back-drilled and blind vias as they are.
2. Turn it into a mesh, and run the solver in the background with progress, a stop button and a limit on memory.
3. Fit the answers and join them to DC, where 3D solvers of this kind lose their footing. The resistance there comes from our own copper solver.
4. The three checks for leak, size and neighbours.
5. Keep every answer under a key made of its shape and materials. The same via appears a hundred times on a board, and is solved once.
6. In the same way: the pads of a capacitor, a sharp bend, a gap in a plane, a connector's launch, the break-out under a BGA with all its neighbours.

**Outside truth:** exact cases, then NGSolve against Yee's method on a set of twelve blocks, then the measured boards.
**Done when:** on all twelve, the two solvers differ by less than 0.1 dB in what passes and 1 dB in what reflects above −30 dB, up to each block's stated top frequency (**target**). Blocks that cannot do this are listed with the reason.

### Step 6: the whole channel (medium)

1. Join lines, blocks, parts and packages into one network, with the neighbours that disturb it.
2. The figures: insertion loss, return loss, crosstalk at the near and far end and its sum, mode conversion, skew, delay.
3. Impedance along the way as a step would see it (TDR), tied to the place on the board.
4. **What costs the most.** Each piece is swapped for a perfect one and the channel is worked out again. The difference is that piece's share, and the list says where to work first.
5. Limit lines that a designer can type or load, with their source.
6. Export as Touchstone, with every assumption written in its header.

**Outside truth:** three short links solved whole in 3D; Antmicro's board with its measurements.
**Done when:** the joined answer is within 0.2 dB and 2° of the whole one up to the stated top frequency (**target**), and the comparison with the measurements is published, good or bad.

### Step 7: the verdict of the standard (medium)

1. **The eye by odds:** pulse response, worst case, then the odds of an error for each point in the eye, with crosstalk, jitter and noise. Two levels first, then four (PAM4).
2. **Channel Operating Margin** for Ethernet. The IEEE's own code is open since 2025 under BSD-3-Clause, with its settings for each kind of link, so it can be ported and checked.
3. **Others as data and not as code:** limits in loss, reflection and crosstalk for a standard are a small file that names the clause of each figure. We ship those whose terms allow it, and anyone can add their own.

**Outside truth:** the IEEE code, or its verified port SiCoPR, on public channels from the 802.3 working groups.
**Done when:** COM agrees to 0.01 dB on at least 20 of those channels with the same settings (**target**).

| Standard | Can we read it? | Can we check ourselves? |
|---|---|---|
| Ethernet (IEEE 802.3) | Free six months after it is published | Yes, open code and open channels |
| USB | To check | USB-IF has free tools; terms to check |
| PCI Express | Members of PCI-SIG | Its simulator SeaSim; terms to check |
| DDR (JEDEC) | To check | No open reference known |
| HDMI | To check | No open reference known |

### Step 8: real drivers and waveforms (large, done for single nets)

1. Read IBIS files. KiCad's reader (`ibis_parser.cpp`, BSD-3-Clause) can be ported. The IBIS Open Forum's own checker is a free download, and its verdict on a file must match ours.
2. Drivers with their rise and fall tables, clamps, package and all three corners; inputs with their termination.
3. The time steps described above, for one line and for its neighbours.
4. Overshoot, ringing, crossing times and slew at the receiver, against its own limits.
5. **Which resistor?** Try the values of the usual series and show what each does.

**Outside truth:** the waveforms that IBIS files hold for a known load; ngspice through KiCad's own translation of the same file.
**Done when:** ten files from five makers give back their own waveforms within 2 % of the swing, and ngspice within 1 % on five boards (**target**).
**Known limit:** IBIS does not follow how noise on the supply shifts an edge (Ding and others, 2021). The result says so.

**Where it is:** built for one net at a time, with what was measured under [IBIS models](#ibis-models). The driver's own waveforms come back within 2 % on 11 of 12 files from six makers, and KiCad's kibis in ngspice agrees within 0.13 % on four chips and three lines, but within 1.8 % on the fifth: we have three boards' worth of lines, not five boards. Neighbours, pairs and files of IBIS 5 and later are not done.

### Step 9: the range over the made board (medium)

1. How much each input moves the result, found by changing one at a time.
2. From that and the maker's tolerances, the spread. Corners first, then random boards, to see whether the two agree.
3. The solver's own error, added on: grid, cuts, blocks, fit.
4. The verdict, by the worst end.

**Done when:** on a channel small enough to solve 1,000 times in full, the quick range covers 99 % of the results and is less than 1.5 times as wide (**target**).

**Built for lines** (`sim/src/impedance/spread`), shown at the cut in *Signals* as *As made*. How, its sources and its checks are in [SIMULATION.md](SIMULATION.md#over-made-boards). On three lines against 1,000 boards each, solved in full, the quick range of impedance, delay and loss held 99.3 to 99.8 % of them and was 1.10 to 1.25 times as wide. Still to do: vias and the whole channel (steps 5 and 6), and the tolerances of the user's own board maker.

### Step 10: while you draw (medium)

1. At the pointer: impedance, delay and skew so far, and coupling to the nearest neighbour. From 2D, which already takes 0.6 to 10 ms for a line.
2. Vias from the store of solved ones. A new shape is solved in the background and marked until it is there.
3. A via planner: pick the layers and the target, see what the opening and the ground vias do, and place the one you like. It fills the store before routing starts.
4. The margin of the channel, brought up to date after each edit, for the pieces that changed.

**Done when:** a change to a track in a solved channel shows its new margin within a second (**target**).

### Later

- **DDR4 and DDR5**, after step 8. A whole byte lane, with timing. DDR5 also needs equalisers.
- **IBIS-AMI**, the makers' own models of receivers. They are programs for Windows and Linux (`.dll`, `.so`) and do not run on a Mac. Running one means running a stranger's code, so it needs its own process and a clear question first. Until then, the standard's reference receiver is used.
- **Supply and signals together**, once the impedance of the power network is there.

### What waits for what

```
0 trial ───────────────→ 5 blocks ─┐
1 materials → 3 lines ─────────────┤
2 networks ────────────────────────┼→ 6 channel → 7 verdict → 9 range → 10 live
4 path ────────────────────────────┘       └────→ 8 drivers
```

Steps 0, 1, 2 and 4 do not wait for each other. They have no window of their own, so they do not hold up schematics and routing.

## How we prove it

Six kinds of proof. Each result in the window rests on the first four at least.

| | Proof | With what |
|---|---|---|
| 1 | Exact answers | Coaxial line and its joints, parallel plates |
| 2 | Finer grid, larger block | Every solve |
| 3 | Another method | NGSolve against Yee's method against our 2D solver |
| 4 | The official code | IEEE 370, COM |
| 5 | Somebody else's measurement | See below |
| 6 | **Our own board, foretold** | See below |

**Measurements we can get:**

| What | Holds | Terms |
|---|---|---|
| [Antmicro's test board](https://github.com/antmicro/signal-integrity-test-board) and [its measurements](https://github.com/antmicro/gerber2ems) | KiCad board with four layers. Reflection of two stubs and two meanders, 0.2 to 6 GHz | Apache-2.0 |
| [IEEE packaging benchmarks](https://packaging-benchmarks.org) | Laminate extraction (IV) and a field of vias (V). Not seen yet | Registration. CC BY-ND 4.0, so not in our repository |
| CMP-28 kit by Wild River | 27 structures, measured to 50 GHz. Several of the papers below use it | To buy. Price not known |
| 802.3 channels | Measured backplanes and cables, no shape given. For steps 2 and 7 | No licence stated: download in tests, do not copy |

None that we have been able to look into gives a differential via with its shape, its materials and a measurement, all three. So:

**Our own test board.** Six to eight layers from a maker that our users use, in standard and in low-loss laminate. On it: lines of two lengths on outer and inner layers, a stepped line, vias with and without stub, with and without ground vias, a gap in the plane, a meander, a pair beside another, a capacitor, a BGA break-out. Two boards of each, one to be cut open. Measured in a laboratory to at least 20 GHz.

**The prediction is committed to this repository before the boards are measured**, first from the data sheets alone and then with the shape from the cut. Both are published with the board, the files and the errors. Nobody can then say that the model was bent to fit, and other tools can be tested on the same board.

**What we expect:** agreement up to 20 or 30 GHz with known materials, clearly worse from data sheets alone. Marin and Shlepnev write that 40 to 50 GHz "may not even be possible" with usual track widths and low-cost boards.

## In the window

- **It starts from a net.** Pick one and *Signals* shows its path as a chain: line, via, line, capacitor, line, connector. Each link lights up its place on the board.
- **The first line is the verdict** in words, such as "Passes 25GBASE-KR with 1.2 dB to spare" or "Cannot tell: the roughness of L3 is not known".
- **Then what costs the most**, as a short list. A click goes there and says what would help.
- **Then the curves:** loss, reflection, crosstalk, impedance along the way, eye. Limits are drawn in, and the range is a band. Pointing at a place in the impedance curve points at it on the board.
- **It moves, on the board itself.** Play sends one edge down the net, slowed some billion times: the copper is coloured by its voltage, an echo runs back from each place that reflects, and a neighbour lights up by what it picks up. Every frame is the solver's answer at that moment, with the time on show, and nothing is drawn that was not solved. It can be paused and dragged along by hand, and stands still under reduced motion. The field of vias in 3D comes with the channel. *The edge down a single net is built, with a plain driver and plain loads: see [below](#the-edge-along-the-track). Neighbours and pairs are not.*
- **What was assumed** is one click away and goes into every export.
- **Missing inputs** are one list with a box for each, and only those that matter.
- **Nothing old looks new.** An edit marks what it touched as out of date, piece by piece.
- **It can be switched off** as a whole, and the 3D solver by itself. Without it, vias give *cannot tell*.
- **The report** holds the verdict, curves, inputs with their sources, and versions of the solvers, for a design review.

## The edge along the track

In *Simulate*, *Signals*, one net at a time. *Edge along the track* sends one edge from the driver, rising unless an IBIS driver is set to fall, down the copper of the net. The board shows the voltage on the tracks and vias, the chart shows it against time at the driver and at one receiver, and the table gives overshoot, undershoot, delay and settling time at every pin.

### What it is worked out from

| | From | Without it |
|---|---|---|
| Tracks, vias, pads, branches, stubs and loops | The board | |
| Impedance and delay of each stretch of track | The 2D solver of [SIMULATION.md](SIMULATION.md) | A short stretch without a return path takes the figures of the track next to it, and its length is named. With a longer one, nothing is shown |
| Rise time | Typed, or the protocol of the net | 800 ps, as for ordinary logic, marked as assumed |
| The pin that drives | Chosen, or the only pin of type *output* (else the only *tri-state*) in the schematic | Asked for |
| Resistance of the driver | Typed, or its [IBIS model](#ibis-models) | 25 Ω, marked as assumed |
| Resistor in series, right at the driver | Typed | None |
| Resistance and capacitance to ground at each other pin | Typed, and its IBIS model if it has one | Open |

What is typed is kept in the project's setup file, under `signals.drives`.

### Method

1. **Copper to lines.** Tracks are cut where the solver changed its impedance. Copper that touches is one place: the ends of tracks, crossings, pads, vias and small drawn copper. The closest contacts are joined first, and one that would only cut a corner of the same track is left out. Copper drawn twice counts once.
2. **Lines to cells.** Each line is cut into cells that a wave crosses in one step, 1/200 of the rise time from 10 to 90 %. A cell has the inductance *L* and the capacitance *C* of all that lies in it, so its impedance is √(L/C) and its delay √(LC). What is left at the end of a line, shorter than a step, delays the wave by reading it between two steps.
3. **Steps.** At a place where lines of impedance *Z* end, each brings a wave *a*, which is a source of 2*a* behind *Z*. By Kirchhoff's laws the voltage there is *v* = Σ(2*a*/*Z*) / Σ(1/*Z*), and each line takes *v* − *a* away again. The driver is one more source behind its resistance. This is the method of Branin (1967). A capacitance is a resistance of Δt/2C with a current beside it, by the rule of trapezia, as Dommel has it (1969).
4. **The edge** rises as the sum of a bell curve, the same one as in [RETURN_PATHS.md](RETURN_PATHS.md).
5. **The end.** It stops when no place has been more than 1 % of the driver's step away from its final level for two rise times and the time down all lines and back. If that takes too much work it stops earlier and says *still ringing*. The figures are read from the whole of it. The chart and the board show at most eight times the longest delay and the rise time, as the way there would be over in a blink otherwise.

**The figures** are shares of the settled level. Overshoot is the peak above it. Undershoot is the lowest point below it after it was first reached. Delay is from the middle of the driver's own edge to 50 % at the pin. Settled is when it comes within 10 % for good.

### Checks

Against exact answers, with the largest difference at any moment as a share of the driver's step:

| Case | Difference |
|---|---|
| Matched line | 0.0006 % |
| Open end behind 10, 25 and 120 Ω, all echoes | 0.0028 % |
| Shorted end | 0.0008 % |
| Step in impedance | 0.0008 % |
| Stub | 0.0006 % |
| Junction of three lines | 0.0008 % |
| Capacitance at the end | 0.0008 % |

**Against ngspice** with its lossless lines (element T), on real nets of KiCad's Tiny Tapeout demo board, as cut by the solver, at 300 ps:

| Net | At the pins | Largest difference |
|---|---|---|
| `out0`, 5 pins, 6 lines | Open | 0.007 % |
| `out0` | 60 Ω on one, 5 pF on another | 0.005 % |
| `out4`, 6 pins, 9 lines | Open | 0.010 % |
| `in3`, 6 pins, 7 lines, 13 to 175 Ω | Open | 0.062 % |

Since the copper's resistance came in, ngspice takes its lossy line (LTRA) for each stretch with resistance. Open at the pins, that gave 0.0023 % on `out0`, 0.0039 % on `out4` and 0.073 % on `in3`. The case with loads on `out0` wasn't finished: ngspice ran for over half an hour on parts of 0.2 ps.

Over the first 6 ns, at every pin. The impedances are the same on both sides, so this proves the waves and not the solver, which has [its own checks](SIMULATION.md).

**Half the step** moves the voltage at the pins by 0.003 % on `out0`, 0.006 % on `out4`, and 0.11 % on `in3`, whose tracks cross pads of 13 Ω.

**Every net of KiCad's 18 demo boards** was tried with a 1 ns edge. 4 boards have no stackup. On the other 14, 2806 nets were followed and 15 refused for a copper area. 478 more are halves of pairs, which are refused as well. The pins that an edge gets to are those that `ecad-connect` finds, on all of them. A net takes 1 to 13 ms on average, and the slowest took 1.4 s (`+3V3_AON` on the Jetson board), on a busy Apple M4 Pro. The impedance before that takes longer: 0.05 to 0.4 s a net on average, by board.

### What it leaves out

- **Vias** count with their delay only, the height of the barrel at the speed of light in the laminate. They take the impedance of the tracks on both sides. The part of the barrel that goes on below the track, their pads and their openings are not in it. No source gives a figure for these that holds for any via; that needs step 5.
- **Loss in the laminate.** The copper's resistance is in, at the knee of the edge (below); the laminate's is not, so an edge arrives a little fast.
- **Neighbours.** No crosstalk, and nothing of what runs off between the planes at a layer change. The list of layer changes has that.
- **Parts in series.** The edge stays on one net, so it ends at a series resistor as at an open pin. A resistor right at the driver can be typed.
- **Pairs.** The two halves act on each other, and adding up two single tracks would be wrong. They are refused.
- **Nets with a copper area**, or with drawn copper larger than 3 mm. A wave spreads in those, and does not run along them.
- **Edges under 25 ps** from 20 to 80 %, as in the review.
- **Real drivers and receivers**, unless a pin has an IBIS model: see [below](#ibis-models).

A stretch of track without a return path has no impedance. One that a wave crosses in under a sixth of the rise time is bridged, as an edge hardly tells apart what is shorter (Johnson and Graham). It is named under the figures. With a longer one the net is refused, and the panel says how long it is.

Nothing here was compared with a measurement.

### IBIS models

A pin of the net can carry a model from an IBIS file: chosen in *Edge along the track*, *IBIS model*, or read from KiCad's `Sim.Device=IBIS` fields on the symbol, as KiCad's own simulator reads them (`Sim.Library`, `Sim.Name`, `Sim.Ibis.Pin`, `Sim.Ibis.Model`, and the corner from `vcc=` in `Sim.Params`). A model that is chosen is kept under `signals.drives` with the file's path from the project. A file that can't be read is refused with its line and why, and nothing changes. Models, the corner, the edge and the resistor are setup, and like the rest of the signal setup a step back doesn't undo them; only loads are steps of the design. Differential models (`Sim.Ibis.Diff`) are left alone, as pairs are refused.

**Reading.** Ported from KiCad's `ibis_parser.cpp` (BSD-3-Clause), to version 4.2 of the standard: `[Component]`, `[Pin]`, `[Package]`, `[Model]` with its four I-V tables, `[Ramp]`, the V-T waveforms with their fixtures, C_comp, the package's R, L and C by pin or for the whole part, Vinl and Vinh, and typ, min and max. Min and max fall back to typ where they say NA. ibischk 7.2.1 gives the same verdict as ours, pass or error, on 13 maker files and 9 damaged ones.

**The die.** Its current is ku·I(pullup) + kd·I(pulldown) + the clamps, into C_comp. With two waveforms for an edge, ku and kd at each moment come from solving both fixtures together, two equations in two unknowns (Tehrani and others, 1996, as KiCad's kibis does it). Where the two fixtures are too alike to tell apart, one waveform is used with ku + kd = 1, and with no waveform the ramp switches over its dt/0.6. The die, the package and a resistor in series are stepped by the rule of trapezia (Dommel, 1969), with Newton's method kept inside a bracket for the tables that are not smooth.

**A model that contradicts itself.** Before its edge is shown, the driver is sent into the fixture of each of its own waveforms. If it's more than 2 % of the swing off, the panel says by how much and not to rely on the edge.

**The line** is the same as without models, with the copper's resistance in each cell. It comes from the 2D solver at 10 MHz, 100 MHz, 1 GHz and 10 GHz and is taken at the knee of the driver's edge, 0.5 / t(10–90) (Johnson and Graham, 1.1), read between them on scales of ten. The time step comes from the driver's own edge, not the typed rise time, and *Speed* shows that edge as *IBIS driver, ps*.

**At each receiver** with a model: overshoot above the high level, undershoot below the low, when it is past the far threshold for good, and whether it meets Vinl and Vinh: it must pass the far one and never ring back into the band between them (Johnson and Graham, 4.3). Without Vinl and Vinh in the file, 0.8 and 2.0 V are taken. *Try E24 resistors* sends both edges through each resistor in series of the E24 series from 10 to 100 Ω (IEC 60063), and none, and names the one that meets every receiver on both edges with the least delay. A click on a row puts it in *Series R*. *Corner* picks typ, min or max for every model, and *Edge* rising or falling.

**Checks**, with the largest difference at any moment as a share of the swing:

| Case | Difference |
|---|---|
| Each driver into the fixture of each of its own waveforms, 12 files from 6 makers, all corners, both edges | Within 1.25 % on 11 files. Largest: lan8742i 1.25 %, pic16f18324 1.19 %, axp1t14 1.16 %. On ltc6953, 89832u and cdclvc1102 under 0.04 % |
| TI TXU0104, model `output_1p2` | 106 %. Its waveforms into 2 kΩ, written to three figures, make ku swing to −22, and the panel warns of it. The other models of the file are within 2 % |
| Resistive IBIS buffer on a lossless line, against the lattice diagram, with 0, 22 and 75 Ω in series | 0.066, 0.015 and 0.021 % of the supply |
| KiCad 10's kibis translation of max31865, pic16f18324, w25q128 and cdclvc1102 in ngspice, on a 50 Ω line of 1 ns, a 75 Ω line of 0.3 ns, and a lossy 40 Ω line of 2 ns with 5 Ω | Within 0.13 % |
| The same for sn74lvc1g04 | 1.4 to 1.8 %. kibis's own model is 1.17 % from the file's waveform, and ours 0.08 % |

The files were downloaded on 2026-12-31: TI's sn74ls04, sn74lvc1g04, cdclvc1102, TXU0104 and sn74axc1t45 from TI; NXP's axp1t14, Microchip's pic16f18324, lan8742i and 89832u, Analog Devices' ltc6953 and max31865, Winbond's w25q128jvsiq and Spansion's s29gl512n from copies of the makers' files in public repositories. They are not in this repository: the tests that use them are ignored, and read the folders that `ECAD_IBIS` and `ECAD_KIBIS` name. No maker file of IBIS 5 or later was found free to download.

**It leaves out** everything IBIS leaves out. Above all an edge doesn't move with noise on the supply, which can be as large as the jitter that is budgeted (Ding and others, 2021); the panel says so. Also the multi-lingual and AMI parts of later versions, [Driver Schedule], series and differential models, and terminators other than what the receiver's model holds. Receivers without a model stay as typed.

## Where the code goes

| Crate | New? | Holds |
|---|---|---|
| `sim`, module `impedance` | | Laminate and copper by frequency (1), lines as S-parameters (3) |
| `sim`, folder `signals` | | The review (R), the edge along the track (`route`, `waves`), joining it all, figures, limits, COM, eye, waveforms, range (6 to 9). Apart from the other solvers, so that work on them does not collide |
| `sim`, folder `network` | | S-parameters, joining, Touchstone, quality, fit, steps and pulses (2). Knows nothing of boards |
| `sim`, folder `ibis` | | Reading IBIS files, KiCad's `Sim` fields, and a buffer stepped in time (8) |
| `model`, `kicad` | | Signals, `net_chains`, `spec_frequency`, `dielectric_model`, links to model files (1, 4) |
| `connect` | | Finding paths through series parts (4) |
| `blocks` | Yes | Cutting out a block, its mesh, running the 3D solver, the store (5) |
| `app` | | `simulate/signals`, which is there already |

`blocks` is made in step 5 and not before, as it runs other programs. Everything runs without a window. Results go into the setup file only as the last verdict with its date; the solved blocks go into the system's cache and can be deleted at any time.

**Dependencies:** `faer` for complex matrices, as [PLAN.md](PLAN.md#building-blocks) foresees, and `rustfft` for pulses. scikit-rf, Octave, ngspice and SiCoPR are only for our tests and are never shipped.

## Risks

| Risk | What we do |
|---|---|
| NGSolve needs Python and pieces written by us | A separate download. Each piece is tested against an exact case |
| A 3D block takes too long | The store, the via planner, and coarse answers with a wider range first |
| The user does not know roughness or tolerances | Ask only when it matters; keep stackups of makers for reuse; say *cannot tell* |
| Fields that are not local, so that cutting is wrong | The three checks. Report the place, no verdict above it |
| A wrong *passes* | The worst end decides, and the verdict only opens once proofs 1 to 4 pass. For the first release it is labelled as not yet proven by measurement |
| Standards that we may not quote | Limits are data that users can add; we ship none without permission |
| Figures quoted from vendors' own papers | Marked in the sources. Our own board settles it |
| Too much at once | At most two steps in work at a time, and step 6 is useful by itself |

## Decisions

| | Question | Proposal |
|---|---|---|
| 1 | 3D in phase 5 instead of 7? | **Yes**, and [PLAN.md](PLAN.md) says so now. Without vias there is no verdict |
| 2 | Which standard first? **[open]** | Ethernet, as it is the only one whose code and channels are open. Then USB, then PCI Express |
| 3 | 3D solver inside the program or as a download? **[open]** | A download, of about 75 MB on macOS |
| 4 | What comes first? | **The review**, decided 2026-12-24. It helps most boards and needs nothing that is not known |
| 5 | Our own test board? **[open]** | Yes, designed during step 5. Get quotes for boards, cut and measurement first |
| 6 | Join PCI-SIG? **[open]** | Not before step 7 works for Ethernet. The fee is said to be $5,000 a year |

## Sources

Read for this plan, on 2026-12-24:

- M. Marin and Y. Shlepnev, [40 GHz PCB interconnect validation: expectations vs reality](https://www.signalintegrityjournal.com/articles/1002-ghz-pcb-interconnect-validation-expectations-vs-reality), 2018. Shlepnev sells the tool that was used.
- Y. Shlepnev, [How to validate interconnect analysis software for 28 Gbps data links](https://www.ibis.org/summits/jan15/shlepnev.pdf), 2015. Same remark.
- Y. Shlepnev, [Decompositional electromagnetic analysis](https://www.signalintegrityjournal.com/articles/3933-advancing-digital-interconnect-design-with-decompositional-electromagnetic-analysis). Cutting into pieces, and where it ends. Same remark.
- [A causal conductor roughness model](https://www.signalintegrityjournal.com/articles/999-a-causal-conductor-roughnass-model-and-its-effect-on-transmission-line-characteristics), 2018.
- L. Simonovich, [Conductor roughness by the cannonball stack](https://www.polarinstruments.com/support/si/AP8203.pdf), 2015.
- B. Casper, M. Haycock and R. Mooney, [An accurate and efficient analysis method for multi-Gb/s chip-to-chip signaling schemes](https://people.engr.tamu.edu/spalermo/ecen689/link_modeling_pda_casper_vlsi_2002.pdf), 2002.
- Y. Ding and others, [Power supply induced jitter for IBIS models](https://www.ibis.org/summits/aug21a/ding.pdf), 2021.
- [IEEE 370 code](https://opensource.ieee.org/elec-char/ieee-370), [COM code](https://opensource.ieee.org/802-com/com_code) and [SiCoPR](https://github.com/tbermen/SiCoPR), each with its licence.
- [NGSolve](https://ngsolve.org) 6.2.2608: its packages, their sizes and licences.
- [Palace](https://awslabs.github.io/palace/stable) 0.20: its guide to boundaries, materials and installation.
- F. H. Branin, *Transient analysis of lossless transmission lines*, Proc. IEEE 55, 1967; H. W. Dommel, *Digital computer solution of electromagnetic transients in single- and multiphase networks*, IEEE Trans. PAS-88, 1969; H. Johnson and M. Graham, *High-Speed Digital Design*, 1993, section 1.3. Named for the edge along the track from memory of their content, not read again. The equations are derived above and checked against exact answers.
- KiCad's `ibis_parser.cpp` and `kibis.cpp` at `master`, read on 2026-12-31: the reader is ported from the first, and the switching coefficients follow the second. The IBIS Open Forum's specification 7.2 and its checker ibischk 7.2.1. B. Tehrani and others, *Accurate IBIS modelling using two waveforms*, ECTC 1996, as kibis names it; the paper itself was not read. IEC 60063 for the E24 series.
- KiCad's source at 11.0.0-rc1: `dielectric_djordjevic_sarkar`, `board_stackup.cpp`, `net_chains`, `kibis`. Read again on 2026-12-30 at `master`, with its tests `test_djordjevic_sarkar.cpp` and the parser and writer of `spec_frequency` and `dielectric_model`.
- scikit-rf 1.9.0, `skrf/media/definedAEpTandZ0.py` and `mline.py`: the same model, as the outside check of ours (`crates/sim/tests/laminate.py`).

Known only from summaries, and to be read before code rests on them:

- P. Triverio and others, *Stability, causality, and passivity in electrical interconnect models*, IEEE Trans. Advanced Packaging 30, 2007.
- A. R. Djordjevic and others, *Wideband frequency-domain characterization of FR-4 and time-domain causality*, IEEE Trans. EMC 43, 2001. Behind a paywall. Its equations (8) to (11) are cited as KiCad and scikit-rf number them, and the code is checked against scikit-rf and Kramers and Kronig instead.
- B. Gustavsen and A. Semlyen, *Rational approximation of frequency domain responses by vector fitting*, IEEE Trans. Power Delivery 14, 1999.
- J. E. Schutt-Aine and R. Mittra, *Scattering parameter transient analysis of transmission lines loaded with nonlinear terminations*, IEEE Trans. MTT 36, 1988. The time steps of step 8.
- IEEE 370-2020, and IEEE 802.3 annexes 93A and 178A.
- The limit of the Djordjevic-Sarkar model at low loss (a patent), and the 5 GHz limit of Hammerstad (several papers).
- The fee of PCI-SIG (Wikipedia).
