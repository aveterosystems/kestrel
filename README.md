<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/kestrel-on-dark.svg">
    <img src="design/logo/kestrel-on-light.svg" alt="Kestrel" height="104">
  </picture>
</h1>

<p align="center">
  <b>Watch your board work before it exists.</b><br>
  PCB design with voltage, current and heat painted on the copper itself. Free, and at home in your KiCad projects.
</p>

<p align="center">
  <a href="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml"><img src="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/for-macOS%20%7C%20Windows%20%7C%20Linux-f0b93a" alt="For macOS, Windows and Linux">
  <img src="https://img.shields.io/badge/written%20in-Rust-f0b93a" alt="Written in Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-f0b93a" alt="Licence: GPL-3.0-or-later"></a>
</p>

<p align="center">
  <a href="#everything-it-does-today">What it does</a> &nbsp;&nbsp;
  <a href="#try-it">Try it</a> &nbsp;&nbsp;
  <a href="docs/PLAN.md">Plan</a> &nbsp;&nbsp;
  <a href="#how-it-is-built">How it is built</a>
</p>

![A circuit board turning slowly, its parts fading away to show how warm each spot of it gets](docs/images/turning.webp)

> [!WARNING]
> **It is early.** Kestrel draws, routes, checks, simulates and exports real KiCad projects today, but nobody has had a board made from its files yet. Keep your project in version control, and run KiCad's own checks before you spend money.

## Why another one?

Most tools tell you a track is legal. Kestrel tells you what it costs you: the millivolts, the amps and the degrees.

- **No migration. None.** Kestrel reads and writes KiCad's own files, and keeps what it does not understand exactly as it was written. Try it on Monday, go back on Tuesday. The colleague on KiCad never has to know.
- **Physics built in, not bolted on.** Voltage drop, current, heat, impedance and crosstalk come from the real copper of the board in front of you. Nothing to export, no second project to keep in step.
- **Your fingers already know it.** Pick the shortcuts of Altium Designer, OrCAD or KiCad. Everything else is one search box away.
- **It stays out of your way.** Checks, fills and simulations run behind you. You keep drawing.

![A KiCad board open in Kestrel, seen in 3D, with its parts, properties and simulation on the right](docs/images/board-3d.webp)

## Find the hot spot while it is still free to move

Give a part its power, and watch the heat spread through every layer, the laminate and the air around the board. Then move the part, not the deadline.

![The heat on a board, painted on its copper, with the hottest point and the parts that cause it](docs/images/heat.webp)

## Know where your volts went

Say which part draws what. Kestrel shows what is lost on the way there and back, through every track, copper area and via. No figures yet? It tries 100 mA for each part, and says so.

![Voltage drop on the 3.3 V net of a ten-layer board with 1,120 parts](docs/images/voltage-drop.webp)

We show our working: every result says what it takes for granted. Treat temperatures as a guide for now, as some come out well off what has been measured. [How the solvers work, and where they fall short](docs/SIMULATION.md).

## Route like you mean it

Tracks go round what is in the way, or shove it aside. Pairs stay paired, lengths get tuned to the target, and a whole part fans out in one go. The width, the gap, the via and its layers are there to change while you draw, with the clearance and the current they carry beside them.

![A track being laid, with its width, layer, length, clearance and current in the panel on the right](docs/images/routing.webp)

## See what your fast signals pay

Changing layer is not free. Kestrel goes through the board, lists the changes that cost most, and plays the edge as it spreads between the planes. Switch on the signal checks, and it also finds tracks that cross a gap in their plane, and neighbours that talk to each other. [What it works out, and how we checked it](docs/RETURN_PATHS.md).

## Pull on any thread

Click a net, and it lights up on the board and in the schematic together. How long is it, on which layers, through how many vias, and what does it join? It is all there before you have asked.

![A 5 V net lit up across a ten-layer board, with its length, layers, sheets and parts beside it](docs/images/net.webp)

## Hear it from us, not from the factory

More than 100 kinds of check run in the background: clearance, creepage, holes, solder mask, silkscreen, lengths, pairs, courtyards, your own KiCad rules, and whether the board still matches its schematic. Edit something, and only what is near it is checked again.

![A board and its schematic side by side, with one part selected in both](docs/images/checks.webp)

When the schematic changes, Kestrel lists what differs. You choose what to take over, and one undo takes all of it back. It works the other way round too.

## Everything it does today

| Area | What you can do |
|---|---|
| **Files** | Opens KiCad projects, boards, schematics, libraries and custom rules, and saves back to the same files · compares with an earlier version · imports DXF drawings · recovers your work after a crash |
| **Schematics** | Wires, buses, labels, power symbols, child sheets and texts · dragging with the wires following · numbering · variants · European or US symbols, whatever the files hold |
| **Boards** | Parts moved, turned, flipped, aligned, spaced, grouped and locked · copper areas, keep-outs and outlines drawn and edited, and refilled after every edit · lines, shapes, text and mounting holes · schematic and board kept in step, both ways · undo for all of it, with a history |
| **Routing** | Walk around or push aside · differential pairs · length tuning · fan-out and escape to inner layers · teardrops · stitching and shielding vias · blind, buried, stacked and micro vias · back drilling · tidying · a started track finished by itself |
| **Layer stack** | Copper layers added and removed, with everything on the board following · thickness and material of every layer · the track width and gap for each impedance on every layer |
| **Checks** | Board, schematic, and what differs between them · custom KiCad rules · return paths and crosstalk · test points |
| **Simulation** | Voltage drop · current density · heat · track and pair impedance · crosstalk · what signals lose where they change layer |
| **Parts** | Every symbol and footprint of your libraries, searched as you type and checked against each other · symbol and footprint editors · parts from supplier zips · 3D models of our own where yours are missing |
| **For the factory** | Gerber X2, drill files, positions, IPC-2581, ODB++ and IPC-D-356 · manufacturing panels · a parts list with your own columns, which warns about doubtful lines · output sets that check first, saved as KiCad job sets |
| **For everyone else** | PDFs and printing · STEP files for the mechanical team · tables as CSV · a guide for building by hand, part by part |
| **The window** | 2D, 3D and schematic, alone or side by side · panels you can drag, fold and stack · layouts you can save · dark, light and your own colours · shortcuts of three programs, or your own |

**Not there yet:** routing several nets at once and routing by itself, repeating a layout for repeated channels, circuit simulation, power network analysis, eye diagrams, import from Altium and Eagle, plug-ins, and an assistant that answers questions about your design.

The [plan](docs/PLAN.md) has the order and what each step must prove. The [comparison](docs/PARITY.md) goes through 167 abilities of Altium Designer and KiCad, one by one.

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

Kestrel is developed on a Mac. On Windows and Linux only machines have tried it so far. Be the first human, and [tell us what you see](https://github.com/aveterosystems/kestrel/issues).

## How it is built

Each part of the engine is a small crate that knows nothing of the window, so you can use it without one.

```
KiCad files → kicad → model → nets, connect, rules → check, fill, edit, update, fab
                        │
                        ├──→ sim       voltage, current, heat, impedance
                        └──→ render → canvas → app
```

- **Lengths are whole nanometres**, and arcs stay arcs until they must be drawn.
- **Every edit is a command** with undo, and changes only its own bytes in the file.
- **Two GPU worlds, one window.** Boards are drawn with [wgpu](https://wgpu.rs) inside a [GPUI](https://github.com/zed-industries/gpui) window without a copy through the processor, thanks to [a small patch](vendor/README.md) that we keep here.

[ARCHITECTURE.md](docs/ARCHITECTURE.md) says where to find everything, and the [rules for the code](AGENTS.md) are short. **Break it for us.** The best thing you can send is a board that Kestrel shows, checks or saves wrongly: open an [issue](https://github.com/aveterosystems/kestrel/issues) with the file, if you may share it, and what KiCad says.

## Thanks and licence

Kestrel stands on the work of the [KiCad](https://www.kicad.org) developers. About a fifth of the code follows KiCad's source, so that both programs read, connect and check a board in the same way. Those files name what they come from. Kestrel is a separate project, and KiCad does not endorse it.

The boards in the pictures are [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) by Lord's Boards (CERN-OHL-P v2), the [Jetson AGX Thor baseboard](https://github.com/antmicro/jetson-agx-thor-baseboard) by [Antmicro](https://www.antmicro.com) (Apache 2.0), and KiCad's own demo `pic_programmer`. Loads and powers in them are made up.

Kestrel is free software under the [GNU General Public Licence, version 3 or later](LICENSE). The crates in `vendor` are under Apache 2.0.
