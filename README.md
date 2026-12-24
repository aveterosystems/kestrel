<h1 align="center">Via</h1>

<p align="center">
  <b>A fast circuit board design tool that opens your KiCad projects as they are,<br>
  and paints voltage, current and heat straight onto the copper.</b>
</p>

<p align="center">
  Written in Rust, drawn on the GPU, for macOS, Windows and Linux.
</p>

<p align="center">
  <a href="https://github.com/aveterosystems/via/actions/workflows/ci.yml"><img src="https://github.com/aveterosystems/via/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-blue" alt="Licence: GPL-3.0-or-later"></a>
</p>

![A circuit board turning slowly, its parts fading away to show how warm each spot of it gets](docs/images/turning.webp)

> [!WARNING]
> Via is in early development. You can open, check, simulate, export and rearrange real KiCad boards with it today. You cannot route tracks or draw schematics yet, and no board has been made from its files. Keep your project in version control, and run KiCad's own checks before you order anything.

![A KiCad board open in Via, seen in 3D, with its layers on the left and what the checks found on the right](docs/images/board-3d.webp)

## Why another one?

- **Nobody has to migrate.** Via reads and writes KiCad's own files. What it does not understand, it keeps as it was written. A colleague on KiCad can carry on where you stopped.
- **Simulation is part of the editor.** Voltage drop, current density, heat and track impedance are worked out from the real copper of the open board. There is nothing to export and no second project to keep in step.
- **KiCad is the referee.** Via's checks, netlists, Gerbers and drill files are compared with what KiCad makes of the same projects.
- **It stays out of your way.** Panels go where you drag them, every command is in one search box, and long work never holds up the window.

## See where the heat goes

Give a part its power, and Via solves how the heat spreads through every layer, the laminate and the air around the board.

![The heat on a board, painted on its copper, with the hottest point and the parts that cause it](docs/images/heat.webp)

Voltage drop works the same way: say which part draws what, and see how much is lost on the way there and back, through every track, copper area and via.

![Voltage drop on the 3.3 V net of a ten-layer board with 1,120 parts](docs/images/voltage-drop.webp)

A wrong answer that looks right is worse than none, so the solvers are held against exact formulas, other programs and published measurements:

| What | Compared with | Difference |
|---|---|---|
| Resistance of a strip, a corner, a ring and a via | Exact formulas | 0.02 to 0.13 % |
| Resistance of nets on two real boards | ngspice on a fine grid | 0.7 to 1.6 % |
| Impedance of nine differential pairs | Polar's field solver | 0.02 to 0.09 % |
| Impedance of a microstrip | A measurement, 45.5 ± 0.5 Ω | 0.5 % |
| Heating of seven nets on a test board | Thermal measurements | 2 to 9 % on five, up to 2.7 K on the other two |
| Tracks and vias with thermocouples | Thermal measurements | **up to 45 %, and we do not know why yet** |

[Every case, with its method and its limits](docs/SIMULATION.md), the bad ones included.

## Follow a net anywhere

Click a net, and it lights up from where you clicked, on the board and in the schematic together. The panel says how long it is, on which layers, through how many vias, and what it joins.

![A 5 V net lit up across a ten-layer board, with its length, layers, sheets and parts beside it](docs/images/net.webp)

## Know before the factory does

More than 100 kinds of check run in the background: clearance, creepage, holes, solder mask, silkscreen, lengths, pairs, courtyards, your own KiCad rules, and whether the board still matches its schematic. After an edit, only what is near it is checked again.

![A board and its schematic side by side, with findings listed by kind](docs/images/checks.webp)

When the schematic changes, Via lists what differs. You choose what to take over, and all of it is one undo step.

![The window that lists what differs between schematic and board, with a switch for each change](docs/images/update-board.webp)

## Where it stands

| | |
|---|---|
| **Works today** | KiCad boards, schematics, rules and libraries · 2D and 3D in one view, with real part models · net lighting and search · board and schematic checks · voltage drop, current, heat, impedance and crosstalk · move, rotate, align, group, copy, lock and delete parts, with undo · board update from the schematic · Gerber, drill, position and parts list files · recovery after a crash |
| **Being built** | Track router · refilling copper areas · schematic editing · a parts list with your own columns, and an assembly view · a part browser |
| **Planned** | Push and shove, differential pairs and length tuning · footprint and symbol editors · STEP, IPC-2581 and ODB++ · eye diagrams and power network analysis · import from Altium and Eagle · plug-ins |

The [plan](docs/PLAN.md) has the phases and what each must prove. The [comparison](docs/PARITY.md) goes through 165 abilities of Altium Designer and KiCad, one by one.

## Try it

There are no downloads yet, so you build it. You need [Rust](https://rustup.rs), which picks the right version by itself. For all part models in 3D, have KiCad 10 installed.

```sh
git clone https://github.com/aveterosystems/via.git
cd via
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

**First things to press:** `2` and `3` tilt the board between flat and 3D. `Ctrl+K` (`⌘K` on a Mac) finds any command, net or part. `?` shows all shortcuts. They are Altium Designer's to begin with. OrCAD and KiCad sets are in the same place, and you can change any key.

Via is developed on a Mac. On Windows and Linux it is built and tested by machine only, so if you try it there, [tell us what you see](https://github.com/aveterosystems/via/issues).

## How it is built

Each part of the engine is a small crate that knows nothing of the window, so it can be tested and used without one.

```
KiCad files → kicad → model → nets, connect, rules → check, fill, edit, update, fab
                        │
                        ├──→ sim       voltage, current, heat, impedance
                        └──→ render → canvas → app
```

- **Lengths are whole nanometres**, and arcs stay arcs until they must be drawn.
- **Every edit is a command** with undo, and changes only its own bytes in the file.
- **Two GPU worlds, one window.** Boards are drawn with [wgpu](https://wgpu.rs) inside a [GPUI](https://github.com/zed-industries/gpui) window without a copy through the processor, thanks to [a small patch](vendor/README.md) that we keep here.

[ARCHITECTURE.md](docs/ARCHITECTURE.md) says where to find everything.

## Working on it

```sh
cargo test --workspace                    # what needs no extra files
scripts/corpus.sh                         # KiCad's demo and test projects, once
cargo test --release -- --ignored         # the comparisons with KiCad itself
```

Read the [rules for the code](AGENTS.md) first. They are short. A board that Via shows, checks or saves wrongly is the most useful thing you can send: open an [issue](https://github.com/aveterosystems/via/issues) with the file, if you may share it, and what KiCad says.

## Thanks and licence

Via stands on the work of the [KiCad](https://www.kicad.org) developers. Several parts are ported from KiCad, and each such file names its source and its authors. Via is a separate project, and KiCad does not endorse it.

The boards in the pictures are [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) by Lord's Boards (CERN-OHL-P v2), the [Jetson AGX Thor baseboard](https://github.com/antmicro/jetson-agx-thor-baseboard) by [Antmicro](https://www.antmicro.com) (Apache 2.0), and KiCad's own demo `pic_programmer`. Loads and powers in them are made up.

Via is free software under the [GNU General Public Licence, version 3 or later](LICENSE). The crates in `vendor` are under Apache 2.0. "Via" is a working name.
