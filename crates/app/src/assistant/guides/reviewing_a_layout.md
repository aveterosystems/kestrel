# Reviewing a finished layout

For a board that is placed and routed, before anyone else sees it. Take it as a colleague's, which you have to sign. That the checks pass says nothing about how it looks or how well it works.

**Look**

1. look_at the whole board with its parts only. Then the copper, one layer at a time. Then each circuit near enough to see every pad.
2. Write down at least ten things that a strict senior engineer would circle, each with its place, the worst first. Don't explain any away. Go through these:
   - **At a glance.** Can you name each circuit from its outline? Is there a lane round it? Is one corner crowded while another is empty?
   - **The main current.** Does it go from its connector through fuse and protection to the converter and the loads in one direction, in one broad area on the outer layer? Every change of layer on that way costs a row of vias, heat and a hole in the ground.
   - **Places.** Does each part stand with the chip it serves, also buttons, straps, test points and LEDs? A track across the whole board usually means that a part stands on the wrong side of it.
   - **Rows.** One line, one step, one angle. Is a part alone beside a row that it could join? Does a part face away from what it connects to?
   - **Tracks.** Does one go away from where it is going, turn back in a hairpin, go round a part, or leave its neighbours? Does a pair go through its protector in one straight line, and do both halves do the same?
   - **Copper.** A flap that leads nowhere, a stub or a via that does nothing, a neck, a step or a notch in an edge, a corner unlike the others. Copper for cooling is broad and joins the pad over its whole side.

**Mend**

1. Start with the parts, as half of all ugly tracks come from where a part stands. Move it, take out the tracks that led there, and draw them again.
2. Draw again whole, rather than adding a piece. A mend that can be seen is no mend.
3. Mend all that you wrote down, or say why it has to stay.
4. Then hold run_checks and simulate against what they said before. Once before and once at the end is enough. Nothing may have got worse: the loop of a converter, the return paths, drop and heat.
5. Look once more at what you changed, and at the whole board.

The list is our own, from what strict readers found on boards that had passed every check.
