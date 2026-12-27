<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/kestrel-on-dark.svg">
    <img src="design/logo/kestrel-on-light.svg" alt="Kestrel" height="104">
  </picture>
</h1>

<p align="center">
  A free PCB editor for KiCad projects, with voltage drop, heat and signal simulation built in.
</p>

<p align="center">
  <a href="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml"><img src="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-f0b93a" alt="Licence: GPL-3.0-or-later"></a>
</p>

![A board coloured by temperature, in 2D and then in 3D. One chip goes from 0.5 W to 1.5 W and the hottest point rises from 53 °C to 86 °C](docs/images/heat.webp)

Kestrel opens your KiCad project, lets you edit the schematic and the board, and saves back to the same files. You can also give a part a power or a current and see what that does to the copper, without exporting anything to another program.

Kestrel can take a board from schematic to Gerbers. It's still early, so keep your project in git and run KiCad's own checks before you order.

## Simulation

Tell it which part supplies a net and what the others draw, and it solves the voltage and current in every track, copper area and via. Give parts a power and it does the same for heat. If you don't have numbers yet, it assumes 100 mA per part so you can at least see where the thin spots are.

![The 3.3 V net of a board coloured by voltage drop. Half an amp is typed in for one connector, the drop goes over its limit, and the current view marks the track with the highest current density](docs/images/voltage-drop.webp)

For fast signals it calculates impedance and crosstalk along the track, and how much of the edge is lost each time the signal changes layer. Here one via loses up to 16 %, because the nearest ground via is too far away for the return current. Adding one beside it brings that down to 3 %:

![A list of layer changes with the worst at 16 %. A ground via is placed next to it and the figure drops to 3 %](docs/images/ground-via.webp)

The voltage and impedance results agree well with published cases. Take temperatures as a guide: they've been checked against 178 published measurements, and about three quarters of the rises come within 20 %. [SIMULATION.md](docs/SIMULATION.md) and [RETURN_PATHS.md](docs/RETURN_PATHS.md) have the methods, the comparisons and the places where it gets things wrong.

## Routing

Tracks walk around obstacles or push them aside. While you route, the panel shows the clearance you have left and how much current the track can carry, and you can change the width, via size or layers without stopping.

![Routing a track round a chip to the pad it belongs to, with its length, clearance and current in the panel](docs/images/routing.webp)

## Your KiCad files

There's nothing to import. Kestrel only rewrites the parts of a file you changed, so your diffs stay small, and anything it doesn't recognise is left as it was. Someone else on the project can carry on using KiCad.

It also has the things you'd expect from a PCB editor: differential pairs, length tuning, design rule checks (including KiCad custom rules), symbol and footprint editors, a 3D view, a parts list, and Gerber, ODB++, IPC-2581, STEP and PDF output. [PARITY.md](docs/PARITY.md) goes through what Altium Designer and KiCad have and when each thing is planned here.

## When not to use it

- You need SPICE, an autorouter for the whole board, eye diagrams or plug-ins. Kestrel doesn't have them yet.
- Your design is in Altium or Eagle. Import it into KiCad first.
- You're on Windows or Linux and need it to be solid. The tests pass there, but it's developed on a Mac and nobody has properly used it on anything else. If you try it, [tell me how it went](https://github.com/aveterosystems/kestrel/issues).

[PLAN.md](docs/PLAN.md) has what's coming and in what order.

## Try it

Download the alpha for macOS, Windows or Linux from the [releases page](https://github.com/aveterosystems/kestrel/releases). It isn't signed yet, so macOS and Windows warn you the first time you open it. The release says how to get past that.

You can also build it with [Rust](https://rustup.rs):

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

Install KiCad 10 too if you want its 3D models. If you don't have a board to open, choose **Open the example** on the opening screen. For more boards, `scripts/corpus.sh` downloads KiCad's demo projects (about 1.5 GB) to `~/.cache/ecad-corpus`.

Press <kbd>⌘</kbd> <kbd>K</kbd> (<kbd>Ctrl</kbd> <kbd>K</kbd> on Windows and Linux) to find any command, net or part, <kbd>3</kbd> for 3D and <kbd>?</kbd> for the shortcuts. You can switch those to Altium's, OrCAD's or KiCad's.

## Code

It's written in Rust, with [GPUI](https://github.com/zed-industries/gpui) for the window and [wgpu](https://wgpu.rs) for the drawing. The engine is split into small crates that don't depend on the window, so you can use the KiCad parser or the solvers on their own. [ARCHITECTURE.md](docs/ARCHITECTURE.md) shows where everything is.

The most useful bug report is a board that Kestrel shows, checks or saves wrongly. If you can share the file, please [open an issue](https://github.com/aveterosystems/kestrel/issues) with it.

## Thanks and licence

About a fifth of the code is ported from [KiCad](https://www.kicad.org), so that both programs read and check a board the same way. Each of those files says which KiCad file it came from. Kestrel is a separate project and isn't endorsed by KiCad.

The boards in the pictures are [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) by Lord's Boards (CERN-OHL-P v2), which is also the example project, and the Tiny Tapeout demo board by Psychogenic Technologies (Apache 2.0). The currents, powers and rise times on them are made up.

Kestrel is under the [GNU GPL, version 3 or later](LICENSE). The crates in `vendor` are under Apache 2.0.
