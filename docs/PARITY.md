Altium and KiCad were checked on 2026-12-23 against the Altium Designer documentation (26.12.2) and the KiCad 10 manuals (10.0.8), with KiCad 11 RC1 features marked "v11". "Unconfirmed" means no source was found, not that the feature is missing.
Kestrel was checked against its code on 2026-12-28. "Yes" and "Partly" count only what can be reached in the window; "shown, not built" means the command is there but does nothing yet.

## Where Kestrel stands

Of the 218 rows in sections 1 to 11, Kestrel has 127, part of 48, and not the other 43. Counted on 2026-12-31.

| Section | Yes | Partly | No |
|---|---|---|---|
| 1. Workspace | 8 | 6 | 4 |
| 2. Layers and object display | 14 | 11 | 4 |
| 3. 3D | 9 | 4 | 11 |
| 4. Routing | 19 | 5 | 1 |
| 5. Placement and editing | 14 | 3 | 2 |
| 6. Copper areas | 3 | 1 | 2 |
| 7. Rules, checks, stackup | 13 | 5 | 2 |
| 8. Schematic, variants, libraries | 13 | 6 | 3 |
| 9. Outputs and documents | 5 | 2 | 1 |
| 10. Simulation, teamwork, automation | 6 | 3 | 7 |
| 11. Everyday editing | 23 | 2 | 6 |

- **Closest**: routing, placement, and drawing a schematic.
- **Behind both**: importing from other tools, scripts and plug-ins, looking at finished Gerbers, and database libraries.
- **Smaller things both have and Kestrel lacks**:
  - Editing: swapping two parts, text variables, net class directives, locking and grouping on a sheet, removing unused pads, merging and subtracting areas.
  - Looking: a second window, saved places on the board, outline drawing, see-through layers and parts, saved 3D views, 3D PDF.
- **Behind Altium alone**: rigid-flex, enclosures and measuring in 3D, supply and price in the parts list, and working on one design with others.
- **Ahead, as far as their documents say**: heat on the board, the list of what a circuit needs of its layout, arranging a sheet that is drawn already in framed blocks, and writing on the silkscreen what connectors, pins and lights are for. Neither has an assistant of its own that lays out a board: see [section 12](#12-assistant-and-agents).

## 1. Workspace

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Dock panels on any side | Left, right, top, bottom; allowed sides set per panel | Panels dock; user steps unconfirmed | Partly. Left, right and bottom, by drag or menu | The top; allowed sides per panel |
| Float panels | Anywhere, also outside the main window | Settings store floating sizes; user steps unconfirmed | No. Panels are docked only | Floating panels, also outside the main window |
| Pin or auto-hide | Pin icon; slides out from an edge button | Unconfirmed | Partly. Panels close to a button at the edge, which opens them again | Panels that slide out over the drawing |
| Group panels | As tabs, or tiled inside each other | Unconfirmed | Yes. Drop on another header to make tabs | – |
| Resize panels | Yes, sizes saved in the layout | Yes, sizes saved | Yes. Drag any gap; sizes are saved | – |
| Collapse or hide panels | F4 hides floating panels | Toggled from View, Panels | Yes. Close to a button, hide the button, hide a side; F4 hides both sides | – |
| See-through floating panels | While editing, or as the cursor nears | Unconfirmed | No | All of it |
| Saved layouts | Save, load, reset; stored as a file | Unconfirmed | Yes. Five built in, your own by name, one per view if you like | Layouts as a file |
| Edit toolbars | Add, remove, copy, create, restore | Edited in Preferences (v10) | Partly. Choose the buttons, show their names. Like tools share a button | New toolbars, order of the tools |
| Edit menus | Yes, with custom commands | Unconfirmed | No | Own menus and commands |
| Remap shortcuts | Primary and alternative key per command | Hotkey editor, import from file | Yes. Any command, over Altium, OrCAD or KiCad keys | Import from a file |
| Command search | Unconfirmed | Unconfirmed | Yes. Commands, parts, nets and sheets | – |
| Second monitor | Panels and documents; remembers window by type | Separate editors; layout memory unconfirmed | No. Shown, not built | Views or panels in a second window |
| Split view | Vertical or horizontal, any two documents | Unconfirmed | Partly. Schematic and board, or 2D and 3D; side by side or stacked | Any two documents, such as two sheets |
| Two views of one board | Unconfirmed | Unconfirmed | Partly. 2D beside 3D | – |
| Dark and light themes | Unconfirmed | Follows Windows setting (v10) | Yes. Both, or following the system, with schemes and your own colours | – |
| Drawings beside settings | Yes, on many rule and preference pages | On some pages of Board Setup and in track and via dialogs | Yes. They follow the values, mark what the pointer is on, and are typed on for limits and checks | Drawings for rule areas, length and pairs |
| Mouse, trackpad, 3D mouse settings | 3D mouse; touch controls | Mouse, trackpad and SpaceMouse pages | Partly. What the wheel and two fingers do, which way and how fast | 3D mouse |

## 2. Layers and object display

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Layer list with eye and colour | All layer types, grouped, eye per group | All layers in one list | Partly. A tab for each copper layer, and one each for silk, courtyards, outlines, mask and paste, all in their own colours | One list of all layers, with top and bottom apart |
| Mask, paste, outline and user layers | Yes | Yes | Partly. Mask, paste and outlines of the side that faces you, a switch for each; drawings and notes as one | Each side and each user layer by itself; adhesive and margin layers |
| Change layer colour | Click swatch; colour profiles | Double-click swatch; needs custom theme | Yes. Every copper layer, silkscreen, courtyards, outlines, mask, paste, board edge, plated pads, vias and their holes, the board and its background, in Settings or from the View menu. Ready-made colours to start from: Standard, Calm, and Dark board in the light theme | Colour profiles of the user's own; adhesive, margin and user layers; top and bottom apart |
| Single layer mode | Shift+S cycles enabled modes | Ctrl+H cycles normal, dim, hide | Yes. All, Dim, Grey, Mono or Only, Shift+S; hold a layer to see it alone | – |
| Grey and one-grey (monochrome) modes | Both | Unconfirmed; dim only | Yes. Under the board and in the View menu | – |
| Keep a chosen layer shown in single mode | Yes, visibility set to permanent | Unconfirmed | No | All of it |
| Adjust dim strength | Sliders for dimmed, masked, highlighted; [ and ] keys | v11 slider for outside a group; general setting unconfirmed | Yes. Slider, and the [ and ] keys; another for the rest of the board beside a selected net | – |
| Single layer in 3D | Yes | Layers can be hidden one by one | Yes. Follows the layer mode | – |
| Built-in layer presets | All, Signal, Plane, NonSignal, Mechanical | Several | Yes. All, Signals, Ground, Outer | Mechanical and similar sets |
| User layer presets | Save, rename, delete, import, export | Save and delete, kept in the project | Partly. Save, use, delete | Rename, import and export; presets kept with the project |
| What a preset stores | Layers, active layer, flipped side | Layers and object types | Yes. Layers, layer in work, layer mode, other objects shown, strengths, flipped side | – |
| Quick preset switch | Button by the layer tabs | Hold Ctrl, press Tab | Partly. From the View list | A key or button to step through them |
| Whole-view settings | Stores visibility, transparency and 3D settings | 3D viewer presets | Partly. Saved with the view, without the 3D settings | 3D settings in a saved view |
| Saved viewports | Location markers saved with the board | Named viewports, Shift+Tab | No | Named places on the board |
| Show or hide by object type | Eye for each type | Objects tab | Partly. Silk, references by sheet, block, kind or one by one, names, courtyards, outlines, mask, paste, notes, marks, ratsnest; copper by sliders | One list with an eye for every type |
| Hide tracks, vias, pads or areas | Yes | Yes | Yes. Sliders down to 0% | – |
| Transparency by object type | Slider per type, 0 to 100% | Sliders for tracks, vias, pads, zones | Yes. Tracks, pads, vias, areas, and the whole current layer | Other types |
| Transparency by object and layer | Grid of types against layers | Object opacity times layer opacity | No | All of it |
| Outline (draft) drawing | Per object type | Pads, vias, tracks | No | All of it |
| Net colours | Per net, on tracks too; F5 toggles | Per net and class; all copper, ratsnest or none | Yes. Per net and class, on schematic and board; F5 steps through all copper, ratsnest, off; solid, checks, stripes, outline or centre line | – |
| Net highlight | Live on hover, or Ctrl+click | Backtick key, or from a net list | Yes. On click, on schematic and board; the whole net stands out while hovering on either | – |
| Ratsnest | Colour can show start and end layers | Hide per net; visible layers only | Yes. On or off for all, or for one net | Colours for the layers at each end; lines of visible layers only |
| Flip board | Ctrl+F, also swaps drawing order | Menu or panel; layer order unchanged | Yes. 2D and 3D | – |
| Layer tabs along the canvas | Yes, coloured | Unconfirmed | Yes. Coloured, under the board | – |
| Pick from stacked objects | Pick list pop-up | Long click shows a menu | Partly. On the schematic, Tab steps through what lies underneath | Anything like it on the board; a pick list |
| Selection filter | Yes | Yes, with locked items | Partly. Parts, pads, tracks, vias and copper areas on the board | Texts, drawings and locked items; a filter on the schematic |
| Lasso select | Unconfirmed | Yes (v10) | Partly. On the board, Alt+drag | On the schematic |
| Select by query or matching properties | Queries, Find Similar | v11 Find by Properties | Partly. Select similar on the board, by fixed properties | Queries, choosing the properties; the schematic |
| Cross-select schematic, board, 3D | Schematic and board | All three | Yes. All three | – |

## 3. 3D

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| 3D view with selection | In the same editor, keys 1, 2, 3 | Separate viewer | Yes. Tilts from 2D; click to select; the names chosen in 2D float over their parts | – |
| View presets | 0, 8, 9 and number pad: six sides, isometric | Six-sided navigator widget | Yes. Six sides on a cube, and an angled view | – |
| Orthographic or perspective | Both | Both | Yes. Both | – |
| Turn about a chosen point | At the cursor, hold Shift | Space sets it | Yes. About the place under the pointer | – |
| Show or hide parts | Shift+Z | By type: SMD, through-hole, not placed | Partly. All parts, Shift+Z, and parts not placed | By type, such as SMD or through-hole |
| Show or hide mask, silk, copper, board body | Transparency slider per layer | Eye per item | Yes | – |
| Layer transparency | Slider per layer | Set with the layer colour | No | All of it |
| Part transparency | Per part | Slider on each footprint model | No | All of it |
| Stretch board thickness | 1 to 100 times | Unconfirmed | Yes. A slider pulls the layers apart | – |
| Realistic or layer colours | Both | Realistic, CAD, solid; board editor copper colours | Yes. Realistic, with the colours of mask and silkscreen from the stackup, changed under View for both sides or each; layer colours when apart | – |
| Saved 3D views | In view configurations | Presets and viewports | No. Saved views hold only 2D settings | 3D settings and camera in a saved view |
| Cross-section | One to three draggable planes; advanced option | Unconfirmed | Partly. One plane, across or along | Two or three planes at once |
| Measure in 3D | Between parts or faces | Unconfirmed | No. Measuring is on the flat board | Distances between parts or faces, and heights |
| 3D clearance check | Live, as a rule, with vertical gap | Unconfirmed; courtyard check is 2D | No | All of it |
| Import an enclosure | STEP, Parasolid, SolidWorks | As a footprint model; dedicated import unconfirmed | No. Shown, not built | STEP enclosure around the board |
| Edit parts in 3D | Yes | Unconfirmed; viewer only | Partly. Turned, flipped, aligned, locked and deleted, and placed by typed figures | Dragging parts, and placing their models |
| Simple bodies for parts with no model | Extruded, cylinder, sphere | Extruded bodies (v11) | Yes. Kestrel's own models for packages, connectors, switches, modules, displays, batteries and more: all but 6 of the 7,324 footprints whose model KiCad 10 doesn't ship. Else a block, or one built from its sizes | – |
| Image export | Chosen resolution, clipboard | Chosen size, clipboard | Partly. PNG, up to 3840 pixels wide | Chosen size; clipboard |
| Ray tracing | Unconfirmed | Yes, also from the command line | No | All of it |
| 3D PDF | Yes | Yes (v10) | No | All of it |
| 3D video | Key-frame editor | Unconfirmed | No | All of it |
| STEP export | Yes, also Parasolid | Yes, also GLB, STL, BREP and more | Yes. Board, with parts, copper and silk as you choose | Parasolid, GLB, STL and other formats |
| Fold flex | Slider, bends in order | Unconfirmed | No | All of it |
| Live link to mechanical CAD | CoDesigner | Unconfirmed | No | All of it |

## 4. Routing

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Interactive routing | Yes, with look-ahead and a heads-up display | Yes | Yes. With vias and layer changes on the way. What the next click lays is striped, and the last leg stays on the pointer unless you turn that off, and a heads-up display shows the net, place, layer, sizes and length | Keeping the last leg for pairs and several nets |
| Obstacle modes | Ignore, stop, walk around, push, hug and push | Highlight, walk around, shove | Yes. Walk around, push, stop, mark clashes | Hug and push |
| Push and shove | Yes | Yes, vias too | Yes. Tracks and vias | Rounded corners while pushing |
| Show clearance while routing | Ctrl+W | Yes | Yes. Shaded round everything on the layer, near the pointer or everywhere, for tracks, pairs and several nets. What holds the track is outlined, with the gap and the rule | For tracks being dragged |
| Corner styles, any angle | Five styles | 45 and 90, arcs; free angle in highlight mode | Yes. 45°, rounded, 90°, any angle | Rounded for pairs and several nets |
| Route differential pairs | Yes | Yes; dragging whole pairs v11 | Yes. At the pair's width and gap; dragging one half takes the other along | Rounded corners |
| Route several nets together | Interactive multi-routing | One after another; together unconfirmed | Partly. A box over the pads or clicks on them, then all tracks side by side at one gap, round what is in the way or pushing it, through rows of vias, onto pads in the same order | Bringing nets into another order, arcs at the corners, pads whose way out is blocked |
| Length tuning | Accordion, trombone, sawtooth | Single, pair, skew | Yes. Accordion, trombone, sawtooth; single, pair, skew. Several nets matched in one step | – |
| Live length target | Gauge while tuning | Pop-up by the cursor | Yes. A gauge while routing a track or pair, with the limits and the target; length now and target while tuning, and the bends stop there | – |
| Delay (time) rules | Yes, with pin-package delay | Yes, tuning profiles (v10) | Partly. Tuning and checks follow a delay rule from KiCad's custom rules | Setting one in the window; pin-package delay |
| Signal paths through series parts | xSignals | Net groups for totals; more unconfirmed | Partly. Shows the nets, the parts between and the length of all | Rules and tuning for the whole path |
| Fanout | Automatic, by rule | Unconfirmed | Yes. One part at a time: dog bone or in pad, and escape on inner layers. Says when vias have to be filled and capped | By rule, for several parts at once |
| Finish or route selected | ActiveRoute | Finish track (F), finish selected | Yes. Finishes the track in hand, Ctrl+Enter; routes the nets of the selected tracks, vias and parts, on the layers you tick | – |
| Full autorouter | Situs, or ActiveRoute for chosen nets | External, through DSN and SES | Yes. All open nets, or the selected ones, as one step to undo; pairs side by side on the outer layers, lines through their ESD protection first, lines of a memory bus matched to their clock. Supplies get areas and tracks by their loads, and the simulation checks them at the end. Keeps the ground layer whole. The tracks show while they're laid. Unroute nets takes their tracks away again | Pairs on inner layers; blind and buried vias |
| Tidy existing tracks | Gloss selected | Cleanup; optimise selected v11 | Yes. Smooth tracks takes out needless corners, jogs and right angles, shortens, and centres tracks on pads, for the selected tracks, a net or the whole board. Tidy tracks removes spare tracks and vias and joins straight ones, with a preview | Smoothing pairs and arcs |
| Follow an outline | Follow mode | Unconfirmed | No | All of it |
| Neck down between pads | Automatic, in open beta | By custom rule; automatic unconfirmed | Partly. At pads, as wide as the pad by itself, or with width and length set per net | Between pads along the way |
| Drag tracks | Yes, with the obstacle modes | Yes, with the router modes | Yes. Tracks, corners, arcs and vias, with the router modes | Arcs pushing others aside; tracks in a group |
| Drag parts with tracks attached | Yes, as a preference | Yes, highlight mode only | Yes. Laid again at 45°, clear of everything else; fan-outs go along whole. Shift+R leaves the tracks | Tracks when nudged, turned or flipped where it stands, aligned or placed by typed figures; routing again what had no room |
| Via stitching and shielding | Both | v11, with exclusions; free vias before | Yes. A grid over an area or shape, or rows beside tracks | Exclusions; updating them after changes |
| Teardrops | Yes | Yes | Yes. Add and remove, whole board or selection. Made again when their pad, via or track changes | When nudged with the arrow keys |
| Pads with too few thermal spokes | Unconfirmed | Found by the check; a track drawn by hand counts as a spoke | Yes. Found by the check, and Add missing thermal spokes joins pins of chips solid and pads with a via of their own by that alone. For the others it lays short tracks and moves tracks out of the way. Routing nets makes up for those it takes | – |
| A via at each pad, and under chips | By fanout rule; unconfirmed under chips | By hand, or in the footprint | Yes. Add vias at pads gives each pad a via of its own to the area of its net on another layer, and pads under chips a grid and a solid join. The check finds exposed pads with none | Vias other than through |
| Blind, buried, micro vias | Via types in the stackup | Yes, without a list of spans | Yes. Spans in the stackup, kept to while routing and checked | – |
| Pin and gate swap | Yes, also pairs | Yes (v10) | Partly. Swapped units on a board are taken back to the schematic; swapped pins are only listed | A swap tool on the board; pins and pairs |

## 5. Placement and editing

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Move, rotate, lock | Yes | Yes | Yes. Also by typed X, Y and angle | – |
| Flip a part to the other side | Yes | F | Yes. Also while moving it | – |
| Align and space evenly | Yes | Yes | Yes | – |
| Push other parts away | Yes, also avoid mode | Unconfirmed | No | Pushing and avoiding other parts |
| Place from the schematic selection | Yes, by cross-select | Yes, pack and move | Yes. One by one in the order they were selected, or gathered into a block. Tab skips a part | – |
| Arrange in an area or room | Yes | Pack and move; auto-place | Partly. A room drawn for chosen parts keeps them in it when they're placed automatically. Chosen parts are gathered side by side; new parts are set down packed beside the board | Rooms made from the sheets; moving a room with its parts |
| Place parts automatically | Unconfirmed | Yes, selected or off the board | Yes. The selected parts, those off the board, or all but locked ones, spread over the free room on a 0.5 mm grid, with space for tracks beside chips with many pins, by the list of layout needs. Rooms keep the parts of a circuit in an area you draw. Each framed block of the schematic gets a place of its own, a chip and its small parts are laid out as one, and circuits that are the same look the same. Channels along a row of connectors are laid out once and repeated at each. Protection and resistors stand in rows in front of their connector. One step to undo | A side to keep to. Rooms are boxes only, and don't keep other parts out |
| Place part names clear of pads and each other | Partly. A chosen position at each part, not checked for what is there | With plugins | Yes. For chosen parts or all, clear of pads, holes, the board edge, other silkscreen and each other. Marking up the silkscreen hides them unless they're asked for | – |
| Write what connectors, pins, buttons, LEDs, polarity, dangerous voltages and the board are for on the silkscreen | Unconfirmed | Unconfirmed | Yes. Worked out from nets, values, loads and the title block, placed together, and any text can be corrected: [SILKSCREEN.md](SILKSCREEN.md) | Texts that move with their part; rows at connectors that aren't at a right angle |
| List of what the circuit needs of the placement, met or not | Unconfirmed | Unconfirmed | Yes. Found in the schematic, or from a datasheet or the user, each with its source. Any can be marked as not needed, and every sort added by hand | – |
| Arrays and paste array | Yes | Grid and circular | Yes. Grid or circle, with new numbers | – |
| Grids and polar grids | Several, by area | Per object type; local grids v11 | Partly. One grid of any size, from an origin, remembered between runs | Polar grids, grids by area or object type |
| Snap to objects, guides | Yes | Pads, tracks, shapes | Partly. Tracks snap to pads and tracks; dimensions and origins to pads, vias, track ends and corners; moved parts go by the grid | Snapping of moved parts and drawings; guides |
| Edit many at once | Properties, list panel | Properties, bulk tools | Yes. Position, width, layer, vias, areas, text, values, net rules | Editing in a list |
| Groups | Unions | Yes | Yes. On the board | – |
| Board outline and cutouts | Board planning mode | Drawn on Edge Cuts | Yes. Rectangle, lines and arcs; corners can be dragged, added and removed, and copper areas that end at the edge go along | Outline from a 3D body, and typing its size |
| DXF import | Yes | Yes | Yes. Layer, units, scale, line width and position | – |
| Geometric constraints | Unconfirmed | v11 | No | All of it |
| Copy layout to repeated circuits | Rooms; also in flat designs | Repeat Layout | Yes. The selected parts and tracks, for every other set of the same footprints joined in the same way, on repeated sheets, or on one sheet when each circuit is numbered in the same order. In place, or one set after the other with the pointer | Choosing the main part, and which of several equal parts stands for which |

## 6. Copper areas

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Draw and refill | Yes, automatic refill as an option | Yes, manual by default | Partly. Draw with straight lines; refills by itself or on command | Arcs in the outline |
| Priority, thermals, hatch | Yes | Yes, zone manager | Yes. Also islands and corners, and narrow spokes to small parts with two ends | Width and gap of the hatch; the size of cut and round corners, and of the islands to remove |
| Switch an area off for now | Shelve | Unconfirmed | No | All of it |
| Plane layers and splits | Yes | Unconfirmed; uses zones | No. A layer can be marked as a plane, and copper areas fill it | Plane layers with split lines |
| Areas for supplies worked out by the program | Unconfirmed | Unconfirmed | Yes. **Add supply areas** picks the supplies by their loads, the layer and the shape before routing, and Route nets does it first where a layer is for power. It always does so along the way from the plug to the converter | A choice of shape by solved voltage; several areas for one net |
| Keep-out areas | Yes, per object type | Rule areas | Yes. Tracks, vias, pads, copper areas, parts; any copper layers. A part's properties show what its own areas keep clear, and what is in them | – |

## 7. Rules, checks, stackup

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Net classes | Yes | Yes, several per net | Yes. Add, edit, rename; several per net | – |
| Rules of a single net | Yes, by a rule that names it | By custom rule, typed as text | Yes. In the net's properties, for one net or many at once | – |
| Clearance table, class against class | Constraint Manager, spreadsheet style | Custom rules or form editor; table unconfirmed | Yes. A grid of the classes, and one of tracks, pads, vias and areas, beside the board and in the board setup. Click a value to change it. It's saved as a KiCad custom rule | – |
| Order of rules, and which one holds | Priorities; Applicable Rules for one or two objects | Order in the rule file; Clearance Resolution report | Yes. The Rules list shows every rule from the strongest on, what it covers and where it's broken, and arrows move the project's own up and down. **What applies** measures the gap between two objects and names the rule that holds | For more than the gap, such as widths and holes |
| Rules set from the schematic | Yes, shared with the board | Net classes and directives | Partly. A net's class and rules can be set with the net selected on a sheet | Directives placed on the sheet |
| Rules by query or expression | Yes | Yes | Partly. KiCad's custom rules and the name patterns of classes are kept to | Writing such rules and patterns in the window |
| Form-based rule editor | Yes | Yes (v10) | Partly. Forms for classes, single nets, stackup, vias, board limits with those of board makers, test points, signal checks and how serious each check is | Forms for lengths by group and other rules. The page Length and pairs is still empty |
| Rules by area | Rooms | Rule areas | Partly. Draw areas and choose what is kept out; KiCad's rules by area are kept to | Own widths and clearance for an area |
| Live checks | Yes | On demand; router stops violations | Yes. After each edit | – |
| Full check and list | Yes | Yes | Yes. Board and schematic, with each check as an error, a warning or off. On the board, things at fault are striped, the gap is dimensioned with the rule beside it, and errors are grouped when zoomed out | – |
| Accept a violation | Waive | Exclude | Yes. On the board and the schematic, one or all of a kind, with a reason, kept in KiCad's project file | KiCad shows some again, where it measures the place differently. Not in files from before KiCad 6 that have no UUIDs, until KiCad has saved them |
| Creepage | Yes | Yes, by custom rule | Yes. By KiCad's custom rule | Setting the rule in the window |
| Return path check | Yes | Unconfirmed | Yes. Gaps, layer changes and crosstalk, crosstalk with every conductor in the cut and from other layers with no plane between; off by default | – |
| How whole the ground layer is | Unconfirmed | No | Yes. Tracks on it, cuts, and how much further return currents go, after each change | – |
| What looks unfinished though no rule forbids it | Unconfirmed | No | Yes. Under **Checks**, **Finish**: small parts that are the wrong way round, chips and relays that don't face what they go to, and parts just out of line, each with its cure | – |
| 3D part spacing rule | Yes | Unconfirmed | No | All of it |
| Edit the stackup | Yes, materials library | Yes, in Board Setup | Yes. Thickness, common materials, layers in pairs, standard stackups of board makers, the spec frequency and Djordjevic-Sarkar model of KiCad 11, and copper roughness (Rz) of each face | A materials library of your own |
| Impedance to width and gap | Simbeor solver | Calculated in tuning profiles | Yes. A table for every layer, single and pair | – |
| Back-drilling | Yes | Yes | Yes. Set, checked and exported | – |
| Rigid-flex stacks | Yes | Unconfirmed; even layer counts only | No | All of it |
| Test points | Assign, check, report | Test point pad property | Partly. A tool places one on the net that is clicked, as a pad on either side or with a hole, where the rules leave room. Mark parts as test points, check every net, list them | Automatic assignment; marking vias, which KiCad's files have no place for |

## 8. Schematic, variants, libraries

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Wires, buses, labels, sheets | Yes | Yes | Yes. Also bus entries, sheet pins and power symbols | – |
| Names for nets that nobody named | Unconfirmed | A label placed by hand | Yes. Listed under Without a name. A name typed in the properties becomes a label where there's room | – |
| Block diagram and cover from the sheets of a project | Unconfirmed | Pins of a sheet from its labels; the rest by hand | Partly. The assistant makes both, and the signals go through sheet pins from then on. Nets are compared before and after | A command for it in the window; changing the colour of a box there; signals as buses |
| Move a wire's corner by its square | Yes, the wire's ends stay | Yes, the other end of each line stays | Yes. The other ends stay, at any angle | – |
| Signal harnesses | Yes | Bus aliases and groups | No. Bus aliases in KiCad files are read | Harnesses; making bus aliases |
| Electrical checks | Yes | Yes | Yes. KiCad's list of checks, each an error, a warning or off; run when a project opens and after each edit. What is wrong has a wavy line under it, and what to do stands beside the pointer. One more finds diodes that short a supply, such as a TVS diode the wrong way round | Editing the pin conflict table |
| Annotate parts | Schematic, board, positional | Yes, also by board position | Partly. All, sheet or selection; across or down | By position on the board |
| Repeated channels | Yes, one sheet many times | Repeated sheets | Partly. A sheet can be used again by its file name | One sheet many times from one symbol |
| Reuse blocks | Yes | Design blocks | Yes, in KiCad's format. Part of a sheet is saved with the layout of its parts, placed on any other sheet, and laid out on the board after the update, for several copies at once | Pictures of blocks; deleting and renaming them in the window; blocks with child sheets, or placed as a sheet |
| Variants | Fit, value, alternate part | Fit, fields, footprint | Partly. Fitted or not, and value | Other fields, footprint, alternate part |
| Schematic to board changes | Change order, reviewed line by line | Update dialog with choices | Yes. A list to tick before anything happens | – |
| Board to schematic changes | Yes | Yes | Partly. References, values, footprints, swapped units | Swapped pins, which are listed to do by hand |
| Library search and place | Workspace and file libraries | Yes | Yes. Every library in one browser | – |
| Look at a part before placing it | Symbol and models in the Components panel | Symbol and footprint in the symbol chooser | Yes. Symbol, footprint and 3D side by side, checked against each other | – |
| Import a part from a supplier's zip | Unconfirmed | Unconfirmed | Yes. Checked, then added to a library of your own | – |
| Symbol and footprint editors | Yes | Yes | Yes. Both, saved as KiCad libraries. A 3D model can be built from sizes or chosen, moved and turned | Showing WRL models |
| Make a footprint from package sizes | IPC wizard | Wizards for some packages, a script for the rest | Yes. By IPC-7351B or from the land pattern of the datasheet, with the line of the board's edge for a connector: [MAKING_PARTS.md](MAKING_PARTS.md) | J-leads and tabs by their sizes |
| Make a symbol from a list of pins | Symbol wizard | Pin table import | Yes. From a pasted table, with its pins put in order | – |
| Database and web libraries | Database, Workspace | Database, HTTP | No | Both |
| Supply, price, lifecycle | ActiveBOM | Unconfirmed | No | All of it |
| BOM | Many formats, templates | Fields table, CSV | Partly. Grouped table, own columns, checks, CSV, parts without a datasheet | Other formats, templates |
| Datasheets | Unconfirmed | Opens the link of the symbol | Yes. Fetched from the maker, kept, searched and shown by page in the window, or added as a PDF: [DATASHEETS.md](DATASHEETS.md) | Scanned pages can't be searched |

## 9. Outputs and documents

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Gerber and drill | Yes, X2 | Yes, X2 | Yes. X2, with drill maps | – |
| Pick and place | Yes | Yes | Yes. CSV | – |
| IPC-2581 and ODB++ | Both | Both | Yes. Both | – |
| Saved output sets | Output jobs | Job sets | Yes. Saved as KiCad job sets | – |
| Release with checks and versions | Yes | Job sets can run checks | Partly. Checks before export, and saved versions, each by itself | One release with its files and version together |
| Fabrication and assembly drawings | Draftsman: linked views, tables, tolerances | Plots, dimensions, tables, drawing sheets | Partly. Schematic and board PDFs, with frame and dimensions; drill maps with a list of the bits, as Gerber | Other tables, linked views |
| Check the output files | CAM editor | Gerber viewer | No | A Gerber viewer |
| Panelisation | Linked board arrays, V-groove, tabs | Unconfirmed | Yes. Rows and columns, rails, V-score or tabs, fiducials, tooling holes; made as a KiCad board | Panels of different boards; links to the board |

## 10. Simulation, teamwork, automation

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Circuit simulation | Yes | Yes, ngspice | Mostly. Operating point, DC sweep, AC, transient and noise with ngspice, from the models KiCad reads, KiCad 6 fields included, and with its netlist; parameter sweeps, tuners, Monte Carlo from tolerances with a histogram and statistics, and worst case; plots with a cursor, a probe that plots the voltage of a wire or the current of a pin and marks it on the sheet in the colour of its trace, operating point voltages beside the nets, and Stop. Settings are kept in KiCad's workbook, the rest in the `.kestrel` file. The assistant runs the same. See [CIRCUITS.md](CIRCUITS.md) | Pole-zero, transfer function and other analyses; varying model parameters; IBIS and S-parameters; measurements in the plot; probes for power and for the voltage between two nets |
| Signal analysis | Reflections, crosstalk | Unconfirmed on the board | Yes. Impedance, loss, crosstalk, an edge along the track with IBIS models on its pins and the series resistor that meets their thresholds soonest, and the range of impedance, delay and loss over made boards | Tolerances of your own board maker; IBIS 5 and later, IBIS on pairs and neighbours |
| Voltage drop | Add-on by Keysight | Unconfirmed | Yes. Also current density, and the source of each load | – |
| Inductance of switching loops | Unconfirmed | Unconfirmed | Yes. Each input capacitor alone and together, with the current over the board, after each change | – |
| Decoupling impedance against a target | Unconfirmed | No | Yes. Each load from 10 kHz to 1 GHz, with copper from the layout, which capacitor carries most at each frequency, and the planes as a cavity where they are a rectangle | Planes of any outline; DC bias of capacitors ([SIMULATION.md](SIMULATION.md#decoupling)) |
| Heat on the board | Unconfirmed | Unconfirmed | Yes. With heatsinks, wind, cables and measured temperatures | – |
| Emissions | Unconfirmed | Unconfirmed | Partly. An estimate of what loops of converters and the fastest signals radiate, from the area their current encloses on the real copper, ranked by margin to CISPR 32 or FCC Part 15 from 30 MHz to 1 GHz. The magnetic near field of a loop over or under the board in 2D and 3D, and its radiation pattern in 3D. Not checked against a measured board ([SIMULATION.md](SIMULATION.md#emissions)) | Common-mode current on cables; conducted emissions; differential pairs; a full-wave solution; the electric near field; a check against a measured board |
| Git | Commit and update inside the app | Status; panel with common commands v11 | Partly. Save, list and bring back versions | Push, pull, branches |
| Visual compare | Yes, schematic, board, BOM | v11 | Partly. Schematic and board against a version or file: a list and marks | BOM compare; merging |
| Local history | Project History (Workspace) | Yes, with restore | Yes. Undo list, and versions with their errors and voltage drop | – |
| Comments and tasks | Yes | Unconfirmed | No | All of it |
| Several people on one board | Compare and merge, live presence | Git merge v11 | No | All of it |
| Scripts and plugins | DelphiScript and more | Python plugins | No. Shown, not built | All of it |
| Command line and headless use | Unconfirmed | Yes; API server v11 | No | All of it |
| Import other tools | Many, KiCad included | Many, Altium included | No. Shown, not built; KiCad files open directly | Altium, OrCAD, Eagle and others |
| Several boards, wire harnesses | Both | Unconfirmed | No | Both |

## 11. Everyday editing

Found missing while checking the list above. Down to "Set how serious each check is", Altium was looked up in its documentation on 2026-12-27, and KiCad in its source code for version 11. Below that, both are from general knowledge.

| Capability | Altium | KiCad | Kestrel | Still missing |
|---|---|---|---|---|
| Find and replace texts and fields | Yes, with wildcards and rules for part of a text | Yes | Yes. Ctrl+F and Ctrl+H, over all sheets or one: values and other fields, references, labels, sheet pins and names, drawn texts. Case, whole words, wildcards | Within a selection; a list of what was found; regular expressions; pin names |
| Repeat the last item | Unconfirmed; the same tool stays in hand, and numbers count up | Yes | Partly. F1 on a Mac, Insert elsewhere: 2.54 mm further down, numbers counted up; a part follows the pointer | Another distance or step; shapes, pictures, tables and pins of sheets |
| Arrange a drawn sheet | Unconfirmed; lining up what is selected | No | Yes. The whole sheet or the selected parts, in one step. Nets, names, references, notes, titles and frames are kept. Blocks in frames are lined up on one grid by what feeds what, and get larger paper when they need it. **Frame as block** puts a frame with a title and notes around the selection. The rules are in [SCHEMATIC_STYLE.md](SCHEMATIC_STYLE.md). A sheet without frames that is too full is refused with what to do | Moving bus entries and child sheets |
| Break a wire or a track | Break Wire, Slice Tracks | Break and Slice | Partly. A click takes 2.54, 5.08 or 10.16 mm, or the whole segment, out of a wire or bus. M B puts a corner in a track, which follows the pointer | Cutting several tracks along a line |
| Turn a part with its wires | Unconfirmed | While dragging; where it stands it comes off them | Yes. While dragging. Turned or mirrored where it stands it comes off its wires, so half a turn swaps the ends of a diode | – |
| Wires at 45° or any angle | 90° and 45°; any angle unconfirmed | All three | Yes. Shift+Space steps through 90°, 45° and any angle, Space turns the corner | – |
| Wires that hop over those they cross | Yes | Yes, since version 10 | Yes, on screen and in the PDF. Six sizes, for all sheets of a project, in the same setting as KiCad's. New projects start with the medium one. Arcs stay apart where wires are close, and in KiCad they run into each other | – |
| Labels that say where their net goes on | Port cross-references | Intersheet references, for global labels | Yes. The first sheet and square of the frame, and how many more sheets, beside every label with room for it; on screen and in the PDF | Going there with a click |
| Lines and shapes on a sheet | Yes | Yes, also Béziers | Yes. Lines, arcs, circles, rectangles and polygons, with width, style, colour and fill set before or after. Corners are dragged, added and removed | Béziers and ellipses; the radius of a rectangle's corners |
| Texts and text boxes on a sheet | Yes | Yes | Yes. Several lines, typed where they stand. Height, bold and italic, also of labels; the alignment of texts; the line and fill of a box. Set before or after placing. Corners of a box are dragged | Fonts, colour and links of texts; the margins of a box |
| Pictures on a sheet | Yes, also linked files and SVG | Yes | Yes. PNG, JPEG, BMP and GIF, from a file, dropped on the window or pasted from another program. Size set before or after placing, or by dragging a corner. Turned and mirrored. In the PDF too | Other kinds of files; pictures on a board |
| Tables on a sheet | No; cells copied from Excel can be pasted | Yes | Yes. Rows, columns, sizes and lines set before or after placing. Cells are typed in with Tab, merged and filled; rows and columns are inserted, deleted and dragged | Saving a table as CSV, pasting one from a spreadsheet, copying single cells |
| Page size and title block | Yes, by templates | Yes, with its own editor for drawing sheets | Yes, for the board and each sheet: KiCad's sizes or one of your own, both ways round, title, revision, date, company and nine comments. A line can be put on all sheets at once | Drawing sheets of your own (`.kicad_wks`); the frame around the board in the window, which only the PDF has |
| Text variables of the project | Parameters and special strings | Yes | No. Those in a project are filled in | Editing them |
| Net class directives on a sheet | Yes, also over an area | Yes | No | Placing them |
| Lock and group on a sheet | Yes. Groups are called unions | Yes | No. On the board only | Both |
| Drag a track arc, round the corners of tracks | Dragging an arc; rounding afterwards unconfirmed | Fillet Tracks | Yes. Dragging an arc changes its radius, which can be typed as well; the corners between selected tracks or of a net are rounded at once | – |
| Dimensions on the board | Yes, also angles; they follow what they measure | Yes | Yes. Across or down, straight between two points, radius, leader and centre mark. Text, unit, decimals, arrows and layer can be changed, and the ends and the crossbar dragged. Saved as KiCad's own | Following the objects they were placed on, as Altium's can; the defaults in KiCad's board setup |
| Swap the places of two parts | Yes | Yes | No | All of it |
| Set the grid and drill origins | Grid; drill unconfirmed | Both | Yes. By a click or typed, with coordinates from the page, the grid or the drill origin | – |
| Remove unused pads, merge or subtract areas | Both | Both | No | Both |
| Zoom to a box or to the selection | Unconfirmed | Both | No. Fit and centre only | Both |
| Set how serious each check is | Yes | Yes | Yes. In Board setup, for the board and the schematic | – |
| Texts, lines and shapes on the board | Yes | Yes | Yes. On any layer, filled or not, with corners to drag | – |
| Mounting holes | Yes | Yes | Yes. Common screw sizes or a typed drill, plated or not | – |
| Copy, paste and nudge on the board | Yes | Yes | Yes. The arrow keys move by one grid step, or ten with Shift | – |
| Leave a part out of the assembly, the parts list or the board | Yes | Yes | Yes. Each by itself | – |
| Netlist for testing bare boards | Yes | Yes | Yes. IPC-D-356 | – |
| Printing | Yes | Yes | Yes. On macOS with the system's window; elsewhere the PDF opens | A print window on Windows and Linux |
| Unsaved work after a crash | Yes | Yes | Yes. A copy is kept, to restore or discard at the next start | – |
| Go through the parts list to fit a board by hand | Unconfirmed | With plugins | Yes. Line by line and one side at a time, with each part lit on the board and ticked off | – |

## 12. Assistant and agents

Read on 2026-12-27 in what each maker publishes, the agent studio on 2026-12-28, and not tried side by side. The other tools are given by kind: a design suite in the browser, a studio in the browser that the user's own agent can design boards in (the "agent studio", still marked as a beta), a service that lays out boards, an open-source editor for KiCad files, a workspace for agents beside KiCad, and an add-on that lets agents drive a desktop suite. "Not stated" means their documents don't say.

| Capability | Altium | KiCad | Other tools with agents | Kestrel | Still missing |
|---|---|---|---|---|---|
| Assistant in the window that knows the open design | No. An agent outside it connects by MCP. Altium's pages disagree on whether that is out yet | No | Browser suite, agent studio, open-source editor, workspace | Yes | – |
| Whose AI account | The user's own | – | Workspace and open-source editor start the user's own agents. Browser suite: a choice of models, own account not stated. Agent studio: the user's own agent on a plan that counts boards, or the studio's on credits, with a choice of models not stated | Yes. The user's own Claude, ChatGPT or Google account, by Claude Code, Codex or Antigravity, with any of their models. Can be changed between two answers | Other agents |
| Changes the schematic | Experimental, off by default | No | All but the layout service | Yes. It says what is joined, and an engine draws it in framed blocks. The notes in each block say why a value was chosen, with the calculation and the page of the datasheet: [SCHEMATIC_STYLE.md](SCHEMATIC_STYLE.md) | Buses; pins on the boxes of further sheets |
| Places and routes the board | No | No | Browser suite, layout service, agent studio. Open-source editor routes, placing not stated | Yes. It places parts and draws the copper that matters itself, a second agent reviews the layout from pictures, and the engines the user has too do the rest. It marks up the silkscreen | Names of the blocks on the silkscreen, tracks spread evenly: [LAYOUT_STYLE.md](LAYOUT_STYLE.md) |
| A board from a written brief | Not stated | No | Browser suite. Agent studio, on two to twelve layers. The add-on in a demonstration | Yes. In an empty project, on two to eight layers | Factory files as the last stage; starting in a project that has something in it |
| Asks, and agrees on a plan first | Not stated | No | Browser suite. Agent studio: its own agent waits for approval after each of six steps, or goes through them by itself if told to | Yes. It stops after each stage unless told not to. Later on it asks for what it needs to know, and for a datasheet that it can't get | – |
| Reads datasheets | To make and check symbols | No | Browser suite, add-on. Agent studio, naming the page not stated | Yes. Values name the page they are from | Scanned pages |
| Makes parts from datasheets | Symbols | No | Browser suite. Agent studio: symbols and footprints, 3D models not stated | Yes. Symbols, footprints and 3D models, shown with their pages before they are accepted | A second reading to compare with |
| Shows its work before it counts | Not stated | No | Open-source editor asks for each change. Browser suite restores the whole project. Agent studio: changes are made, then approved step by step; versions can be compared and brought back, and its own agent's changes put back one by one | Yes. On a copy, with errors, voltage drop and heat before and after, to accept or reject as one. Before that it looks at pictures of its sheets and board, and mends what reads or lies badly | Accepting single changes |
| Simulates its own work | Not stated | No | Browser suite: voltage drop. Open-source editor: SPICE. Agent studio: SPICE, voltage drop, heat, signals and an estimate of emissions, each problem with its fix | Yes. Voltage drop and heat, with pictures of where the current is densest and the board warmest; SPICE of the schematic, with sweeps, Monte Carlo and worst case | Signals |
| Several layouts to choose from | No | No | Layout service. Agent studio: only branches to try another layout on | Partly. Placing routes up to six briefly and takes the easiest by itself | Seeing them side by side and choosing |
| Several jobs side by side | Not stated | No | Workspace. Agent studio: not stated | No. One conversation at a time; earlier ones are kept | All of it |
| Decisions kept with the project | Not stated | No | Agent studio says what each part, net and block is there for; a list of decisions not stated. Others: not stated | Partly. The sources of loads and layout needs are | A list of what was decided and why, which can be changed later |
| Factory files and ordering by the agent | No | No | Browser suite. Agent studio: files only, the user orders from the factory | No. The user exports the files | Files; ordering |
| Outside agents can drive it | MCP, see above | Through its API, by add-ons | Browser suite, open-source editor. Agent studio, by MCP | No | An MCP server or a command line |
| Published results | None found | – | Open-source editor: eight tasks of its own, one run each. Agent studio: one board timed with and without it, 21 and 102 minutes, by its own test; neither the board nor how the results were judged is given | No. Trials with KiCad's checks as the judge, on briefs of our own | A run of PCB Gym, where the best published is 32.1 %: [ASSISTANT.md](ASSISTANT.md#how-its-measured) |

So the browser suite is the one to beat. Its agent covers as much of the way from a brief to an order, and ends with files and ordering, which ours doesn't.

The agent studio comes close behind. It goes from a brief to factory files as well, on the user's own agent if they like, so working on the user's own account no longer sets ours apart. It tests more than ours does, and makes the case and the firmware too. But it imports a KiCad project and exports a new one, while ours works in KiCad's own files. An open board is also worked on at its maker's servers, though its desktop app can route on the user's own computer.

Ours shows the errors, voltage drop and heat before anything counts. Whose boards are better isn't known, as nobody has measured them on the same task.

## Sources

**Altium Designer**
- Workspace: [panels](https://www.altium.com/documentation/altium-designer/working-with-panels), [customisation](https://www.altium.com/documentation/altium-designer/configuration-customization), [system preferences](https://www.altium.com/documentation/altium-designer/preferences/system), [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors), [split view and cross-select](https://www.altium.com/documentation/altium-designer/sch-pcb/cross-probing-selecting), [navigation](https://www.altium.com/documentation/altium-designer/navigating-document)
- Display: [view of the PCB](https://www.altium.com/documentation/altium-designer/pcb/your-view-of-the-board), [Board Insight](https://www.altium.com/documentation/altium-designer/pcb/board-insight-system), [net colours](https://www.altium.com/documentation/altium-designer/sch-pcb/using-net-highlight-color), [selection](https://www.altium.com/documentation/altium-designer/design-object-selection), [find similar](https://www.altium.com/documentation/altium-designer/find-similar-objects-tools)
- 3D: [3D view](https://www.altium.com/documentation/altium-designer/pcb/3d-view), [3D bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies), [collision checks](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies/additional-tools), [measuring](https://www.altium.com/documentation/altium-designer/pcb/measuring-distances), [rigid-flex](https://www.altium.com/documentation/altium-designer/pcb/rigid-flex-design), [mechanical data](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export), [3D PDF](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/pdf3d-file), [3D video](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/3d-pcb-video)
- Routing: [interactive](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), [ActiveRoute](https://www.altium.com/documentation/altium-designer/pcb/routing/activeroute), [Situs](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter), [pairs](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/interactively-routing-differential-pairs), [length tuning](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/length-tuning), [xSignals](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/xsignals), [pin-package delay](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/xsignals/pin-package-delay), [stitching](https://www.altium.com/documentation/altium-designer/pcb/via-stitching-via-shielding), [teardrops](https://www.altium.com/documentation/altium-designer/pcb/removing-unused-pads-adding-teardrops), [via types](https://www.altium.com/documentation/altium-designer/pcb/blind-buried-micro-vias), [swapping](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts)
- Part names: [component text position](https://altium.com/documentation/altium-designer/pcb-dlg-autopositioncomponent-text-position-ad)
- Placement and copper: [placing](https://www.altium.com/documentation/altium-designer/pcb/placing-components/advanced-tools), [editing](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques), [grids and guides](https://www.altium.com/documentation/altium-designer/pcb/grids-guides), [rooms](https://www.altium.com/documentation/altium-designer/pcb/rooms), [layout replication](https://www.altium.com/documentation/altium-designer/pcb/layout-replication), [polygons](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons), [planes](https://www.altium.com/documentation/altium-designer/pcb/internal-power-split-planes), [keep-outs](https://www.altium.com/documentation/altium-designer/pcb/object-specific-keepouts), [unions](https://www.altium.com/documentation/altium-designer/pcb/unions)
- Rules and stackup: [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager), [design rules](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules), [electrical rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/electrical), [high-speed rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/high-speed), [placement rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/placement), [checks](https://www.altium.com/documentation/altium-designer/pcb/drc), [violations](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations), [layer stack](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack), [test points](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints)
- Schematic and data: [multi-channel](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design), [buses and harnesses](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses), [reuse](https://www.altium.com/documentation/altium-designer/schematic/design-reuse), [validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation), [annotation](https://www.altium.com/documentation/altium-designer/schematic/annotating-design-components), [variants](https://www.altium.com/documentation/altium-designer/design-variants), [synchronisation](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized), [libraries](https://www.altium.com/documentation/altium-designer/components-libraries), [ActiveBOM](https://www.altium.com/documentation/altium-designer/activebom), [BOM reports](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/bom-report-manager)
- Outputs and teamwork: [output jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs), [fabrication data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data), [assembly data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/assembly-data), [release](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release), [CAM editor](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/cam), [Draftsman](https://www.altium.com/documentation/altium-designer/draftsman), [panelisation](https://www.altium.com/documentation/altium-designer/pcb/board-panelization), [circuit simulation](https://www.altium.com/documentation/altium-designer/circuit-simulation), [signal integrity](https://www.altium.com/documentation/altium-designer/analyzing-pcb/si-analysis/si-analyzer-altium), [power analysis](https://www.altium.com/documentation/altium-designer/analyzing-pcb/pi-analysis/power-analyzer-keysight), [version control](https://www.altium.com/documentation/altium-designer/using-external-version-control), [history](https://www.altium.com/documentation/altium-designer/project-history), [comments](https://www.altium.com/documentation/altium-designer/document-commenting), [presence](https://www.altium.com/documentation/altium-designer/collaborators-visualization-conflict-prevention), [board merge](https://www.altium.com/documentation/altium-designer/pcb/codesign), [scripting](https://www.altium.com/documentation/altium-designer/scripting), [import and export](https://www.altium.com/documentation/altium-designer/design-tools-interfacing), [multi-board](https://www.altium.com/documentation/altium-designer/multi-board-design/physical-assembly), [harness](https://www.altium.com/documentation/altium-designer/harness-design), [release notes and version](https://www.altium.com/documentation/altium-designer/new)
- Everyday editing: [schematic techniques](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques), [schematic shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors), [texts](https://www.altium.com/documentation/altium-designer/schematic/text-objects), [images](https://www.altium.com/documentation/altium-designer/schematic-image?amp=&version=21), [the page](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document), [directives](https://www.altium.com/documentation/altium-designer/schematic/directives), [unions on a sheet](https://www.altium.com/documentation/altium-designer/sch-cmd-manageunionsmanageunions-ad), [tracks and arcs](https://www.altium.com/documentation/altium-designer/pcb/tracks-arcs), [dimensions](https://www.altium.com/documentation/altium-designer/pcb/including-design-details), [combining polygons](https://www.altium.com/documentation/altium-designer/pcb/editing-polygonal-shaped-design-objects)
- Agents: [MCP server of Altium Designer](https://www.altium.com/documentation/altium-developer-center/altium-designer/mcp), [of Altium 365](https://www.altium.com/documentation/altium-developer-center/altium-365/mcp), [what the developer page calls coming soon](https://developer.altium.com/)

**KiCad**
- Part names: [open request](https://gitlab.com/kicad/code/kicad/-/issues/11392)
- [PCB editor manual 10.0, with the 3D viewer](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html), [schematic manual 10.0](https://docs.kicad.org/10.0/en/eeschema/eeschema.html), [project manager manual 10.0](https://docs.kicad.org/10.0/en/kicad/kicad.html), [command line 10.0](https://docs.kicad.org/10.0/en/cli/cli.html)
- [Panel settings in the source reference](https://docs.kicad.org/doxygen/structPCBNEW__SETTINGS_1_1AUI__PANELS.html), used only for floating and docked sizes
- [KiCad 10 release](https://www.kicad.org/blog/2026/03/Version-10.0.0-Released/), [KiCad 11 RC1](https://www.kicad.org/blog/2026/12/KiCad-Version-11.0.0-Release-Candidate-1-Available/), [developers' v11 feature thread](https://forum.kicad.info/t/post-v10-new-features-and-development-news/66611)
