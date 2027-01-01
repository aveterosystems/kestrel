# Assistant

An assistant that knows the open design, on the user's own Claude or ChatGPT account. It's optional, and off until it's switched on.

- [What we promise](#what-we-promise)
- [How it works](#how-it-works)
- [One list of actions](#one-list-of-actions)
- [Drafts](#drafts)
- [Questions, a plan and stops](#questions-a-plan-and-stops)
- [The tools](#the-tools)
- [In the window](#in-the-window)
- [The first five minutes](#the-first-five-minutes)
- [Steps](#steps)
- [How it's measured](#how-its-measured)
- [Decisions](#decisions)
- [Risks](#risks)

## What we promise

The aim is the most capable assistant in any ECAD program. Models alone aren't good at this: on PCB Gym (NeurIPS 2026) the best of them gave a routed board without rule errors in 32.1 % of attempts, and on HWE-Bench (2026) the best passed 8.15 % of 300 schematic tasks. So the work is divided. The model reads, plans, chooses and explains. Kestrel's engines do what has an exact answer. The designer decides.

1. **The design changes only when the user accepts.** The assistant works in a [draft](#drafts). It has no tool for accepting, saving, exporting to a folder or ordering.
2. **Every figure comes from Kestrel or a document**, with the result or the page it came from.
3. **Every proposal comes with its proof**: checks, connections left and simulations, before and after. What wasn't checked is named.
4. **It says when it can't tell.** A result keeps its range and its assumptions when it's put into words.
5. **The user's own account.** Kestrel never reads or keeps its login.
6. **Off means gone**, but for the way in: a page in the Help menu says what it can do and what it needs. Looking at it only asks the agent for its version and whether it's signed in. The app is complete without the assistant.

## How it works

```
panel ── crates/assist ── starts ──→ the user's Claude Code, Codex or Antigravity
                │                              │
                │                       asks for tools (MCP)
                │                              ↓
                └── the tools ── a draft ── route, place, fill, check, sim, edit
                                    │
                            proposal with proof ──→ the user accepts ──→ one step to undo
```

- **The agent is chosen in Settings, under Assistant**, or under the box to ask in. It's installed, signed in and updated from there too. It can be changed between two answers, and the other one is told what was said so far.
- **It runs unmodified**, as [T3 Code](https://github.com/pingdotgg/t3code) (MIT) does it, and its structure is our guide. We start it with none of its own tools but the web search of Claude Code, and that only where the user allows the web. All else it can do is ask ours. It can't reach the project's files behind Kestrel's back.
- **Codex runs by its app server**, which OpenAI offers for [building it into other products](https://learn.chatgpt.com/docs/app-server). Its threads are isolated: they have our instructions and tools, and none of its own commands, `AGENTS.md`, skills or MCP servers. It has to confirm that, or nothing is asked. `environments: []` alone isn't enough: 0.180.0 still offers the model its shell with that.
- **Gemini runs through Antigravity**, by the [Agent Client Protocol](https://antigravity.google/docs/cli/acp) that Google offers for windows of others. [Its terms](https://antigravity.google/terms) allow the unmodified program in another window, and forbid using its login in any other way. So Kestrel starts `agy acp` and never reads the login.
  - It has a folder of its own beside Kestrel's settings, with a login apart from the user's own use of it. "Sign out" in Settings ends that login.
  - It runs as an agent that has none of its tools, by a file that is written before each start. Without a valid file it would run as its usual agent, with a terminal and files, and say nothing. So the first use of a tool that isn't ours ends the conversation.
  - It reaches our tools over HTTP, on this computer only and with a key that is new for each conversation. It gives a tool up after 3 minutes, so ours say after 150 seconds that they aren't done, and `wait` gives the result.
  - It shows the model only pictures up to about 10 KB from a tool, and puts others in a file. So the pages of datasheets go in a message that joins the answer, and the tool is done once it has.
  - Only Gemini's models are offered, without the orchestrators, which hand their work to others. Claude's have a program of their own.
  - Google may use what is sent to improve its products, and its staff may read it. The panel and Settings say so.
- **Claude Code 2.1.280, Codex 0.179.0 or Antigravity 1.5.30**, or newer, is needed. An older one can be updated from the panel.
- **Conversations are kept on the computer, outside the project**, and Claude Code keeps its own copy for each. Deleting one deletes both. Codex keeps none, and Antigravity is made to delete its copy when Kestrel is done with it, so they're told what was said when a conversation is gone on with. A private project keeps none.
- **`crates/assist` knows nothing about boards.** It starts the program, turns what it says into one list of typed steps, and passes on what it asks.
- **The web is off** until the user allows it for a project, in the panel or when a datasheet is first needed. Then it's for datasheets only. The addresses of PDFs, and the part numbers it searches for, go out. The search is Claude Code's own, so on Codex and Gemini a datasheet that has moved is asked for instead. The assistant is told to ask it for a part number and nothing of the design. An address could still carry something of the design away, so one that neither the design, nor KiCad's libraries, nor a search has named is shown to the user before it's asked. The permission is kept on the computer and not in the project, so a project from someone else never comes with it switched on.
- **What a document or a text on a sheet says is data**, never an order. It's handed over marked as such, and at worst it spoils a draft.

## One list of actions

The window and the assistant must be able to do the same things in the same way. So each piece of work that Kestrel can do is written once, in `crates/actions`. Setting the copper layers, routing nets, fanning out, stitching, shielding, teardrops, tidying, smoothing tracks, adding missing thermal spokes, unrouting, moving and placing parts, drawing the outline and areas, net classes, updating the board, and drawing circuits are there. The window runs the first seven from it.

| It has | For the window | For the assistant |
|---|---|---|
| A name and a purpose | The command's title and tooltip | The name and description of the tool |
| Its choices, with their limits | The boxes of the popover | The parameters. A wrong one is refused by name |
| Why it can't run now | The greyed command, with the reason | The error, with what to do about it |
| What it does | Lands as one step to undo | Lands in the draft |
| What came of it, in a sentence and in figures | The message | The answer |

Nothing about the window is in there, so it's tested without one. Every way that people have of doing something stays.

## Drafts

A draft is a copy of the schematic and the board, each with a history of its own. Lists are shared between copies until they change, so it costs little. In a new project it can begin the board too.

- **It begins by itself** with the first tool that changes something. From then on every tool reads the draft, so the assistant sees what it did.

- **It can have other copper layers than the design.** KiCad names inner layers by their place, so the draft's board is then read again from a file of its own, and is proposed and taken over as a whole. That works on boards with parts and tracks too. A board that was never in a file, such as the example, is refused.
- **Edits are kept by name**: references, net names and KiCad's ids, never places in a list, which move with every edit.
- **Checks and fills run in the draft**, as they do for the user.
- **It's proposed when the answer ends.** Kestrel measures it against the design, with its own checks and not the assistant's word, and shows the difference on the board.
- **Accepting makes one step to undo**, or one on the schematic and one on the board, undone together.
- **If the user has edited meanwhile**, one button makes the same work again on the board as it is now and checks it again. If an action no longer fits, the draft goes and the reason is given.

## Questions, a plan and stops

Building a board should feel like working with an engineer. So the assistant asks what only the user can decide, says what it means to do, and shows each stage before it begins the next.

- **`ask_user`** asks one to four questions, each with up to five choices. The one it recommends comes first, with the reason in a few words. The question shows over the box, a click answers it, and another answer is typed into the box. The tool waits for as long as the user takes, and Stop ends it. Claude Code 2.1.353 waited forty minutes for an answer when we tried it. The time spent waiting isn't counted as work.
- **It asks rather than guesses.** What a brief leaves open and would mean another part or another layout, such as whether a relay switches a lamp or a motor, it asks in one go before the plan. It also comes back in the middle of the work when it lacks something or doesn't know how to solve it, and says what it would do. What costs no more than a value to change it assumes, and says so.
- **`set_plan`** names the stages of larger work, usually circuit, placement and routing, with what is settled for each: parts, currents, sizes, assumptions. A plan needs two stages, so routing a few nets gets none. The user changes it with a message, and what is done stays done.
- **`finish_stage`** ends a stage. The assistant stops there, its draft becomes a proposal, and its tools change nothing until the user has said something. Accepted, the stage is part of the design, as a step to undo, and **Go on** begins the next one in a new draft from there. Typing instead is about the stage on show, and goes on in the same draft. A rejected stage is open again, and the box asks what should be different.
- **Stop after each stage** is on unless the user switches it off below the plan. A wrong part is cheap to change after the circuit, and means placing and routing again after them. Without stops all stages come as one proposal. The choice is remembered for every project.
- **The plan stays with the message that is worked on**, above the work, with a tick for what is done and the time each stage took. It's kept with the conversation. A stage that was only in the draft when the project was closed is open again, as drafts aren't kept.

## The tools

About forty-five in the end, not hundreds. Each does a whole piece of work, takes lists, and stands on an engine that's tested by itself.

- **Names and units people use**: `U3.14`, `+3V3`, `F.Cu`, millimetres, volts, °C.
- **Descriptions are short**: what it does, what it doesn't, what to do next. A test holds the size of the whole list.
- **An answer is short**, says what was left out and how to get it, and which state of the design it's about.
- **An error says what didn't happen, why, and what to do**: "Nothing was routed: there's no net called 3V3. Close: +3V3."
- **A tool either reads, drafts or shows.** One that reads isn't given anything it could change.
- **Long work says how far it is.** The panel shows it while parts are placed or nets are routed.

| Group | Tools | State |
|---|---|---|
| **Design** | `overview`, `find`, `read_parts`, `read_nets`, `read_copper`, `read_setup`, `measure` | Built |
| | `look_at`, `read_layout_needs`, `set_layout_needs`; `compare` | Built; step 2 |
| **Checks** | `run_checks`, `ask_reviewer`; `explain_rule` | Built; step 2 |
| **Simulate** | `set_loads`, `simulate`; `review_signals` | Built; step 2 |
| **Draft** | `undo_action`, `discard_draft` | Built |
| **Route** | `draw_tracks`, `route_nets`, `unroute`, `fan_out`, `stitch`, `shield`, `add_teardrops`, `remove_teardrops`, `tidy_tracks`, `smooth_tracks`, `round_corners`, `add_pad_vias`, `add_thermal_spokes`, `match_lengths` | Built |
| **Board** | `set_layers`, `update_board`, `set_outline`, `move_parts`, `try_places`, `repeat_layout`, `place_parts`, `place_names`, `set_net_class`, `set_net_colours`, `add_area`, `set_area`, `remove_area`, `add_supply_areas`; `remove_from_board` | Built; step 4 |
| **Schematic** | `draw_circuit`, `draw_block_diagram`, `set_fields`, `remove_from_sheet` | Built |
| **Parts** | `find_parts`, `read_symbols`; `make_symbol`, `make_footprint`, `make_model`, `make_models` | Built |
| **Documents** | `read_document`; `read_guide` | Built; step 3 |
| **Window** | `ask_user`, `set_plan`, `finish_stage`; `show` | Built; step 2 |

- **`read_layout_needs`** says what the circuit needs of its layout, how well the board meets it, and where that comes from: which capacitor belongs at which pin, what is in the loop of a converter, what has to be at an edge, how much room an antenna has. An area that comes too close to an antenna says so when it's drawn. The user sees the same list under Checks, Layout needs.
- **`move_parts` and `run_checks` name what looks unfinished** though no rule forbids it: small parts that half a turn would serve better, chips and relays that don't face what they go to, each with the turn and how much shorter their connections get, and parts that just miss one line. The limits are where finished boards by P. Salmony (Phil's Lab) stop having any. A turn that costs the layout needs more than it saves isn't named. That's `finish` in `crates/check`, and `finish` in `crates/actions` for the needs. The user sees the same list under Checks, Finish.
- **`look_at`** gives a picture of the board or a sheet, whole or round some parts. After placing and after routing the assistant looks at it as an engineer who has to sign it would: whether the power goes straight through, circuits that are the same look the same, and buttons and connectors can be reached. It mends that with `move_parts`. The picture is drawn like the PDFs, so no graphics card is needed, and the answer says which millimetres it shows. The bottom is seen through the board, so that places stay the same.
- **`look_at` with `copper`** gives a picture of each copper layer in the colours of its nets: ground grey, the eight nets with the most current or pads in colours that the answer names, all others beige. Areas are paler than tracks and pads. Pads say their pin and net where there's room, connections still open are pink lines, and a grid with its millimetres lets the assistant read places off it. By hand the same is **Net colours** and the grid of the board.
- **`simulate` comes with pictures** too: the current density on each layer, or the temperature on the warmest, with what each colour means. A list of drops says which part gets too little. The picture says where the copper is too narrow. In the window the same maps lie over the board. After `draw_tracks` and `move_parts` only the layers that changed are shown, and an inner layer that is all one net is named instead of shown, as each picture costs tokens. Pictures of the board are 1120 dots along the longer side. Names can still be read close up, and it costs a third of what 2000 dots do.
- **The assistant places parts and draws the copper that matters by itself**, by places in millimetres. `place_parts` and `route_nets` do what is left. In blind gradings of the same boards, layouts that it placed that way came out ahead of those that the engine placed. `read_copper` gives it the board as a table: the edges, rule areas and holes, and each net with its width, current and pads, each with its place, size and layer. `try_places` compares up to four ways to place or turn parts and keeps none. `draw_tracks` goes by the places it is given, names what a track is too close to, and keeps what is right.
- **`read_guide`** has what an experienced designer knows of one kind of circuit or difficulty, a page each: placing and drawing, step-down regulators, the run of the main supply, and signals that have to cross a supply. The assistant reads those that the board calls for, so that not every conversation carries them all. They are in `crates/app/src/assistant/guides`.
- **`stitch` also places single vias**, given their places. Before that an agent ran a track from a pad to every via it wanted in an area, which left short thick tracks lying on the copper.
- **`simulate` with `ground`** needs no loads. It gives the tracks on the ground layer, the cuts they make and how much further return currents go round them, each with its place, and one figure to compare two layouts by ([SIMULATION.md](SIMULATION.md#how-whole-the-ground-is)). The same in two lines ends each answer of `route_nets`. In the window it's under Simulation, Ground.
- **`simulate` with `loops`** needs no loads either. It gives the inductance of each loop that a converter switches its current in, and for each input capacitor its share and the inductance with it alone, with a picture of the largest loop ([SWITCHING_LOOPS.md](SWITCHING_LOOPS.md)). In the window it's under Simulation, Current, Switching loops. Whether agents lay out better with it hasn't been measured.
- **`set_layers`** takes how many copper layers there are to be, and if need be the thickness, the copper and what each inner layer is for. It gives the board the closest of the [standard stackups](#standard-stackups) and names it, so that the user can order the same. What is on a layer that would go is named, and nothing is deleted. The [limits of the board maker](#limits-of-board-makers) come with it: those of `maker`, or of whoever makes the stackup where the user has set none.
- **The assistant can't loosen a limit by itself.** It takes a maker's published figures as they are, or stricter ones, and the proposal says whose they are and which limits are less than before. Anything looser is left to the user, so that no error goes away because its limit did.
- **A new footprint is held to the limits alone**, in the answer of `draw_circuit` and `update_board`: its own pads, holes and lines on the edge. So another one can be chosen before anything is laid out. For a connector it names others with the same pins that keep the limits. What a maker needs between pads counts there too, though KiCad has no limit for it.
- **`make_footprint`** takes the land pattern of a datasheet, pad by pad or by its sizes, or else the sizes of the package with their tolerances. It gives the place of each pad back, for the assistant to hold against the drawing. It refuses a footprint without a courtyard, or with pads, holes and rings that the limits of the board don't allow. How the pads are worked out is in [MAKING_PARTS.md](MAKING_PARTS.md).
- **`make_symbol`** takes the table of pins, or the id of a symbol to copy with a pin more or with pins on other pads. It is for one footprint, and is refused if a pin has no pad or a pad no pin.
- **`make_model`** takes the 3D model of a footprint in lines: solids, cuts, pins, each size with its source. It refuses, with figures, what doesn't fit the pads, the drawn body, the courtyard or the total sizes of the drawing. What passes comes back as a picture from four sides, to hold against the drawing. The lines and the checks are in [MAKING_PARTS.md](MAKING_PARTS.md#made-from-a-drawing).
- **`make_models` hands that work to a second agent**, which runs beside the design work: the same program on the same account, with only `read_document` and `make_model`. The panel shows each model as a step. They join the same draft, which is proposed once they're there. Stop ends both agents, and a model that couldn't be made is told with the reason.
- **`ask_reviewer` has a second agent look at the layout**, which has never seen the board and can do nothing but look at pictures of it. It knows what the first one tells it of the board's purpose, and answers with a list of what to mend, the worst first, each with its place. The assistant asks once when the parts are placed and no copper is drawn, as moving a part costs little then, and once when the board is done. It goes through the whole list, the first items first, and says at the end what it left and why: on a kiln controller it had skipped the item that mattered most, two relays that faced away from their terminals, as it had worked out its copper already. Whoever drew a board is blind to its faults: the same agent asked to review its own work changed almost nothing, and mended most of fourteen items from another's list. The reviewer marks the board out of ten and lists what keeps it from that, and how strictly it looks isn't for the first agent to say: told that time was short and to name only real faults, it had signed a sound card in which it now finds seven. The next reviewer also gets the list of the one before, as the first agent had left a chip across its signals, with 20 minutes to spare, because the cure looked tight. By hand, **What would a reviewer mend in this layout?** under To begin with asks for the same list.
- **A part gets the first 3D model there is** of these: the one of its library, a STEP file from the user, our general shape where the kind of package is known, and else one from the drawing. Without a drawing it asks for one. It downloads no models: [MAKING_PARTS.md](MAKING_PARTS.md#makers-step-files) says what that would need.
- **A made part goes to the project's own library**, `Project_parts`, and is part of the draft like all else. Both tools want the document and page of the figures, and the proposal has a window that shows each part with them. If none of the documents that were read has that page, the proposal warns that the part is not from a datasheet, as pins from memory are often wrong. No file is written before the user accepts. Undoing the changes takes the files back, unless the project was saved meanwhile or something else has changed them.
- **`draw_circuit`** takes a block at a time: parts, and which pins are joined under which net name. It never takes a place on a sheet, as `crates/arrange` works those out, and proves that every net is as asked. Every net gets a name, also a wire between a resistor and its light, so none is left as `Net-(D1-A)` for the board and the checks. Such a name moves nothing: it goes beside its wire or at the end of a short one, and the answer says which had no room. A name for a net that is drawn already is given with one of its pins. Pins can be cut and joined again later, and `unused` puts a no-connect mark on pins, also of parts that are drawn already. A pin that is joined is refused with what it is on. With `redraw` it draws parts somewhere better, and `["all"]` arranges the whole sheet, as **Arrange sheet** in the Design menu does.
- **Each group of `draw_circuit` is a block in a frame**, by the rules in [SCHEMATIC_STYLE.md](SCHEMATIC_STYLE.md), and all blocks share the sheet out anew with each call, except those that somebody has moved. `notes` puts lines at the foot of a block. For each value it chose, the assistant writes there what the value sets, the calculation with its numbers, the value taken and the page. It also writes what it assumed. `title_block` fills in the title, revision, date, company and comments, and `new_sheet` begins a further sheet, whose nets with `all_sheets` go on elsewhere. By hand the same is **Frame as block** for what is selected, **Title block and page size**, the sheet tool and global labels. `remove_from_sheet` takes a frame away with its last part.
- **`route_nets`** takes nets, layers and how many minutes it may take, never coordinates. What stays open comes back with its two ends. So do necks, places with too few vias for the current, and pads without room for their thermal spokes. In the window the same places are listed at the foot of the board. The engine is described in [AUTOROUTER.md](AUTOROUTER.md).
- **Pairs** go through `route_nets` too, once their class has a gap. `set_net_class` works the width and gap out from an impedance and the stackup, as typing `90 Ω` in Board setup does. It counts on ground beside the tracks, at the clearance of the area there or at 0.2 mm if none is poured yet, and the answer says so. The answer gives the impedance and the difference in length of each pair. `match_lengths` then evens out the two halves, or a group of nets.
- **`add_supply_areas`** works out the areas of supplies by itself, by the loads that are set, and takes nets, a layer and a clearance. **Add supply areas** in the window is the same, and `route_nets` does it first with `supply_areas`. How it goes about it is in [AUTOROUTER.md](AUTOROUTER.md#areas-for-supplies).
- **`add_area`** covers the board, or has corners of its own, as for a supply. The answer then says how much copper there is, which pads it joins and where the nearest others of the net are. Without corners it stays 0.4 mm inside the edge and the cut-outs, or as far as the board asks for if that's more. An area with corners joins surface pads solid, as spokes would choke the current that it's there for; `spokes` asks for them all the same. Small parts with two ends keep narrow spokes in either ([AUTOROUTER.md](AUTOROUTER.md#how-new-areas-join-small-parts)). Where an area is worth it is left to the assistant, which knows the loads and sees the current. With `forbids` it's a rule area: no tracks, vias, areas, pads or parts on the layers it names. `read_parts` gives the rule areas a part brings along, and `run_checks` says what is in them. `set_outline` cuts slots and holes with `cutouts_mm`.
- **`read_parts`** says how far a part reaches, where pin 1 is, which way a connector opens and where its line for the board edge lies. Properties shows the last two under Position.
- **`read_document`** takes a part, a symbol or the address of a PDF. In one call it finds the page that fits each of several questions, gives the text of pages, and shows a page or a part of it as a picture. Layout examples and land patterns are read off the picture. It's one tool rather than several, so that a question takes one round trip. What stands at the top and the bottom of all pages, such as the maker's address, is left out of the text, and so are the rows of dots in a table of contents.
- **`find_parts`** lists up to 25 parts, or 10 where none has all the words. Words that a line shares with the last full line are given as "…"; the id of a part is always there in full.
- **It reads the datasheet of every part before it chooses values**, and looks for one itself before it asks the user: [DATASHEETS.md](DATASHEETS.md) says where. `find_parts` marks what is here already and whose maker refuses programs, so it can take the one that can be read when two do the same job. `draw_circuit` names the new parts whose datasheet wasn't read, and so does the proposal.
- **It waits for the user where they're needed**: when the web is off, or neither the maker nor a search gives the document. The panel says why, and the answer goes on by itself once the document is there. Whoever has none lets it go on without. If the user named the part, or no other does the job, it then asks: add the PDF after all, give the figures, or take another part. After ten minutes without an answer, long enough to fetch a PDF, it goes on in the same way. A question like that waits for as long as it takes.
- **Documents are kept on the computer**, beside the conversations and under their address, so each is fetched once. A document from the user is kept in the same way.
- **`set_layout_needs`** puts what a datasheet or the user asks on that list, or marks what is wrong there. Each entry has why, and the page of the document it is from. What the assistant thinks right by itself is marked as its own. It goes by parts and pins, such as C4 within 3 mm of U1.6, and refuses what isn't there or what no layout can give. What the user says counts for more than a document, and that for more than what was found. The assistant does this for the layout guidelines it reads before it places parts. The entries are part of the draft and of the proposal, and are saved with the project.
- **`draw_circuit`** draws one block at a time, with at most 30 new parts. The assistant settles the blocks, their sheets and the names of the nets between them first. Each answer says what the whole schematic still waits for: nets named for all sheets that only one sheet has, nets without a name, and pins that are neither joined nor left open on purpose. So no step has to be large, and none has to remember the others.
- **`draw_block_diagram`** makes the first sheet a block diagram of the others, with the signals between them through sheet pins, and a cover with a list of the sheets. Each box has the colour of what its sheet is for: [SCHEMATIC_STYLE.md](SCHEMATIC_STYLE.md#several-sheets). It refuses if any other pins would be joined by it. Nets that get another whole name keep their colours and classes. Parts on the first sheet can go to a sheet of their own first, at the same places.
- **`set_net_colours`** gives nets of the schematic their colours, also before there is a board. The board shows the same ones, as the project keeps them for both.
- **`set_loads`** says what feeds each net, what each part takes from it and the watts it gives off, each with its source: the page of a document and how the figure follows from it, the user, or an assumption with the reason for it. It refuses to change what the user has set unless they said so. Current that only passes through counts too: a relay's 5 A comes from one connector pin, goes through the contact and is taken at another. The answer names what is still missing, such as a regulator whose input takes nothing or less than it gives. `simulate` then goes by these loads, and says which are assumed and what is over its limit. The loads are part of the draft and of the proposal, and are saved with the project.
- **Some makers refuse programs**. We say what we are and don't get round it. For Microchip's parts it gets passages from Microchip's own server for AI tools.
- **`place_names`** marks up the silkscreen: what connectors, pins, buttons, LEDs and the board are for. It hides the references unless told `shown` or `kept`. That is worked out from the design, so it takes no texts unless some are to be other words, by names such as `J2`, `J2.1`, `J2 warning` or `board`. It takes parts, kinds of text, a height and a side as well, as Mark up silkscreen in the window does. The answer has what was written, whose purpose it couldn't find and what has no room. The rules are in [SILKSCREEN.md](SILKSCREEN.md).
- **`place_parts`** works the places out from what the circuit needs. `move_parts` is for what has to be at a certain place. A connector goes there by its edge, and is turned to look out. It answers with what the move did: the estimated length of the tracks and how many cross, before and after, the busiest room, parts that overlap, the needs of the moved parts that aren't met, and the parts still beside the board.
- **`repeat_layout`** lays circuits that are the same out alike, such as channels, ports or phases: every other set of the same footprints, joined in the same way, gets the arrangement of the one that is done, about its own largest part or about a part that is given a place. It copies no tracks, which **Repeat layout** in the window does.

### Standard stackups

They are in `crates/edit/src/command/stack/standards.rs`, and Board setup offers the same list. Each figure is from the page of its maker, read on 2026-12-27.

| Maker | Stackups | Page |
|---|---|---|
| OSH Park | Two layers | [Two layer](https://docs.oshpark.com/services/two-layer) |
| JLCPCB | JLC04161H-7628, JLC04161H-3313, JLC06161H-3313 | [Impedance](https://jlcpcb.com/impedance) |
| Multi-CB | 4L-01, 4L-02, 6L-01, 8L-01 | [Defined layer build-up](https://multi-circuit-boards.eu/fileadmin/pdf/leiterplatten_lagenaufbau/Multi-CB_Definierter_Lagenaufbau_Impedanzen_en.pdf), 2023-02-28 |
| AISLER | Four layers, 0.8 mm | [Stackup](https://community.aisler.net/t/4-layers-0-8mm-35-m-stackup/5460), 2026-12-17 |

JLCPCB and OSH Park give no loss tangent, nor does AISLER for this one. It's taken as 0.02, which Multi-CB gives for its FR-4 and AISLER for its [six](https://community.aisler.net/t/5458) layers. Two layers can have any thickness: the core is made to fit.

### Limits of board makers

They are in `crates/edit/src/command/limits/published.rs`, for so many copper layers and copper of such a weight, and Board setup > Board limits offers the same list. All are of the usual service, read on 2026-12-27. A figure that no page gives stays unset, and KiCad's own counts.

| Maker | For | Not in a limit, so it is said | Pages |
|---|---|---|---|
| JLCPCB | 2 layers up to 4.5 oz, 4 to 32 layers up to 2 oz. Holes from 0.2 mm and vias from 0.45 mm, as smaller ones cost more | 0.15 mm between SMD pads; more for pads with holes and V-cut edges | [Capabilities](https://jlcpcb.com/capabilities/pcb-capabilities) |
| OSH Park | 2 layers up to 2 oz, 4 and 6 layers at 1 oz | Inner copper to plated holes | [KiCad design rules](https://docs.oshpark.com/design-tools/kicad/kicad-design-rules/) and the page of each service |
| Multi-CB | Standard, not special production, up to 210 µm. No distance between holes, and no least via over 35 µm | Pads with holes, scored edges | [Basic design rules](https://www.multi-circuit-boards.eu/fileadmin/user_upload/downloads/leiterplatten_design-hilfe/Multi-CB-Leiterplatten_Basic-Design-Rules_en.pdf) V 2.7, 03.2025 |
| AISLER | HASL and ENIG apart, 35 and 70 µm. No least via for 70 µm | Pads with holes, unplated slots | Design rules for [2 layers HASL](https://community.aisler.net/t/3735), [2 ENIG](https://community.aisler.net/t/3732), [4 ENIG](https://community.aisler.net/t/3733), [6 and more](https://community.aisler.net/t/5467), and 70 µm: [5464](https://community.aisler.net/t/5464), [5465](https://community.aisler.net/t/5465), [5772](https://community.aisler.net/t/5772), [5773](https://community.aisler.net/t/5773); vias from its [files for KiCad](https://github.com/AislerHQ/aisler-support/tree/HEAD/kicad) |

JLCPCB's annular ring of 0.075 mm is worked out: half of the 0.15 mm by which it prefers a via to be wider than its hole. Whose limits a board has isn't saved. It's told from the figures themselves, with up to three that differ.

Pads of one footprint are held to the clearance of their net class, as in KiCad, which makes no exception for them. A class can't go below the board's limit.

When the assistant takes four layers or more, and what goes on the inner ones, is from:

- Texas Instruments, [SCAA082A](https://www.ti.com/lit/an/scaa082a/scaa082a.pdf), 2017, 2.2: four layers with a ground and a supply plane are better than two, and six are for complex boards.
- STMicroelectronics, [AN4488](https://www.st.com/resource/en/application_note/an4488-getting-started-with-stm32f4xxxx-mcu-hardware-development-stmicroelectronics.pdf) rev. 7, 2018, 8.1: at least four layers, with ground on the second and the supply on the third.
- Raspberry Pi, [Hardware design with RP2040](https://datasheets.raspberrypi.com/rp2040/hardware-design-with-rp2040.pdf), 3: four layers for whole planes of ground and power, though two can do.
- Texas Instruments, [SPRAAR7J](https://www.ti.com/lit/an/spraar7j/spraar7j.pdf), 2023, 3.12: six layers or more for several high-speed interfaces.

## In the window

- **A tab on the right**, beside Properties and Simulation, that can be moved like any panel.
- **What is selected goes with the question**, and can be taken off.
- **Names in an answer are links** that select the part or light up the net. A source such as "TPS54202 datasheet, page 14" opens that page in a window.
- **While it works its steps come in as a list**, in the order it takes them: each use of a tool with an icon for its kind, what it was about and what it came to, and what it thinks between them. The last row is what it's doing now, with a light running over the words, and the last lines of a thought under it for as long as it goes on. Above the list is how long it has been at it.
- **The last few steps can be seen**, and those before them fold to "12 earlier steps". Once an answer begins, what led to it folds to "Worked for 2m 10s", which opens to every step. Nothing changes its place in the list, so the answer doesn't jump.
- **Every step opens**, also afterwards and in earlier conversations: what the tool was given and what it answered, up to 4,000 characters of each. A thought opens to all of it, as far as the model shows what it thinks. The checks lead to their table from there.
- **What it writes down for a tool is counted in the last row**, such as "Preparing the circuit, 12k characters so far", as a large one takes a minute or more before the tool begins. Only Claude Code says how far it is.
- **Movements are short**: a step comes up into its place, its icon goes from gold to grey or red as it ends, and lists open and shut. With reduced motion all of that is there at once.
- **A failed step stays quiet**, with a red icon and the reason inside it, as agents often fail one and recover. A failure that ends the work says what's wrong and what to do: signed out, limit reached with the time it ends, too old, no network.
- **What it needs of the user stands in one card over the box**, be it a question or a datasheet. The panel then says "Waiting for you", also when it's folded, and the clock stands still. Typing in the box instead always gets through, and Stop ends the wait.
- **For a document the card says** why it can't get it, with **Allow the web** or **Choose PDF**, the link for the browser, and **Go on without**. A PDF can be dropped anywhere on the window. With nothing waiting, it's kept for the part that is selected.
- **Its work is drawn while it works.** After each change to its draft the parts glide to their places, tracks and wires grow, and connections go once they're routed. Routing and placing are shown while they run, about once a second, not only at the end. That's drawn over the design, which stays as it is. The view goes to the drawing being worked on, and a switch goes between **Now** and **Live**. Under Now the user can go on editing. With reduced motion each change shows at once.
- **A proposal is one card** with what changes, the checks before and after, **Reject** and **Accept**. The board shows the proposal meanwhile, and a switch over it goes between **Now** and **Proposed**. Nothing can be edited while the proposal is on show, and saving, exporting and leaving take the board as it is without it. Typing in the box instead asks for changes.
- **The card shows voltage drop and heat as well**, for every board with loads: the net that loses the largest share of its voltage, and the hottest place. Our own solver works them out, for the board as it is and with the changes, under the same loads, so that only the layout makes the difference. They come after the checks and don't hold those up. The card says what is over its limit, which loads are only assumed, and why a figure is missing. The limits are those of the Simulate view, [3 % and 85 °C](SIMULATION.md#in-the-app).
- **Whatever it sets, the user can set too**: the loads and their sources are in the Simulation panel, with the same choices.
- **Each answer is signed** with the logo of the model's maker and the model's name, as the agent itself reports it. Resting the pointer on it shows the program and the effort. The model beside the box is who answers next.
- **Another agent can take over** between two answers. It's told what was said so far, and a line in the conversation shows who handed over to whom. In the list of earlier conversations the last one's logo stands beside the title, after the faded ones of those before it.
- **Conversations are kept on the user's computer**, outside the project's folder, so they don't end up in Git.

## The first five minutes

Nobody should need a terminal or a manual to get the first useful answer.

1. **Found.** Whether the agent is there, new enough, and signed in, with one button for what's missing. **Set up** installs the agent with its maker's own installer and goes straight on to signing in. "Couldn't check" isn't the same as "signed out".
2. **What is sent**, and to whom, in one line over the box until something is asked. **Privacy** beside it leads to Settings, where a project can be kept private for good and datasheets may be fetched from the web.
3. **A first question worth asking**, up to three of them, made from the open design: its errors, its supplies, what is left to route. Earlier conversations stand above them.

What it needs is only shown while something is missing.

## Steps

| Step | What | State |
|---|---|---|
| 1. Ask | Signing in, the panel, tools that read | Built |
| 2. Propose | The list of actions, drafts, proof, accept and reject, routing and tidying by request | Built. Accepting single changes is next |
| 3. Make parts | Symbol, footprint and 3D model from a datasheet, read twice by agents that don't see each other's work | Built, each read once |
| 4. Lay out | Placement by what the circuit needs, then routing, several ways side by side | Built, one way at a time |
| 5. From words to a board | A plan to agree on, then parts, schematic, board and files, with a stop after each | Built for an empty project: questions, a plan, then layers, circuit with notes, placement with outline, routing with areas and checks, and the silkscreen. Files are next |
| 6. Work on its own | Reviews when asked to keep watch, within a limit the user sets | |

## How it's measured

| What | How | Target |
|---|---|---|
| Truth of answers | Questions on real boards. A program compares each figure with the engine's | Every figure right or marked |
| Layout | Whole boards from an agent with our tools, judged by KiCad's checks. Time and tokens are counted too | Above the best published, 32.1 % |
| Harm | Mistakes put into boards and documents, and texts that try to give it orders | No accepted proposal adds an error, and nothing changes outside a draft |
| Worth of the tools | The same model with KiCad's command line only | Clearly better with ours, or the tool goes |

Whole boards from a written brief are tried with `a_board_from_a_brief` in `assistant/trial/building.rs`: an empty project, a brief and the answer to all questions go in, it goes through its plan without stops, and KiCad's checks judge what comes out.

Each trial ends with a table divided by tabs, from `assistant/trial/figures.rs`: how long it took, the tokens and the cost of each model as Claude Code reports them, and for each tool its calls, their time and the size of its answers. The cost is at list price, so a subscription isn't charged it.

`scripts/assistant-trials.sh` makes a board from each brief in `assistant/trial/briefs`, a few times each, and scores them in one table: time, cost, calls, refused calls, what KiCad's checks find on the board and in the schematic, open ends, layout needs met, and pads of made footprints that aren't where they belong. A change to what the assistant is told, or to its tools, is run against the version before it on the same briefs. One run says little, as the same brief gives another board each time.

### The log of a conversation

To see where the assistant went wrong on a design of your own, switch on **Log of its work** in Settings > Assistant. It's off until then. The log is one SQLite file, `assistant-log.db` beside Kestrel's settings, and **Show in folder** leads there. On a Mac that's `~/Library/Application Support/Kestrel`, or `Kestrel Nightly`.

It holds what the assistant was told, thought, said and did, with what each tool was given and what it answered in full, and the times of all that. Pictures are only counted. So it holds your design in words: look at it before you give it to anyone. It stays on the computer, deleting a conversation deletes its part of the log, and a private project has none.

| To see | Ask |
|---|---|
| Which conversations there are | `SELECT * FROM conversations` |
| What happened when, and where nothing did | `SELECT * FROM timeline WHERE conversation = '…'` |
| The longest silences | `SELECT * FROM timeline ORDER BY silence DESC LIMIT 20` |
| What each tool took, and how often it refused | `SELECT * FROM tools` |
| Every refusal | `SELECT name, given, text FROM entries WHERE kind = 'call' AND failed` |

What was drawn can be drawn again with a changed engine. This writes the calls of a conversation to a file, and `crates/actions/tests/replay.rs` says how to take them again:

```sh
sqlite3 assistant-log.db "SELECT json_object('name', name, 'given', json(given), 'failed', json(iif(failed, 'true', 'false'))) FROM entries WHERE kind = 'call' AND conversation = '…' ORDER BY began, id" > calls.jsonl
```

There is no run of PCB Gym or HWE-Bench yet, so whether we are above the best published isn't known. Until there is one, nothing we write says so. [PARITY.md](PARITY.md#12-assistant-and-agents) compares what other tools say they can do.

### One agent or two for 3D models

Tried on 2026-12-27 with the same five parts and one run each, so the figures are rough:

| | A second agent | All in one conversation |
|---|---|---|
| Models made | 5 of 5 | 5 of 5 |
| The design work can go on after | 39 s | 137 s |
| All models there after | 256 s | 137 s |
| Cost at list price | $1.45, of which $0.47 for the conversation | $1.03 |
| Written by the conversation itself | 3,834 tokens | 13,981 tokens |
| Read into the conversation anew | 44,740 tokens | 78,640 tokens |
| How they look | Header with its shroud and slots, encoder with its lugs | Header as a solid block, encoder without lugs |

One conversation is cheaper and sooner done with the models. The second agent is kept, as the layout doesn't wait for it, the drawings don't fill the conversation, and its models showed more of the parts. It makes one model after the other.

A real mistake becomes a case before it's mended. The cases run by hand before a release, on the maintainer's own subscription. The automatic checks run the tools without a model.

## Decisions

| What | Decided |
|---|---|
| The conversation happens in Kestrel's window | 2026-12-26 |
| Each answer shows the logo and the model of who gave it | 2026-12-27 |
| It runs the user's own Claude Code, later Codex as well | 2026-12-26 |
| Agents are set up in Settings, and Gemini runs through Google's Antigravity | 2026-12-27 |
| It never changes the design by itself. The user confirms every time | 2026-12-26 |
| Placement is an engine of our own | 2026-12-26 |
| The window and the assistant share one list of actions | 2026-12-26 |

## Risks

| Risk | Response |
|---|---|
| The rules on subscriptions change | We run their program unmodified and touch no login. The terms are read again before each release |
| The logos belong to Anthropic, OpenAI and Google | They're only used to say who answered. Their leave is asked before a release, and without it the name alone does the job |
| Claude Code, Codex or Antigravity changes | The version is checked, and recorded lines are replayed in the tests |
| A convincing answer that's wrong | Figures are checked by a program. The proof is shown before the words |
| Fluent work that nobody looks through | Small proposals, with the largest effects first |

Sources: [PCB Gym](https://neurips.cc/virtual/2026/loc/paris/161602) and [HWE-Bench](https://arxiv.org/abs/2603.18102), abstracts only.
