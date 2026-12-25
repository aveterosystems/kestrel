<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/kestrel-on-dark.svg">
    <img src="design/logo/kestrel-on-light.svg" alt="Kestrel" height="104">
  </picture>
</h1>

<p align="center">
  <b>Circuit board design that shows voltage, current and heat on the copper itself.</b><br>
  Free, and opens your KiCad projects as they are.
</p>

<p align="center">
  <a href="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml"><img src="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/for-macOS%20%7C%20Windows%20%7C%20Linux-f0b93a" alt="For macOS, Windows and Linux">
  <img src="https://img.shields.io/badge/written%20in-Rust-f0b93a" alt="Written in Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-f0b93a" alt="Licence: GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="#what-it-does-today">What it does</a> &nbsp;&nbsp;
  <a href="#try-it">Try it</a> &nbsp;&nbsp;
  <a href="docs/PLAN.md">Plan</a> &nbsp;&nbsp;
  <a href="#how-it-is-built">How it is built</a>
</p>

![A circuit board turning slowly, its parts fading away to show how warm each spot of it gets](docs/images/turning.webp)

> [!WARNING]
> Kestrel is in early development. You can open, check, simulate, export and rearrange real KiCad boards with it today, lay tracks by hand and draw schematics. No board has been made from its files. Keep your project in version control, and run KiCad's own checks before you order anything.

## Why another one?

- **Nobody has to migrate.** Kestrel reads and writes KiCad's own files. What it does not understand, it keeps as it was written. A colleague on KiCad can carry on where you stopped.
- **Simulation is part of the editor.** Voltage drop, current density, heat and track impedance are worked out from the real copper of the open board. There is nothing to export and no second project to keep in step.
- **Made for people who do this all day.** Use the shortcuts you know from Altium Designer, OrCAD or KiCad. Every command is in one search box, and panels go where you drag them.
- **It stays out of your way.** Long work never holds up the window.

![A KiCad board open in Kestrel, seen in 3D, with its layers on the left and what the checks found on the right](docs/images/board-3d.webp)

## See where the heat goes

Give a part its power, and Kestrel solves how the heat spreads through every layer, the laminate and the air around the board.

![The heat on a board, painted on its copper, with the hottest point and the parts that cause it](docs/images/heat.webp)

## See what the copper costs you

Say which part draws what, and see how much voltage is lost on the way there and back, through every track, copper area and via.

![Voltage drop on the 3.3 V net of a ten-layer board with 1,120 parts](docs/images/voltage-drop.webp)

Every result says what it takes for granted. Treat temperatures as a guide for now: some come out well off what has been measured, and mending that is under way. [How the solvers work, and where they fall short](docs/SIMULATION.md).

## Follow a net anywhere

Click a net, and it lights up from where you clicked, on the board and in the schematic together. The panel says how long it is, on which layers, through how many vias, and what it joins.

![A 5 V net lit up across a ten-layer board, with its length, layers, sheets and parts beside it](docs/images/net.webp)

## Know before the factory does

More than 100 kinds of check run in the background: clearance, creepage, holes, solder mask, silkscreen, lengths, pairs, courtyards, your own KiCad rules, and whether the board still matches its schematic. After an edit, only what is near it is checked again.

![A board and its schematic side by side, with one part selected in both](docs/images/checks.webp)

When the schematic changes, Kestrel lists what differs. You choose what to take over, and all of it is one undo step.

![The window that lists what differs between schematic and board, with a switch for each change](docs/images/update-board.webp)

## What it does today

| Area | What you can do |
|---|---|
| **Files** | Opens KiCad projects, boards, schematics, libraries and custom rules · saves back to the same files · recovers your work after a crash |
| **Views** | 2D and 3D, alone or beside the schematic · real part models · all layers, one, or the others dimmed · European or US symbols, whatever the files hold · dark, light and your own colours |
| **Finding things** | Nets that light up on board and schematic together · one search box for parts, nets and commands · tables you can save as CSV · measuring |
| **Editing the board** | Move, rotate, flip, align, space, group, copy, lock and delete · copper areas refilled after every edit · the board updated from its schematic · undo for all of it, with a history |
| **Drawing schematics** | Wires, buses, labels, power symbols, child sheets and texts · drag with the wires following · numbering |
| **Layer stack** | Copper layers added and removed, with everything on the board following · thickness, material and use of every layer, both halves kept alike · the track width and gap for each impedance on every layer · the spans that blind, buried and micro vias may have, kept to while routing and checked |
| **Routing** | Tracks laid by hand that go round what is in the way, with vias, widths and corners by the rules · tracks and vias dragged with everything joined to them · a started track finished by itself |
| **Checks** | Board, schematic, and what differs between them · custom KiCad rules |
| **Simulation** | Voltage drop · current density · heat · track and pair impedance · crosstalk |
| **Finding parts** | Every symbol and footprint of your libraries, searched as you type · symbol, footprint and 3D model side by side, checked against each other · parts from supplier zips, added to a library of your own |
| **Factory files** | Gerber X2 · drill files and maps · positions · a parts list with your own columns, which warns about doubtful lines · in a folder or a zip file |
| **Building by hand** | Goes through the parts list line by line, lights up where each part goes and which pad is first, and remembers what you have placed |
| **The window** | Panels you can drag, fold and stack · saved layouts · shortcuts of Altium Designer, OrCAD or KiCad, and your own |

**Planned:** results that follow the pointer while you draw, push and shove, differential pairs and length tuning, footprint, symbol and 3D model editors, eye diagrams and power network analysis, STEP, IPC-2581 and ODB++, import from Altium and Eagle, and plug-ins.

The [plan](docs/PLAN.md) has the phases and what each must prove. The [comparison](docs/PARITY.md) goes through 167 abilities of Altium Designer and KiCad, one by one.

## Try it

Downloads for macOS, Windows and Linux will be on the [releases page](https://github.com/aveterosystems/kestrel/releases), starting with version 0.1.0. Each release says how to open it the first time.

To build it yourself, you need [Rust](https://rustup.rs), which picks the right version by itself. For all part models in 3D, have KiCad 10 installed.

```sh
git clone https://github.com/aveterosystems/kestrel.git
cd kestrel
cargo run --release -p ecad-app -- path/to/your/board.kicad_pro
```

<details>
<summary>What Linux needs first</summary>

```sh
sudo apt-get install libfontconfig-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev
```

You also need a Vulkan driver for your graphics card.
</details>

No board at hand? `scripts/corpus.sh` fetches KiCad's own demo projects, about 1.5 GB, into `~/.cache/ecad-corpus`.

| Press this first | To do this |
|---|---|
| <kbd>2</kbd> <kbd>3</kbd> | Tilt the board between flat and 3D |
| <kbd>Ctrl</kbd> <kbd>K</kbd>, or <kbd>⌘</kbd> <kbd>K</kbd> on a Mac | Find any command, net or part |
| <kbd>?</kbd> | See all shortcuts, choose another set or change them |

Kestrel is developed on a Mac. On Windows and Linux it is only built and tried by machine, so if you use it there, [tell us what you see](https://github.com/aveterosystems/kestrel/issues).

## How it is built

Each part of the engine is a small crate that knows nothing of the window, so it can be used without one.

```
KiCad files → kicad → model → nets, connect, rules → check, fill, edit, update, fab
                        │
                        ├──→ sim       voltage, current, heat, impedance
                        └──→ render → canvas → app
```

- **Lengths are whole nanometres**, and arcs stay arcs until they must be drawn.
- **Every edit is a command** with undo, and changes only its own bytes in the file.
- **Two GPU worlds, one window.** Boards are drawn with [wgpu](https://wgpu.rs) inside a [GPUI](https://github.com/zed-industries/gpui) window without a copy through the processor, thanks to [a small patch](vendor/README.md) that we keep here.

[ARCHITECTURE.md](docs/ARCHITECTURE.md) says where to find everything, and the [rules for the code](AGENTS.md) are short. The most useful thing you can send is a board that Kestrel shows, checks or saves wrongly: open an [issue](https://github.com/aveterosystems/kestrel/issues) with the file, if you may share it, and what KiCad says.

## Thanks and licence

Kestrel stands on the work of the [KiCad](https://www.kicad.org) developers. About a fifth of the code follows KiCad's source, so that both programs read, connect and check a board in the same way. Those files name what they come from. Kestrel is a separate project, and KiCad does not endorse it.

The boards in the pictures are [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) by Lord's Boards (CERN-OHL-P v2), the [Jetson AGX Thor baseboard](https://github.com/antmicro/jetson-agx-thor-baseboard) by [Antmicro](https://www.antmicro.com) (Apache 2.0), and KiCad's own demo `pic_programmer`. Loads and powers in them are made up.

Kestrel is free software under the [GNU General Public Licence, version 3 or later](LICENSE). The crates in `vendor` are under Apache 2.0.
