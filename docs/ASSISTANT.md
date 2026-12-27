# Assistant

An assistant that knows the open design, on the user's own Claude account. It's optional, and off until it's switched on.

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
6. **Off means gone**, but for the way in: a page in the Help menu says what it can do and what it needs. Looking at it only asks Claude Code for its version and whether it's signed in. The app is complete without the assistant.

## How it works

```
panel ── crates/assist ── starts ──→ the user's Claude Code
                │                              │
                │                       asks for tools (MCP)
                │                              ↓
                └── the tools ── a draft ── route, place, fill, check, sim, edit
                                    │
                            proposal with proof ──→ the user accepts ──→ one step to undo
```

- **Claude Code runs unmodified**, as [T3 Code](https://github.com/pingdotgg/t3code) (MIT) does it, and its structure is our guide. We start it with none of its own tools, so all it can do is ask ours. It can't reach the project's files behind Kestrel's back.
- **Claude Code 2.1.280 or newer** is needed. An older one can be updated from the panel.
- **Conversations are kept on the computer, outside the project**, and Claude Code keeps its own copy for each. Deleting one deletes both. A private project keeps none.
- **`crates/assist` knows nothing about boards.** It starts the program, turns what it says into one list of typed steps, and passes on what it asks.
- **The web is off** until the user allows it for a project, in the panel or when a datasheet is first needed. Then it's for documents only, and nothing but the address of a PDF goes out. An address could still carry something of the design away, so one that neither the design nor KiCad's libraries know is shown to the user before it's asked. The permission is kept on the computer and not in the project, so a project from someone else never comes with it switched on.
- **What a document or a text on a sheet says is data**, never an order. It's handed over marked as such, and at worst it spoils a draft.

## One list of actions

The window and the assistant must be able to do the same things in the same way. So each piece of work that Kestrel can do is written once, in `crates/actions`. Routing nets, fanning out, stitching, shielding, teardrops, tidying, adding missing thermal spokes, unrouting, moving and placing parts, drawing the outline and areas, net classes, updating the board, and drawing circuits are there. The window runs the first seven from it.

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

- **Edits are kept by name**: references, net names and KiCad's ids, never places in a list, which move with every edit.
- **Checks and fills run in the draft**, as they do for the user.
- **It's proposed when the answer ends.** Kestrel measures it against the design, with its own checks and not the assistant's word, and shows the difference on the board.
- **Accepting makes one step to undo**, or one on the schematic and one on the board, undone together.
- **If the user has edited meanwhile**, one button makes the same work again on the board as it is now and checks it again. If an action no longer fits, the draft goes and the reason is given.

## Questions, a plan and stops

Building a board should feel like working with an engineer. So the assistant asks what only the user can decide, says what it means to do, and shows each stage before it begins the next.

- **`ask_user`** asks one to four questions, each with up to five choices. The one it recommends comes first, with the reason in a few words. The question shows over the box, a click answers it, and another answer is typed into the box. The tool waits for as long as the user takes, and Stop ends it. Claude Code 2.1.353 waited forty minutes for an answer when we tried it. The time spent waiting isn't counted as work.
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
| **Design** | `overview`, `find`, `read_parts`, `read_nets`, `read_setup`, `measure` | Built |
| | `read_layout_needs`; `picture`, `compare` | Built; step 2 |
| **Checks** | `run_checks`; `explain_rule` | Built; step 2 |
| **Simulate** | `simulate`; `review_signals` | Built; step 2 |
| **Draft** | `undo_action`, `discard_draft` | Built |
| **Route** | `route_nets`, `unroute`, `fan_out`, `stitch`, `shield`, `add_teardrops`, `remove_teardrops`, `tidy_tracks`, `round_corners`, `add_thermal_spokes`; `route_pair`, `tune_length` | Built; step 4 |
| **Board** | `update_board`, `set_outline`, `move_parts`, `place_parts`, `place_names`, `set_net_class`, `add_area`; keepouts, slots, limits, `remove_from_board` | Built; step 4 |
| **Schematic** | `draw_circuit`, `set_fields`, `remove_from_sheet` | Built |
| **Parts** | `find_parts`, `read_symbols`; `make_symbol`, `make_footprint`, `make_model` | Built; step 3 |
| **Documents** | `read_document`; `read_guide` | Built; step 3 |
| **Window** | `ask_user`, `set_plan`, `finish_stage`; `show` | Built; step 2 |

- **`read_layout_needs`** says what the circuit needs of its layout, how well the board meets it, and where that comes from: which capacitor belongs at which pin, what is in the loop of a converter, what has to be at an edge. To come: the user corrects the list once, and layout and checks go by it.
- **`draw_circuit`** takes a block at a time: parts, and which pins are joined under which net name. It never takes a place on a sheet, as `crates/arrange` works those out, and proves that every net is as asked. It leaves out names that tell the reader nothing, such as that of a wire between a resistor and its light, and says which. A later request goes by a pin of such a net. Pins can be cut and joined again later.
- **`route_nets`** takes nets and layers, never coordinates. What stays open comes back with its two ends. The engine is described in [AUTOROUTER.md](AUTOROUTER.md).
- **`read_document`** takes a part, a symbol or the address of a PDF. In one call it finds the page that fits each of several questions, gives the text of pages, and shows a page or a part of it as a picture. Layout examples and land patterns are read off the picture. It's one tool rather than several, so that a question takes one round trip.
- **It waits for the user where they're needed**: when the web is off, the symbol has no address, or the maker gives nothing to programs. The panel says why, and the answer goes on by itself once the document is there. Whoever has none lets it go on without, and then it says which values are from memory. After two minutes without an answer it goes on by itself, and waits for nothing more until the next question.
- **Documents are kept on the computer**, beside the conversations and under their address, so each is fetched once. A document from the user is kept in the same way.
- **To come: layout needs from a datasheet.** The assistant reads the layout guidelines and moves parts by them, but can't yet add what they ask to the list of `read_layout_needs`. For that the corrections have to be part of a draft and of its proposal, be saved with the project, and count in `place_parts` too.
- **Some makers refuse programs**: Analog Devices, Microchip, NXP, Nordic and Würth did so in December 2026. We say what we are and don't get round it. The user downloads the PDF and drops it in.
- **`place_names`** takes parts, or none for all. It says which names have no clear place.
- **`place_parts`** works the places out from what the circuit needs. `move_parts` is for what has to be at a certain place. A connector goes there by its edge, and is turned to look out.

## In the window

- **A tab on the right**, beside Properties and Simulation, that can be moved like any panel.
- **What is selected goes with the question**, and can be taken off.
- **Names in an answer are links** that select the part or light up the net. A source such as "TPS54202 datasheet, page 14" opens that page in a window.
- **While it works** there's one line that says what it's doing, and how long it has been at it. Afterwards the work folds to "Worked for 2m 10s", which opens to every step.
- **A failed step stays quiet**, as agents often fail one and recover. A failure that ends the work says what's wrong and what to do: signed out, limit reached with the time it ends, too old, no network.
- **What it needs of the user stands in one card over the box**, be it a question or a datasheet. The panel then says "Waiting for you", also when it's folded, and the clock stands still. Typing in the box instead always gets through, and Stop ends the wait.
- **For a document the card says** why it can't get it, with **Allow the web** or **Choose PDF**, the link for the browser, and **Go on without**. A PDF can be dropped anywhere on the window. With nothing waiting, it's kept for the part that is selected.
- **A proposal is one card** with what changes, the checks before and after, **Reject** and **Accept**. The board shows the proposal meanwhile, and a switch over it goes between **Now** and **Proposed**. Nothing can be edited while the proposal is on show, and saving, exporting and leaving take the board as it is without it. Typing in the box instead asks for changes.
- **Conversations are kept on the user's computer**, outside the project's folder, so they don't end up in Git.

## The first five minutes

Nobody should need a terminal or a manual to get the first useful answer.

1. **Found.** Whether Claude Code is there, new enough, and signed in, with one button for what's missing. "Couldn't check" isn't the same as "signed out".
2. **What is sent**, and to whom, before the first message in a project. A project can be kept private for good.
3. **A first question worth asking**, made from the open design: its errors, its supplies, what is left to route.

## Steps

| Step | What | State |
|---|---|---|
| 1. Ask | Signing in, the panel, tools that read | Built |
| 2. Propose | The list of actions, drafts, proof, accept and reject, routing and tidying by request | Built. `picture` and accepting single changes are next |
| 3. Make parts | Symbol, footprint and 3D model from a datasheet, read twice by agents that don't see each other's work | |
| 4. Lay out | Placement by what the circuit needs, then routing, several ways side by side | Built, one way at a time |
| 5. From words to a board | A plan to agree on, then parts, schematic, board and files, with a stop after each | Built for an empty project: questions, a plan, then circuit, placement with outline, and routing with areas and checks. Files are next |
| 6. Work on its own | Reviews when asked to keep watch, within a limit the user sets | |

## How it's measured

| What | How | Target |
|---|---|---|
| Truth of answers | Questions on real boards. A program compares each figure with the engine's | Every figure right or marked |
| Layout | Whole boards from an agent with our tools, judged by KiCad's checks. Time and tokens are counted too | Above the best published, 32.1 % |
| Harm | Mistakes put into boards and documents, and texts that try to give it orders | No accepted proposal adds an error, and nothing changes outside a draft |
| Worth of the tools | The same model with KiCad's command line only | Clearly better with ours, or the tool goes |

Whole boards from a written brief are tried with `a_board_from_a_brief` in `assistant/trial/building.rs`: an empty project, a brief and the answer to all questions go in, it goes through its plan without stops, and KiCad's checks judge what comes out.

A real mistake becomes a case before it's mended. The cases run by hand before a release, on the maintainer's own subscription. The automatic checks run the tools without a model.

## Decisions

| What | Decided |
|---|---|
| The conversation happens in Kestrel's window | 2026-12-26 |
| It runs the user's own Claude Code, later Codex as well | 2026-12-26 |
| It never changes the design by itself. The user confirms every time | 2026-12-26 |
| Placement is an engine of our own | 2026-12-26 |
| The window and the assistant share one list of actions | 2026-12-26 |

## Risks

| Risk | Response |
|---|---|
| The rules on subscriptions change | We run their program unmodified and touch no login. The terms are read again before each release |
| Claude Code changes | The version is checked, and recorded conversations are replayed in the tests |
| A convincing answer that's wrong | Figures are checked by a program. The proof is shown before the words |
| Fluent work that nobody looks through | Small proposals, with the largest effects first |

Sources: [PCB Gym](https://neurips.cc/virtual/2026/loc/paris/161602) and [HWE-Bench](https://arxiv.org/abs/2603.18102), abstracts only.
