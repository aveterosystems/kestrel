# Architecture

How the code is laid out, and where to find each part of the app. What is planned and why is in [PLAN.md](PLAN.md); the rules for the code are in [AGENTS.md](../AGENTS.md).

## The crates

| Crate | What it does |
|---|---|
| `model` | The design as every other crate sees it: lengths, shapes, boards and sheets. A design is cheap to copy, so work in the background takes a copy. |
| `kicad` | Reads KiCad files into the model, keeps the text as written, and puts changes back without losing anything. |
| `nets` | Works out what joins what in a schematic, under KiCad's names. |
| `step` | Turns the solids in STEP files into coloured triangles. |
| `text` | What the texts of a board say, breaking them into lines, the strokes of KiCad's letters, and the outlines of the letters we draw on schematics. |
| `picture` | Reads the pictures on a sheet, as large as KiCad takes them to be, and turns them. |
| `render` | Draws boards and sheets with wgpu, flat and in 3D, into any texture. |
| `sim` | Voltage drop, current and heat on the real copper of a board. |
| `canvas` | Shows a wgpu picture inside a GPUI window. |
| `app` | The window: `ecad-app`, the program itself. |
| `connect`, `rules`, `check` | Which copper is joined, what the design rules ask for, and the checks built on both. |
| `pdf` | PDF drawings of the schematic and of chosen layers of the board, drawn by `render` and `fab` as the screen and the Gerber files have them. |
| `fill`, `edit`, `fab` | Filling copper areas, changes of boards and schematics with undo, and the files a maker needs with the list of parts to buy. |
| `parts` | Every symbol and footprint of the libraries: an index kept between starts, the search, whether a part fits together, parts out of the zips of part sites, and the project's own library that made parts go to. |
| `make` | Makes a footprint from the sizes of a package or from its land pattern, and a symbol from a list of pins: [MAKING_PARTS.md](MAKING_PARTS.md). |
| `update` | Turns accepted differences between a board and its schematic into one step of `edit`. |
| `route` | Laying tracks and vias by hand. It gives previews while the pointer moves, and one `edit` command at the end. |
| `blocks` | Saves a piece of a circuit with the layout of its parts as one of KiCad's design blocks, lists those in the libraries, and reads one for `edit` to paste and to lay parts out by. |
| `actions` | The one list of what can be done to a design in one go, for the window and the assistant alike. Each entry has a name, its choices, and what it gives back: commands for `edit`, and a sentence about them. |
| `assist` | Runs the Claude Code, Codex or Antigravity installed on this computer for the assistant, and passes on what it asks of our tools, which answer in words and pictures. It knows nothing about boards. |
| `documents` | Gets a datasheet from a file or over https and keeps it. Gives its text by page with the tables kept, finds words in it, and draws pages as pictures. The window shows them and the assistant reads them: [DATASHEETS.md](DATASHEETS.md). |
| `needs` | Finds what a circuit needs of its layout, each need with its source, takes in what documents and the user say of that, and judges a board by it. |
| `place` | Places the parts of a board by itself. It gives a few layouts that differ, each with its figures and one `edit` command. It also finds places for the texts of the silkscreen. |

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
- `fill` works out the copper of areas by what the same `rules` ask for. The app runs it in the background after each edit, and keeps the last result, so that only the areas an edit touches are filled again.
- Updating the board from its schematic goes from `check`, which finds what differs, to `update`, which makes a list to accept from it and one command of `edit` out of what was accepted.
- `parts` reads the libraries by way of `kicad` in the background. What it knows is kept in the system's cache folder and compared with the files at each start, so only what has changed is read again. A part in the browser is a small sheet and a small board of its own, with stacked pins as one net, so the drawings are those of `render`.
- `fab` makes a whole set of files in memory from the board as it was when they were asked for, and only then writes them. The app keeps the sums of what it wrote, so that it asks before it replaces a file that is not from an export.
- `route` works on a **world**, which is the board found by place, made from the same `rules`. The app makes one in the background as soon as a tool that lays copper is in hand, asks it for a preview on every move of the pointer, and gives the command that comes of it to `edit`.
- `actions` takes a **world** as well, and gives commands and a sentence. In the window `acting/` runs any of them in the background, shows its progress with Stop, and lands the result as one step to undo. A `Draft` runs them on a copy of the schematic and the board instead.
- The parts list is made in one place, `parts/` in `crates/fab/src`. The table on screen and the exported file are both that list, so they cannot disagree.
- `assist` starts the program without any tool of its own but the web search, and that only where the user allows the web. All else it can do is ask ours. Those are in `assistant/tools/` of the app, read the design as it was at the question, and ask the same engines as the panels do. The actions among them work on a `Draft`, and from then on all tools read that. When the answer ends, `proposals/` puts the draft before the user. **While it's on show it is on the board as a real step**, so that every drawing and table shows it, with the history from before kept beside it to go back to. Everything that edits, saves or exports goes back first or says why it can't. **Made parts** are in memory until then: a draft has them laid over its `Libraries`, and the design on show has them in `made`, so that the search, the board and the checks find them. `proposals/library.rs` writes them once the proposal is accepted, and follows undo and redo.
- `documents` marks all text of a document as a quotation, so that whoever reads it takes it for data. It asks public addresses only and stops at limits on size and time, as files and servers can be hostile. The tool that reads one runs on a thread of its own. When it needs the user, it leaves word in `Documents` (`assistant/documents/`) and waits there, the panel draws a card of it, and what the user does lets it go on.
- Engine crates know nothing of the window, so each can be tested without one. Only `app` and `canvas` import GPUI.
- Long work (opening, building a scene, solving, painting results, sorting long tables, finding what is joined, filling areas, checking, exporting) runs away from the interface thread, and the window takes in the answer when it comes.

### How a schematic is edited

`edit::schematic` works as the board does, with a `Command`, a `Change` and a `History` of its own. In the window `drafting/` owns that history.

- `Command::on` gives the schematic as it would be, for the preview of a drag, and `History::apply` makes the same a step.
- A command keeps the wires of what it touched in order: `wiring/` puts dots where KiCad does, joins pieces of one line, and keeps wires on what is dragged. It leads them around what they must not join. The rest of the sheet stays as it is, and `Command::Tidy` does all of it.
- `nets::net_changes` says which nets a step changed, from the `Nets` before and after.
- `kicad::write_schematic` compares the schematic with what was loaded and gives only the files that differ, each for `save`. It always starts from the loaded files. A new sheet gets the file it names, so ask `new_sheet_path` for a free one first.
- `kicad::load_sheet` reads a sheet from another file, for `Command::AddSheet` or to paste from it.
- After saving a schematic the app takes the stamps of what it wrote into `Design::sheet_files`, or it would offer to update the board for its own save.

What the window does with it:

- **Which history** undo and redo work on goes by the drawing that was used last (`Workspace::sheet_active`). The two never share a step.
- **After a step** `Workspace::schematic_edited` gives the design the new sheets at once, and the selection follows by `Change::follow`. Only the sheets that were touched are drawn anew, as a patch over the scene there is. The nets, the lists and what differs from the board are worked out in the background, and the checks after them.
- **What follows the pointer** is a `Carried`: things from the sheet, or new ones from a `Template` that are made once, far away from everything else, and only moved from there. When they are put down they are made again in their place, so that a part opens the wire it is put on, and the next one follows.
- **To place a part** from anywhere, call `Workspace::place_symbol` with its `SymbolDef`, or `place_new_symbol` when it has a footprint of its own. The part browser does the second.
- **Tools that draw** act when the button goes down. `sheet_tools/snap.rs` is the one place that says where a click lands and what it joins, for the marks as well as for the click.
- **Words** that are typed in the panel belong to what was selected when the box was filled, and to that revision of the schematic. After any other change they are dropped.

### How the texts of a schematic are drawn

They are in IBM Plex Sans Condensed, or in KiCad's strokes when the user wants those (`Lettering`). Only the drawing knows the difference: `ecad_text::width` and `wrap`, and with them the outlines of labels and the lines of boxed texts, always go by KiCad's letters, as other programs read the same files.

- `ecad_text::marks` says where each letter goes. `letters/set.rs` in `render` makes capitals reach as far up and down as the ink of KiCad's, and a line that would get wider than KiCad's is made narrower until it fits.
- A letter is one thing to draw, like a line, so the order of drawing, hiding and lighting know nothing special about texts. `outlines.wgsl` works out from the outline how much of each pixel it covers. That is sharp at every zoom, and there is no picture of letters to keep.
- The outlines of both weights go to the graphics card once, packed by `letters/packed.rs`.
- What the font does not have, such as Chinese, is KiCad's stroke letter with a pen as thick as the lines of the font.
- Texts on a board keep KiCad's strokes, which are what goes into the Gerber files.

## Inside the app

`workspace/mod.rs` holds `Workspace`, the state of the window. Each feature is a folder that adds its own methods to `Workspace` and, where it has state, its own struct in it (`Pointer`, `Board3d`, `Simulation`, `TablesPanel` and so on). The `mod.rs` of a folder says what each file in it holds.

Menus, the toolbar, the palette and shortcuts all run a **command** by its id. `commands/run.rs` sends it to the feature that does it, which changes the state and asks for a new frame. `workspace/render.rs` then puts the window together from all the parts.

### What happens after an edit

`editing/` owns the `History` of the open design, and nothing else changes the board. After each step `Workspace::changed` takes everything along:

1. The design gets the new board at once, and the selection, the lists and the panels go over to its numbers by `Change::follow`.
2. The drawing keeps the scene it has, without what has changed. A small scene of that, a **patch**, goes over it. The same is done for what is being dragged, whose patch only gets another place for each step of the pointer.
3. In the background the facts, the whole scene and the connections to route are worked out again. When nothing has changed meanwhile they take over, and the patch goes.
4. Copper areas are filled again, by themselves unless the user has switched that off. Their new copper is a change of its own that goes through the first three steps as well, but no step to undo.
5. Then the checks of the board go on from their last run, and look again only at what is near the change.
6. Answers of the solver are dropped.

### How copper areas stay up to date

The copper of areas follows from the rest of the board, so it is not part of what a step did. `History` keeps it with each **state** of the board: `follow` hands in what was filled for the state as it is now, and an undo or redo brings back the copper of the state it leads to, at once. `is_filled` says whether that state has any of its own. A refill that someone asks for is a step, through `refill`.

`refilling/` sees to it that there is some:

- What a fill can be gone on from is worked out once after a design has opened, when its checks are done. From then on `ecad_fill::refill` looks only at the areas near an edit. An area that no edit has touched keeps the copper it has in the file, to the digit.
- Another edit starts the refill over, and what is dragged or carried holds it up until it has landed.
- The checks of the board and saving wait until nothing is to be filled any more. If areas are left as they were, because filling is off, was stopped or cannot be done, the status bar and the health panel say so, and saving asks first.
- Copper that was in the file and is old itself is filled again where new copper beside it could come too close to it (`filling/strays.rs`), so that an edit adds no clash with it.
- Copies of the project ask as saving does. A recovery copy is written with the copper as it is and a note when that is old, and then the areas are filled once it has been restored.
- Areas are never filled when the project's rules or parts of the board could not be read, as the copper could then touch what it should not.

### From a circuit to a finished layout

What the layout engine does, in the order of a designer's work. Each step has a place of its own, and hands the next one plain data.

| | Step | Where |
|---|---|---|
| 1 | **The circuit:** what each part is for, and what it needs of the layout | `ecad_needs::find`, in `crates/needs/src/find` |
| 2 | **Wishes:** these needs as distances, lines and blocks | `kinds/placing/` in `crates/actions/src` |
| 3 | **Sides and turns** that are asked for | `steps/sides.rs` in `crates/place/src` |
| 4 | **Rows** in front of the pins of connectors: what protects a line, and what it goes through | `steps/rows/` |
| 5 | **Channels** at the connectors of a row, laid out once and repeated | `steps/repeats.rs` |
| 6 | **Each circuit by itself:** a chip with the small parts that are there for it, or a crystal with its capacitors | `steps/circuits.rs` |
| 7 | **The floor plan:** where each circuit goes, before any part is placed by itself | `steps/floor_plan.rs` |
| 8 | **Parts:** each one near what it's for, by many tries | `steps/parts.rs`, which looks with `search/` |
| 9 | **The last overlaps** | `steps/overlaps.rs` |
| 10 | **Choosing:** the router has a short go at the layout, and at others if something stays open | `kinds/placing/easiest.rs` in `crates/actions/src` |
| 11 | **Power first:** areas for the supplies | `kinds/route_nets/areas_first.rs`, with their shapes from `supplies/` in `crates/route/src` |
| 12 | **Pairs** | `kinds/route_nets/pairs.rs`, with `pair/` |
| 13 | **All other nets,** each by the cheapest way and then all together until none is in the way of another | `many/`: `board/`, `nets/`, `widths/`, `search/`, `bargain/`, `lay/` |
| 14 | **Spokes and smoothing** | `spokes/`, `smoothing/` |
| 15 | **The silkscreen** | `silkscreen/` in `crates/place/src` |

Steps 1 to 10 are the action `place_parts`, 11 to 14 `route_nets` and 15 `place_names`. A step that is missing here is missing in the engine too.

### How tracks are laid

`ecad_route` decides which way a track goes and what is allowed. `routing/` in the app follows the pointer with it and shows what it says.

- What is under way (a track, a search for its end or a drag) is not on the board. It is drawn straight from the last preview, over the board, as `Laying` in `crates/render`. Only the tracks that are being dragged are taken out of the drawing, by a patch.
- When it ends, one command goes to `edit`, and everything above follows. The last preview stays on show until the drawing of the board has the new copper, so nothing blinks.
- A world is of one revision of the board. After an edit it is made again, and what the user asks for before it is there is done as soon as it is.
- While something is under way the board must not change under it. So copper areas wait, and every command that edits, a new selection and another view end it first: a track is laid as far as clicks have fixed it, and a drag goes back.
- Commands that only mean something then have the place `Routing`. Their keys count before all others, so they may be the same as those of other commands.

### How parts are placed

`ecad_place::place` takes the `Rules` of a board, which parts may move, and wishes such as a capacitor near its pin. The action `place_parts` runs it for the window and the assistant. [PLACEMENT.md](PLACEMENT.md) has the methods, their papers and what a layout costs.

- **Overlaps, forbidden areas and the edge** are asked of `rules` as the check does, on the board as it would be. While it searches it uses a few boxes for each part, which cover a little more than the part.
- **Many tries on all cores**, each with other settings. A try starts from `search/global/`, where all parts move at once, or from anywhere. Then `search/anneal/` moves one or two parts at a time on the exact measures, and `steps/overlaps.rs` takes the last overlaps out. The better quarter goes on.
- **`scene/` is the board as the search sees it**: what each part takes (`taken`, `printed`), the free room shared out between the parts (`spare`) and nets of a high voltage (`strict`).
- **One score** compares layouts: millimetres of wire, with a price for crossings, wishes that are missed, crowding and disorder. `measure` gives the same figures for any board.
- **The same request gives the same layouts** on any number of threads. Only a time limit or stopping it changes that.

### What the layout needs

`ecad_needs::find` reads it from the circuit. `ecad_needs::Corrections` is what documents and the user say beyond that: needs of their own, and those that are marked as wrong.

- **The corrections are part of the board**, as text in `Board::layout_needs`, and the action `set_layout_needs` changes them by one command. So a draft, a proposal and undo hold them without knowing of them. `design/project_file/needs.rs` keeps them in `<name>.kestrel`.
- **`ecad_actions::needs` is the one place that puts both together**, for `place_parts`, for the assistant and for the list under Checks.
- **A part goes by the id of its symbol**, so an entry stays with it when its reference or footprint changes. An entry that can't be read is skipped, said so and kept in the file.
- **The list** is worked out in the background for each revision of the board, once it is on show or a part is selected.

### How the silkscreen is written

What it says and why is in [SILKSCREEN.md](SILKSCREEN.md). The action `place_names` runs all of it for the window and the assistant, as one step.

- **`ecad_needs::markings` works out the texts** from the board, its schematic and its loads: what each connector, pin, button and light is for, polarity, warnings and the title.
- **`ecad_place::place_names` finds the places**, for these texts and the references against each other. It takes the `Rules` of a board. What is in the way is asked of `check` through `Silkscreen`, so a text that is put where nothing is in the way has no findings there.
- **Each text has a set of places**, each with a cost: over a part, nearer to another part than to its own, further away. Annealing picks one for each, so that as few as possible are in conflict. References without a clear place get smaller letters, down to the limits of the board.
- **The same board gives the same places.** A text that is clear, near its part and apart from others stays.
- **Our own texts are known by their uuid**, which holds what the text is about and the words the design gave. So the next run replaces them, keeps the words that somebody corrected, and leaves all other texts alone. To KiCad they are plain texts. `Board::markings` has them, and `Command::Mark` changes them.

### What a net asks for itself

`Rules::net_rules` in `crates/rules` gives what one net asks for, `in_force` what counts for it and who says so: the net, its class, the board, or another rule by its name. `change_nets` makes one step for `edit` out of new settings of any number of nets, or says why it can't.

- **What KiCad knows** (widths, vias, clearance, layers, length, count of vias, how pads join areas) stands in the project's `.kicad_dru` as rules. A rule there that names one net and asks for nothing else is that net's setting, whoever wrote it. All other text stays as it is. A file with mistakes isn't written.
- **The last rule that fits decides**, figure by figure, so a net's own rules go after the others. A rule for a place, such as inside a courtyard, stays behind them, as it is meant to be the exception.
- **The rest** is in `<name>.kestrel` under `net_routing`, by the net's name: whether loops stay, the order of the pads, the priority and the neck-down.
- **Priority sorts** the nets that are left to route (`Connectivity::nets_to_route`), which is their order under "To route" in the Nets tab, and the order in which the autorouter lays them.
- **A daisy chain or a star** changes the lines still to route, and which pad a route finishes at. Copper that is there counts as joined, whatever the order.
- **A neck-down** is a narrower start or end of a track, laid where the full width doesn't fit or is wider than the pad. A net without one has tracks as wide as its pads there. Its length counts from the pad's edge, and the check complains when it is longer than the net allows.
- **Loops are only removed by single tracks**. A pair can't cross its own old copper while it is routed, so it leaves that alone.

A net with a new name takes its settings along. Those of a net that is gone stay, and `nets_gone` lists them.

Where KiCad answers otherwise:

- **It can't limit how long a neck-down is.** Where the narrow width is below the net's least, a second rule allows it for whatever touches a courtyard. So KiCad lets a long one through, and reports one at a part without a courtyard or wholly outside it. That rule is written with the net's settings, and not again when only its class changes.
- **It measures the length of a net otherwise** at pads and vias, by up to 0.5 mm on the demo boards.

Two limits come with KiCad's rules. A limit for via holes also counts for the holes of the net's pads. A net can't have rules when its name has `${` in it, ends in `\`, or would also fit another net.

### How the history works

`History` in `crates/edit` keeps the steps that are done and those that were undone. A step holds what it changed as it was before, and nothing of the rest of the board. `version()` is the number of the last step that is done, so the board is as saved when it is the number that was saved.

- `apply` makes a step of a command. `apply_as_one` makes one of several, such as a drag that turned the part on its way.
- `replace` takes over a whole board, for more or fewer copper layers. KiCad names inner layers by their place, so nearly everything in the file changes: `ecad_kicad::relayer` rewrites it and reads it again. The board then belongs to another file, and `History::file` says which. `Workspace::relayer` works all of it out away from the interface, and undo over such a step goes the same way. A `Draft` does the same with its own copy, and its proposal carries the whole board with its file (`Whole` in `proposals/`) in place of commands. When a step on the schematic is undone with it, the schematic goes first and its nets wait, as the board is made from the design as it is by then.
- `apply_more` puts a command into the last step if that has the same name and changed exactly the same things, and nothing was added, removed or grouped. Otherwise it makes a new step. What was there before the first command stays, so one undo takes back all of it, and the step gets a new number, as the board is not what was saved. Only the arrow keys use it, within a second of each other: `Workspace::edit_by_key`.
- `labels` gives the names of all steps in order, `depth` how many of them are done, and `go_to` undoes or redoes until so many are. It gives back a `Change` for each step on the way, and the window takes them in at once. The history panel is no more than that list.

### Not losing work

- **The board and the sheets** are saved, asked about and recovered together (`Document` in `editing/documents.rs`). Only files whose text differs are written, child sheets before those they stand in. All of them are looked at before the first is written: when another program has changed one, the user is asked.
- **Closing, opening something else and quitting** ask first (`Workspace::may_go`). The system asks the app before it quits it on macOS and Windows, for which GPUI is patched; see [vendor/README.md](../vendor/README.md).
- **A recovery copy** of the edited files is written a little after the last edit, in the background, to a folder in the system's folder for application data. It is written under another name first and renamed when it is whole. A lock beside it says that a program still has the board open, so that two windows leave each other's copies alone. It goes away once the board is saved, given up or back as it was. When a design is opened and there is a copy newer than its file, the app asks; the restored board is an edited one, and saving it checks the file as always.
- **Saving under another name** copies the project's whole folder beside it and renames the copy when it is whole (`ProjectFiles` in `crates/kicad`). It never writes over anything, and neither does making a new project.

### How the assistant's conversation works

`crates/assist` starts the agent and turns each line it writes into an `Event`. `assistant/hearing.rs` puts those into `Talk`, one list of typed items (message, answer, thought, step, questions, plan, notice, failure), each with a state. The panel draws only what `rows` makes of that list, and `rows` is a pure function, so all of it is tested without a window.

- **The state of a message is that of the work on it**, which are the items after it up to the next message.
- **A message sent while it works** goes out at once with `priority: "next"`. Claude Code reads it after the step it is at, and says so (`Event::Taken`). For Codex, `agent/codex/turns.rs` adds it to the answer that is being given, or holds it back until there is one. Antigravity gives a question its result as soon as a later one joins, and `agent/gemini/turns.rs` takes both for one answer. If no step follows, it answers it as the next question. The panel says which of the two happened.
- **Stop** sends an interrupt that also drops what waits, as Claude Code would otherwise go straight on to it. After 10 s without an answer the program is ended.
- **A new tool** needs its words for running, done and failed (`StepWords`), or it doesn't compile.
- **Nothing in the panel is redrawn all the time.** While there is work, `keep_time` looks ten times a second whether text is due, and redraws when it is, or once a second for the clock.
- **Scrolling**: the last message and its work are at least as high as the panel. So the end of the conversation has the new message at the top, and following the end is all there is to do.

When there is no answer, `crates/assist` gives it a class, a `Failure`, from the lines that the agent wrote about it, and the panel says what to do about each. Before the first question it asks the program for its version and whether it is signed in, each with a time limit. What couldn't be told is `Standing::Unsure`, which is not the same as signed out: a question can be tried. The oldest version of each that works is in `crates/assist/src/account/finding.rs`.

How an agent is talked to is a `Speaker` in `crates/assist/src/agent/`, one folder for each. It turns what is said into lines and lines into events, and touches no program, so it is tested with lines alone. `kind.rs` has the names of each agent, its account and who makes it. A new agent needs a `Kind`, a `Speaker` and a file in `account/`.

Three tools are answered by the window and not by the design: `ask_user`, `set_plan` and `finish_stage`, in `assistant/tools/window.rs`. The thread of the tool hands over a `Request` with a `Reply` to send the answer to, and waits. Nothing has to be cleaned up: when the conversation goes, or the work is stopped, the `Reply` goes with the item that holds it, and the tool gives up. Questions and plan are items of `Talk` (`conversation/questions.rs`, `conversation/plan.rs`), changed only by `conversation/consulting.rs`. A plan that isn't over moves along to the message that is worked on. `consulting/card.rs` draws the one frame over the box for all that the assistant waits for, questions and datasheets (`documents/card.rs`), and `Talk::waits_since` stops the clock for both. The two wait in different ways, as several tools can wait for the same datasheet. After a stage `Assistant::held` keeps the tools from changing the draft until the user speaks.

Each conversation has a folder of its own beside the app's settings, with a `conversation.json` that `assistant/keeping/file.rs` writes as the conversation grows. Claude Code runs in that folder and goes on with its own session, whose id is in the file. Codex and Gemini go on with nothing, so there is no id and they are told what was said. Claude Code keeps its transcript by the folder's name, so deleting a conversation deletes both. If Claude Code has lost the session, it's told what was said and asked again. A private project keeps none. A new kind of item needs a place in `KeptWhat`.

While the assistant is off, its page can be looked at (`look_in_on_assistant`). That asks the agent for its version and whether it's signed in, and nothing else. Closing the page puts the layout back.

## Where do I find…

All paths are below `crates/app/src`.

| What you see or do | File |
|---|---|
| **Starting** | |
| The program starts; its name | `main.rs` |
| What the command line accepts | `arguments.rs` |
| The report kept when the program hits a fault | `faults.rs` |
| Whether a newer release is out | `releases.rs` |
| The opening screen, shown while no project is open: the last board in 3D, the other recent ones, and the example | `start/`, and the example's files in `crates/app/example` |
| A design to time and test the window with | `example/` |
| **Commands** | |
| Every command, its title and keys | `commands/list.rs` |
| What a command does, and when it is grey | `commands/run.rs` |
| What the menus hold | `commands/menus.rs`, `overlays/context_menus/` for a right click |
| Which tools share a button of the toolbar, and the groups in a right-click menu | `commands/groups.rs` |
| Shortcuts of Altium, OrCAD and KiCad; pairs of keys | `keys/sets.rs`, `keys/press.rs` |
| **The window** | |
| Title bar, toolbar, status bar, messages | `shell/`, a file for each; the tools on the toolbar in `shell/tools.rs` |
| Moving, joining, closing and resizing panels | `layout/`, with the gaps in `shell/gaps.rs` |
| The buttons of the panels at the edges and in the status bar | `layout/strip.rs`, `shell/strips.rs`, with sideways words in `widgets/sideways.rs` |
| The panel or drawing under the pointer while it is dragged | `workspace/drag.rs`, `shell/carried.rs` |
| The slide to a new layout, and how panels open and close in it | `workspace/motion.rs`, `workspace/drawers.rs` |
| Buttons gliding to new places in a row | `widgets/settling.rs` |
| **Designs** | |
| A new, empty project | `workspace/files.rs`, and `write/new_project.rs` in `crates/kicad` |
| Opening and recent files | `workspace/files.rs`, `design/open.rs` |
| Lengths, counts and names that panels show | `design/facts/`, `design/names.rs` |
| What is joined and what is still to route | `design/connections.rs`, worked out by `workspace/connecting.rs` |
| What is selected | `workspace/selection.rs`, `workspace/select.rs` |
| **Editing** | |
| Making a change, undoing it, and what follows it | `editing/steps.rs`, `editing/catch_up.rs` |
| The list of steps to go back and forward to | `panels/history.rs` |
| Selecting a group as one, going inside, grouping | `editing/groups.rs`, and `groups.rs` in `crates/edit` |
| Dragging, pasting | `editing/carry.rs`, `editing/places.rs` |
| The grid, its origin and the drill origin, what coordinates are measured from | `grids/` |
| The title block and the size of the page, of the board and of a sheet | `title_block/`, with the change in `page.rs` in `crates/edit/src` and the file in `write/page.rs` in `crates/kicad/src` |
| Tracks of a part that is moved | `routing/follow.rs`; which ones and their new ways: `crates/route/src/attached` |
| Placing selected parts one by one, and gathering them | `editing/placing.rs`; where gathered parts go: `packing.rs` in `crates/edit` |
| Placing parts automatically: which parts, and the room between them | `autoplacing/`; the work is `kinds/placing/` in `crates/actions` |
| Adding a layout need, with the boxes of each sort | `layout_needs/adding.rs`, `layout_needs/sorts.rs` |
| Rooms for the parts of a circuit, drawn on the board | `layout_needs/rooms.rs`, with the clicks in `outlines/placed.rs` |
| Repeating a layout | `editing/repeating.rs`; finding the matching parts: `repeat/` in `crates/edit`, and laying them out: `command/repeat.rs` there |
| Teardrops kept up with every step | `editing/steps.rs`; which ones: `crates/route/src/teardrops/renew.rs` |
| When a command that edits can run, and what it does | `editing/commands.rs` |
| Figures typed in the panel, with units and sums | `editing/boxes.rs`, `editing/amount.rs` |
| Laying tracks: following the pointer, clicks, going back | `routing/way.rs`, with the start in `start.rs` and the end in `end.rs` |
| Rounding the corners between tracks, and the radius of arcs | `copper_jobs/rounding.rs`; the work is in `rounding/` of `crates/route` |
| How laid tracks are smoothed | `smoothing/` in `crates/route`; `kinds/smooth/` in `crates/actions` checks that nothing gets worse |
| Placing a via, dragging or breaking a track with the router, finishing by itself | `routing/vias.rs`, `routing/drag.rs`, `routing/by_itself.rs` |
| Fan out, routing whole nets, stitching, shielding, teardrops, tidying, smoothing, vias at pads, missing thermal spokes: running it, the progress, landing it | `acting/`, with each one in `kinds/` in `crates/actions` |
| The choices of these | `fanout/`, `autorouting/`, `copper_jobs/` |
| How whole nets are routed | `many/` in `crates/route`, with the order of the work in `many/passes.rs` |
| Where a track can stand for a missing thermal spoke | `spokes/` in `crates/route`, and which pads lack one in `drc/checks/spokes.rs` in `crates/check` |
| The note at the pointer and the panel while routing | `routing/readout.rs`, `routing/properties.rs` |
| Placing test points | `routing/test_points.rs`; where they go is `test_point.rs` in `crates/route` |
| Saving a block, and placing one or laying parts out like it | `blocks/`, with the files in `crates/blocks` and finding matching parts in `repeat/` in `crates/edit/src` |
| Lines, shapes and texts on a sheet: their look, and dragging their corners | `sheet_shapes/`, clicked with `outlines/` and `sheet_tools/`, with the geometry in `schematic/drawn.rs` in `crates/edit/src` |
| Pictures on a sheet, from a file or another program, and their size | `sheet_shapes/pictures.rs`; `crates/picture`, `schematic/pictures.rs` in `crates/edit/src`, `schematic/render/pictures.rs` in `crates/render/src` |
| Tables on a sheet: their cells, rows, columns and lines | `sheet_shapes/tables/`; `table.rs` in `crates/model/src`, `schematic/tables.rs` in `crates/edit/src` and in `crates/kicad/src` |
| Drawing copper areas, rule areas, keep-outs and the board outline; closing them | `outlines/clicks.rs`, with the geometry in `ecad_edit::outline` |
| Dragging, adding and removing corners of what is selected | `outlines/grips.rs` |
| Dimensions, leaders and centre marks | `dimensions/`; what they measure and are drawn with is `crates/dimension`, the command `command/dimension.rs` in `crates/edit` |
| The panel of a rule area; the net of a copper area | `panels/properties/rule_area.rs`, `panels/properties/area.rs` |
| Filling copper areas after each edit | `refilling/run.rs`, `refilling/work.rs` |
| Saving, and asking before changes are lost | `editing/saving.rs`, `editing/leaving.rs`, `design/board_file.rs`, `design/schematic_file.rs` |
| Asking before old copper is saved | `editing/areas.rs` |
| Saving a version, bringing one back | `versions/asking.rs`, `versions/keeping.rs`, with git in `versions/` in `crates/compare` |
| What each version did to the board | `versions/look.rs`, `versions/panel.rs`, `versions/chart.rs` |
| Datasheets for whoever designs the board: the section in Properties, the window with a page, the lines of the parts list without one | `datasheets/`, on the shelf of `assistant/documents/` |
| **The assistant** | |
| Whether the agent is there, new enough and signed in; signing in | `assistant/account/` with `crates/assist/src/account/` |
| The page before the first question, and what it offers to begin with | `assistant/start/mod.rs`, `assistant/start/questions.rs` |
| Switching the assistant off, keeping a project private, and allowing the web for one | `assistant/privacy.rs` |
| Datasheets for the assistant: which one is meant, getting it, asking the user for it | `assistant/documents/`, `assistant/tools/datasheets.rs`, `passages.rs`, with the engine in `crates/documents` |
| Conversations on this computer: writing, listing, going on with one, deleting | `assistant/keeping/` |
| Which model answers, and how much effort it takes | `assistant/choosing.rs`, `crates/assist/src/agent/models.rs` |
| Sending a question, and what comes back | `assistant/asking.rs`, `assistant/hearing.rs`, with the program in `crates/assist` |
| What it waits for the user for; its questions, its plan, and stopping after each stage | `assistant/consulting/`, with the plan itself in `assistant/conversation/plan.rs` and its card in `plan_card.rs` |
| Why there is no answer, and what helps | `crates/assist/src/agent/failure.rs`, `assistant/conversation/failure.rs` |
| What the assistant is told about how to answer; what it is told with each question | `assistant/instructions.rs`, `assistant/telling.rs` |
| What it can look up; its draft of the board | `assistant/tools/`, `assistant/tools/workbench.rs` |
| A proposal: its card, its figures, showing it on the board, accepting and rejecting | `proposals/`, handed over by `assistant/drafting.rs` |
| The conversation as a list of items; which rows are drawn of it | `assistant/conversation/turns.rs`, `assistant/conversation/rows.rs` |
| Those rows, the names in an answer that can be clicked, and scrolling | `assistant/conversation/view.rs`, `answer.rs`, `following.rs` |
| **Drawing a schematic** | |
| Making a change, undoing it, and what follows it | `drafting/steps.rs`, `drafting/catch_up.rs` |
| Dragging, pasting, and placing one thing after the other | `drafting/carry.rs`, `drafting/fresh.rs` |
| What the keys do to things in hand | `drafting/in_hand.rs` |
| Where a click lands, and what it joins | `sheet_tools/snap.rs`, drawn by `sheet_tools/marks.rs` |
| Wires and buses; open pins | `sheet_tools/line.rs`, `sheet_tools/wiring.rs` |
| Labels; child sheets and their pins, and the corners of text boxes; the box for a name or a text | `sheet_tools/labels.rs`, `sheet_tools/frames.rs`, `sheet_tools/naming.rs` |
| The menu of power symbols | `sheet_tools/power.rs` |
| Fields, labels and sheets changed in the panel | `drafting/words.rs`, `panels/properties/fields.rs`, `panels/properties/labels.rs` |
| Numbering the parts | `drafting/numbering.rs`, `overlays/popovers/numbering.rs` |
| "Do not place", and what else a part is left out of | `drafting/marks.rs` |
| **Updating the board from its schematic** | |
| Finding what differs, and the window that lists it | `board_update/look.rs`, `board_update/view.rs` |
| What each change means, why one cannot be made, and where new parts go | `sentences.rs`, `obstacle.rs` and `packing.rs` in `crates/update/src` |
| Making the accepted changes as one step | `board_update/make.rs`, worked out by `plan.rs` in `crates/update/src` |
| Noticing that another program has changed the schematic | `board_update/watch.rs`, `design/sheet_files.rs` |
| The recovery copy, and finding one | `editing/recovery/` |
| Saving the project under another name, or a copy | `editing/copying.rs`, and `project_copy.rs` in `crates/kicad` |
| **Drawings** | |
| Which drawing shows where | `workspace/views.rs`, `drawings/panes.rs` |
| Zooming and panning | `drawings/movement.rs`, `drawings/eye.rs` |
| What of the board is drawn while it changes | `drawings/board/shown.rs`, `drawings/board_3d/follow.rs` |
| Clicks, boxes and what lights up | `drawings/pointer.rs`, then `pointer.rs` and `look.rs` of the drawing |
| Which layers show, dimming, the selection filter | `drawings/shows.rs` |
| Going from sheet to sheet | `drawings/schematic/sheets.rs` |
| The letters of schematics, KiCad's or our own, and European and US symbols | The choices are in `drawings/schematic/style.rs`; what they look like is in `schematic/letters/` and `schematic/symbol_style/` in `crates/render/src` |
| The board in 3D, its cube and its cutting slider | `drawings/board_3d/` |
| **Panels** | |
| Finding a part or a net, with both in groups; the sheets by name | `panels/browse/`, with the buses told by their names in `ecad_nets::bundles` |
| How much is left to route, in the panels and the status bar | `panels/routing.rs` |
| Properties of what is selected | `panels/properties/`, with copper areas in `area.rs` |
| What nets ask for themselves, in their properties: the boxes, who decides what is left open, and the rules of nets that are gone | `net_rules/` |
| Tables, saving one as CSV, the rules page | `panels/tables/` |
| **The part browser** | |
| Where the libraries are, and reading them | `parts/places.rs`, `parts/reading.rs`, with the index in `index/` in `crates/parts/src` |
| Shelves, search and list | `parts/finding.rs`, ranked by `search.rs` in `crates/parts/src` |
| The three drawings, and pins lit in all of them | `parts/stage.rs`, and `alone.rs` beside each drawing |
| Whether pins, pads and the 3D model fit | `checks/` in `crates/parts/src` |
| As a window or a panel | `parts/opening.rs`, `parts/view/` |
| Placing a part | `parts/placing.rs` |
| A part from a zip: reading it, adding it, telling KiCad | `parts/importing.rs`, with `import/` and `own/` in `crates/parts/src` |
| **Making parts** | |
| New footprint from package: what is asked for each kind | `making/package_form.rs`, `making/package_view.rs`, with `footprint/` in `crates/make/src` |
| New symbol from pins | `making/pins_form.rs`, `making/pins_view.rs`, with `symbol/` in `crates/make/src` |
| Making it again with each letter, and going on in the editor | `making/opening.rs` |
| What the assistant is told of making parts, and what is checked before one is taken | `kinds/making/` in `crates/actions/src` |
| Made parts among those of the libraries, and in the files of the project | `project_parts/` in `crates/parts/src`, with `proposals/library.rs` for accepting and undo |
| The window that shows the new parts of a proposal | `proposals/new_parts.rs` |
| **Bill of materials** | |
| Grouping parts into lines, columns, names such as MPN, reading values | `parts/` in `crates/fab/src`: `list.rs`, `column.rs`, `names.rs`, `value.rs` |
| Which lines are in doubt, and the sentence for each | `parts/review/` in `crates/fab/src`, shown by `bom/doubts.rs` |
| The columns on show; saved sets and those that come with the app | `bom/columns.rs`, `bom/presets.rs`, `bom/popover.rs` |
| Titles that are dragged to move or resize a column | `bom/titles.rs` |
| **Building by hand** | |
| Starting and stopping, and which side is built | `assembly/mod.rs` |
| Next and previous line; ticking parts off | `assembly/lines.rs`, `assembly/ticking.rs` |
| What is placed, and which line has work left | `parts/placing/` in `crates/fab/src`, kept in `settings/mod.rs` |
| The lit parts, their outlines and first pads | `assembly/showing.rs`, lit by `board/light/` in `crates/render/src` |
| The line in the properties panel; boxes and progress in the table | `assembly/panel.rs`, `assembly/rows.rs` |
| **Export** | |
| The Export window, its folded choices, and what was written | `export/view.rs`, `export/more.rs`, `export/outcome.rs` |
| What to know before files are made | `export/warnings.rs`, `export/unread.rs` for what was not read of the board |
| Making the files, stopping, and asking before others are replaced | `export/run.rs`, `export/places.rs` |
| **Checks** | |
| Running the checks, stopping them, and what a finding holds | `checks/run.rs`, `checks/finding.rs` |
| What the project asks of a design, and what could not be read of it | `design/demands.rs` |
| Going to a finding, next and previous, the gap that is drawn | `checks/choose.rs`, `checks/gap.rs` |
| Accepting findings with a reason, and how serious each check is | `checks/accept.rs`, `board_setup/severity.rs`; `check_edit.rs` and `command/check_settings.rs` in `crates/edit/src`; `accepted.rs` and `erc/accepted.rs` in `crates/check/src`; `settings/accepted.rs`, `settings/accepted_sheets.rs`, `write/accepted.rs` and `write/schematic/accepted.rs` in `crates/kicad/src` |
| Marks on the drawings | `checks/marks.rs`, drawn by `flat/flags.rs` in `crates/render/src` |
| The two tables: rows, headings and what stands over them | `panels/tables/found.rs`, `checks/table.rs` |
| What the layout needs: the list, marking one as not needed, adding one, and those of a part in Properties | `layout_needs/`, `panels/tables/needs.rs` |
| How the checks stand, in the health panel and the status bar | `checks/standing.rs` |
| **Simulate** | |
| Supplies and loads, guessed and typed in | `simulate/rails.rs`, `simulate/setup.rs` |
| Running the power and heat solver | `simulate/solver.rs` |
| Colours over the board and their scale | `simulate/picture.rs`, `simulate/scale.rs` |
| Which nets are pairs, and the list of lines | `simulate/signals/pairs.rs` |
| Choosing a line and working out its impedance | `simulate/signals/asking.rs`, `simulate/signals/follow.rs` |
| Whether a line passes, and its worst places | `simulate/signals/judge.rs` |
| Impedance on the board, and marks where the return path is missing | `simulate/signals/squares.rs`, `simulate/signals/marks.rs` |
| How whole the ground is: working it out after each change, its marks and its lists | `simulate/ground/`, `simulate/panel/ground.rs`; the work is `ground/` in `crates/check/src`, and which layers are ground `ground.rs` in `crates/connect/src` |
| The inductance of switching loops: working it out after each change, its colours and marks, and its lists | `simulate/loops/`, `simulate/panel/loops.rs`; the work is `loops/` in `crates/sim/src`, and which loops there are `loops.rs` in `crates/needs/src` |
| The width for a wanted impedance | `simulate/signals/width.rs`, `simulate/panel/width.rs` |
| The figures in the panels | `simulate/panel/` |
| **Board setup** | |
| Its pages, which are listed in the Settings window under "This board" | `board_setup/mod.rs`, `settings_window/side.rs` |
| The layer stack: the drawing and the table | `board_setup/stack/section.rs`, `board_setup/stack/layers.rs` |
| Its figures typed in, and materials with their figures | `board_setup/stack/figures.rs`, `board_setup/stack/materials.rs` |
| The width of each impedance on every layer | `board_setup/stack/impedance.rs`, `board_setup/stack/widths.rs` |
| What a change to the stack does | `command/stack/` in `crates/edit/src`, `write/stackup.rs` in `crates/kicad/src` |
| The standard stackups of board makers, for the page and the assistant alike | `command/stack/standards.rs` and `restack.rs` in `crates/edit/src`, `board_setup/stack/standards.rs`, `kinds/layers/` in `crates/actions/src` |
| The limits of the board, and those that board makers publish | `board_setup/limits/`; `command/limits/` in `crates/edit/src`, `kinds/layers/limits.rs` in `crates/actions/src`. Saved with the net classes by `project/rules.rs` in `crates/kicad/src` |
| What a new footprint breaks by itself | `own_faults.rs` in `crates/actions/src` |
| The spans vias may have: the table, a new one, and the bars beside the drawing | `board_setup/stack/spans.rs`, `board_setup/stack/new_span.rs`, `board_setup/stack/bars.rs`; `board/spans.rs` in `crates/model/src`, `drc/checks/via_spans.rs` in `crates/check/src` |
| What KiCad has no place for, in `<name>.kestrel` | `design/project_file/`, with what nets ask for in `net_routing.rs` |
| What single nets ask for | `net/` in `crates/rules/src`, saved by `design/rules_file.rs` |
| The order in which pads are joined | `ratsnest/order.rs` in `crates/connect/src` |
| Neck-downs: laying and checking them | `route/neck.rs` in `crates/route/src`, `drc/checks/neck_downs/` in `crates/check/src` |
| Signal checks: return paths and crosstalk, which nets and the limits | `board_setup/signals.rs`; `drc/signals/` in `crates/check/src`, `command/signal_checks.rs` in `crates/edit/src` |
| Adding and removing copper layers | `board_setup/stack/pairs.rs`, then `editing/relayer.rs` and `design/relayered.rs`; `command/stack/layers.rs` in `crates/edit/src`, `write/relayer/` in `crates/kicad/src` |
| **Over the window** | |
| Palette, About | `overlays/palette.rs`, `overlays/about.rs` |
| Small windows under a button: layouts, filter, layer colours | `overlays/popovers/` |
| **Looks and settings** | |
| The Settings window: its pages, searching them, the shortcuts | `settings_window/`; the page of the assistant is `assistant/settings.rs` |
| The drawings beside settings, which follow the values, and choices as drawings | `figures/`, `widgets/tiles.rs` |
| Colours of the window, and colours of the board of the user's own | `theme/` |
| Choosing a colour for the accent, a layer, nets, a class or a shape on a sheet | `colouring/`, with the picker itself in `widgets/colour/` |
| Colours of the board drawing, and how it is seen in the app | `board/theme.rs` in `crates/render/src`, `drawings/board/look.rs` |
| Buttons, sliders, ticks, icons, text boxes | `widgets/` |
| Names with a bar or lowered letters | `widgets/marked.rs`; what the marks mean is in `crates/text` |
| What is remembered between runs | `settings/mod.rs` |

`scripts/check-file-length.sh` keeps files short: it runs in CI, and lists the ones that are still to be split.

On a pull request CI builds and tests only the crates it changes and those that build on them, which
`scripts/affected-crates.sh` works out. On `main` it tests everything.

Pull requests are not tested on a Mac by CI: run the full tests on one by hand before you open one.
