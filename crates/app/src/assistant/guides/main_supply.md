# The run of the main supply

For before route_nets, on a board where one supply goes to three circuits or more. Where it runs decides how the whole board looks, and how much room the signals have. route_nets lays it the shortest way, which is often through the middle. You see where it should go: draw that, and the rest follows it.

**What to aim for**

1. One broad spine with short branches, like a tree with a clear trunk. One sees at once where it starts, at the output of the regulator, and where it goes.
2. The spine goes where nothing else wants to: along the board edge, or in the lane between two circuits. Not through a circuit, under a chip, a crystal or an antenna, or from part to part in small steps.
3. Long straight stretches and few 45° turns. Parts in a row are fed from one straight run past them.
4. Each circuit has a branch of its own, which ends at its capacitors. The chip is fed from there.
5. Signals still get past. Between the pins of a chip and its connector no supply runs across.
6. A longer run is fine if it is calmer. At 1 mm wide, 100 mm of it in 35 µm copper is about 50 mΩ: hold that against the current.

**Which layer:** with whole ground inside, the back. On two layers a long run on the back cuts the ground, so it stays on the front, beside the parts, or becomes an area there. With a power layer it needs no run at all.

**How to do it here**

1. Look at the board as a picture of its copper, and at the outline: corners may be cut in, and holes stand in the way.
2. draw_tracks, all runs in one go. The first starts at the output capacitor of the regulator, with a place just outside its pad, the other layer, then the places of the way. Those after it start at a place on the first. Width 1 mm for the spine, 0.5 to 0.6 mm for branches that carry little.
3. Look at the picture. Is it calm? Draw anew what isn't, twice at most.
4. route_nets for everything. It joins each pad to the run by the shortest way, pours small areas at the chips, and lays the signals round it.
5. Where the run leaves the regulator it needs vias for its whole current, about 1.5 A for each hole of 0.3 mm, and two at least.

If draw_tracks says a run is too close to something, move the run, not the rule.

What to aim for is taken from boards by P. Salmony (Phil's Lab). The current of a via is by IPC-2221B, 6.2, at 10 K, with 20 µm of plating.
