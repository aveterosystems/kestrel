# Placing and drawing a board yourself

For every board. You know what a good layout looks like, so work the places out from the sizes and give them, one circuit at a time. place_parts and route_nets are for what is left, and never move what you have placed.

**Before the first part**

1. read_parts of all parts of the circuit, in one call: the place and size of every pad, the net of each, and how far each part reaches. Work from these figures and never from memory of a package.
2. A pad at (x, y) from the middle of its part stands at (x·cos a + y·sin a, y·cos a − x·sin a) once the part is turned by a. y goes down, and a is anticlockwise. At 90° that is (y, −x), at 180° (−x, −y), at 270° (−y, x).
3. Settle the flow of the whole board in a line or two: where the supply comes in, which way each signal goes, which circuit stands where. Neighbours in the circuit are neighbours on the board. Leave a lane of 2 mm or more between circuits. What carries the main current stands in one line from its connector to the loads, so that one broad area on the outer layer joins it all. A button, a strap, a pull-up or an LED stands by the pin it serves, and the supply passes outside of them: one that runs between a chip and its own small parts makes each of their signals cross it. A chip that talks to the processor stands right beside those pins of it, a lane away.
4. Before you settle the angle of a chip between a processor and connectors, write down which of its sides faces which, and follow each bundle and each output in your head. Outputs that leave in the wrong order have to go round a connector or through the ground later, and no routing mends that. Keep small parts and regulators off the ways of the bundles.
5. With two layers the back is the ground plane. Plan the front so that bundles run there all the way, and go down only to cross one thing, for 2 to 3 mm. What crosses the same thing crosses together, side by side.

**Each circuit**

1. The chip first. Choose its angle by its pins: those with the most current face the parts and the connector they feed, inputs face where the signals come from. Try all four in your head by which net leaves at which side.
2. Then what serves a pin, in the order of how much it matters: the smallest capacitor of a supply pin, the bootstrap capacitor, crystal, feedback divider, the coil and the filter behind it. Each stands right at its pin, not somewhere near the chip.
3. Turn every small part so that the pad of the shared net faces the pin or the part it goes to, and its other pad faces where that net goes on. Two parts on one net have those pads side by side. A part whose pads are the wrong way round is a mistake, also if it can be routed. move_parts names those it finds, and parts that just miss a line.
4. Parts of one kind stand in a row or column: the same angle, one line through their middles, the same step. Outlines may almost touch, where no track or via has to pass. What belongs to one output stands behind that output, and not at the connector.
5. Channels that are alike get the same places, moved or mirrored. If a chip has its channels on both sides of an axis, so have their parts.
6. Give all parts of the circuit in one call of move_parts. Then look_at it, near enough to read the pads. Mend what is wrong in one more call. Twice is usually enough.

On a board of more than some 60 parts do one circuit after the other, the largest chip first, and look at the whole board after every few.

**Copper**

1. Ground first: a whole area on its layer. Look at the clearance of every ground area, also of the planes inside that came with the board: 0.2 to 0.25 mm lets the ground flow between pads and vias. At 0.5 mm the rings round neighbouring vias join to slots, and return currents go round them. set_area changes an area that is there.
2. Then each net with current as one area of a simple shape: straight edges, 45° corners, as wide as the neighbours leave, over whole pads. With spokes false it joins them solidly, which is best for the current and the heat. Holes that are soldered by hand want spokes.
3. An area that misses a pad or gets narrow is drawn again with better corners. Never lay a fat track over an area to mend it.
4. The way out and the way back of a current lie side by side. If the supply has to reach two sides of a chip, take it round as a broad area, not under the chip as a thin track. What a relay or a connector carries at another voltage than the logic has its own side on every layer: no coil, signal or supply track passes over or under it.
5. Then the signals. A few you draw yourself with draw_tracks: straight out of the pad, one 45° turn, straight in, parallel to their neighbours at an even distance. A pair goes through its protector in one straight line, without turning back. Many, or those of a chip with fine pitch, go to route_nets, once your areas and the tracks that matter are there.
6. Vias inside an area go there with stitch and at_mm, in a straight row or an even array. A track from the pad to such a via does nothing and looks unfinished. Each ground pad of a small part gets a via beside it, or lies in ground copper that has one near. Under the pad of a hot chip an even array. Elsewhere vias follow the edges of areas and the ways of the current. A plain grid over the whole board adds holes and nothing else.

**Then look, near enough to see each pad:** stubs, slivers, tracks that leave a pad at an angle, a neck in an area, a part that breaks its row, ground that is cut. Mend it now.

**Fresh eyes.** You are blind to what you drew yourself. Call ask_reviewer twice and no more: as soon as all parts are placed, before you work out a single corner of copper, and when the board is done. Go through its whole list, the first items first, also where that means turning a chip or a relay and placing its parts anew. An item that you would rather leave, as it looks tight or your way seems as good, you try first: move the parts, look, and then choose. Keep time for the second list: mending it is worth more than all else at the end. What you drew anew may have made room, so add_pad_vias once more. Then run_checks and simulate once more against what they said before.

The steps are our own, from boards drawn with these tools and from boards by P. Salmony (Phil's Lab).
