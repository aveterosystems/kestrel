Checked 2026-12-23 against the Altium Designer documentation (26.12.2) and the KiCad 10 manuals (10.0.8), with KiCad 11 RC1 features marked "v11". "Unconfirmed" means no source was found, not that the feature is missing.
Phases come from [PLAN.md](PLAN.md). "Stated" means the plan promises it without giving a phase; "0 (mockup)" means the mockup shows it and phase 0 rebuilds it; "6 to decide" means no earlier phase needs it, so phase 6 builds it or drops it with a reason. The mockup is as of 2026-12-23, and "menu item only" or "listed" means it is shown but not built.

## 1. Workspace

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Dock panels on any side | Left, right, top, bottom; allowed sides set per panel | Panels dock; user steps unconfirmed | Left, right and bottom; drag or menu | 0 (mockup) |
| Float panels | Anywhere, also outside the main window | Settings store floating sizes; user steps unconfirmed | No, docked only | 1 |
| Pin or auto-hide | Pin icon; slides out from an edge button | Unconfirmed | Fold to a header, or hide a side; no slide-out | 1 |
| Group panels | As tabs, or tiled inside each other | Unconfirmed | Drop on another header to make tabs | 0 (mockup) |
| Resize panels | Yes, sizes saved in the layout | Yes, sizes saved | Drag any gap, sizes kept | 0 (mockup) |
| Collapse or hide panels | F4 hides floating panels | Toggled from View, Panels | Fold, hide, hide a side, F4 hides both | 0 (mockup) |
| See-through floating panels | While editing, or as the cursor nears | Unconfirmed | No | 6 to decide |
| Saved layouts | Save, load, reset; stored as a file | Unconfirmed | Four built in, plus your own | 0 (mockup) |
| Edit toolbars | Add, remove, copy, create, restore | Edited in Preferences (v10) | Choose tools, show names | 1 |
| Edit menus | Yes, with custom commands | Unconfirmed | No | 6 to decide |
| Remap shortcuts | Primary and alternative key per command | Hotkey editor, import from file | Any command, over three key sets | 1 |
| Command search | Unconfirmed | Unconfirmed | Yes | 1 |
| Second monitor | Panels and documents; remembers window by type | Separate editors; layout memory unconfirmed | Menu item only | 1 |
| Split view | Vertical or horizontal, any two documents | Unconfirmed | Schematic and board, or 2D and 3D; resize, stack | 0 (mockup) |
| Two views of one board | Unconfirmed | Unconfirmed | 2D beside 3D | 1 |
| Dark and light themes | Unconfirmed | Follows Windows setting (v10) | Yes, with schemes and your own colours | 0 (mockup) |
| Mouse, trackpad, 3D mouse settings | 3D mouse; touch controls | Mouse, trackpad and SpaceMouse pages | No settings | 6 to decide |

## 2. Layers and object display

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Layer list with eye and colour | All layer types, grouped, eye per group | All layers in one list | Copper, silk, courtyards, outlines, mask, paste | 1 |
| Mask, paste, outline and user layers | Yes | Yes | Yes, no user layers | 1 |
| Change layer colour | Click swatch; colour profiles | Double-click swatch; needs custom theme | Yes, all copper layers | 1 |
| Single layer mode | Shift+S cycles enabled modes | Ctrl+H cycles normal, dim, hide | All, Dim, Only; hold a layer to see it alone | 0 (mockup) |
| Grey and one-grey (monochrome) modes | Both | Unconfirmed; dim only | No | 6 to decide |
| Keep a chosen layer shown in single mode | Yes, visibility set to permanent | Unconfirmed | No | 1 |
| Adjust dim strength | Sliders for dimmed, masked, highlighted; [ and ] keys | v11 slider for outside a group; general setting unconfirmed | Slider | 1 |
| Single layer in 3D | Yes | Layers can be hidden one by one | Yes, follows the layer mode | 1 |
| Built-in layer presets | All, Signal, Plane, NonSignal, Mechanical | Several | All, Signals, Ground, Outer | 1 |
| User layer presets | Save, rename, delete, import, export | Save and delete, kept in the project | Save, use, delete | 1 |
| What a preset stores | Layers, active layer, flipped side | Layers and object types | Layers, mode, side, strengths, 3D settings | 1 |
| Quick preset switch | Button by the layer tabs | Hold Ctrl, press Tab | Pop-up list | 1 |
| Whole-view settings | Stores visibility, transparency and 3D settings | 3D viewer presets | Saved with the view | 1 |
| Saved viewports | Location markers saved with the board | Named viewports, Shift+Tab | No | 1 |
| Show or hide by object type | Eye for each type | Objects tab | Eight kinds | 1 |
| Hide tracks, vias, pads or areas | Yes | Yes | Strength sliders down to 0% | 1 |
| Transparency by object type | Slider per type, 0 to 100% | Sliders for tracks, vias, pads, zones | Tracks, pads, vias, areas | 1 |
| Transparency by object and layer | Grid of types against layers | Object opacity times layer opacity | No | 6 to decide |
| Outline (draft) drawing | Per object type | Pads, vias, tracks | No | 6 to decide |
| Net colours | Per net, on tracks too; F5 toggles | Per net and class; all copper, ratsnest or none | Per net, on the schematic and the board; F5 toggles | 1 |
| Net highlight | Live on hover, or Ctrl+click | Backtick key, or from a net list | Yes, on click | 1 |
| Ratsnest | Colour can show start and end layers | Hide per net; visible layers only | Shown, no controls | 1 |
| Flip board | Ctrl+F, also swaps drawing order | Menu or panel; layer order unchanged | Yes, 2D and 3D | 0 (mockup) |
| Layer tabs along the canvas | Yes, coloured | Unconfirmed | No | 6 to decide |
| Pick from stacked objects | Pick list pop-up | Long click shows a menu | No | 6 to decide |
| Selection filter | Yes | Yes, with locked items | Yes, no locked option | 1 |
| Lasso select | Unconfirmed | Yes (v10) | No | 1 |
| Select by query or matching properties | Queries, Find Similar | v11 Find by Properties | Select similar, fixed criteria | 6 to decide |
| Cross-select schematic, board, 3D | Schematic and board | All three | All three | 1 |

## 3. 3D

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| 3D view with selection | In the same editor, keys 1, 2, 3 | Separate viewer | Yes, tilts from 2D | 1 |
| View presets | 0, 8, 9 and number pad: six sides, isometric | Six-sided navigator widget | Six sides on a cube | 1 |
| Orthographic or perspective | Both | Both | Both | 1 |
| Turn about a chosen point | At the cursor, hold Shift | Space sets it | No | 6 to decide |
| Show or hide parts | Shift+Z | By type: SMD, through-hole, not placed | All parts, Shift+Z. Parts that are not placed are left out, or see-through | 1 |
| Show or hide mask, silk, copper, board body | Transparency slider per layer | Eye per item | Yes | 1 |
| Layer transparency | Slider per layer | Set with the layer colour | No | 6 to decide |
| Part transparency | Per part | Slider on each footprint model | No | 6 to decide |
| Stretch board thickness | 1 to 100 times | Unconfirmed | Pulls layers apart | 0 (mockup) |
| Realistic or layer colours | Both | Realistic, CAD, solid; board editor copper colours | Realistic with mask colours; layer colours when apart | 1 |
| Saved 3D views | In view configurations | Presets and viewports | Settings, not the camera | 1 |
| Cross-section | One to three draggable planes; advanced option | Unconfirmed | One plane, across or along | 1 |
| Measure in 3D | Between parts or faces | Unconfirmed | No | 2 |
| 3D clearance check | Live, as a rule, with vertical gap | Unconfirmed; courtyard check is 2D | No | 6 to decide |
| Import an enclosure | STEP, Parasolid, SolidWorks | As a footprint model; dedicated import unconfirmed | Menu item only | STEP import 5; enclosure 6 to decide |
| Edit parts in 3D | Yes | Unconfirmed; viewer only | No | 6 to decide |
| Simple bodies for parts with no model | Extruded, cylinder, sphere | Extruded bodies (v11) | No | 6 to decide |
| Image export | Chosen resolution, clipboard | Chosen size, clipboard | PNG at screen size | 5 |
| Ray tracing | Unconfirmed | Yes, also from the command line | No | 5 |
| 3D PDF | Yes | Yes (v10) | No | 6 |
| 3D video | Key-frame editor | Unconfirmed | No | 6 to decide |
| STEP export | Yes, also Parasolid | Yes, also GLB, STL, BREP and more | Listed, not built | 5 |
| Fold flex | Slider, bends in order | Unconfirmed | No | 7 |
| Live link to mechanical CAD | CoDesigner | Unconfirmed | No | 6 to decide |

## 4. Routing

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Interactive routing | Yes | Yes | Yes, with vias | 2 |
| Obstacle modes | Ignore, stop, walk around, push, hug and push | Highlight, walk around, shove | Walk around, mark; push listed, not built | 2 |
| Push and shove | Yes | Yes, vias too | Listed, not built | 3 |
| Show clearance while routing | Ctrl+W | Yes | Live number and warning | 2 |
| Corner styles, any angle | Five styles | 45 and 90, arcs; free angle in highlight mode | 45 only, can swap side | 2 |
| Route differential pairs | Yes | Yes; dragging whole pairs v11 | Yes, walks around, checks itself, shows impedance | 3 |
| Route several nets together | Interactive multi-routing | One after another; together unconfirmed | No | 6 to decide |
| Length tuning | Accordion, trombone, sawtooth | Single, pair, skew | Trombone waves on one track | 3 |
| Live length target | Gauge while tuning | Pop-up by the cursor | Yes, waves stop at the target | 3 |
| Delay (time) rules | Yes, with pin-package delay | Yes, tuning profiles (v10) | No | 3 |
| Signal paths through series parts | xSignals | Net groups for totals; more unconfirmed | No | 3 |
| Fanout | Automatic, by rule | Unconfirmed | No | 6 to decide |
| Finish or route selected | ActiveRoute | Finish track (F), finish selected | No | 2 and 3 |
| Full autorouter | Situs, or ActiveRoute for chosen nets | External, through DSN and SES | No | 3 |
| Tidy existing tracks | Gloss selected | Cleanup; optimise selected v11 | No | 2 and 3 |
| Follow an outline | Follow mode | Unconfirmed | No | 6 to decide |
| Neck down between pads | Automatic, in open beta | By custom rule; automatic unconfirmed | At pads, set per net; key 3 changes width | 6 to decide |
| Drag tracks | Yes, with the obstacle modes | Yes, with the router modes | Slides and stops at other copper; vias too | 3 |
| Drag parts with tracks attached | Yes, as a preference | Yes, highlight mode only | Yes | 3 |
| Via stitching and shielding | Both | v11, with exclusions; free vias before | No | 3 |
| Teardrops | Yes | Yes | No | 3 |
| Blind, buried, micro vias | Via types in the stackup | Yes, without a list of spans | Next-layer vias only | 2, built: spans in the stackup, kept to while routing and checked; back drilling 5 |
| Pin and gate swap | Yes, also pairs | Yes (v10) | No | 4 |

## 5. Placement and editing

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Move, rotate, lock | Yes | Yes | Yes | 2 |
| Flip a part to the other side | Yes | F | Yes | 2 |
| Align and space evenly | Yes | Yes | Yes | 2 |
| Push other parts away | Yes, also avoid mode | Unconfirmed | No | 6 to decide |
| Place from the schematic selection | Yes, by cross-select | Yes, pack and move | Shows selection only | 6 to decide |
| Arrange in an area or room | Yes | Pack and move; auto-place | No | 6 to decide |
| Arrays and paste array | Yes | Grid and circular | No | 2 |
| Grids and polar grids | Several, by area | Per object type; local grids v11 | One grid, fixed sizes | 6 to decide |
| Snap to objects, guides | Yes | Pads, tracks, shapes | Grid and pads, no setting | 2 |
| Edit many at once | Properties, list panel | Properties, bulk tools | Yes, width and layer | Stated |
| Groups | Unions | Yes | Menu item only | 2 |
| Board outline and cutouts | Board planning mode | Drawn on Edge Cuts | Shown, no tool | 2 |
| DXF import | Yes | Yes | No | 2 basics, 6 rest |
| Geometric constraints | Unconfirmed | v11 | No | 6 |
| Copy layout to repeated circuits | Rooms; also in flat designs | Repeat Layout | No | 3 |

## 6. Copper areas

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Draw and refill | Yes, automatic refill as an option | Yes, manual by default | Yes, refills after each change | 2 |
| Priority, thermals, hatch | Yes | Yes, zone manager | Spokes or solid, islands; newest area wins; no hatch | 2 |
| Switch an area off for now | Shelve | Unconfirmed | No | 6 to decide |
| Plane layers and splits | Yes | Unconfirmed; uses zones | No | 6 to decide |
| Keep-out areas | Yes, per object type | Rule areas | Areas with their own widths and clearance; no keep-out | 2 |

## 7. Rules, checks, stackup

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Net classes | Yes | Yes, several per net | Yes, several per net, added and edited in the app | 2 |
| Rules of a single net | Yes, by a rule that names it | By custom rule, typed as text | In the net's properties, for one net or many at once | 2 |
| Clearance table, class against class | Constraint Manager, spreadsheet style | Custom rules or form editor; table unconfirmed | Yes | 2 |
| Rules set from the schematic | Yes, shared with the board | Net classes and directives | No | 4 |
| Rules by query or expression | Yes | Yes | Name patterns when filling a class or group | 2 |
| Form-based rule editor | Yes | Yes (v10) | Tables for every rule type shown | 2 |
| Rules by area | Rooms | Rule areas | Yes | 2 |
| Live checks | Yes | On demand; router stops violations | Clearance, holes, rings, width, edge, length, courtyards | 2 |
| Full check and list | Yes | Yes | Live for those; the rest are stored KiCad results | 2 |
| Accept a violation | Waive | Exclude | Allow one or all alike, with a reason | 2 |
| Creepage | Yes | Yes, by custom rule | No | 5, built early |
| Return path check | Yes | Unconfirmed | No | 6 to decide |
| 3D part spacing rule | Yes | Unconfirmed | No | 6 to decide |
| Edit the stackup | Yes, materials library | Yes, in Board Setup | Thickness and material values | 2, built; layers come and go in pairs |
| Impedance to width and gap | Simbeor solver | Calculated in tuning profiles | Estimate, outer layers | 3, built early as a table for every layer |
| Back-drilling | Yes | Yes | No | 5, read and exported early |
| Rigid-flex stacks | Yes | Unconfirmed; even layer counts only | No | 7 |
| Test points | Assign, check, report | Test point pad property | No | 6 to decide |

## 8. Schematic, variants, libraries

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Wires, buses, labels, sheets | Yes | Yes | Wires, labels, power symbols; no buses or sheets | 4, built early |
| Move a wire's corner by its square | Yes, the wire's ends stay | Yes, the other end of each line stays | No | Built: the other ends stay, at any angle |
| Signal harnesses | Yes | Bus aliases and groups | No | 4 for buses, built early; harness 6 to decide |
| Electrical checks | Yes | Yes | Yes, stored results | 4 |
| Annotate parts | Schematic, board, positional | Yes, also by board position | New parts only | 4, built early; not by board position |
| Repeated channels | Yes, one sheet many times | Repeated sheets | Shown, no tool | 4 |
| Reuse blocks | Yes | Design blocks | No | 4 |
| Variants | Fit, value, alternate part | Fit, fields, footprint | No | 4 |
| Schematic to board changes | Change order, reviewed line by line | Update dialog with choices | List of changes to tick before anything happens | 2 |
| Board to schematic changes | Yes | Yes | No | 4 |
| Library search and place | Workspace and file libraries | Yes | Every library in one browser, as a window or a panel | 2 and 4; built |
| Look at a part before placing it | Symbol and models in the Components panel | Symbol and footprint in the symbol chooser | All three side by side, with pins lit in each, and checked against each other | 4; built |
| Import a part from a supplier's zip | Unconfirmed | Unconfirmed | Checked, turned if needed, then added to a library of the user's own | 4; built |
| Symbol and footprint editors | Yes | Yes | No | Footprint 2, symbol 4 |
| Database and web libraries | Database, Workspace | Database, HTTP | No | 5 |
| Supply, price, lifecycle | ActiveBOM | Unconfirmed | No | 7 |
| BOM | Many formats, templates | Fields table, CSV | Yes, CSV | 2, full in 4 |

## 9. Outputs and documents

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Gerber and drill | Yes, X2 | Yes, X2 | Listed, not built | 2 |
| Pick and place | Yes | Yes | Yes, CSV | 2 |
| IPC-2581 and ODB++ | Both | Both | Listed, not built | 5 |
| Saved output sets | Output jobs | Job sets | Ticks, not saved | 5 |
| Release with checks and versions | Yes | Job sets can run checks | Warning only | 7 |
| Fabrication and assembly drawings | Draftsman: linked views, tables, tolerances | Plots, dimensions, tables, drawing sheets | Listed as PDF, not built | PDF 4; linked drawings 6 to decide |
| Check the output files | CAM editor | Gerber viewer | No | 5 |
| Panelisation | Linked board arrays, V-groove, tabs | Unconfirmed | No | 5 |

## 10. Simulation, teamwork, automation

| Capability | Altium | KiCad | In the mockup | Planned phase |
|---|---|---|---|---|
| Circuit simulation | Yes | Yes, ngspice | No | 4 |
| Signal analysis | Reflections, crosstalk | Unconfirmed on the board | USB pair impedance | 3 and 5 |
| Voltage drop | Add-on by Keysight | Unconfirmed | Yes | 1 |
| Heat on the board | Unconfirmed | Unconfirmed | Yes | 1 |
| Git | Commit and update inside the app | Status; panel with common commands v11 | Yes, versions are commits; no push or pull | Commit built |
| Visual compare | Yes, schematic, board, BOM | v11 | No | 1 view, 6 merge |
| Local history | Project History (Workspace) | Yes, with restore | Yes, with restore, and the checks and voltage drop of each version | Built |
| Comments and tasks | Yes | Unconfirmed | No | 7 |
| Several people on one board | Compare and merge, live presence | Git merge v11 | No | Ruled out live; review 7 |
| Scripts and plugins | DelphiScript and more | Python plugins | No | 6 |
| Command line and headless use | Unconfirmed | Yes; API server v11 | No | CLI 0, API 6 |
| Import other tools | Many, KiCad included | Many, Altium included | No | 6 |
| Several boards, wire harnesses | Both | Unconfirmed | No | 7 |

## Sources

**Altium Designer**
- Workspace: [panels](https://www.altium.com/documentation/altium-designer/working-with-panels), [customisation](https://www.altium.com/documentation/altium-designer/configuration-customization), [system preferences](https://www.altium.com/documentation/altium-designer/preferences/system), [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors), [split view and cross-select](https://www.altium.com/documentation/altium-designer/sch-pcb/cross-probing-selecting), [navigation](https://www.altium.com/documentation/altium-designer/navigating-document)
- Display: [view of the PCB](https://www.altium.com/documentation/altium-designer/pcb/your-view-of-the-board), [Board Insight](https://www.altium.com/documentation/altium-designer/pcb/board-insight-system), [net colours](https://www.altium.com/documentation/altium-designer/sch-pcb/using-net-highlight-color), [selection](https://www.altium.com/documentation/altium-designer/design-object-selection), [find similar](https://www.altium.com/documentation/altium-designer/find-similar-objects-tools)
- 3D: [3D view](https://www.altium.com/documentation/altium-designer/pcb/3d-view), [3D bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies), [collision checks](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies/additional-tools), [measuring](https://www.altium.com/documentation/altium-designer/pcb/measuring-distances), [rigid-flex](https://www.altium.com/documentation/altium-designer/pcb/rigid-flex-design), [mechanical data](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export), [3D PDF](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/pdf3d-file), [3D video](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/3d-pcb-video)
- Routing: [interactive](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), [ActiveRoute](https://www.altium.com/documentation/altium-designer/pcb/routing/activeroute), [Situs](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter), [pairs](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/interactively-routing-differential-pairs), [length tuning](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/length-tuning), [xSignals](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/xsignals), [pin-package delay](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/xsignals/pin-package-delay), [stitching](https://www.altium.com/documentation/altium-designer/pcb/via-stitching-via-shielding), [teardrops](https://www.altium.com/documentation/altium-designer/pcb/removing-unused-pads-adding-teardrops), [via types](https://www.altium.com/documentation/altium-designer/pcb/blind-buried-micro-vias), [swapping](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts)
- Placement and copper: [placing](https://www.altium.com/documentation/altium-designer/pcb/placing-components/advanced-tools), [editing](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques), [grids and guides](https://www.altium.com/documentation/altium-designer/pcb/grids-guides), [rooms](https://www.altium.com/documentation/altium-designer/pcb/rooms), [layout replication](https://www.altium.com/documentation/altium-designer/pcb/layout-replication), [polygons](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons), [planes](https://www.altium.com/documentation/altium-designer/pcb/internal-power-split-planes), [keep-outs](https://www.altium.com/documentation/altium-designer/pcb/object-specific-keepouts), [unions](https://www.altium.com/documentation/altium-designer/pcb/unions)
- Rules and stackup: [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager), [design rules](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules), [electrical rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/electrical), [high-speed rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/high-speed), [placement rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/placement), [checks](https://www.altium.com/documentation/altium-designer/pcb/drc), [violations](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations), [layer stack](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack), [test points](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints)
- Schematic and data: [multi-channel](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design), [buses and harnesses](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses), [reuse](https://www.altium.com/documentation/altium-designer/schematic/design-reuse), [validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation), [annotation](https://www.altium.com/documentation/altium-designer/schematic/annotating-design-components), [variants](https://www.altium.com/documentation/altium-designer/design-variants), [synchronisation](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized), [libraries](https://www.altium.com/documentation/altium-designer/components-libraries), [ActiveBOM](https://www.altium.com/documentation/altium-designer/activebom), [BOM reports](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/bom-report-manager)
- Outputs and teamwork: [output jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs), [fabrication data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data), [assembly data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/assembly-data), [release](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release), [CAM editor](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/cam), [Draftsman](https://www.altium.com/documentation/altium-designer/draftsman), [panelisation](https://www.altium.com/documentation/altium-designer/pcb/board-panelization), [circuit simulation](https://www.altium.com/documentation/altium-designer/circuit-simulation), [signal integrity](https://www.altium.com/documentation/altium-designer/analyzing-pcb/si-analysis/si-analyzer-altium), [power analysis](https://www.altium.com/documentation/altium-designer/analyzing-pcb/pi-analysis/power-analyzer-keysight), [version control](https://www.altium.com/documentation/altium-designer/using-external-version-control), [history](https://www.altium.com/documentation/altium-designer/project-history), [comments](https://www.altium.com/documentation/altium-designer/document-commenting), [presence](https://www.altium.com/documentation/altium-designer/collaborators-visualization-conflict-prevention), [board merge](https://www.altium.com/documentation/altium-designer/pcb/codesign), [scripting](https://www.altium.com/documentation/altium-designer/scripting), [import and export](https://www.altium.com/documentation/altium-designer/design-tools-interfacing), [multi-board](https://www.altium.com/documentation/altium-designer/multi-board-design/physical-assembly), [harness](https://www.altium.com/documentation/altium-designer/harness-design), [release notes and version](https://www.altium.com/documentation/altium-designer/new)

**KiCad**
- [PCB editor manual 10.0, with the 3D viewer](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html), [schematic manual 10.0](https://docs.kicad.org/10.0/en/eeschema/eeschema.html), [project manager manual 10.0](https://docs.kicad.org/10.0/en/kicad/kicad.html), [command line 10.0](https://docs.kicad.org/10.0/en/cli/cli.html)
- [Panel settings in the source reference](https://docs.kicad.org/doxygen/structPCBNEW__SETTINGS_1_1AUI__PANELS.html), used only for floating and docked sizes
- [KiCad 10 release](https://www.kicad.org/blog/2026/03/Version-10.0.0-Released/), [KiCad 11 RC1](https://www.kicad.org/blog/2026/12/KiCad-Version-11.0.0-Release-Candidate-1-Available/), [developers' v11 feature thread](https://forum.kicad.info/t/post-v10-new-features-and-development-news/66611)
