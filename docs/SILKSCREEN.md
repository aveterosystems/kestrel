# The silkscreen

What Kestrel writes on a board so that somebody can wire it, use it and service it without the schematic. **Mark up silkscreen** in the Place menu does it, and so does the assistant's `place_names`. Both take the same options.

## What it writes

| Text | Where the words come from | Why |
|---|---|---|
| What a connector is for | Its value, if that says so (`7-12V IN`, not `S2B-PH-SM4-TB`). Else the plug or the bus on its nets, such as USB-C, SWD, I2C, CAN or UART. Else the one supply it has, with IN or OUT | [SparkFun](#sources): label any connector |
| Volts and amps at a connector | The loads that the user or a document gave. An assumed figure isn't printed, as nobody could tell it from a rating | |
| What is on each pin | The net, without the word that all of them begin with: COM, NO and NC for `K1_COM`, `K1_NO` and `K1_NC`. Two pins of a supply without a known voltage get + and −. Plugs with a standard of their own, such as USB or a debugging plug with more than 6 pins, get none. Neither does a connector where only the supplies would be named. A net behind one series resistor has the name of the signal | [SparkFun](#sources): label pins where applicable |
| What a button, LED or jumper is for | Its value, else its signal. An LED takes the signal behind its resistor, the relay whose coil it's on, or POWER | [SparkFun](#sources): label any LED with its purpose, and switches with their states |
| Test points, connectors with one pin | The net | |
| Polarity and pin 1 | K at an LED or diode, + at a polarised capacitor, 1 at a part that fits two ways round. Only where the footprint looks the same upside down | [KLC F5.1](#sources) |
| DANGER with the voltage | A connector above 60 V DC or 30 V AC, by its loads or the name of its net | ES1 of IEC 62368-1, by [UL](#sources) |
| Name, revision and date of the board | The title block of the board, else of the first sheet, else the name of the project | |

What nothing in the design explains is named in the answer and has an empty box in the window. It's never guessed. The same goes for LEDs or buttons that would all get the same words. A text can have up to 80 letters.

What somebody already wrote within 5 mm of the pads of a part names it, and isn't written a second time. A board with a text that begins like its title gets no title.

A hot part isn't marked by itself, as that needs a simulation. The assistant writes HOT where one gives a surface that people touch more than 60 °C, the limit for metal touched for up to ten seconds (TS1 of IEC 62368-1).

## Where it goes

1. **Never** on a pad, a mask opening or a hole, over other silkscreen, under a part, or closer than 0.25 mm to the edge. 0.45 mm is kept where possible, for boards that are scored. A text that can't keep that is left out and named.
2. **Next to what it names**, and closer to that than to any other part with a text. A title or a list with the name of its part can go anywhere.
3. **Readable from two directions**, from the bottom or the right of the board.
4. **The texts of a connector stand in one line**, each at its pin. Where they are wider than the pins are apart, they are turned or take turns in two rows. Two texts one after the other are 0.4 mm apart or more, so that they don't read as one word, and a row that breaks this is placed again. Where nothing of that fits, they become a list with the numbers of the pins if the connector has no name, and are left out if it has. [Placing parts](PLACEMENT.md#the-room-between-parts) keeps room for the row.
5. **On the side of the part.** For parts whose pins go through the board the other side is used when there is no room, or both sides if asked for.
6. **Off vias** where there's a choice.

## References

References are hidden, as R12 tells nobody who uses the board anything, and dozens of them hide what does. The assembly drawing still has them all. P. Salmony's boards do the same: 84 of 88 are hidden on one, and 89 of 96 on another.

**References** in the window, and `references` for the assistant, says what becomes of them:

- **Hidden**, unless you choose otherwise.
- **Shown**, for a board that's soldered or repaired by hand. They are placed with everything else.
- **As they are**, which leaves each as you set it.

Texts about use come before references that are shown. When there's no room for both:

- A reference moves first, then gets smaller, down to the least height in the board's rules or 0.8 mm.
- Then it's hidden, but only for resistors, capacitors, inductors and ferrite beads on two pads up to 3.6 mm long, an 0805 with pads for soldering by hand. The assembly drawing still has them.
- Mounting holes and fiducials need none, so theirs are hidden.

## Sizes

| Text | Height | Line |
|---|---|---|
| Pins, polarity | 1.0 mm | 0.15 mm |
| Functions, warnings | 1.2 mm | 0.18 mm |
| Name of the board | 1.5 mm | 0.225 mm |

1.0 mm with a line of 0.15 mm is what KLC F5.1 asks for, and the least that JLCPCB prints in its standard process. Eurocircuits prints lines from 0.10 mm. The height can be set from 0.5 to 5 mm, and the others go by it. Texts without room get smaller, down to the same least height as references.

## Changing it

- **They are plain texts**, also for KiCad. Move, change or delete them like any other.
- **Running it again** replaces its own texts and leaves yours. Words you corrected stay corrected, and a locked text stays where it is.
- **One step** undoes all of it.

Limits:

- A text that you delete comes back with the next run of its kind, unless its box is empty again.
- The texts don't move with their part. Run it again after moving parts.
- Connectors at other angles than right angles get a list, not a row.

## Sources

Read on 2026-12-27.

- **SparkFun**: [Eagle guidelines](https://cdn.sparkfun.com/images/tutorials/BeginningEmbedded/9-EaglePCBs/Eagle%20Guidelines.doc). What to label, labels in a straight line, off vias, pads and bare metal.
- **KLC F5.1**: [KiCad's library convention](https://klc.kicad.org/footprint/f5/f5.1.html). Height, line, 0.2 mm to bare copper, pin 1 and polarity.
- **Eurocircuits**: [legend print](https://www.eurocircuits.com/pcb-design-guidelines-legend-print/). 0.25 mm to a milled edge and 0.45 mm to a scored one, 0.1 mm to bare copper and holes.
- **JLCPCB**: [characters](https://jlcpcb.com/blog/character-design-specifications). Height from 1.0 mm, line from 0.15 mm, about 1 to 6.
- **UL on IEC 62368-1**: [voltages](https://japan.ul.com/wp-content/uploads/sites/27/2014/06/1_techbrief_ESvsSELV.pdf), [touch temperatures](https://japan.ul.com/wp-content/uploads/sites/27/2014/06/1_techbrief_touchtemp.pdf).

IPC-2221 and IPC-A-610 have rules for markings too. They're sold, and we haven't read them, so nothing here is taken from them. What has no source above is our own judgement: the order of the rules, the 60 °C for HOT, and which references may go.
