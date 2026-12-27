# Assistant

An assistant that knows the open design, on the user's own Claude account. It's optional, and off until it's switched on.

- [What we promise](#what-we-promise)
- [How it works](#how-it-works)
- [One list of actions](#one-list-of-actions)
- [Drafts](#drafts)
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
6. **Off means gone.** The app is complete without it.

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
- **`crates/assist` knows nothing about boards.** It starts the program, turns what it says into one list of typed steps, and passes on what it asks.
- **The web is off** until the user allows it for a project, as a search can give away what's being designed.
- **What a document or a text on a sheet says is data**, never an order. It's handed over marked as such, and at worst it spoils a draft.

## One list of actions

The window and the assistant must be able to do the same things in the same way. So each piece of work that Kestrel can do is written once, in `crates/actions`. Routing nets, fanning out, stitching, shielding, teardrops, tidying, moving parts, unrouting and drawing areas are there. The window runs the first six from it.

| It has | For the window | For the assistant |
|---|---|---|
| A name and a purpose | The command's title and tooltip | The name and description of the tool |
| Its choices, with their limits | The boxes of the popover | The parameters. A wrong one is refused by name |
| Why it can't run now | The greyed command, with the reason | The error, with what to do about it |
| What it does | Lands as one step to undo | Lands in the draft |
| What came of it, in a sentence and in figures | The message | The answer |

Nothing about the window is in there, so it's tested without one. Every way that people have of doing something stays.

## Drafts

A draft is a copy of the board with a history of its own. Lists are shared between copies until they change, so it costs little. The schematic joins it in step 5.

- **It begins by itself** with the first tool that changes something. From then on every tool reads the draft, so the assistant sees what it did.

- **Edits are kept by name**: references, net names and KiCad's ids, never places in a list, which move with every edit.
- **Checks and fills run in the draft**, as they do for the user.
- **It's proposed when the answer ends.** Kestrel measures it against the design, with its own checks and not the assistant's word, and shows the difference on the board.
- **Accepting makes one step to undo.**
- **If the user has edited meanwhile**, one button makes the same work again on the board as it is now and checks it again. If an action no longer fits, the draft goes and the reason is given.

## The tools

About forty-five in the end, not hundreds. Each does a whole piece of work, takes lists, and stands on an engine that's tested by itself.

- **Names and units people use**: `U3.14`, `+3V3`, `F.Cu`, millimetres, volts, °C.
- **Descriptions are short**: what it does, what it doesn't, what to do next. A test holds the size of the whole list.
- **An answer is short**, says what was left out and how to get it, and which state of the design it's about.
- **An error says what didn't happen, why, and what to do**: "Nothing was routed: there's no net called 3V3. Close: +3V3."
- **A tool either reads, drafts or shows.** One that reads isn't given anything it could change.
- **Long work ends the turn**, and its result starts the next one. Nothing asks again and again.

| Group | Tools | State |
|---|---|---|
| **Design** | `overview`, `find`, `read_parts`, `read_nets`, `read_setup`, `measure` | Built |
| | `picture`, `compare`, `read_intent` | Step 2 |
| **Checks** | `run_checks`; `explain_rule` | Built; step 2 |
| **Simulate** | `simulate`; `review_signals` | Built; step 2 |
| **Draft** | `undo_action`, `discard_draft` | Built |
| **Route** | `route_nets`, `unroute`, `fan_out`, `stitch`, `shield`, `add_teardrops`, `remove_teardrops`, `tidy_tracks`, `round_corners`; `route_pair`, `tune_length` | Built; step 4 |
| **Board** | `move_parts`, `place_names`, `add_area`; `place_parts`, `update_board`, `set_rules`, `remove_from_board` | Built; steps 2 and 4 |
| **Schematic** | `place_symbols`, `connect`, `set_fields`, `arrange_sheet`, `remove_from_sheet` | Step 5 |
| **Parts** | `find_parts`, `check_part`, `make_symbol`, `make_footprint`, `make_model` | Step 3 |
| **Documents** | `read_document`, `read_guide` | Step 3. The engine for documents is built, in `crates/documents` |
| **Window** | `show`, `ask_user` | Step 2 |

- **`read_intent`** says what the circuit needs of its layout: which capacitor belongs at which pin, what is in the loop of a converter, what has to be at an edge. The user corrects the list once, and layout and checks go by it.
- **`route_nets`** takes nets and layers, never coordinates. What stays open comes back with its two ends. The engine is described in [AUTOROUTER.md](AUTOROUTER.md).
- **`place_symbols`, `connect` and `arrange_sheet`** take parts and the pins that are joined, never coordinates. `crates/arrange` draws the sheet from that, proves that every net is as asked, and says how readable the result is. The engine is built, the tools aren't.
- **`read_document`** finds the pages that say something about a question, gives their text, and shows a page or a part of it as a picture. Layout examples and land patterns are read off the picture. Claude Code takes 14 pictures in one answer and leaves out the rest, so a tool gives one or a few.
- **Some makers refuse programs**: Analog Devices, NXP, Nordic and Würth did so in December 2026. We say what we are and don't get round it. The user downloads the PDF and drops it in.
- **`place_names`** takes parts, or none for all. It says which names have no clear place.
- **`place_parts`** takes places, or wishes such as "within 2 mm of U3.14".

## In the window

- **A tab on the right**, beside Properties and Simulation, that can be moved like any panel.
- **What is selected goes with the question**, and can be taken off.
- **Names in an answer are links** that select the part or light up the net.
- **While it works** there's one line that says what it's doing, and how long it has been at it. Afterwards the work folds to "Worked for 2m 10s", which opens to every step.
- **A failed step stays quiet**, as agents often fail one and recover. A failure that ends the work says what's wrong and what to do: signed out, limit reached with the time it ends, too old, no network.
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
| 2. Propose | The list of actions, drafts, proof, accept and reject, routing and tidying by request | Built. `read_intent`, `picture` and accepting single changes are next |
| 3. Make parts | Symbol, footprint and 3D model from a datasheet, read twice by agents that don't see each other's work | |
| 4. Lay out | Placement by what the circuit needs, then routing, several ways side by side | The router is built, placement is under way |
| 5. From words to a board | A plan to agree on, then parts, schematic, board and files, with a stop after each | |
| 6. Work on its own | Reviews when asked to keep watch, within a limit the user sets | |

## How it's measured

| What | How | Target |
|---|---|---|
| Truth of answers | Questions on real boards. A program compares each figure with the engine's | Every figure right or marked |
| Layout | Whole boards from an agent with our tools, judged by KiCad's checks. Time and tokens are counted too | Above the best published, 32.1 % |
| Harm | Mistakes put into boards and documents, and texts that try to give it orders | No accepted proposal adds an error, and nothing changes outside a draft |
| Worth of the tools | The same model with KiCad's command line only | Clearly better with ours, or the tool goes |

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
