# Working on this code

Read [docs/PLAN.md](docs/PLAN.md) first. It holds the architecture, the phases and what each must prove.

## Layout

| Crate | Holds | May depend on |
|---|---|---|
| `crates/model` | Board, sheets, geometry. The shape every other crate agrees on. | nothing here |
| `crates/kicad` | Reading and writing KiCad files without losing anything | model, text, dimension, picture |
| `crates/nets` | What joins what in a schematic, and what its texts say | model, text |
| `crates/text` | What the texts of a board say, breaking them into lines, and the strokes and outlines of their letters | model |
| `crates/dimension` | What the dimensions on a board measure, and the lines and texts they are drawn with | model, text |
| `crates/dxf` | Reading DXF drawings into shapes on a board layer | model |
| `crates/step` | Turning the solids in STEP files into coloured triangles, and writing STEP files | nothing here |
| `crates/picture` | Pictures on a sheet, such as logos and photographs: reading their files as KiCad does, their pixels, and turning them | model |
| `crates/render` | Drawing on the GPU with wgpu, 2D and 3D | model, nets, text, step, picture |
| `crates/connect` | Which copper is joined, the ratsnest of what is not, and which layers are ground | model, nets |
| `crates/rules` | What the design rules ask for between two things, and what single nets ask for themselves. All rules in their order, and changing that. The one place that answers it. | model |
| `crates/check` | Design rule checks (`drc`) and electrical rule checks (`erc`), how whole the ground is (`ground`), and what looks unfinished though no rule forbids it (`finish`) | model, nets, connect, rules, sim, spice |
| `crates/fill` | Filling copper areas | model, rules |
| `crates/edit` | Every change to a board or a schematic as a command, with undo | model, rules, nets, dimension, picture |
| `crates/update` | Turning accepted differences from the schematic into one step on the board, and from the board into one step on the schematic | model, nets, check, connect, edit |
| `crates/arrange` | Drawing a readable schematic from parts and what joins them, arranging a sheet that is drawn already, the frames of its blocks, and the block diagram and cover of a project. Its rules are in [docs/SCHEMATIC_STYLE.md](docs/SCHEMATIC_STYLE.md) | model, nets, text, edit |
| `crates/compare` | What changed between an earlier version of a board or schematic and the one now, by uuid. Saving versions of a project in git, and bringing one back | model, kicad, nets, check, edit |
| `crates/route` | Laying tracks and vias, by hand or for many nets at once, with every rule kept | model, rules, connect, edit, fill |
| `crates/place` | Placing the parts of a board by itself, by its rules and by wishes that say what the circuit needs. Placing their names and other texts on the silkscreen | model, text, rules, connect, check, edit |
| `crates/blocks` | Pieces of circuits with their layouts, saved in KiCad's design block format to use again | model, kicad, nets, edit |
| `crates/actions` | The one list of what can be done to a design in one go, such as making a part, drawing a circuit, setting its layers, placing parts or routing nets. The window and the assistant both run it from here. Also drafts: a copy of a schematic and its board with steps of its own | model, kicad, nets, text, rules, connect, edit, fill, route, parts, arrange, check, sim, update, needs, place, make |
| `crates/fab` | Gerber, drill, position and parts list files | model, text |
| `crates/pdf` | PDF drawings of schematics and boards, for sharing and printing | model, nets, text, render, fab, picture |
| `crates/solids` | The board and its parts as a STEP file | model, fab, render, step |
| `crates/panel` | Manufacturing panels of several copies of a board, as a KiCad board | model, kicad, fab |
| `crates/parts` | All symbols and footprints a project can use: the index, the search, whether a part fits together, importing parts, and the library of a project's own that made parts go to | model, kicad, nets |
| `crates/make` | Making footprints from the sizes of a package and symbols from a list of pins, by IPC-7351 and KiCad's library convention, and 3D bodies from the sizes in a drawing | model, kicad, text, nets, edit, parts, render, step |
| `crates/sim` | Power, heat, signals, the inductance of switching loops (`loops`), the impedance of a supply's decoupling (`decoupling`), and an estimate of emissions (`emissions`) | model |
| `crates/spice` | Circuit simulation: the SPICE models of a schematic's parts as KiCad reads them, its SPICE netlist, the five analyses and KiCad's simulator workbook that keeps them, running ngspice and reading its results, and runs of many: sweeps, Monte Carlo and worst case | model, nets |
| `crates/needs` | What a circuit needs of its layout, each need with its source, what the user corrects of that, and how well a placed board meets it. Which switching loops it has, which capacitors decouple each load, and the loop of a signal. What its silkscreen has to say | model, nets, text, connect, sim |
| `crates/assist` | Talking to the agent program installed on this computer, and answering what it asks of our tools. Knows nothing about boards. | nothing here |
| `crates/documents` | Datasheets and application notes: getting them, their text by page, and pictures of pages | nothing here |
| `crates/canvas` | Showing wgpu pictures inside a GPUI window. Knows nothing about boards. | GPUI |
| `crates/app` | The window. Only this crate and `canvas` may import GPUI. | all |

Change `crates/model` only when your own work cannot go on without it, keep the change small, and say so in your report: other people build on it at the same time.

## Structure

Someone new should find any piece of code from the folder and file names alone.

- **One idea in each file, named after that idea.** Aim for under 300 lines. At 400, split it. Tables of data are the only exception.
- **A feature is a folder.** `mod.rs` holds the public types and says in a few lines what the feature does and what each file in it holds. The files beside it hold the parts. Folders go at most two deep below `src`.
- **`lib.rs` is the map of its crate**: what the crate is for, its modules in reading order, and what it exports. No logic.
- **Reading order in a file**: what it is for, public types, public functions, then the helpers they use.
- **Functions do one thing**, at one level of detail. Aim for under 40 lines.
- **Names are whole words that say what a thing is or does.** One or two letters only for coordinates, short closures and loops of a few lines. No abbreviations that are not in common use by board designers.
- **Private unless used elsewhere.** `pub(crate)` before `pub`. Every `pub` item has a doc comment.
- **State has one owner.** Interface code shows state and asks for changes. What a change means lives in an engine crate, where it can be tested without a window.
- **Every piece of the interface exists once.** Buttons, tabs, rows, headings, menus and floating surfaces are in `crates/app/src/widgets`, and the frame of a window is in `overlays/window.rs`. Look there first. If a piece almost fits, change it there; do not draw a second one.
- **Tests stand beside the code** in a `tests.rs` in the same folder once they pass about 100 lines. Tests of the public interface go in the crate's `tests` folder.
- No `utils`, `helpers`, `common` or `misc`: name what it holds.

## Commits

- Commit after each working step, with one change in each. The first line says what was done, and the text below it why.
- No attribution lines of any kind.

## Pull request titles

GitHub lists the titles in the changelog of each release, so write each one as a line of it. Commits are named the same way.

- Start with a plain verb: Add, Fix, Improve, Change, Remove, Update. Then name the feature or part of the app, as the app itself calls it.
- State the change. Don't describe its effect, tell a story or make a slogan.
- For a fix, name what was wrong.
- It has to make sense to someone who sees only that line. Aim for under 70 characters, with no `feat:` in front. Details go in the description.

| Not | But |
|---|---|
| Let typing replace what is in a box | Change text boxes to select the whole value on click |
| Give the same board the same temperatures every time | Fix heat results differing slightly between runs |
| Say when a newer release is out | Add a notice when a new version is available |
| Judge a line by what an edge of its signal meets | Change the impedance check to account for rise time |

## Rules

- The least code that fully does the job. No option, trait or layer for later. Use the standard library, then a dependency already here, then a new well-kept one.
- Lengths are `i64` nanometres. Arcs stay arcs until something has to be drawn or filled.
- The engine never touches the interface, and long work never runs on the interface thread.
- No `unwrap` or `panic` on anything that comes from a file, the GPU or the system. A damaged file gives an error or a repair that is reported, never a crash.
- `unsafe` needs a `SAFETY` comment.
- Comments say why, in one plain sentence. No banners, no history.
- Text the user sees is short and plain, in sentence case, with British spelling. Write what a board designer would say to a colleague:
  - Use a label and a value, not a sentence: "Rise time, ps: 30", "Source: USB-IF test EL_6".
  - A message says what happened, then what to do: "No outline. Draw one on Edge.Cuts."
  - Use the words of the trade: return path, annular ring, stackup, clearance. Do not describe a thing that has a name.
  - Leave out how the program reached its answer, unless the user has to act on it. Assumptions and sources go in their own row or under Method.
  - Use contractions: "couldn't", "isn't", "can't".
- The product's name appears once, as a constant in `crates/app`.
- Porting from KiCad is allowed (GPLv3 or later). Name the KiCad source file at the top and keep its copyright line. Never copy from Signex or from Altium material.
- Mark a shortcut with a known limit as `// shortcut: <the limit>, <when to upgrade>`.

## Tests

- Anything with a branch, a loop or a formula gets a test that would fail if it were wrong. Prefer checks against an outside truth: `kicad-cli`, an exact answer, a published figure.
- Large files come from `scripts/corpus.sh`, which puts KiCad's demo and test projects in `~/.cache/ecad-corpus` (or `$ECAD_CORPUS`). Tests that need them are `#[ignore]`d, and run with `cargo test --release -- --ignored`. Never copy those files into this repository. The one exception is the example that comes with the app, in `crates/app/example`.
- **Try every feature by hand before you call it done.** Passing tests are not enough. For anything that shows in the window:
  - Build the app from the exact state you hand over and use the feature as a designer would, with real clicks and keys on a copy of a real board. Setting its state from code or a saved setting does not count.
  - Try what it is for, both sides of every limit, input that should be refused, undo, and closing and opening the project again.
  - Take a picture of each state and look at it: nothing cut off, wrapped, cramped or out of line, at the usual panel width, in dark and in light.
  - Do it without the screen, which belongs to whoever uses the Mac: `crates/app/src/by_hand.rs` runs the real window unseen, with clicks, keys and pictures from a script. It says what it cannot try. Open a window on the screen only when asked to.
  - Send input only to the app you started, with your own settings file (`ECAD_SETTINGS`), and quit it afterwards.
  - Fix what you find, add the test that would have caught it, and try again.
  - The report and the pull request say what was tried and what was seen, with the pictures in the report. What was not tried is named. A feature nobody has tried is not merged.
- For an engine without a window, run it on a real board and check its answer against an outside truth.
- Before you finish: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Update the documents a change makes out of date in the same pull request: [docs/PARITY.md](docs/PARITY.md) for what the program can do, `docs/PLAN.md` for what is next, the table of crates above, and the document of the feature.
- Report what you measured and what you did not check. Do not round up.
