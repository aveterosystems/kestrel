# Kestrel: plan

Written 2026-12-23. Items marked **[open]** are not decided. Performance numbers are targets, not measurements.

## What Kestrel is

A fast, clean, cross-platform ECAD tool in Rust. It should match KiCad, feel closer to Altium Designer, and treat simulation of power, heat and signals as a core part of the product.

**Status:** the foundations and the viewer with its simulations are built. The board editor, routing by hand and the schematic editor work, with the gaps that the [README](../README.md) lists. The first builds for others, 0.x, are early ones: see [Production ready](#production-ready) for what 1.0 needs. The [interface mockup](../design/mockup/) was approved on 2026-12-23.

**The way in:** Kestrel opens an existing KiCad project, edits it in place, and saves it so that a teammate on KiCad can carry on. Nobody has to migrate. It also means Kestrel is useful before it is finished, because KiCad can do whatever Kestrel cannot do yet.

**What "at least match KiCad" means here:** the parity table below. The baseline is KiCad 10, with KiCad 11 features added. KiCad 11 is at release candidate, and its developers have estimated a final release around February 2027.

## The landscape

- **KiCad** is the bar and is still moving. Version 10 added design variants, time-domain tuning and a graphical rule editor. Version 11 adds geometric constraints, via stitching, visual diff and merge, and a headless API server.
- **Signex** is the closest competitor: a Rust and wgpu schematic and PCB editor started in April 2026. Looked at again on 2026-12-27, at its version 26.12.2: it has push routing, differential pairs, checks with rules of its own, a 3D view, and Gerber, ODB++ and IPC-2581 files. Simulation and plugins are still planned, and its assistant is only in the paid edition.
  - Its licence (FSL) forbids commercial competing use, so do not copy from it. Each release becomes Apache-2.0 after two years.
  - Its KiCad import is one-way. Kestrel's in-place editing is the main difference.
- **Tools with an agent** are the newest rivals. A design suite in the browser goes from a brief to an order, a studio in the browser lets the user's own agent go from a brief to factory files, a service lays out boards from a finished schematic, and open-source editors and add-ons let coding agents work on KiCad and Altium projects. [PARITY.md](PARITY.md#12-assistant-and-agents) compares what they say they do with ours.
- **LibrePCB and Horizon** are established open-source C++ tools with their own file formats.

"Rust and GPU-accelerated" is therefore not enough to stand out. In-place KiCad editing, a better interface, simulation built into the editor, and an assistant whose work is measured before it is accepted are.

## Decisions

### 1. Licence: GPL-3.0-or-later

Decided 2026-12-23. This mattered most, because it sets how the hardest parts get built.

| | GPL-3.0-or-later (recommended) | Permissive, source-available or closed |
|---|---|---|
| KiCad source (GPLv3+) | Can be ported: router, DRC, zone fill, importers | Must not be read or ported; build from docs and published papers |
| Speed to parity | Much faster | Much slower, mainly the router and importers |
| Business model | Services, hosting, support, paid builds | Also allows closed paid editions |
| Reversible? | Not once KiCad code is in | Can move to GPL later |

GPL fits the parity goal and matches Seam (AGPL) and Porchlight (GPL). KiCad code (GPLv3 or later) can now be ported: say in the file which KiCad file it came from and keep its copyright line. Signex's licence still forbids copying from it.

### 2. File format: KiCad's own files

- Read and write `.kicad_pro`, `.kicad_sch`, `.kicad_pcb`, `.kicad_sym`, `.kicad_mod` and `.kicad_dru` directly.
- Keep every token Kestrel does not understand and write it back unchanged.
- Recover from damaged files, and say what was repaired. KiCad's own `RoyalBlue54L-Feather` demo board has 349 lines with a missing bracket, and KiCad opens it anyway.
- Refuse to save over a file from a newer format version than Kestrel knows. Open it read-only instead.
- Kestrel's internal model is its own.

**A Kestrel project** is a folder with one file of our own, `<name>.kestrel`, beside KiCad's files of the same name.

- **It holds what KiCad has no place for**: today the spans that vias may have, the signal checks, how single nets are routed and what documents and the user say the layout needs, and later simulation setups, electrical rules, review notes and output settings. The schematic and the board stay in KiCad's files alone, so there is never a second copy of a design to keep in step.
- **A KiCad project opens as it is.** The file is written once there is something to keep in it.
- **It is text that works well with Git**: JSON with a version number, always in the same order. What a version does not know, it keeps. A file from a newer version is never written over.
- **It names layers and nets by name**, and parts and tracks by KiCad's own ids.
- Still to come: `<name>.simulation.json` moves into it, New project makes one, and it is what you double-click.

**Our own format for the schematic and board** comes only if something has to change what they are and cannot stand beside them, such as one project with several connected boards. KiCad's files would then be something to open and to export.

### 3. Interface toolkit: GPUI

GPUI 0.3 runs on macOS, Windows, Linux and the web, and `gpui-component` adds docking, tables, charts and over 75 components. Both are Apache-2.0.

**The one gap** is the board canvas. Kestrel needs to draw millions of shapes, and 3D, with its own shaders inside a GPUI window. Checked in the GPUI source on 2026-12-23:

- GPUI has three renderers: Metal on macOS, D3D11 on Windows, wgpu on Linux and the web.
- Its call for showing an externally drawn surface exists on Apple platforms only. Embedding a native view works on macOS only, with a [Windows version open for review](https://github.com/zed-industries/gpui/pull/407).
- [Sharing a texture with a host app](https://github.com/zed-industries/gpui/issues/11) is an open request.

**So the first job in phase 0** is a small GPUI patch that paints a texture Kestrel drew itself, tested on macOS, Windows and Linux with the 85 MB board. Offer it upstream, since others want it too.

**If the patch does not work out**, egui 0.38 already supports custom drawing on every platform, at the cost of more styling work. Only the app crate may import the toolkit, so this choice never reaches the engine.

### 4. Name

The name is Kestrel, since 2026-12-24. It appears in one place in the code, and the crates are called `ecad-*`, so neither files nor crates change with it.

## Architecture

```
app (GPUI shell)         cli (headless)         scripts / plugins / agents
        \                      |                      /
         +------------ commands (one catalogue) -----+
                               |
                   model: board, sheets, nets, rules
                 /        |         |          \
            kicad       check      route       fab
          (files)     (ERC, DRC,  (router)   (Gerber, drill,
                       zone fill)             BOM, PDF, STEP)
                 \             |            /
            sim (power, heat, signals)     render (GPU canvas, 2D and 3D)
                      both read snapshots
```

Create each crate in the phase that first needs it, not up front.

Rules that are expensive to add later, so they hold from the start:

1. **Every edit is a command** with typed parameters. Menus, shortcuts, the palette, the CLI, plugins and agents all use the same catalogue. One command is one undo step.
2. **The document has cheap snapshots.** DRC, zone fill and routing read a snapshot on background threads, so the interface never waits for them.
3. **Integer nanometres, real arcs.** Coordinates are `i64` nm. Arcs stay arcs and are only flattened at the edges (fill, triangulation).
4. **One rules engine.** The router, DRC and zone fill ask the same function for a clearance, so they cannot disagree. A rule area wins, then a value between two classes, then the larger class value.
5. **Derived data is incremental.** Connectivity, ratsnest, DRC and fills update for the changed area only.
6. **Simulation reads the live board.** A solver takes a snapshot, runs in the background, and its result goes stale visibly when the copper it used changes. There is no export or separate simulation project.
7. **No interface code in the engine.** Everything must run headless, which is also how it is tested.

### What the model must hold from the start

These are cheap now and painful to retrofit:

- The stackup is physical: thickness, dielectric constant, loss tangent and copper roughness for each layer.
- A **signal** is separate from a net: a pin-to-pin path that can pass through series parts (Altium calls these xSignals). Length and delay rules attach to signals.
- Parts can carry model references: SPICE, IBIS, Touchstone.
- Rules can express time as well as length.
- A project can hold more than one board.

- Nets can have sources and loads, and parts can have power and thermal figures. KiCad files have no place for these, so they go in a file beside the project.

### Building blocks

| Need | Use | Watch out for |
|---|---|---|
| Interface | `gpui`, `gpui-component` | Pre-1.0: pin versions and expect breaking changes |
| GPU canvas | wgpu | Must share textures with GPUI's Metal and D3D11 renderers; see decision 3 |
| Polygon operations | `i_overlay` or `clipper2-rust`; compare in phase 2 | |
| Spatial index | `rstar` | |
| Writing PDF | `krilla` | |
| Reading PDF | `hayro`, for the pictures and the letters. How letters become rows and columns is ours, in `crates/documents` | Doesn't read scanned pages. They're shown as a picture |
| Sparse maths for the solvers | `faer` | |
| Plugins | `wasmtime` (sandboxed) | |
| STEP and solids | OpenCASCADE through `opencascade` | Large C++ build, LGPL. Keep it in an optional crate. |
| Circuit simulation | ngspice | Mostly BSD, with some LGPL and GPL files |
| Full-wave EM | NGSolve (LGPL-2.1, with GPL parts) | Run as a separate program |
| Autorouting | Our own, in `crates/route` | See [AUTOROUTER.md](AUTOROUTER.md) |
| Placement | Our own, in `crates/place` | See [PLACEMENT.md](PLACEMENT.md) |
| Placing silkscreen texts | Our own, in `crates/place/src/silkscreen` | Annealing over places round each part, after Christensen, Marks and Shieber (ACM Transactions on Graphics 14(3), 1995) |
| Router | Our own | Topola (Rust, MIT) is worth watching but is work in progress |

KiCad's libraries are CC-BY-SA. Kestrel starts by reading the user's installed copy. If we ship them, it must be as a separate package with the same licence and attribution.

## Interface

The reference is the [mockup](../design/mockup/): open `index.html` in a browser. It shows a real KiCad board and schematic, and its power and heat views run a small real solver.

The feel comes from Altium rather than KiCad:

- **Nets light up from where you click**, spreading along the wires and tracks, in the schematic and on the board together. On the schematic that is `Alt`+click: a plain click takes the whole wire, and another one the piece under the pointer.
- **2 and 3 tilt the same view** between flat and 3D. Everything selected stays selected.
- **The layer stack pulls apart** to show how a net moves between layers.
- **The layer panel is the board's real cross-section**, with its thicknesses and materials.
- **Results are painted on the board**, in 2D or 3D, never in a separate report window.

The aim is simpler to approach than Altium and just as capable. Its users are professional PCB designers and electrical engineers, so simplicity never removes a function: it decides when the function appears.

Rules for every screen:

- **What you need follows what you are doing.** Selecting, routing and simulating each fill the right side with their own facts and controls. Of the rest, only the buttons of the panels are always on screen.
- **Two clicks at most** to any fact about the selection. Right-click offers its actions everywhere: canvas, lists and tables. Every such menu has one order: what is done most with the thing, groups named as on the toolbar, copy and delete, and Properties.
- **The health of the board is one list**: work left to route, checks, and simulated power, heat and signals against their limits.

- **One window.** Schematic, board, simulation and library share a selection, and can be split side by side or moved to a second screen (phase 1).
- **One side to start with.** Design, Properties and Simulation are stacked on the right, and the drawing has the rest. Every panel has a button at the edge of the side it is on, those at the bottom in the status bar, and a click opens it or closes it to that button. A side with nothing open takes no more than its slim strip of buttons. Opening one closes the one used longest ago when there is no room for all.
- **The Design panel finds, the tables compare.** It has two tabs. Parts are grouped by sheet, with the main ones first and the many small ones folded away. Nets are grouped by what they are for: left to route, power, pairs, buses. Measurements are in the tables below the drawing, which a group of nets filters.
- **The window is the user's to arrange.** Rounded panels sit apart with small gaps. Drag a panel by its header or its button to another side, drop it on another to make tabs, drag a gap to resize, close it, or hide its button too. Layouts can be named and saved.
- **The canvas comes first.** One key hides both sides. A drawing that is all in view stays so when a panel opens, and one looked at closely stays where it is.
- **Commands live in the menu bar**: the system's own on macOS, the title bar on Windows and Linux. The toolbar holds only drawing tools, and the user picks which. Tools that do a like job share a button, which takes the one used last and opens the rest.
- **One layer at a time without unticking anything.** All, Dim and Only sit above the layer list, and holding a layer shows it alone until let go.
- **Every change of state moves**: panels slide, menus grow from their button, nets light up along the copper. Nothing takes longer than about 300 ms, and the system's reduced-motion setting turns it off.
- **Colours belong to the user**: built-in schemes, or their own tint, accent and colours of the board.
- **One inspector instead of property dialogs.** It edits the selection live, including many items at once, and accepts expressions such as `2.54*3`.
- **Whole features can be switched off.** The assistant, simulation and each checking tool have a switch in settings. Off means gone: no panel, button, menu item, shortcut or background work. The one exception is "Ask the assistant" in the Help menu and the command palette, which leads to the page that says what the assistant does and switches it on. Everything else works the same without them.
- **A setup can be shared.** Layout, toolbar, shortcuts, colours and switches are saved together under a name, and can be exported as one file for a colleague or another computer.
- **Everything is in the command palette**, with its shortcut shown. Altium Designer shortcuts are the default, with OrCAD and KiCad sets to choose from, and any of them can be changed. After the first key of a pair, such as P, Kestrel lists what can follow, so the keys teach themselves.
- **Errors appear as you work**, on the canvas, with the rule that caused them and a suggested fix.
- **Light and dark themes** from one set of design tokens. Status never relies on colour alone.

## Assistant

An optional helper that runs on the user's own AI account. The app is complete without it. How it works and what comes next is in [ASSISTANT.md](ASSISTANT.md).

- **Off until switched on**, by one switch in settings. While it is off, nothing starts, nothing is sent, and no trace of it is on screen.
- **The user's own agent.** Kestrel starts the Claude Code, the Codex or the Antigravity installed on the computer. Others can follow. Signing in happens in that agent. Kestrel never asks for, sees or stores its login. Check each provider's terms again before a release.
- **It works through our tools only.** It reads the design and runs the real checks and simulations (built). Next it proposes edits, through the same list of actions as the menus. It has no way of its own to change a board.
- **Nothing changes unseen.** A proposed edit is drawn on the board to accept or reject, is one undo step, and is checked again afterwards.
- **It says what it shares** before the first message in each project, and a project can be kept private for good.
- **It can arrange the window too**: "give me a layout for routing" uses the same layout, toolbar and colour commands as the user, and is undone the same way.
- **One crate, `crates/assist`.** Only the app knows it, and no engine crate does, so it can be left out of a build.

## Performance targets

Benchmarks are KiCad's two largest demo boards, `jetson-agx-thor-baseboard` (85 MB) and `vme-wren` (70 MB). Record KiCad's own figures on the same machine first.

| | Target |
|---|---|
| Pan and zoom | Never misses a frame: 120 Hz on an M4 Pro, 60 Hz on integrated graphics |
| Open the 85 MB board | Under 2 s to first view |
| Start the app | Under 0.5 s |
| Click to highlighted net | Next frame |
| DRC after one edit | Under 100 ms |
| Full DRC and refill | Faster than KiCad on the same board |
| Voltage drop after changing a load | Under 100 ms on a small board. The mockup's single-threaded JavaScript takes about 1 s for 44,000 cells |

CI fails when a benchmark regresses.

## Simulation

Simulation is the main reason to choose Kestrel over KiCad, so it starts in the first release. Voltage drop and heat only need to *read* a board, which makes them possible long before the editor is finished.

| Stage | What it answers | Method | Phase |
|---|---|---|---|
| DC power | How much voltage reaches each part? Where is current crowding? Which vias are overloaded? | Finite volume on the real copper, all layers, including the ground return | 1 |
| Heat | How hot does each area get, and what does copper or a via array change? | Heat spreading through the layers, with cooling from both faces | 1 |
| Power and heat together | Copper resistance rises with temperature; lost power becomes heat | Repeat the two above until they agree | 1 |
| Impedance | What width and gap give 50 or 90 ohms on this stackup? | 2D field solver on the cross-section | 3 |
| Circuits | Does the circuit work? | ngspice | 4 |
| Signals | Does the link pass its standard, and what costs the most? | 2D and 3D field solutions joined as S-parameters, then the standard's own method | 5 |
| Power network AC | Are there enough capacitors, in the right places? | Plane and capacitor impedance against a target. Built for each load, with copper from the layout; planes of any outline still to do ([SIMULATION.md](SIMULATION.md#decoupling)) | 5 |
| Vias in 3D | What do vias, pads and gaps in planes do at high frequency? | NGSolve, checked against Yee's method | 5 |

Every solver must pass these before users see its results:

1. **Exact cases:** a straight strip, a ring, a uniform heated plate, where the answer is known on paper.
2. **Grid check:** halving the cell size moves the answer by less than a stated amount.
3. **Published or measured cases**, with the error written down.

Each result shows its assumptions beside it. A confident wrong answer is worse than none.

The whole way to signals, step by step with a test for each, is in [SIGNALS.md](SIGNALS.md).

## Phases

Each phase ends with a test, not a date. For scale, Signex took about eight months, with three main committers, to reach a routable board without STEP, IPC-2581, ODB++ or simulation.

The board comes before the schematic because KiCad can still edit schematics on the same project in the meantime. That puts the riskiest work first.

### Phase 0: prove the foundations

Build: KiCad parser and writer, core model, the GPUI texture patch and board canvas, the mockup's main window rebuilt in GPUI, CI on macOS, Windows and Linux.

Done when:
- Every KiCad demo and every installed symbol and footprint (about 15,400 footprints) loads and saves with no loss.
- `kicad-cli` produces the same Gerbers and netlists from the original and the re-saved files, ignoring timestamps.
- The 85 MB board meets the pan and zoom target.
- The canvas works inside GPUI on all three systems. If not, switch to egui here, before anything depends on it.
- The real window has been compared with the mockup and feels right.

### Phase 1: viewer with power and heat simulation (first release)

Schematic and board viewing, layers, search, net highlight, cross-probing, measuring, command palette, menu bar, layouts, colour schemes and shortcut editing, visual comparison of two git versions, the 3D board with cross-section and separated layers, a second window, and the power and heat solvers.

Done when: Kestrel is the nicer way to open and review a KiCad project, and answers power and heat questions KiCad cannot. It never writes to KiCad files, so it is a safe first release.

### Phase 2: board editor

Place, move, rotate, align, group. Route with collision highlighting and walk-around. Vias, zones and fill, net classes, clearance between classes, rule areas, KiCad custom rules, live DRC, allowed errors with a reason, stackup editing, update from schematic with a list of changes to accept. Footprint editor. Gerber, drill, position and BOM output.

Done when: a real board is laid out in Kestrel, manufactured, and works. DRC results match `kicad-cli pcb drc` on the test boards, with every difference explained.

Then the assistant, in wave 2 of "Next step": first answering questions about the open design, then proposing edits.

### Phase 3: serious routing

Push and shove, dragging, differential pairs, length, skew and delay tuning, teardrops, via stitching, multichannel layout, autorouting ([AUTOROUTER.md](AUTOROUTER.md)). The 2D impedance solver sets widths and gaps from the stackup.

Done when: a DDR or USB 3 class board is comfortable to route from start to finish.

### Phase 4: schematic editor

Wires, buses, labels, hierarchy, annotation, symbol editor and libraries, fields table, ERC, variants, design blocks, two-way sync with the board, PDF, circuit simulation with ngspice.

Done when: a full project goes from blank to Gerbers without opening KiCad. This is the first version that can replace it.

### Phase 5: manufacturing and signal integrity

Signal analysis with vias in 3D, by the steps of [SIGNALS.md](SIGNALS.md), and power-network analysis. STEP import and export, IPC-2581, ODB++, IPC-D-356, job sets, panel output, Gerber viewer, database and HTTP libraries.

### Phase 6: close the parity gap

Importers (Altium and Eagle first), calculators, stable plugin API and package manager, everything else in the table.

Done when: every row in the parity table is done or deliberately dropped, with the reason written down.

### Phase 7: towards Altium

1. **System design**: rigid-flex, multi-board assemblies, harnesses.
2. **Lifecycle**: live supplier data, review, releases, collaboration.

## Where Kestrel goes beyond KiCad

Agreed on 2026-12-24, all of it, in this order. Drawing schematics and routing in the window come before it.

1. **Power and heat as you draw.** The voltage drop and the temperature follow while a track is widened or a via added. Currents come from the schematic, and a check says which via or track carries too much. Signals follow on the same path.
2. **Checks to trust.** What KiCad finds is the least Kestrel finds. On top of that: weak return paths, thin necks under high current, too few vias on a power net. Each finding is explained in plain words with a way to mend it, and an accepted one keeps its reason.
3. **Routing.** Push and shove, pairs and length tuning only match KiCad. Beyond it: impedance, current and temperature shown at the pointer, and several tracks laid at once.
4. **Parts and rules.** One place for symbol, footprint, 3D model, stock and price. Footprints made from the sizes in a datasheet and checked against the model. Rules that read like sentences, saved in KiCad's own language.
5. **Review.** Two versions of a board or schematic side by side, with comments. KiCad 11 compares and merges as well, so the comments and what changed in power, heat and checks are what is new. Versions saved in git are there, each with its errors, warnings and voltage drop before and after.

The assistant uses the same checks and solvers to test what it proposes.

## Parity table

This lists areas. [PARITY.md](PARITY.md) goes through them one by one against Altium and KiCad, and says what Kestrel has today, with a count at the top. When a phase starts, expand its rows from the matching chapters of the KiCad manual.

| Area | Includes | Phase |
|---|---|---|
| Files | Project, board, schematic, symbols, footprints, rules, worksheets, embedded files | 0 |
| Viewing | Layers, presets, net colours, selection filter, lasso, cross-probe, ratsnest | 1 |
| Compare and merge | Visual diff, git merge tool (v11) | 1 view, 6 merge |
| Board editing | Move, align, distribute, arrays, groups, locking, swap, geometric constraints (v11) | 2; constraints 6 |
| Graphics | Shapes, booleans, text, tables, dimensions, barcodes, images, DXF and SVG import | 2 basics, 6 rest |
| Zones | Priorities, thermals, hatched fill, islands, rule areas | 2 |
| Vias and holes | Through, blind, buried, micro, padstacks, backdrill, post-machining, IPC-4761 | 2 basics, 5 rest |
| Router | Highlight, walk-around, shove, posture, drag, finish, optimise | 2 and 3 |
| High speed | Pairs, length, skew, delay, tuning profiles | 3 |
| Reuse | Multichannel, design blocks | 3 and 4 |
| DRC | Electrical, manufacturing, courtyard, silkscreen, mask, schematic match, creepage, custom rules, exclusions, suggested fixes | 2, creepage 5 |
| Rule editor | Graphical and text | 2 text, 4 graphical |
| Footprints | Editor, from package sizes, custom pads, net ties, library manager, compare with library | 2 |
| Schematic | Hierarchy, buses, net classes, directives, multi-unit, alternate pins, power symbols | 4 |
| ERC | Pin matrix, severities, exclusions, reports | 4 |
| Symbols | Editor, derived symbols, alternate bodies, database and HTTP libraries | 4, remote 5 |
| Variants and BOM | Variants, fields table, presets, exports | 4 |
| Sync | Schematic to board and back, pin and gate swap, re-annotation | 2 forward, 4 back |
| Fabrication | Gerber, drill, position, IPC-2581, ODB++, IPC-D-356, GenCAD, job sets | 2 and 5 |
| Documents | PDF, SVG, DXF, printing, drawing sheet editor | 4, editor 6 |
| 3D | Viewer, ray-traced images, STEP, GLB, STL, VRML, IDF, 3D PDF | 1 viewer, 5 export, rare formats 6 |
| Gerber viewer | X2 attributes, compare, measure | 5 |
| Simulation | SPICE analyses, plots, tuning, S-parameter Smith chart (v11) | 4, Smith chart 5 |
| Import | Altium, Eagle, Allegro, PADS, CADSTAR, P-CAD, EasyEDA, gEDA, Fabmaster, OrCAD (v11), DipTrace (v11) | 6; use `kicad-cli pcb import` until then |
| Calculators | Track width, via, impedance, spacing, regulators, attenuators | 6 |
| Automation | CLI, API, plugins, package manager | CLI from 0, API 6 |
| Assistant | Optional, on the user's own AI account | questions, reading datasheets, making parts from them, work on the board, and a board from a written brief built; a list of decisions, factory files and jobs side by side to do |
| Projects | Templates, archive, local history (built), git (saving is built), translations | 6 |

## How we know it is right

- **KiCad is the referee.** CI runs `kicad-cli` on the same files and compares DRC, ERC, netlists and rendered Gerbers with Kestrel's.
- **Fuzz the parser**, and test every command as do, undo, compare.
- **Image tests** for the canvas and the interface.
- **Real boards.** From phase 2, each phase ships with a board that was actually made.
- Fetch KiCad's demo projects in CI rather than copying them into the repo, because their licences vary.

## Production ready

Decided on 2026-12-24: Kestrel has to become a tool that a company can trust with its boards. Matching features is not enough. Each line below needs a test or a record that shows it. Builds before that are called early, and say so.

**There today**
- Saving replaces a file in one step, and a copy of unsaved work survives a crash.
- A crash leaves a report on the user's own computer. Nothing is sent unless the user sends it. A crash inside a graphics driver leaves none.
- Every change goes through a pull request with checks on Windows and Linux, and on macOS when GitHub has one free.
- Every six hours, what was merged becomes a [nightly](RELEASING.md#the-nightly), an app beside Kestrel that updates itself, so it's used before it's released.
- Checks, saved files and factory files are compared with KiCad on its demo boards.

**Needed before 1.0**
- **Nothing in a file can crash it.** Every reader is fuzzed, and what it finds becomes a test.
- **It installs like any other program.** Signed packages for macOS, Windows and Linux, with updates that are signed and can be put off.
- **It runs on real machines**: older and built-in graphics, high and low pixel density, two screens, a lost graphics device. It says so plainly when a computer cannot run it.
- **It stays fast.** The times in this plan are measured for each change, and a slower one fails.
- **It holds up over a day**: hours of editing the largest boards with no growth in memory and no lost step in undo.
- **It can be used without a mouse**, and with the system's settings for contrast, text size and less motion.
- **It has a manual**, and every release says what changed.

**Needed before anyone sends a board from it to a factory without KiCad's checks**
- Boards laid out in Kestrel have been made, fitted and measured.
- Factory files have been read by a second program besides KiCad, and accepted by at least two makers.
- Simulated voltage and temperature have been compared with measurements on a real board, with the error published.
- Several designers who did not build it have used it for real work, and what stopped them has been mended.

## Main risks

| Risk | Response |
|---|---|
| Push-and-shove routing is the hardest single part | The GPL route allows a port. Walk-around alone is already useful. |
| Saving damages someone's KiCad project | Phase 0 round-trip gate, preserved unknown data, atomic saves with a backup |
| KiCad 11 changes the format | Support 10 first; open newer files read-only until 11 is final and tested |
| GPUI cannot host the canvas on every system | Tested first in phase 0, with egui as the fallback |
| GPUI is pre-1.0 and changes often | Pin it, keep our patch small, and keep it out of the engine |
| Scope | One phase at a time. The parity table is the only place to add features. |
| Wrong simulation results | Exact, grid and measured checks before release, with assumptions shown next to every result |

## Not in the plan

A web version, mobile versions, real-time collaboration and a native file format.

## Next step

Decided on 2026-12-25: everything below is wanted, in this order. Each item is done when it works in the window, not when it is a menu item. Waves run five or six at a time and never two in the same part of the window.

Apart from the waves, and built: Kestrel's own generic 3D models, made from a package's sizes for any part whose model is missing, so that few boards show bare boxes and no KiCad model stands in. The look is in `design/mockup/generic-models.html`. [MAKING_PARTS.md](MAKING_PARTS.md#3d-models) lists the kinds and counts what is still a block, which is 6 of the 7,324 footprints whose model KiCad 10 doesn't ship. Next: heights from datasheets where they are still assumed.

For any other part, a 3D model is made from the sizes in its drawing, by the assistant or by hand in the footprint editor. That's built too. Next, asked for on 2026-12-27:

- **Make 3D model** in Properties and in the footprint editor, for parts with none and for parts whose general shape is wrong. It sends the question to the assistant. Editing by hand and choosing a file stand beside it.
- A list of the parts on the board without a proper 3D model, missing ones first, then doubtful general shapes with the reason: assumed height, a lead that misses its pad, a body outside the courtyard. It uses what Properties works out already, and one button asks the assistant for all.
- A setting for the assistant, "Make missing 3D models": Ask, Always or Never, with one question for all of them near the end. It counts missing ones only.

Next for layouts: what [LAYOUT_STYLE.md](LAYOUT_STYLE.md) lists as not yet. Those are the rules that placing, routing and pouring go by.

Next for the assistant, as [ASSISTANT.md](ASSISTANT.md#steps) and the limits in [PLACEMENT.md](PLACEMENT.md#limits) have it:

- Buttons and connectors at the edge without being asked.
- Fabrication files as the last stage, and accepting single changes of a proposal.
- Several layouts side by side to choose from, and several jobs at once.
- A run of PCB Gym, to know where it stands against the best published.

Where each stands on 2026-12-28. [PARITY.md](PARITY.md) says what is still missing in each.

| Wave | Built | Still to do |
|---|---|---|
| 1. A board from nothing, dense routing | Copper areas, rule areas, keep-outs and the outline. Push and shove. Footprint editor. PDF and printing. Via protection, vias in pads, microvia rules | |
| 2 | Lines, shapes, text, mounting holes, paste as an array, lasso. Differential pairs. Length tuning. Symbol editor. Footprints from package sizes and symbols from a list of pins. Output sets, IPC-2581, ODB++ and IPC-D-356. The assistant answers questions, reads datasheets, takes layout needs and makes symbols and footprints from them, and proposes work to accept or reject, up to a whole board from a written brief, stage by stage, on two to eight layers. Dimensions | Tuning a signal through series parts, and by delay in the window. |
| 3 | Fan out and BGA escape. Routing the selected nets, or all open ones, by themselves ([AUTOROUTER.md](AUTOROUTER.md)), and several nets together by hand. Pairs laid by themselves and several nets matched in length. Teardrops, stitching, shielding, tidying, smoothing tracks, missing thermal spokes. Variants, and updating the schematic from the board. Return path and crosstalk checks, how whole the ground layer is, and the inductance of switching loops ([SWITCHING_LOOPS.md](SWITCHING_LOOPS.md)) | |
| 4 | Placing test points and marking pads as such, with checks and a list. Marking up the silkscreen from the design ([SILKSCREEN.md](SILKSCREEN.md)). Back drilling. STEP export and panels. Repeating a layout. DXF import. Comparing with an earlier version. Circuit simulation with ngspice: operating point, DC sweep, AC, transient and noise, with a probe on the schematic, sweeps, tuning, Monte Carlo and worst case. Decoupling impedance against a target ([SIMULATION.md](SIMULATION.md#decoupling)). A first estimate of emissions from loops and fast signals against CISPR 32 and FCC, with the magnetic near field and the radiation pattern in 3D ([SIMULATION.md](SIMULATION.md#emissions)) | Circuit simulation beyond its second step ([CIRCUITS.md](CIRCUITS.md)): other analyses, IBIS and S-parameters, measurements. Emissions from cables' common-mode current, conducted emissions, a full-wave solution, and a check against a measured board and a measured near-field scan; planes of any outline for decoupling, eye diagrams |

**Next: edit as Altium and KiCad do.** Decided on 2026-12-26: schematic and layout editing has to match both. Read what both do before building a gesture, and take Altium's way where they differ. In this order:

1. Schematic: built. Wires at 45° and any angle, breaking a wire, repeating the last item, find and replace, and arranging a drawn sheet or the selected parts, in blocks with frames ([SCHEMATIC_STYLE.md](SCHEMATIC_STYLE.md)).
2. Board: built. Parts keep their tracks when moved, and are placed from the selection in the schematic.
3. Tracks: built. Breaking a track, dragging arcs, rounding corners and typing their radius, dimensions, and placing test points.
4. Checks: built. Accepting a violation with a reason, and setting how serious each check is.
5. Repeating a layout and routing several nets together: built, and so are the grouped toolbar and right-click menus, free grids and origins.
6. Sheets: built. Title block, page size, lines and shapes, text boxes, pictures, tables, and blocks to reuse.

All six are built.

**Next: the look of the board, the schematic and the settings.** Decided on 2026-12-28: all of the [mockup](../design/next-look/README.md) goes in, a piece at a time. In this order:

1. While routing: built. Clearance shading, what holds the track and by how much, look-ahead, stripes until a click lays it, the heads-up display and the length gauge.
2. Errors: built. Stripes on the objects at fault, the gap as a dimension, the rule beside the error, and errors grouped when zoomed out.
3. The board: built. Flat copper on charcoal, solid areas, square pads on the screen only, pin and net on one line, layers on vias, and quieter silkscreen.
4. What shows: built. See through, grey and single-tone layers, the net at a glance, net colours in the style the user chooses, and part names by sheet, block, kind or one by one.
5. The schematic: built. Wavy lines under what is wrong, with what to do about it beside the pointer; where labels go on; the rules of pairs beside their wires; power and ground in colours of their own; the whole net under the pointer; and all else faded beside a lit net.
6. Rules: built. The list beside the board with what each rule covers and where it's broken, the clearance grids by class and by object, and which rule holds between two objects.
7. Settings: built. One window for the program and the board, with a search over both, drawings that follow the values, choices as drawings, and figures typed where they are measured.
8. 3D: built. A pale backdrop, copper that shows through the mask, brighter gold, and the names of the same parts as in 2D, floating over them.

Since 2026-12-30 the board is nearer to Altium Designer: yellow silkscreen, grey rings on vias, the next copper layer showing in the gaps in its own colour, a deeper solder mask and gold, and a 3D view that starts straight above the board. That takes the place of the quieter silkscreen, and of vias in the colour of the layer in front. Both are still there as the ready-made colours called Calm, and every colour of the board can be changed.

All eight are built. After that comes the list in "Where Kestrel goes beyond KiCad" from the top. Beside it stand the things that both Altium and KiCad have and Kestrel lacks, listed in [PARITY.md](PARITY.md#where-kestrel-stands).

## Sources

- [KiCad 10 release](https://www.kicad.org/blog/2026/03/Version-10.0.0-Released/), [KiCad 11 RC1](https://www.kicad.org/blog/2026/12/KiCad-Version-11.0.0-Release-Candidate-1-Available/), [v11 feature thread](https://forum.kicad.info/t/post-v10-new-features-and-development-news/66611)
- [KiCad PCB manual](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html), [schematic manual](https://docs.kicad.org/10.0/en/eeschema/eeschema.html), [file formats](https://dev-docs.kicad.org/en/file-formats/)
- [KiCad library licence](https://www.kicad.org/libraries/license/), [KiCad source licences](https://github.com/KiCad/kicad-source-mirror/blob/master/LICENSE.README)
- [Signex](https://github.com/alplabai/signex), [GPUI](https://github.com/zed-industries/gpui), [egui](https://github.com/emilk/egui), [Topola](https://codeberg.org/topola/topola), [Palace](https://github.com/awslabs/palace), [openEMS](https://github.com/thliebig/openEMS), [ngspice](https://github.com/ngspice/ngspice)
- [Altium Power Analyzer](https://www.altium.com/products/extensions/power-analyzer). The rest of the Altium list is from general knowledge; check it against Altium's documentation before relying on it.
