# Autorouter

Kestrel routes the nets you choose, or all that are open, by itself. The same engine serves the designer and the [assistant](ASSISTANT.md). It lives in `crates/route/src/many`.

## How it works

The method is known: nets bargain for places until no two want the same one ([PathFinder, McMurchie and Ebeling, FPGA 1995](https://doi.org/10.1145/201310.201328)). How it's carried over to a board, with narrower tracks near pads as a second state of each place, follows [Trouting](https://github.com/TommyHolt/trouting) (MIT, © 2026 Tommy Holt).

1. **Grid.** Every copper layer becomes a grid with a step of 0.05 mm, shifted so that as many pads as can be lie on it. The step doubles on boards too large for the memory.
2. **Walls.** For each kind of net (width, clearance, via), every place is open, shut, or open to one net only. The rules engine answers this, so custom rules count. A track that keeps its distance at both ends of a step and not between them can't take that step.
3. **First round.** Every net takes its cheapest way, even through others. Length, vias, turns, narrow tracks and layers with planes each have a price.
4. **Bargaining.** Where nets meet, the place gets dearer, and the nets there are laid again. The price of meeting rises by 60 % each round.
5. **Settling.** What still meets is taken out and joined again round everything else, if need be by laying what is in the way again.
6. **Shortening.** Each net is laid again beside all others as long as that makes it cheaper. Only nets near a change are tried again.
   Where the first go leaves something open, eleven more follow with other prices, and the best three are made shorter. The answer hangs on how much was looked at, never on the clock, so it's the same each time.
7. **Exact check.** The tracks are measured by the exact shapes and rules, not by the grid. A net with something too close is left out and reported as open.
8. **Areas.** Areas are filled again round the new tracks. If that cut one apart, its net is joined again, up to four times.
9. **Thermal spokes.** Pads that the new tracks took spokes from get them back as short tracks into the area, on another side.

A net with an area is joined to it by a track and a via beside the pad. Holes stay out of a net's own solder pads, unless the board has its vias filled and capped. Pads that carry heat away are left out of that rule.

## Missing thermal spokes

A pad in an area has a "starved thermal" when tracks or neighbours leave it fewer spokes than the rules ask for. **Add missing thermal spokes** in the Route menu mends all of them on the board, and `add_thermal_spokes` is the same for the assistant. The engine is `crates/route/src/spokes`.

It lays a short straight track from the pad into the filled copper. KiCad's check counts such a track as a spoke (`drc_test_provider_zone_connections.cpp`), and it's laid only where it does the work of one:

- Its whole width leaves the pad, and halfway across the gap it touches neither another spoke nor other copper of its net.
- It ends in the area past the gap, at most 2 mm from the pad.
- It's as wide as the area's own spokes, or else narrower in steps of 0.05 mm, down to the least width of the area and of its tracks.
- It keeps every rule that a routed track keeps.

A pad gets all the spokes it lacks or none. The areas are then filled again and the check has to agree. Pads with no room are named.

What it doesn't do, and why:

- **Turning the spokes of a pad** changes the part, and KiCad's check then finds that it differs from its library.
- **A via beside the pad** joins it to other layers, but the check still finds too few spokes on this one.
- **Pushing tracks aside** helps in few cases: most pads left over are walled in on that layer.
- **A solid join** draws the heat away in soldering. It stays the designer's choice, in the settings of the pad.

| Boards | Starved pads before | After, by KiCad's check | Anything else worse |
|---|---|---|---|
| Six demo and test boards of KiCad, tracks as they came | 48 | 8 | No |
| Three boards laid out by the assistant, as they came | 5 | 0 | No |
| Ten boards by the assistant and three demos of KiCad, routed anew | 34 | 9 by routing alone, 1 with the command | No |

On the third row, connections, vias and the routed tracks are the same as without it. The spokes add 0 to 6.4 mm of track. `cargo test --release -p ecad-actions --test spokes_kicad -- --ignored` repeats the first row.

## What it doesn't do yet

- Differential pairs as pairs. They're routed as two single nets.
- Blind, buried and microvias. Only vias through the whole board.
- The order that a net's own setting asks for (daisy chain, star).
- Copper that joins two nets on purpose (net ties).
- Lengths, return paths and voltage loss. The checks and simulations find these afterwards.
- Moving tracks that are there already.

## How it's measured

`cargo run --release -p ecad-route --example route_nets -- <folder> <board>...` routes whole boards and saves them. KiCad's own check then has to find no error and no open connection.

The boards are those of [PCBWorld](https://github.com/LGAI-Research/PCBWorld) (BSD-3-Clause), taken from the open-source boards of PCBench, and 37 four-layer boards of the same collection. Tracks are stripped, and each net keeps the width its designer gave it. Compared are boards without a fault, vias, length, time, and how many places were looked at.

## Steps

| Step | State |
|---|---|
| 1. Grid, walls, bargaining, exact check | Built |
| 2. Areas and planes | Built |
| 3. In the window: chosen nets or all, with progress, Stop and one undo step | Built |
| 4. Pairs, exits from under a BGA, length | |
| 5. Blind and buried vias, return paths, loss | |
