# Architecture

How the code is laid out, and where to find each part of the app. What is planned and why is in [PLAN.md](PLAN.md); the rules for the code are in [AGENTS.md](../AGENTS.md).

## The crates

| Crate | What it does |
|---|---|
| `model` | The design as every other crate sees it: lengths, shapes, boards and sheets. A design is cheap to copy, so work in the background takes a copy. |
| `kicad` | Reads KiCad files into the model, keeps the text as written, and puts changes back without losing anything. |
| `nets` | Works out what joins what in a schematic, under KiCad's names. |
| `step` | Turns the solids in STEP files into coloured triangles. |
| `text` | What the texts of a board say, breaking them into lines, and the strokes of their letters. |
| `render` | Draws boards and sheets with wgpu, flat and in 3D, into any texture. |
| `sim` | Voltage drop, current and heat on the real copper of a board. |
| `canvas` | Shows a wgpu picture inside a GPUI window. |
| `app` | The window: `ecad-app`, the program itself. |
| `connect`, `rules`, `check` | Which copper is joined, what the design rules ask for, and the checks built on both. |
| `fill`, `edit`, `fab` | Filling copper areas, changes with undo, and the files a maker needs. |

A design goes through them in one direction:

```
KiCad files → kicad → model → nets ─→ render → canvas → app
                        │             ↑                  ↑
                        │  STEP files → step             │
                        └──→ sim ────────────────────────┘
```

- `connect` takes the board from `model`, and what it finds goes to `app` in the background once a design is open.
- `check` goes by what `rules` says the project asks for. The app runs it in the background once what is joined is known, and keeps the checked board, so that after a change only what is near it is checked again.
- The app does not use `fill`, `edit` and `fab` yet.
- Engine crates know nothing of the window, so each can be tested without one. Only `app` and `canvas` import GPUI.
- Long work (opening, building a scene, solving, painting results, sorting long tables, finding what is joined, checking) runs away from the interface thread, and the window takes in the answer when it comes.

## Inside the app

`workspace/mod.rs` holds `Workspace`, the state of the window. Each feature is a folder that adds its own methods to `Workspace` and, where it has state, its own struct in it (`Pointer`, `Board3d`, `Simulation`, `TablesPanel` and so on). The `mod.rs` of a folder says what each file in it holds.

Menus, the toolbar, the palette and shortcuts all run a **command** by its id. `commands/run.rs` sends it to the feature that does it, which changes the state and asks for a new frame. `workspace/render.rs` then puts the window together from all the parts.

## Where do I find…

All paths are below `crates/app/src`.

| What you see or do | File |
|---|---|
| **Starting** | |
| The program starts; its name | `main.rs` |
| What the command line accepts | `arguments.rs` |
| The design shown before one is opened | `example/` |
| **Commands** | |
| Every command, its title and keys | `commands/list.rs` |
| What a command does, and when it is grey | `commands/run.rs` |
| What the menus hold | `commands/menus.rs`, `overlays/context_menus.rs` for a right click |
| Shortcuts of Altium, OrCAD and KiCad; pairs of keys | `keys/sets.rs`, `keys/press.rs` |
| **The window** | |
| Title bar, toolbar, status bar, messages | `shell/`, a file for each |
| Moving, joining, folding and resizing panels | `layout/`, with the gaps in `shell/gaps.rs` |
| The panel or drawing under the pointer while it is dragged | `workspace/drag.rs`, `shell/carried.rs` |
| The slide to a new layout | `workspace/motion.rs` |
| **Designs** | |
| Opening, saving and recent files | `workspace/files.rs`, `design/open.rs` |
| Lengths, counts and names that panels show | `design/facts/`, `design/names.rs` |
| What is joined and what is still to route | `design/connections.rs`, worked out by `workspace/connecting.rs` |
| What is selected | `workspace/selection.rs`, `workspace/select.rs` |
| **Drawings** | |
| Which drawing shows where | `workspace/views.rs`, `drawings/panes.rs` |
| Zooming and panning | `drawings/movement.rs`, `drawings/eye.rs` |
| Clicks, boxes and what lights up | `drawings/pointer.rs`, then `pointer.rs` and `look.rs` of the drawing |
| Which layers show, dimming, the selection filter | `drawings/shows.rs` |
| Going from sheet to sheet | `drawings/schematic/sheets.rs` |
| The board in 3D, its cube and its cutting slider | `drawings/board_3d/` |
| **Panels** | |
| Layers; nets, parts and sheets; health | `panels/layers.rs`, `panels/browse.rs`, `panels/health.rs` |
| How much is left to route, in the panels and the status bar | `panels/routing.rs` |
| Properties of what is selected | `panels/properties/` |
| Tables, saving one as CSV, the rules page | `panels/tables/` |
| **Checks** | |
| Running the checks, stopping them, and what a finding holds | `checks/run.rs`, `checks/finding.rs` |
| What the project asks of a design, and what could not be read of it | `design/demands.rs` |
| Going to a finding, next and previous, the gap that is drawn | `checks/choose.rs`, `checks/gap.rs` |
| Marks on the drawings | `checks/marks.rs`, drawn by `flat/flags.rs` in `crates/render/src` |
| The two tables: rows, headings and what stands over them | `panels/tables/found.rs`, `checks/table.rs` |
| How the checks stand, in the health panel and the status bar | `checks/standing.rs` |
| **Simulate** | |
| Supplies and loads, guessed and typed in | `simulate/rails.rs`, `simulate/setup.rs` |
| Running the power and heat solver | `simulate/solver.rs` |
| Colours over the board and their scale | `simulate/picture.rs`, `simulate/scale.rs` |
| Which nets are pairs, and the list of lines | `simulate/signals/pairs.rs` |
| Choosing a line and working out its impedance | `simulate/signals/asking.rs`, `simulate/signals/follow.rs` |
| Whether a line passes, and its worst places | `simulate/signals/judge.rs` |
| Impedance on the board, and marks where the return path is missing | `simulate/signals/squares.rs`, `simulate/signals/marks.rs` |
| The width for a wanted impedance | `simulate/signals/width.rs`, `simulate/panel/width.rs` |
| The figures in the panels | `simulate/panel/` |
| **Over the window** | |
| Palette, list of shortcuts, About | `overlays/palette.rs`, `overlays/shortcuts.rs`, `overlays/about.rs` |
| Small windows under a button: layouts, filter, appearance | `overlays/popovers/` |
| **Looks and settings** | |
| Colours of the window and of layers | `theme/` |
| Buttons, sliders, ticks, icons, text boxes | `widgets/` |
| What is remembered between runs | `settings/mod.rs` |

`scripts/check-file-length.sh` keeps files short: it runs in CI, and lists the ones that are still to be split.
