# Kestrel interface mockup

Open `index.html` in a browser. It needs a connection for three.js and the font. **Help, About this mockup** lists things to try.

This is a design to react to, not the application. Your layouts, colours and shortcuts are kept in the browser. Changes to the board are not.

## Where the data comes from

- `data.js`: board, schematic and rule-check results extracted from RoyalBlue54L Feather by Lord's Boards, licensed CERN-OHL-P v2, from the KiCad 10 demo projects.
- `parts3d.js`: the same board's part models, exported with KiCad. The models come from KiCad's 3D library, licensed CC-BY-SA 4.0 with an exception for use in designs.
- `libdata.js`, `libmodels.js`: 81 parts of KiCad's own symbol, footprint and 3D libraries for the part browser, licensed CC-BY-SA 4.0 with an exception for use in designs. The check that a model's legs meet the pads runs on these models.
- Power and heat views run a small real solver in `sim.js`. Their loads and power figures are examples, not project data.
