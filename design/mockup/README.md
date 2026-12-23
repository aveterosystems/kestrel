# Via interface mockup

Open `index.html` in a browser. It needs a connection for three.js and the font. Click **?** in the top right for things to try.

This is a design to react to, not the application. Nothing is saved.

## Where the data comes from

- `data.js`: board, schematic and rule-check results extracted from RoyalBlue54L Feather by Lord's Boards, licensed CERN-OHL-P v2, from the KiCad 10 demo projects.
- `parts3d.js`: the same board's part models, exported with KiCad. The models come from KiCad's 3D library, licensed CC-BY-SA 4.0 with an exception for use in designs.
- Power and heat views run a small real solver in `sim.js`. Their loads and power figures are examples, not project data.
