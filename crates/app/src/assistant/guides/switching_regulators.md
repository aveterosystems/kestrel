# Step-down switching regulators

What matters most, in this order. The datasheet of the part goes first where it says otherwise.

1. **The input loop.** The input current is switched on and off within nanoseconds, so the way VIN pin, input capacitor, ground pin has to be the shortest on the board. Put the small ceramic (100 nF, or the smallest there is) right at the VIN and ground pins, on the same side, with no via between them [TI1, TI2, ADI, JLC]. The larger input ceramic comes next to it. A bulk electrolytic may be farther off.
2. **The coil at the switch pin.** Join the two with a short, wide bar. This copper radiates: no larger than the pads and the current need, no pour for cooling, no via, no test point [TI1, JLC]. The bootstrap capacitor sits right at its two pins.
3. **The output capacitors behind the coil,** so that the current goes coil, capacitors, load. Their ground pads lie toward the ground pin of the chip.
4. **The feedback divider at the feedback pin,** not at the output [TI1, TI2, JLC]. Its long track is the one from the output, taken behind the output capacitors. It keeps away from the switch copper and the coil. Its lower resistor goes to quiet ground, not into the input loop.
5. **Ground.** A whole ground area on the layer below, not cut under the chip, its input loop or the coil [TI1, JLC]. Ground on the side of the parts joins the ground pads of the input capacitor and the chip directly. Vias to the layer below stand beside those pads, outside the loop.
6. **Heat.** It leaves through the ground pad or the VIN copper: an array of vias under the pad where there is one, and otherwise many beside the ground pin [TI1].
7. **The exits.** Input and output each leave the block as one wide pour. Tracks of other nets go round the coil, not under it [JLC].

**Arrangement that works:** input at one side, output at the other. In a line: input capacitors, chip, coil, output capacitors. If the VIN and switch pins lie on the same side, turn the chip so that its VIN and ground pins face the input capacitor, and let the coil come second. Of the two ways round the chip take the one that brings the output capacitors to the side of the feedback pin: otherwise the feedback track goes round the whole converter.

**Mistakes to look for:** an input capacitor more than 2 or 3 mm from its pins; one whose ground reaches the chip only through a via; output capacitors beyond another circuit; a switch net drawn as a long track or with vias; feedback taken at the coil in place of the capacitors.

**Before you go on:** look_at the block alone. Can you draw the input loop with your finger without leaving the top layer? measure gives the distances.

Sources: [TI1] TI, LM70840-Q1 datasheet, 8.4.1. [TI2] TI, TPSM365R3 datasheet, 8.4.1. [ADI] F. Dostal, The Golden Rule of Board Layout for Switch-Mode Power Supplies, Analog Devices. [JLC] JLCPCB, Buck Converter PCB. The distances under mistakes and the arrangement are ours.
