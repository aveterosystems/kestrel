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
| `update` | Turns accepted differences between a board and its schematic into one step of `edit`. |

A design goes through them in one direction:

```
KiCad files → kicad → model → nets ─→ render → canvas → app
                        │             ↑                  ↑
                        │  STEP files → step             │
                        └──→ sim ────────────────────────┘
```

- `connect` takes the board from `model`, and what it finds goes to `app` in the background once a design is open.
- An edit goes from `app` to `edit`, which gives back the board as it is then and a `Change` that says what was touched. `kicad` writes the difference into the file.
- `check` goes by what `rules` says the project asks for. The app runs it in the background once what is joined is known, and keeps the checked board, so that after a change only what is near it is checked again.
- Updating the board from its schematic goes from `check`, which finds what differs, to `update`, which makes a list to accept from it and one command of `edit` out of what was accepted.
- `fab` makes a whole set of files in memory from the board as it was when they were asked for, and only then writes them. The app keeps the sums of what it wrote, so that it asks before it replaces a file that is not from an export.
- The app does not use `fill` yet.
- Engine crates know nothing of the window, so each can be tested without one. Only `app` and `canvas` import GPUI.
- Long work (opening, building a scene, solving, painting results, sorting long tables, finding what is joined, checking, exporting) runs away from the interface thread, and the window takes in the answer when it comes.

## Inside the app

`workspace/mod.rs` holds `Workspace`, the state of the window. Each feature is a folder that adds its own methods to `Workspace` and, where it has state, its own struct in it (`Pointer`, `Board3d`, `Simulation`, `TablesPanel` and so on). The `mod.rs` of a folder says what each file in it holds.

Menus, the toolbar, the palette and shortcuts all run a **command** by its id. `commands/run.rs` sends it to the feature that does it, which changes the state and asks for a new frame. `workspace/render.rs` then puts the window together from all the parts.

### What happens after an edit

`editing/` owns the `History` of the open design, and nothing else changes the board. After each step `Workspace::changed` takes everything along:

1. The design gets the new board at once, and the selection, the lists and the panels go over to its numbers by `Change::follow`.
2. The drawing keeps the scene it has, without what has changed. A small scene of that, a **patch**, goes over it. The same is done for what is being dragged, whose patch only gets another place for each step of the pointer.
3. In the background the facts, the whole scene and the connections to route are worked out again. When nothing has changed meanwhile they take over, and the patch goes.
4. Then the checks of the board go on from their last run, and look again only at what is near the change.
5. Answers of the solver are dropped.

Whatever has to follow edits one day, such as refilled areas, can start from the same `Change`.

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
| Opening and recent files | `workspace/files.rs`, `design/open.rs` |
| Lengths, counts and names that panels show | `design/facts/`, `design/names.rs` |
| What is joined and what is still to route | `design/connections.rs`, worked out by `workspace/connecting.rs` |
| What is selected | `workspace/selection.rs`, `workspace/select.rs` |
| **Editing** | |
| Making a change, undoing it, and what follows it | `editing/steps.rs`, `editing/catch_up.rs` |
| Dragging, pasting, the grid | `editing/carry.rs`, `editing/places.rs` |
| When a command that edits can run, and what it does | `editing/commands.rs` |
| Figures typed in the panel, with units and sums | `editing/boxes.rs`, `editing/amount.rs` |
| Saving, and asking before changes are lost | `editing/saving.rs`, `design/board_file.rs` |
| **Updating the board from its schematic** | |
| Finding what differs, and the window that lists it | `board_update/look.rs`, `board_update/view.rs` |
| What each change means, why one cannot be made, and where new parts go | `sentences.rs`, `obstacle.rs` and `packing.rs` in `crates/update/src` |
| Making the accepted changes as one step | `board_update/make.rs`, worked out by `plan.rs` in `crates/update/src` |
| Noticing that another program has changed the schematic | `board_update/watch.rs`, `design/sheet_files.rs` |
| **Drawings** | |
| Which drawing shows where | `workspace/views.rs`, `drawings/panes.rs` |
| Zooming and panning | `drawings/movement.rs`, `drawings/eye.rs` |
| What of the board is drawn while it changes | `drawings/board/shown.rs`, `drawings/board_3d/follow.rs` |
| Clicks, boxes and what lights up | `drawings/pointer.rs`, then `pointer.rs` and `look.rs` of the drawing |
| Which layers show, dimming, the selection filter | `drawings/shows.rs` |
| Going from sheet to sheet | `drawings/schematic/sheets.rs` |
| The board in 3D, its cube and its cutting slider | `drawings/board_3d/` |
| **Panels** | |
| Layers; nets, parts and sheets; health | `panels/layers.rs`, `panels/browse.rs`, `panels/health.rs` |
| How much is left to route, in the panels and the status bar | `panels/routing.rs` |
| Properties of what is selected | `panels/properties/` |
| Tables, saving one as CSV, the rules page | `panels/tables/` |
| **Export** | |
| The Export window, its folded choices, and what was written | `export/view.rs`, `export/more.rs`, `export/outcome.rs` |
| What to know before files are made | `export/warnings.rs`, `export/unread.rs` for what was not read of the board |
| Making the files, stopping, and asking before others are replaced | `export/run.rs`, `export/places.rs` |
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
