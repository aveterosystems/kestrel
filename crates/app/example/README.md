# The example project

What the opening screen offers to someone who hasn't opened a project yet.

| File | What it is |
|---|---|
| `royalblue54l-feather.zip` | RoyalBlue54L Feather by [Lord's Boards](https://www.crowdsupply.com/lords-boards/royalblue54l-feather), as it is among KiCad's demo projects, without its pictures and NFC antenna. Its 183 vias were saved there as blind, with holes of 0.00001 mm. Here they are through vias with holes of 0.25 and 0.3 mm, as in [its maker's own files](https://github.com/LordsBoards/RoyalBlue54L-Feather-Hardware). Its simulation setup is ours, and the 0.5 W it gives U1 is made up. |
| `LICENSE` | The licence of that project, CERN-OHL-P v2, which is in the zip as well |
| `plain.png`, `heat.png` | Its board as the opening screen draws it, without and with the heat of that setup |

To take the pictures again, unpack the zip and give its project to the unseen runner (`crates/app/src/by_hand.rs`) with these steps:

```
wait 2000
key 3
wait 4000
portrait plain.png
key cmd-k
text heat
key enter
wait 25000
key 3
wait 3000
portrait heat.png
```
