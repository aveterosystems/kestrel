<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/kestrel-on-dark.svg">
    <img src="design/logo/kestrel-on-light.svg" alt="Kestrel" height="104">
  </picture>
</h1>

<p align="center">
  A free PCB design app for KiCad projects. Draw the schematic, lay out the board and simulate the circuit, the power, the heat and the signals in one window.
</p>

<p align="center">
  <a href="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml"><img src="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-f0b93a" alt="Licence: GPL-3.0-or-later"></a>
</p>

![A flight controller in Kestrel: the finished board in 3D, the block diagram and supply sheet of its schematic, its signals being routed automatically, and then the current and heat in its copper](docs/images/overview.webp)

Kestrel is a schematic and board editor that works straight on KiCad's files. It covers the whole job, from a blank sheet to the files you send to the manufacturer. Simulation is built into the editor, so you can see what a change does to the board while you're making it. Placement and routing can be done by hand, by Kestrel, or together with an assistant you give the work to in plain words.

[Try it](#try-it) on macOS, Windows or Linux. It opens the KiCad projects you already have.

## Simulation while you design

![The flight controller coloured by voltage drop, current density and temperature. The regulator's power goes from 0.59 W to 0.98 W, the hottest point rises from 57 °C to 76 °C, and the board turns in 3D](docs/images/board-simulation.webp)

Kestrel works out the voltage and current in every track, copper area and via, and how warm the board gets. The figures come from your copper as it's drawn, so when you widen a track or move a regulator you can see what that did. Parts you haven't given a current or a power start with an assumed one, and it's marked as such.

For signals there's impedance, loss, crosstalk, and the edge that arrives at each pin, with IBIS models if you have them. It finds the vias where the return current has no short way back, shows the impedance your decoupling gives a chip, and estimates what the board will radiate.

The circuit itself runs in ngspice, with the same models and settings as in KiCad. Here the resistor of a filter is tuned with a slider, then the filter is run 100 times with parts from across their tolerances:

![A low-pass filter and its frequency response. A slider changes R1 and the curve follows. Then 100 runs with parts from across their tolerances show the lowest and highest response and how the results spread](docs/images/circuit-simulation.webp)

Voltage and impedance agree closely with published cases. Temperatures have been checked against 178 published measurements, and [SIMULATION.md](docs/SIMULATION.md) shows how close they come. Treat the emissions as a way to find the worst loop, since they haven't been checked against a measured board yet. [CIRCUITS.md](docs/CIRCUITS.md) and [RETURN_PATHS.md](docs/RETURN_PATHS.md) have the methods and sources for the rest.

## Layout by hand, or done for you

![Automatic routing. Route nets is chosen from the command search, and the 78 signal connections of the flight controller are routed one after another. The checks show no errors](docs/images/automatic-routing.webp)

**Place parts automatically** and **Route nets** work on a selection or the whole board. They run on your own computer, with no account and nothing to pay. Placement starts from what the circuit needs, such as a decoupling capacitor close to its pin or a connector at the edge, and you can read that list and correct it. Routing follows the same rules as the design rule check, and one undo takes it all back. [PLACEMENT.md](docs/PLACEMENT.md) and [AUTOROUTER.md](docs/AUTOROUTER.md) explain how they work.

![Routing a track by hand, down to the back of the board through a via and up again. The clearance round the pads nearby is shown, with a note of what the track is closest to, until the net is complete](docs/images/routing.webp)

When you route by hand, tracks push others aside or walk round them, and you can see the clearance on both sides as you go. The width, the via and the layer can be changed without letting go of the track. Move a part and its tracks are laid again behind it.

A package that isn't in the library can be made from the sizes in its datasheet, with the symbol, the footprint and the 3D model.

## Schematics somebody else can read

![The schematic of the flight controller: a cover page with its contents and key figures, a coloured block diagram, and sheets with framed circuits and notes that give the calculations and datasheet pages](docs/images/schematic.webp)

A schematic is easier to review when each circuit has its own frame and title, with a note beside it that says why a resistor has its value and which page of the datasheet it came from. **Arrange sheet** lines up a sheet that has become hard to follow and leaves every connection as it was. Nets keep one colour on the schematic and the board, so you can find the same signal in both.

The cover page, block diagram and notes above were drawn by the assistant. The rules for a tidy sheet are in [SCHEMATIC_STYLE.md](docs/SCHEMATIC_STYLE.md).

## An assistant that works in the same editor

![The assistant designs the flight controller from a paragraph. It reads datasheets, draws the schematic sheet by sheet, places the parts and routes them. Its proposal lists the errors, voltage drop and hottest place before and after. It's accepted, and the finished black board turns in 3D](docs/images/assistant.webp)

<p align="center"><sub>The waiting is left out of this recording.</sub></p>

You can hand the assistant a small job or a large one. Ask it where a net loses its voltage, have it reroute a few tracks or move a capacitor closer to its pin, or let it turn a datasheet into a symbol and footprint. You can also describe a whole board. The flight controller on this page began as a paragraph. The assistant read the datasheets, drew the schematic, placed the 66 parts and routed them on four layers. We asked it for shorter routes on two tracks and to clear the last warnings, and KiCad's own checks now find nothing on the board or in the schematic.

It uses the same tools as you do and works on a copy of your project. You can watch it, stop it or steer it, and nothing in your design changes until you accept. Before you do, you see the errors, the voltage drop and the hottest place before and after. It also tells you what to check. Here it warned that the regulator gets hot at the full 500 mA, and that it had picked the pin order of one connector itself. Check its work as you would a colleague's, above all the choice of parts.

The assistant runs on your own account, with Claude through [Claude Code](https://code.claude.com/docs/en/setup), ChatGPT through [Codex](https://developers.openai.com/codex/cli) or Gemini through [Antigravity](https://antigravity.google/docs/install/?tab=cli). What it reads of your design goes to Anthropic, OpenAI or Google. It's off until you switch it on, and you can mark a project as private to keep it out. Everything else in Kestrel works without it. [ASSISTANT.md](docs/ASSISTANT.md) has the details.

## Your project stays a KiCad project

There's nothing to import or convert. Kestrel rewrites only what you changed and leaves anything it doesn't know as it was, so your diffs stay small and a colleague can carry on in KiCad.

You can save versions as you go. Each is a git commit, and Kestrel shows what has changed since on the schematic and the board. When the board is ready you get Gerbers, drill and position files, ODB++, IPC-2581, STEP, PDF and a parts list. [PARITY.md](docs/PARITY.md) compares it with Altium Designer and KiCad, feature by feature.

## Try it

Download it for macOS, Windows or Linux from the [releases page](https://github.com/aveterosystems/kestrel/releases). It isn't signed yet, so macOS and Windows warn you the first time you open it, and the release says how to get past that.

Much of this page is newer than 0.1.0-alpha.1, the assistant included. Until the next release, get [Kestrel Nightly](https://github.com/aveterosystems/kestrel/releases?q=nightly&expanded=true). It has every change as soon as it's merged, updates itself, and installs beside Kestrel.

If you have no board to hand, choose **Open the example** on the opening screen. Press <kbd>⌘</kbd> <kbd>K</kbd> (<kbd>Ctrl</kbd> <kbd>K</kbd> on Windows and Linux) to find any command, net or part, <kbd>3</kbd> for 3D and <kbd>?</kbd> for the shortcuts, which can be Altium's, OrCAD's or KiCad's. Install ngspice for circuit simulation, and KiCad 10 if you want its 3D models.

To build it yourself you need [Rust](https://rustup.rs):

```sh
git clone https://github.com/aveterosystems/kestrel.git
cd kestrel
cargo run --release -p ecad-app -- path/to/your/board.kicad_pro
```

<details>
<summary>Linux packages</summary>

```sh
sudo apt-get install libfontconfig-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev
```

You also need a Vulkan driver.
</details>

## Good to know

- It's an alpha. Keep your project in git and run KiCad's own checks before you order.
- It's developed on a Mac. The tests pass on Windows and Linux, but few people have used it there. If you do, [tell us how it went](https://github.com/aveterosystems/kestrel/issues).
- There's no rigid-flex, scripting or plug-ins yet, and no import from Altium or Eagle. Bring those designs in through KiCad.

[PLAN.md](docs/PLAN.md) has what's coming and in what order.

## Code

It's written in Rust, with [GPUI](https://github.com/zed-industries/gpui) for the window and [wgpu](https://wgpu.rs) for the drawing. The engine is split into small crates that don't depend on the window, so you can use the KiCad parser or the solvers on their own. [ARCHITECTURE.md](docs/ARCHITECTURE.md) shows where everything is.

The most useful bug report is a board that Kestrel shows, checks or saves wrongly. If you can share the file, please [open an issue](https://github.com/aveterosystems/kestrel/issues) with it.

## Thanks and licence

About 8 % of the code is in files ported from [KiCad](https://www.kicad.org), so that both programs read and check a board the same way. Each of those files says which KiCad file it came from. Kestrel is a separate project and isn't endorsed by KiCad.

The flight controller was designed by the assistant for this page. Two of its 3D models were put back by hand. The filter is a demo from KiCad, with tolerances added. The example project is the [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) by Lord's Boards (CERN-OHL-P v2).

Kestrel is under the [GNU GPL, version 3 or later](LICENSE). The crates in `vendor` are under Apache 2.0.
