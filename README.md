<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/kestrel-on-dark.svg">
    <img src="design/logo/kestrel-on-light.svg" alt="Kestrel" height="104">
  </picture>
</h1>

<p align="center">
  A free PCB editor for KiCad projects. The assistant can draw a circuit and lay out its board with you, and voltage drop, heat and signal simulation are built in.
</p>

<p align="center">
  <a href="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml"><img src="https://github.com/aveterosystems/kestrel/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-f0b93a" alt="Licence: GPL-3.0-or-later"></a>
</p>

![The assistant builds a Wi-Fi relay board from one paragraph. It draws the schematic a block at a time, places the parts, routes them and fills the ground areas. The proposal is accepted with no errors and nothing left to route, and the finished board turns in 3D](docs/images/assistant.webp)

Kestrel opens your KiCad project, lets you edit the schematic and the board, and saves back to the same files. You can draw and route by hand, or describe what you want and have the assistant do it. Give a part a power or a current and you see what that does to the copper, without exporting anything to another program.

It covers the whole job, from schematic to Gerbers. It's still early, so keep your project in git and run KiCad's own checks before you order.

## Assistant

The board above began as a paragraph: an ESP32-C3 module that switches two relays, powered and programmed over USB-C, on no more than 80 × 60 mm. The assistant read the datasheets, drew the schematic, placed the 37 parts and routed them. Then it simulated the voltage drop and the heat. That took it 3 minutes and 41 seconds. The recording replays the steps of that run without the waiting. KiCad's own checks find no errors or warnings on the result. It still said what to look at before ordering: the relays are only good for 2.5 A if the load is inductive, and it hadn't checked the current rating of the terminals.

It also works on a board you already have. Ask where a net loses its voltage, or have it reroute a net, stitch an area or move a capacitor closer to its pin. It uses the same placement, routing, checks and simulations as you do.

Everything it does happens on a copy. You can watch it being drawn, and at the end you see the errors, the voltage drop and the hottest place before and after, and accept or reject it. Larger jobs come in stages, so you can look over the circuit before anything is placed. Values it takes from a datasheet link to the page they came from. Look over its work as you would anyone else's, above all the choice of parts.

It runs on your own account, with Claude through [Claude Code](https://code.claude.com/docs/en/setup), with ChatGPT through [Codex](https://developers.openai.com/codex/cli) or with Gemini through [Antigravity](https://antigravity.google/docs/install/?tab=cli), so what it reads of your design goes to Anthropic, OpenAI or Google. You choose which in Settings. Nothing is sent until you switch the assistant on, and you can mark a project as private to keep it out. [ASSISTANT.md](docs/ASSISTANT.md) has the details.

The assistant isn't in the 0.1.0-alpha.1 download. Until the next release, [try the nightly](#try-it) to use it.

## Simulation

![A board coloured by temperature, in 2D and then in 3D. One chip goes from 0.5 W to 1.5 W and the hottest point rises from 53 °C to 86 °C](docs/images/heat.webp)

Tell it which part supplies a net and what the others draw, and it solves the voltage and current in every track, copper area and via. Give parts a power and it does the same for heat. If you don't have numbers yet, it assumes 100 mA per part so you can at least see where the thin spots are.

![The 3.3 V net of a board coloured by voltage drop. Half an amp is typed in for one connector, the drop goes over its limit, and the current view marks the track with the highest current density](docs/images/voltage-drop.webp)

For fast signals it calculates impedance and crosstalk along the track, and how much of the edge is lost each time the signal changes layer. Here one via loses up to 16 %, because the nearest ground via is too far away for the return current. Adding one beside it brings that down to 3 %:

![A list of layer changes with the worst at 16 %. A ground via is placed next to it and the figure drops to 3 %](docs/images/ground-via.webp)

The voltage and impedance results agree well with published cases. Take temperatures as a guide: they've been checked against 178 published measurements, and about three quarters of the rises come within 20 %. [SIMULATION.md](docs/SIMULATION.md) and [RETURN_PATHS.md](docs/RETURN_PATHS.md) have the methods, the comparisons and the places where it gets things wrong.

## Routing

Tracks walk around obstacles or push them aside. While you route, the panel shows the clearance you have left and how much current the track can carry, and you can change the width, via size or layers without stopping. If you move a part later, its tracks are laid again as it goes.

![Routing a track round a chip to the pad it belongs to, with its length, clearance and current in the panel](docs/images/routing.webp)

**Route nets** does the rest for you: the nets of whatever you've selected, or every open one, on the layers you tick. It goes by the same rules as the design rule check. Connections it can't find a way for stay open, and one undo takes it all back. Differential pairs with a gap of their own are laid first, side by side, and **Match lengths** evens them out afterwards. [AUTOROUTER.md](docs/AUTOROUTER.md) explains how it works.

**Place parts automatically** does the same for placement. It starts from what the circuit needs, such as a decoupling capacitor right at its pin or a connector at the edge. You can see that list, correct it and add to it.

## Your KiCad files

There's nothing to import. Kestrel only rewrites the parts of a file you changed, so your diffs stay small, and anything it doesn't recognise is left as it was. Someone else on the project can carry on using KiCad.

You can save versions of a project as you go. Each one is a git commit, and Kestrel shows what changed on the schematic and the board since then, along with the errors and the voltage drop before and after. Any version can be brought back.

It also has the things you'd expect from a PCB editor: copper areas, differential pairs, length tuning, design rule checks (including KiCad custom rules), symbol and footprint editors, a 3D view, a parts list, and Gerber, ODB++, IPC-2581, STEP and PDF output. [PARITY.md](docs/PARITY.md) compares it with Altium Designer and KiCad, feature by feature.

## When not to use it

- You need SPICE, eye diagrams, rigid-flex, plug-ins or scripting. Kestrel doesn't have them yet.
- Your design is in Altium or Eagle. Import it into KiCad first.
- You're on Windows or Linux and need it to be solid. The tests pass there, but it's developed on a Mac and nobody has properly used it on anything else. If you try it, [tell me how it went](https://github.com/aveterosystems/kestrel/issues).

[PLAN.md](docs/PLAN.md) has what's coming and in what order.

## Try it

Download the alpha for macOS, Windows or Linux from the [releases page](https://github.com/aveterosystems/kestrel/releases). It isn't signed yet, so macOS and Windows warn you the first time you open it. The release says how to get past that.

Some of what's described here is newer than 0.1.0-alpha.1: the [assistant](#assistant), **Route nets**, **Place parts automatically**, tracks that follow a part, and the example project. To get them now, try [Kestrel Nightly](https://github.com/aveterosystems/kestrel/releases?q=nightly&expanded=true). It has every change as soon as it's merged, updates itself, and is installed beside Kestrel. Expect rough edges, and keep your projects in version control.

You can also build Kestrel with [Rust](https://rustup.rs):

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

About a tenth of the code is ported from [KiCad](https://www.kicad.org), so that both programs read and check a board the same way. Each of those files says which KiCad file it came from. Kestrel is a separate project and isn't endorsed by KiCad.

The boards in the pictures are [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) by Lord's Boards (CERN-OHL-P v2), which is also the example project, and the Tiny Tapeout demo board by Psychogenic Technologies (Apache 2.0). The currents, powers and rise times on them are made up.

Kestrel is under the [GNU GPL, version 3 or later](LICENSE). The crates in `vendor` are under Apache 2.0.
