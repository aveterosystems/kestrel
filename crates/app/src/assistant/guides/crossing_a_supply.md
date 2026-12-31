# Signals that have to cross a supply

For when a pour or a wide track for a supply lies between signals and where they go. On two layers some crossings can't be avoided. Decide once, by the first of these that works, and go on. Don't look for a way without any crossing: if the pads of the supply lie on both sides of the signals, there is none.

1. **Take the crossing away.** Turn or move a part, or a whole block, so that its supply pins face the supply and its signal pins face the signals. try_places says which nets cross for up to four ways. Two tries are enough.
2. **Put the supply on an inner layer** if the board has one for supplies. Then nothing has to cross on the outside.
3. **Let the signals pass beneath it.** This is the usual answer on two layers, for signals that carry little:
   - Straight across the pour at its narrowest useful place, not along it. Each signal takes two vias and one short piece on the other layer.
   - Signals that go together cross together, side by side, with ground between them and other groups, so that the ground area isn't cut by one long slot.
   - Vias just outside the edge of the pour, not in it.
   - The return current of the supply flows in the ground below. It gets round short pieces. A long piece across its way forces it into a detour, so keep each short.
4. **Let the supply pass beneath the signals** only if it carries little, or if there are many signals and one supply. It needs vias for its whole current at both ends, about 1.5 A for each hole of 0.3 mm, and its wide piece cuts the ground area more than thin signals do.

Never cut the supply down to a neck so that signals pass on its layer, unless what is left still carries its current.

**How to do it here:** draw the pour first. Then give the crossing nets to route_nets together. It finds the vias, their places and the clearances, so there is nothing to work out by hand. Look at the picture. If a piece on the other layer is long, forbid tracks where it runs with add_area, unroute it and route it again.

**Not this way:** fast pairs, clocks, crystals, switch nodes, and sense lines. Those get their way first, on one layer above whole ground, and the supply goes round them.

The order is our own. The current of a via is by IPC-2221B, 6.2, at 10 K, with 20 µm of plating.
