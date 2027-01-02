# Autorouter

Kestrel routes the nets you choose, or all that are open, by itself. The same engine serves the designer and the [assistant](ASSISTANT.md). It lives in `crates/route/src/many`.

## How it works

The method is known: nets bargain for places until no two want the same one ([PathFinder, McMurchie and Ebeling, FPGA 1995](https://doi.org/10.1145/201310.201328)). How it's carried over to a board, with narrower tracks near pads as a second state of each place, follows [Trouting](https://github.com/TommyHolt/trouting) (MIT, © 2026 Tommy Holt).

1. **Grid.** Every copper layer becomes a grid with a step of 0.05 mm, shifted so that as many pads as can be lie on it. Where pins are so close that a track can only leave them along their middle, only those count. The step doubles where tracks are wide and far apart, and on boards too large for the memory.
2. **Walls.** For each kind of net (width, clearance, via), every place is open, shut, or open to one net only. The rules engine answers this, so custom rules count. A track that keeps its distance at both ends of a step and not between them can't take that step.
3. **First round.** Every net takes its cheapest way, even through others. Length, vias, turns, narrow tracks and layers with an area over more than half the board each have a price. A wide track counts more than a thin one, by its width, so supplies go straight and signals go round them. A right angle costs three times as much as half of one, and a sharper turn eight times. Tracks leave a pad from its middle, where there's room. On a layer that is kept whole a track costs ten times as much, so it's the last resort, and then as short as can be (see [The ground layer](#the-ground-layer)). So does a track of another net through an area that covers less than half the board, such as one for a supply, as it would cut the area apart. A net with no way at all, even through others, may be narrower for longer and take a smaller via (see [Necks](#necks)). If that doesn't help either, the pad is shut in: it's left out, and the answer says what is round it. Where a net falls apart into groups like this, the largest is laid first and the others in the passes after it.

   Then the **main supplies** are laid where the fewest others want to go: along the edge, off the signal pins of large chips, and straight in to each part. The edge is that of the outline itself, with its corners and notches. A way through the middle counts three times as much, so it's taken where the edge would be a long way round. The longest run of a net is laid first and at its full width, and the parts near it are joined to it by branches. The runs stay there, also when other nets are tried again, and the signals go round them.

   Three nets or more that lead from one part to another, such as the lines of a memory card, are a **bundle**. What goes on behind a row of resistors is a bundle of its own. Its nets are laid one after the other in the order of their pads, and from this round on a step costs half as much again where none of the bundle is beside it.
4. **Bargaining.** Where nets meet, the place gets dearer, and the nets there are laid again. The price of meeting rises by 30 % each round. It ends when nets no longer meet, or after 15 rounds that weren't clearly calmer. Until then each search takes a good way, not the best, as nets are laid again anyway, and only the ways that meet others are. A coarse map leads it round what is in the way, and several nets are looked for at once (see [Crowded boards](#crowded-boards)). Shortening then finds the best.
5. **Settling.** What still meets is taken out and joined again round everything else. If need be it goes through what is in the way, which is then laid again, and so on for up to 30 nets in a row. That only counts if fewer connections are open at the end, and never if a main supply loses its place by it.
6. **More goes.** Where something is still open, the router goes on from what it has, with narrower tracks and smaller vias allowed for the nets that are open. Then up to eleven goes with other prices follow, four at a time, for as long as they leave less open. Where five connections and one in twenty stay open on two layers, it says that the board needs four.
7. **Shortening.** In the best three, each net is laid again beside all others as long as that makes it at least 1 % cheaper. Only nets near a change are tried again. One search looks at 200,000 places at most, and at 50,000 once tracks go side by side, as those that take longer hardly ever find anything. A via counts as much as 2 mm of track here. One through a board of 1.6 mm has about 1.3 nH (Johnson and Graham, *High-Speed Digital Design*, 1993, chapter 7), and 2 mm of thin track above a plane on the far side has about as much. So a net goes beneath what is in its way sooner than a long way round it. A turn costs ten times as much as before, so tracks lose corners that they don't need. In the last stage a step with no other track beside it and a via with none in line cost half as much again, so tracks run side by side and vias stand in rows.

   **Slants** cost a little more than going across and then down, at every stage. So tracks run level and upright, and slant where they are led round something. By length alone 30 to 40 % of the runs over 3 mm were slanted on our boards. On 34 boards that people laid out the share is 21 % in the middle one, and it goes from none to half. For the supplies with a side of their own it costs 3, so they run along the edge or straight across.
8. **Exact check.** The tracks are measured by the exact shapes and rules, not by the grid. A net with something too close is left out and tried again round the rest.
9. **Necks.** Each narrow part gets as wide as it has room for.
10. **Areas.** Areas are filled again round the new tracks. If that cut one apart or left a pad without its area, the router goes on from there. Its own tracks may move for that, except those of nets with areas.
11. **Vias for the current.** Where one via is too few for its tracks, more go beside it (see [Vias by current](#vias-by-current)).
12. **Thermal spokes.** Pads that the new tracks took spokes from do without where they can, as pins of chips and pads with a via of their own. The others get them back as short tracks into the area, on another side. Where there's no room, its own new tracks are moved for that, with two seconds for each try.
13. **Smoothing.** The new tracks lose needless corners and small jogs (see [Smoothing tracks](#smoothing-tracks)). Those of nets that go with a clock are [matched](#matching-lengths) then.

A net with an area is joined to it by a track and a via beside the pad. Holes stay out of a net's own solder pads, and 0.25 mm from their edges where there's room, so that solder mask keeps the solder on the pad ([Eurocircuits](https://www.eurocircuits.com/pcb-assembly-guidelines-tombstoning/)). In a crowded place a hole may come nearer, but never into the pad. Only the pad under a part, or one marked as a heatsink, may have holes in it. Neither holds where the board has its vias filled and capped.

On 14 boards stripped of their tracks, holes nearer than 0.25 mm to a pad of a part with two ends fell from 191 to 12, and to other solder pads from 240 to 32. The same 1893 of 1975 connections were joined, with 8 % fewer vias, the same length and 6 % more places looked at.

## The ground layer

The current of every track and supply comes back in the copper beneath it. A track that cuts this copper sends the current round it, and the loop that it makes radiates (Ott, *Electromagnetic Compatibility Engineering*, 2009, chapter 16). So the router keeps one layer whole where it can. That's `crates/route/src/many/board/whole.rs`:

- **On four layers or more**, each inner layer that's mostly ground, that's marked for power or that has an area over more than half the board.
- **On two**, the side that's ground, unless it has more pads than the other. So draw ground there before routing, usually on B.Cu.

Tracks drop to it only to pass beneath something, for as short a way as they can. If something is left open, the goes with other prices may use more of it.

**Ground pads go down first.** Each ground pad gets its own way to the layer that's kept whole while there's still room for a via. Another ground area on the outside doesn't count for that, as tracks cut it apart later and leave pads without a way. If more nets have tracks already than are open, ground pads that an area joins are left as they are.

**Ground on the outer layers only** can be cut into islands, as tracks have to be there too. After the first go the areas are filled round its tracks. If they join less ground than before, ground is routed again like any other net, as if it had no areas, so the other nets leave it a way. A step of it on the side that's ground costs a tenth, as it's no more than a piece of the area there. At the end the areas are filled, the ground tracks that they make unnecessary go, and what is left of the others ends where it joins the area. That's `crates/route/src/many/nets/islands.rs`.

Six real boards have two layers and ground areas. Against the router before it, all goes:

| | Our placement, before | Now | The designer's, before | Now |
|---|---|---|---|---|
| Open connections, StickHub | 12 | 2 | 0 | 0 |
| Open connections, interf_u | 23 | 15 | 14 | 7 |
| Open connections, the other four | 0 | 0 | 1 | 1 |
| Nets complete, of 414 | 404 | 403 | 411 | 408 |
| Vias | 481 | 533 | 443 | 420 |
| Tracks, m | 10.0 | 10.2 | 12.4 | 11.9 |
| Time, s | 610 | 608 | 605 | 642 |

What stays open is now mostly single signals, no longer ground. On a board as full as interf_u that costs a few of them.

**A ground via counts as 2 mm of track**, as every via does. A longer track would be the worse way to ground.

On 18 real boards with their designer's placement and none of their tracks, one go each, against the router before it:

| | Before | Now |
|---|---|---|
| Nets complete, of 1869 | 1749 | 1743 |
| Open connections, a ground net counting once for each part | 212 | 168 |
| Tracks of other nets in the ground | 9.8 m | 5.0 m |
| Longest cut, median | 50 mm | 17 mm |
| Right angles and sharper | 849 | 310 |
| Pieces of track under 0.3 mm | 10,944 | 4,435 |
| Vias | 3318 | 5255 |

- **It takes more vias**, as a track that only passes beneath something needs two each time, and as ground pads get their own.
- **Fewer ground pads are left open, but a few more signals are** on boards that are too full to finish. There the ground still gets cut. The fullest, with 371 nets on four layers, has 90 connections open and more track in its ground than before.
- **One board of two layers is worse in connections**: 2 of 275 stay open where there were none. In return the ground has 0.13 m of other tracks instead of 0.92 m. With all goes 1 stays open.
- **Most boards took between a quarter and three times as long.** Two small ones took six to eight times as long, such as 46 s instead of 6 s.

## Crowded boards

A search that goes by the straight distance to its goal learns of what is in the way only by running into it. On a full board it looked at over a million places for one net, and the bargaining came to its limit after two to five rounds. It needs a few dozen.

**A coarse map first** (`guide.rs`). Where the nearest copper of the net is 2 mm away or more, be it a pad, a track or an area, the board is taken in squares of eight by eight places. A square costs what the best of its rows and columns does, with its walls, the nets that are there now and those that have met there. From the goal back this gives about what is still to pay from each square, and the search goes by that. It's a guess, so the way may not be the cheapest. It only leads while nets bargain.

**The nearest copper is always in view** (`join.rs`). A search looks near its two ends first and at the whole board last. For an area it began with the pad alone, so a pad far from its area was looked for three times, twice in vain. On a board of six layers one 5 V net took more than half of all work like that.

**Eight nets at a time** (`batches.rs`). Each is looked for as if only it moved, and then they're put on the board one after the other. A net that finds another of its eight in its new way is looked for again, which happens to about one in four. So the tracks are the same however many cores there are.

On 18 real boards without their tracks, all goes, against the router before it:

| | The designers' placement, before | Now | Our placement, before | Now |
|---|---|---|---|---|
| Open connections | 160 | 92 | 314 | 199 |
| Nets complete, of 1869 and 1870 | 1742 | 1796 | 1651 | 1726 |
| Vias | 5249 | 4393 | 5043 | 4760 |
| Tracks, m | 72.5 | 72.6 | 60.0 | 62.2 |
| Tracks of other nets in the ground, m | 4.8 | 3.9 | 4.3 | 4.4 |
| Errors in copper and holes that KiCad finds | 92 | 88 | 105 | 105 |
| Time, min | 61 | 78 | 52 | 78 |

With a limit of 5 minutes the four most crowded of them have 94 connections open instead of 171, and 238 instead of 302.

- **One board is worse:** with six layers and 94 nets, one connection stays open where there was none.
- **The largest is still far from done.** With 371 nets on four layers, 73 connections stay open in the designer's placement and 175 in ours.
- **Most of the extra time goes to three boards**, each of which takes over ten minutes without a limit.
- **Currents have further to go round cuts** in our placements: 17.8 m in all instead of 12.6 m, most of it on the largest board.
- **On two boards more ground pads have too few spokes**, 6 more in all. Three others have 6 fewer.

## Necks

**A track is never wider than the pad it comes to.** Out of a pin it is as wide as the pin (its copper, where the pad has a shape of its own), but no less than the net's least width, and gets its full width 0.25 mm past the edge of the pad. Nets that Kestrel routes get this once they are laid (`crates/route/src/pin_widths.rs`), and so does a track laid by hand. Pairs keep the width for their impedance.

A wide track often can't reach a fine pin at its full width. Near a pad it may be as narrow as the board's minimum track width, for 1 mm. Where the project sets no minimum, that's 0.1 mm. If the net or its class sets a neck of its own, that counts instead.

Where that isn't enough, the neck may be longer, but no longer than its heat allows:

- A neck makes more heat than it can give off, and passes it on to the copper at both ends. How warm it gets follows from the equation of the fin (Incropera and DeWitt, *Fundamentals of Heat and Mass Transfer*, chapter 3).
- The current is what the wide track may carry by IPC-2221B, 6.2, on an outer layer, at a rise of 10 K.
- The longest neck is the one whose hottest place is twice as far above the board's temperature as the wide track. In 35 µm copper, 0.2 mm in a track of 1 mm may be 2 mm long.
- The length is measured along the copper, with every bend. A neck that goes on from a narrow pad to the next, through a via or over a branch, counts as one. It ends where the track has had its full width for as long as it's wide, in a pad as wide as the track, and in an area of the net.
- In a neck of several widths each piece takes its own share of the longest one there may be, and together they may take all of it. That's exact for copper that gives off heat at its ends alone: how warm it gets depends only on the voltage along it (F. Kohlrausch, *Annalen der Physik* 306, 1900).

Such a net may also take a smaller via near its pads: the smallest that any net class of the board has.

A connection that has no way even then may have a longer neck near its pads. The answer names each of these as too long for the heat.

The answer names each neck with its narrowest width, its length outside pads and vias, how long it may be, and the nearest pad. The one that uses most of what its heat allows comes first. Judge the current there, above all on inner layers, where a track gives off less heat.

In the window the same list stands at the foot of the board once the nets are routed: connections that are still open, pads without room for their spokes, necks too long for their heat, places with too few vias, and then the other necks. A click on a line goes there. It stays until it's closed, the routing is undone or the next job starts.

## Pairs

With **Lay side by side** on, the two nets of a differential pair are laid first, as a pair, before all other nets. That's `crates/route/src/pair/whole.rs`.

- **Pairs with a gap of their own** are laid like this: from their net class, a custom rule or a tuning profile. In Board setup, Net classes, the width and gap can be typed as an impedance, such as 90 Ω, and are worked out from the stackup.
- **Pairs that nobody has set up** too, if their names say what they carry: USB, PCI Express, HDMI, DisplayPort, MIPI, SATA, SGMII, SFI, LVDS clocks and Ethernet, such as USB_D_P and USB_D_N. DisplayPort lanes are also known by ML0 or DP0 alone, and TX and RX pairs count as serial links. A pair goes on behind its coupling capacitors, so one name is enough for both sides. They get a net class of their own in the same step, which can be changed afterwards like any other. Its width and gap give the impedance of the link, 90 Ω for USB, where the stackup is known and the halves come out no wider than 0.4 mm. Otherwise they are those of the default class. Other names that end like a pair, such as OUT_P and OUT_N, are single nets, and so are nets that are in a class already. That's `known_pairs.rs` in `crates/actions/src/kinds/route_nets`.
- **The width can be less** where the full one has no way through, down to 40 %. It gets wider again wherever there is room.
- **No pair costs a connection.** If more is open at the end than with single nets, the pairs are laid as single nets, and the answer says so. A pair that leaves no way to a pad between its halves, such as the ground pin in the middle of a protector, is laid as single nets from the start, and only that pair. A pair nobody has set up that couldn't be laid side by side gets no class, so its nets have the usual width.
- **The answer gives** the width, gap, impedance and the difference in length of each pair.
- **On a board that's full already**, a pair rarely finds a way. Of ten pairs on finished demo boards, six were laid with all other tracks taken away, and none with them in place. So route pairs first.

## Protection

A line that comes in at a connector goes to its ESD protector first, and everything else on the net starts at the protector's own pad. A stub between the line and the protector lets the voltage rise before the protector takes it ([TI SLVA680](https://www.ti.com/lit/pdf/slva680), page 4). That's `crates/route/src/many/nets/passing.rs`.

- **Which parts are protectors** follows from the circuit, as in [placing](PLACEMENT.md): by the type number or the library, on a line that comes from a connector, also behind a fuse or a series resistor.
- **It gives way.** Where there's no way past the protector, the line is joined as any other. That way is looked for once, as on a full board nothing else takes longer.
- **Not for** nets with an area, and protectors that stand further from the connector than what they protect. Move the protector first.

On 26 boards that the assistant had drawn, 8 of the 29 protected lines that could be measured had a stub of 2 to 13 mm. Routed again with this rule, none has. No connection was lost, and lengths and vias are about the same.

## Matching lengths

**Match lengths** in the Route menu bends the tracks of routed nets until they are as long as the longest, or as a length you type, within a tolerance. `match_lengths` is the same for the assistant. The two halves of one pair are matched to each other, and in a group with other nets they get longer together. A bend that breaks a rule or cuts an area apart is taken back. Nets with no room for bends are named with what they lack.

**Lines that go with a clock** are matched while nets are routed, but only as far as the makers of chips ask for. That's `matching.rs` in `crates/actions/src/kinds/route_nets`:

| Bus, by the names of its nets | Apart at most | Source |
|---|---|---|
| SD, SDIO, SDMMC, MMC, eMMC | 50 ps, about 7 mm on the outside | [AMD UG863](https://docs.amd.com/r/en-US/ug863-versal-pcb-design/SD/SDIO/eMMC). ST allows 250 ps ([AN4938](https://www.st.com/resource/en/application_note/an4938-getting-started-with-stm32h74xig-and-stm32h75xig-mcu-hardware-development-stmicroelectronics.pdf), 9.4.1) |
| QSPI, OSPI, FMC, SDRAM | 10 mm | ST AN4938, 9.4.2 and 9.4.3 |

A bus is a clock and at least two more lines between the same two chips, also through a resistor. Each line counts from chip to chip, without its branches and without the time its signal takes inside the chips. Lines that are too short get bends until they're just within the limit. The answer gives how far apart they are, and names those with no room for bends. DDR3 and faster memories need more than this and aren't matched by themselves.

## Vias by current

A via carries what its plating lets it, whatever the width of the track that comes to it. So a wide track into a plane may need several:

- **What a via may carry** is IPC-2221B, 6.2, on an outer layer, at a rise of 10 K. The copper across it is that of the plating, as in KiCad's calculator (`panel_via_size.cpp`). The plating is taken as 20 µm thick, the average that IPC-6012 asks for in class 2. A hole of 0.3 mm carries 1.6 A.
- **What it has to carry** is what the track may carry at its usual width, by the same formula and rise, with the copper of its layer. From layer to layer that's the second largest of what comes to the via. An area brings as much as anything takes.
- **More vias** go right beside the first, each with its own stub of track, or in the same piece of the area. They stand in rows, as close together as the rules allow, and aslant only where there's no other room. They keep every rule that a routed via keeps, and stay off the net's solder pads in the same way.

The answer names each place without room for all of them, with how many there are and how many it needs. Vias that were there before are left as they are.

A **main supply**, one with eight pads or more, gets as many vias as its run is wide, also where somebody drew the run. Its tracks may be thinner elsewhere, so a place without room for more isn't named there.

## How much work it may do

Two things end a run that can't join everything: its work and its time. Work counts the places looked at, so without a time limit the same board gives the same tracks on every computer. The measure is the first round of the board:

| What | At most |
|---|---|
| The first go | 300 first rounds |
| Each go with other prices | 100 first rounds, and three times the work of the first that joins everything |
| Shortening | 100 first rounds |
| Any of these | 750 million places, one to three minutes |
| A short go, to [compare layouts](PLACEMENT.md#comparing-layouts) while placing | 75 million places |
| All of them | 2,000 million places, then only shortening is left. A board with hundreds of connections and no way for some can take over ten minutes |

At a limit, the best so far counts. A pad that is shut in costs no more than the first round.

**Time** is 5 minutes unless something else is asked for: under **Time limit** in the popover, or `minutes` for the assistant. An eighth of it is kept for the shortening, and another for joining again what the new tracks cut off from areas. The router then finishes the round that it is in, keeps the best so far with every rule kept, and names what is open. Routing again goes on from there.

**Two goes.** The first may take half of the time. It lays everything as described here: areas along the power path, broad supplies with a side of their own, bundles, level tracks and vias in rows. All of that takes room, and a full board doesn't have it. So if anything stays open, a second go gets the rest of the time and does without: tracks go the shortest way while they make room for each other, and supplies are as wide as their class or their loads ask for. They're straightened at the end where there's room. The one that leaves fewer open counts, and the first if both leave as many. The answer says so where it's the second. That's `plainly.rs` in `crates/actions/src/kinds/route_nets`.

Routing takes longer than the limit by its last step, the tidying of tracks and thermal spokes: 13 s on a board with 208 connections and a limit of 1 minute.

## Seen while it works

The board shows the tracks while they're laid, about once a second. It's the first go that is shown, and in the first rounds tracks of different nets still cross. The status bar says how many are in the way. A switch goes between **Live** and **Now**, the board as it is. Nothing is changed until the end: **Stop** leaves the board as it was, and what is laid is one step to undo. What is shown has no influence on the result. Placing shows each better layout in the same way.

## Areas for supplies

**Add supply areas** in the Route menu, and `add_supply_areas` for the assistant, works out copper areas for the supplies of a placed board, before it's routed. **Route nets** does it first when it routes all open nets and an inner layer is there for power. **Areas for all supplies** turns that on or off for any board. For the assistant that's `supply_areas` of `route_nets`. Without such a layer it's off, as the areas take the side that the signals need and drive them through the ground on the other side. The engine is `crates/route/src/supplies`, and the choice of nets and layers is in `crates/actions/src/kinds/supply_areas`.

**Along the power path** Route nets adds areas on every board, on the side of the parts: from the plug over fuses, diodes, transistors and coils to the converter, and at its output. Of a net with more than 8 pads only those within 8 mm of what feeds it are joined, and tracks do the rest. **Areas along the power path** turns that off, and `path_areas` for the assistant. On two layers the areas share their side with the signals. There a short go says first whether they leave more open than tracks alone, and if so, tracks it is.

**Tracks of supplies** are 0.5 mm wide where there is room, and so are those of ground. In 35 µm copper that carries 1.4 A for 10 °C on the outside (IPC-2221). Where there's no room they go down to the width of their class, for as long as it takes. It's only for nets of the default class, as a class of its own means that somebody chose the width. **Supply track width** changes it, and `supply_mm` for the assistant. 0 is the width of the class.

**The loads count where they are set.** A supply whose loads take more than such a track may carry gets one that may, by the same formula, up to 5 mm. Once all is routed the simulation solves the supplies: how much of its voltage each load loses, and which vias carry more than they may. The answer names what is over the limit. Nothing is mended by itself.

**At the parts** Route nets also adds small areas for supplies where pads of one stand together, such as a pin with its capacitors.

**Supplies that go far** run on the side with fewer pads where the ground has a layer inside the board: those with 8 pads or more, with a via at each part. They are twice as wide where that side is all but free, with a tenth of the pads of the other or fewer. A step of theirs costs three times as much on the other side. So the side with the parts is left to signals, as on the four-layer boards of Phil's Lab. It isn't done on two layers, as it would cut the ground, or where both sides have parts. That's `crates/route/src/many/widths/trunks.rs`.

**Which nets.** Those that carry 0.25 A or more by the loads that are set. Without loads, all supplies that the design names and that feed parts. Left out are ground, nets with an area or tracks already, and nets that switch, such as the output of a motor driver: a large area of those radiates. A net that is chosen gets one whatever it carries.

**Which layer.** An inner layer that is marked or named for power and has no area yet. The net with most pads gets all of it, and others get islands in it. A net whose pads all lie within 15 mm stays outside, and so does everything where there's no such layer. There it's the side with most pads of the supplies.

**What shape.** The steps follow SPROUT ([Bairamkulov, Roy, Nagarajan, Srinivas and Friedman, DAC 2021](https://doi.org/10.1109/DAC18074.2021.9586128)): free space becomes a grid, the cheapest ways between the pads are the seed, and that grows. SPROUT grows cell by cell where a solved voltage says it helps most. Here it grows in boxes of an even width, so the edges stay straight, and no voltage is solved.

1. **Grid.** Cells of 0.5 mm. Not free are those near the copper of others, outside the board, in rule areas and round the antenna of a module.
2. **Ways.** From the pad that feeds the net to those that take 10 % of its current or more, the nearest first. Turns, narrow places, the inside of other chips and crossing the open connections of others each have a price. A pad is left to tracks if the way to it is over a quarter and 1.5 mm longer than along the grid.
3. **Width.** Three times what the current needs by IPC-2221B at 10 K, from 1.5 to 6 mm, where there is room. Nowhere is it narrower than the current needs or than the net's tracks, except at the pad itself.
4. **Pads.** Others of the net within 4 mm are taken in. Gaps up to 2 mm are filled, and small steps in the edge are straightened.
5. **Spokes.** Small parts with two ends get narrow ones, as in every new area. They're joined solid where spokes would choke the current: where it has to go through the pad, and at a part between two areas, such as a diode. So is a pad that the area reaches from one side only.
6. **Corners** are cut by 0.5 mm.

Route nets then goes round the areas and joins the pads that they leave. If more connections stay open with the areas than without, or more of those of the supplies, it lays the supplies as tracks and says so. That second go needs a quarter of the time. On two layers there isn't the time for both: a short go with the areas and one without say which leaves less open, and that one gets all of it.

**What it gives.** Three designs of our own, placed and then routed by the engine alone with the same loads. Nothing is open and KiCad finds no error in any of them. "Marked" has the last inner layer marked for power. The worst load is the largest drop at a part, as a share of its supply.

| Board | Supplies as | Worst load | Lost in copper | Tracks, mm | Vias without ground |
|---|---|---|---|---|---|
| Two motor drivers, 2 layers | Tracks | 0.52 %, 26 mV | 0.130 W | 511 | 18 |
| | Areas | 0.29 %, 15 mV | 0.120 W | 386 | 21 |
| Two motor drivers, 4 layers | Tracks | 0.38 %, 19 mV | 0.162 W | 494 | 14 |
| | Areas | 0.38 %, 19 mV | 0.115 W | 382 | 17 |
| | Areas, marked | 0.22 %, 11 mV | 0.082 W | 413 | 15 |
| USB with a radio module, 2 layers | Tracks | 0.47 %, 16 mV | 0.011 W | 428 | 14 |
| | Areas | 0.48 %, 16 mV | 0.010 W | 426 | 13 |
| USB with a radio module, 4 layers | Tracks | 0.21 %, 7 mV | 0.004 W | 429 | 15 |
| | Areas | 0.26 %, 9 mV | 0.005 W | 424 | 17 |
| | Areas, marked | 0.09 %, 3 mV | 0.002 W | 395 | 14 |
| Battery charger, 2 layers | Tracks | 0.16 %, 8 mV | 0.009 W | 218 | 4 |
| | Areas | 0.16 %, 8 mV | 0.008 W | 178 | 6 |
| Battery charger, 4 layers | Tracks | 0.15 %, 7 mV | 0.008 W | 205 | 4 |
| | Areas | 0.12 %, 6 mV | 0.007 W | 166 | 6 |
| | Areas, marked | 0.13 %, 7 mV | 0.008 W | 165 | 6 |

Areas help most where the current is large or a layer is marked for power. On a small current they change little, and on the 4-layer USB board without a marked layer the tracks were slightly better. On a side that signals share they cost signal vias: 15 instead of 2 on the 2-layer motor board.

Two of KiCad's demos, without their tracks and with 1 A assumed from each supply. The router doesn't finish either of them, with areas or without:

| Board | Supplies as | Open | KiCad errors | Worst load | Lost in copper |
|---|---|---|---|---|---|
| StickHub, 2 layers | Tracks | 2 | 8 | 2.62 %, 131 mV | 0.139 W |
| | Areas | 1 | 7 | 0.85 %, 42 mV | 0.044 W |
| RoyalBlue54L Feather, 8 layers | Tracks | 28 | 69 | 1.50 %, 75 mV | 0.203 W |
| | Areas, given way | 28 | 69 | 1.50 %, 75 mV | 0.203 W |
| | Areas, marked | 24 | 65 | 1.37 %, 68 mV | 0.161 W |

On the Feather, one supply pin that tracks join stayed open with the areas, so they gave way. Errors include open connections, and leave out those of silkscreen, courtyards, libraries and loose ends of tracks.

`cargo test --release -p ecad-actions --test supply_areas_kicad -- --ignored --nocapture` measures it. `SUPPLIES_ON` names other boards and `SUPPLIES_OUT` a folder to save them in.

## Vias at pads

**Add vias at pads** in the Route menu, and `add_pad_vias` for the assistant, takes current and heat straight down to an area on another layer:

- **Beside a pad** goes one via, as near as the rules let it, with a short track. Where an area of the net already covers the whole way from the pad to the via, there is no track, as it would only lie in the area. A pad that has a through via or plated hole of its net within 1 mm is left. A via through a 1.6 mm board adds about 1.3 nH (Johnson and Graham, *High-Speed Digital Design*, section 7.1), and a millimetre of track about half of that, so a via further off adds more than its own.
- **In a pad under a chip** goes a grid, 1.0 to 1.2 mm apart (Texas Instruments SLMA002, section 4). A pad too small for that gets two vias along its longer side where they fit. A grid that is there in part, as its other places were taken before, is made whole when the vias are asked for again. Areas join the pad and its holes solid from then on, as spokes hold the heat back (same section). Spokes that a rule or the pad itself asks for stay.

**Route nets** lays the grids under chips itself, before the tracks, when it routes all open nets and makes areas along the power path. Afterwards tracks would be in their way.

A via only goes where the area has copper on the other side, and where the planes it passes stay whole. Pads with no room are named. The design rule check has "No thermal vias in exposed pad" for a pad under a chip with an area below it and no via, as a warning.

`cargo test --release -p ecad-actions --test pad_vias_kicad -- --ignored --nocapture` runs it on nine real boards, and KiCad finds nothing new on them.

## How new areas join small parts

A small part with two ends stands up in the oven when the solder at one end melts before that at the other, so both pads need about the same copper ([Eurocircuits on tombstoning](https://www.eurocircuits.com/pcb-assembly-guidelines-tombstoning/)). A new copper area, drawn by hand or with `add_area`, treats the pads of these parts by themselves:

- **Spokes of 0.25 mm** join them, or of the area's least width if that's more. All other pads get the spokes of the area, 0.5 mm. On our trial boards 0402 pads on ground had 1.5 mm of copper across their spokes, and those of KiCad's demos have 0.6 to 0.7 mm. With narrow spokes it's 0.75 mm.
- **Spokes instead of solid copper**, also in an area with corners of its own, which joins all other surface pads solid for the current.
- **Which parts**: two ends, both surface-mount, and no pad larger than 2.5 mm², which is that of a 1206 for soldering by hand. Fuses, beads and coils (F, FB and L) don't count, as they carry what a supply gives.

It's written as the pad's own setting, so KiCad fills the same copper. What a pad or footprint says already stays, and so do rules of the project for spokes. Changing the spokes of the area later doesn't change these pads, and parts that come into the area later get its usual spokes.

`cargo test --release -p ecad-actions --test areas_kicad -- --ignored --nocapture` pours the areas of real boards anew and compares narrow spokes with wide ones. On four demos and 16 boards laid out by the assistant KiCad finds nothing new once **Add missing thermal spokes** has run. Before that, narrow spokes miss the copper at three more pads of one demo and at three pads of two of the 16. On six of the 16, 17 pads would have been joined solid.

## Missing thermal spokes

A pad in an area has a "starved thermal" when tracks or neighbours leave it fewer spokes than the rules ask for. **Add missing thermal spokes** in the Route menu mends all of them on the board, and `add_thermal_spokes` is the same for the assistant. The engine is `crates/route/src/spokes`.

First, the area joins the pad solid if it's a surface-mount pin of a part with more than two pins. An oven heats the whole board, so such a pin solders without spokes, and a short track beside each pin would look like something left over. A part with two ends can stand up in the oven if one end heats more slowly, and a pad with a hole is hard to solder by hand in a solid plane, so these aren't joined solid.

Next, a surface-mount pad that has a via of its own within 2 mm, straight out of one of its sides, does without spokes. The area leaves it alone, and the via joins the two. Where no track led to that via yet, one is laid. A via that the pad reaches through the pad beside it counts as well. KiCad's check asks for spokes only where the area joins the pad itself.

Beside any other pad it lays a short straight track from the pad into the filled copper. KiCad's check counts such a track as a spoke (`drc_test_provider_zone_connections.cpp`), and it's laid only where it does the work of one:

- Its whole width leaves the pad, and halfway across the gap it touches neither another spoke nor other copper of its net.
- It ends in the area past the gap, at most 2 mm from the pad.
- It goes straight out of a side, or where that has no room at 45 degrees, or else at an angle between.
- It starts in the pad and may pass a via of its net that the pad lies on.
- It's as wide as the area's own spokes, or else narrower in steps of 0.05 mm, down to the least width of the area and of its tracks.
- It keeps every rule that a routed track keeps.

A pad gets all the spokes it lacks or none. The areas are then filled again and the check has to agree.

Where tracks of other nets leave no room, they're moved. What is in the way is taken out up to the next branch or pad, and laid again round the new spokes. That only counts if the pad has its spokes, no other pad lost one, nothing more is open, and no neck is too long for its heat. Locked tracks, pairs and arcs stay. **Move tracks to make room** in the popover, or `move_tracks`, switches it off.

A pad that still lacks spokes is named.

What it doesn't do, and why:

- **Turning the spokes of a pad** changes the part, and KiCad's check then finds that it differs from its library.
- **A solid join of a small part or a pad with a hole** draws the heat away in soldering. It stays the designer's choice, in the settings of the pad.

| Boards | Starved pads before | After, by KiCad's check | Anything else worse |
|---|---|---|---|
| Six demo and test boards of KiCad, tracks as they came | 48 | 2 | No |
| Three boards laid out by the assistant, as they came | 5 | 0 | No |
| Ten boards by the assistant and three demos of KiCad, routed anew | 34 | 9 by routing alone, 1 with the command | No |

The third row was measured before tracks were moved to make room. There, connections, vias and the routed tracks are the same as without it. The spokes add 0 to 6.4 mm of track. `cargo test --release -p ecad-actions --test spokes_kicad -- --ignored` repeats the first row.

## Smoothing tracks

**Smooth tracks** in the Route menu and in the right-click menu of tracks lays tracks anew as a designer would: the selected ones, the selected net, or the whole board with nothing selected. `smooth_tracks` is the same for the assistant. It works on tracks that were routed, drawn by hand or drawn by the assistant. The engine is `crates/route/src/smoothing`.

- Needless corners and small jogs go, and right angles become 45 degrees.
- The cut of a corner is 3.5 widths of the track long where there is room. That is the middle one of 31 boards that people laid out.
- Tracks leave long pads along them. A run beside the middle of a pad moves sideways onto it, where there's room.
- Tracks go further from their neighbours where there's room to spare. Other runs that move stay on the 0.05 mm grid.
- A branch slides along a straight trunk if that makes it shorter.

It works on stretches between pads, vias and branches, so with one track selected the whole stretch changes. A new way counts only if it keeps every rule, is no longer (0.05 mm at most, for a run that goes onto a pad's middle), has no more right angles, runs over no more gaps in the areas beside it and crosses no more of a smaller area of another net. Then the areas are filled and the design rule check runs. Tracks near anything that got worse, such as a pad with a spoke less, stay as they were. It repeats until it finds nothing more, so a second run changes nothing.

Locked tracks, arcs, pairs, guard tracks, bends made for length and nets with a length rule stay. So does everything at net ties.

| Board | Corners outside pads | Right angles outside pads | Length saved | Time |
|---|---|---|---|---|
| Four layouts of one motor board, by the router and by the assistant | 235 → 188 | 15 → 2 | 20.3 mm of 1,574 mm | 1 s each |
| pic_programmer | 240 → 148 | 2 → 1 | 87.0 mm | 1 s |
| kit-dev-coldfire | 2,042 → 1,699 | 42 → 11 | 65.8 mm | 2 s |
| video | 5,392 → 3,959 | 209 → 27 | 353.3 mm | 4 s |
| jetson-agx-thor-baseboard, 22,000 tracks | 11,772 → 10,006 | 162 → 153 | 342.2 mm | 17 s |
| vme-wren, 27,000 tracks | 13,354 → 11,598 | 41 → 27 | 388.1 mm | 97 s |

The motor boards had 263 tracks under 0.3 mm, now 157. Routed anew, `route_nets` lays 557 tracks on them with smoothing and 752 without, with the same vias, connections and violations.

`cargo test --release -p ecad-actions --test smooth_kicad -- --ignored` smooths 25 boards by people and checks that KiCad's design rule check finds nothing new and that a second run changes nothing.

## What it doesn't do yet

- Keep off drawings on the solder mask. A track or a via beneath a logo that's left free of mask is bare.
- Differential pairs on inner layers.
- Blind, buried and microvias. Only vias through the whole board.
- The order that a net's own setting asks for (daisy chain, star).
- Copper that joins two nets on purpose (net ties).
- Lengths, return paths and voltage loss. **Match lengths** in the Route menu evens out lengths afterwards, and the checks and simulations find the rest.
- Moving tracks that were there before it started. **Smooth tracks** does that when you ask for it.
- Areas for supplies by solved voltage: the width goes by a formula. A net gets one area, and what lies further off is joined by tracks.
- Spokes for a large current. A pad with a hole keeps the spokes of its area, also at a supply connector, where they can carry over 40 A/mm². The current simulation shows them as "Narrow copper area", and nothing widens them.
- Vias closer than the grid. **Stitch** leaves out a place that has no room and looks for no other near it, so at a pitch of 3 mm a free place can still be 7 mm from the next ground hole.

## How it's measured

`cargo run --release -p ecad-route --example route_nets -- <folder> <board>...` routes whole boards and saves them. KiCad's own check then has to find no error and no open connection.

The boards are those of [PCBWorld](https://github.com/LGAI-Research/PCBWorld) (BSD-3-Clause), taken from the open-source boards of PCBench, and 37 four-layer boards of the same collection. Tracks are stripped, and each net keeps the width its designer gave it. Compared are boards without a fault, vias, length, time, and how many places were looked at.

## Steps

| Step | State |
|---|---|
| 1. Grid, walls, bargaining, exact check | Built |
| 2. Areas and planes | Built |
| 3. In the window: chosen nets or all, with progress, Stop and one undo step | Built |
| 4. Pairs, exits from under a BGA, length | Pairs on the outer layers and matching lengths are built |
| 5. Blind and buried vias, return paths, loss | |
