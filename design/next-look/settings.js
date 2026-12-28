// Every page of Settings and Board setup: what is on it, and which drawing goes with it.
'use strict';
/* A row: [key, name, kind, choices or range, more]. Kinds: seg, tiles, switch, slider, num, list, ticks, note, text. */
const V = {
  unit: 'mm', boardGrid: 0.1, measuredFrom: 'page', symbolGrid: 1.27, updates: true, mode: 'System', scheme: 'Graphite', lessMotion: false,
  layout: 'Standard', compact: false, stack: false, toolNames: true, fold: true, byView: false, panels: { Design: true, Properties: true, Simulation: true, History: true, Versions: true, Assistant: true, Tables: false }, boardTools: { Select: true, Route: true, Via: true, Copper: true, Part: true, Draw: true, Measure: true }, sheetTools: { Select: true, Wire: true, Label: true, Part: true, Power: true, 'No-connect': true, Sheet: true, Draw: true }, tables: { Checks: true, List: true, 'Bill of materials': true, Nets: true, Tracks: true, Vias: true, 'Copper areas': true, Holes: true, 'Test points': true, Changes: true }, foot: { 'Errors and warnings': true, 'Left to route': true, Variant: true, 'Pointer position': true, Grid: true, Units: true, Zoom: true },
  symbols: 'drawn', letters: false, wireCorners: '90', wireGap: 2.54, netColours: 'copper', netStyle: 'checks', netFar: 'solid', otherLayers: 'dim', dimmed: 26, through: false, front: 60, areaFill: 86, refill: true, boardOutline: 'box', powerColours: true, areaCorners: '45', fillShapes: true, holeSize: 'M3', holeKind: 'plain',
  obstacles: 'around', trackCorners: '45', follow: true, viaKind: 'through', shade: 'near', shadeStrength: 55, hud: true, ahead: true, gauge: true, bends: 'accordion', tuned: 'length', wheel: 'zoom', wheelUp: 'in', trackpad: 'pan', zoomSpeed: 50, keySet: 'altium', useAssistant: true, agent: 'Claude Code', stops: true, privateP: false, web: true,
  symmetric: true, maskColour: 'Blue', ordered: '1.6', stackT: B.stackup.filter(s => s.t >= 0.03).map(s => s.t), zW: 0.18, zH: 0.1, zOhm: 50, spans: { through: true, blind: false, buried: false, micro: false }, aspect: 10, stacked: 2, inPad: 'filled', padForm: 'square',
  classes: [...B.classes.map(c => ({ name: c.name, clearance: c.clearance, width: c.width, via: 0.45, drill: 0.2, dpw: c.dpw || 0.2, dpg: c.dpg || 0.25 })), { name: 'Power', clearance: 0.2, width: 0.4, via: 0.6, drill: 0.3, dpw: 0.2, dpg: 0.25 }, { name: 'RF', clearance: 0.25, width: 0.18, via: 0.45, drill: 0.2, dpw: 0.2, dpg: 0.25 }], pick: 1, between: {}, pairPick: [0, 1],
  ra: { tracks: false, vias: false, pads: true, areas: false, parts: true }, lenMin: 16, lenTarget: 18, lenMax: 20, pairGap: 0.203, uncoupled: 2.5, skew: 0.15, viaCount: 2, limits: { clearance: 0.1, track: 0.1, via: 0.35, ring: 0.05, hole: 0.2, holeHole: 0.2, holeCu: 0.2, edge: 0.127 }, maker: 'None',
  gaps: true, changes: true, crosstalk: true, retDist: 5.08, xtalk: 1, rise: 50, everyNet: false, apart: true, clearParts: true, tpGap: 2.54, tpPart: 1.27, checkSet: 'Board', severity: {},
};
const FIRST = JSON.parse(JSON.stringify(V));
/** Reads or writes a value by its path, such as limits.via. */
const read = k => k.split('.').reduce((o, p) => o?.[p], V), write = (k, v) => { const p = k.split('.'), last = p.pop(); p.reduce((o, q) => o[q], V)[last] = v; };
const usual = k => k.split('.').reduce((o, p) => o?.[p], FIRST);
const three = (...l) => l.map(s => [s, s]);
const LAYOUTS = { Standard: { panels: 2 }, 'Two sides': { left: true, panels: 2 }, Routing: { panels: 1 }, Review: { panels: 2, bottom: true }, Focus: { right: false } };
const PAGES = [
  { id: 'general', of: 'app', name: 'General', groups: [
    { name: 'Units', pic: PIC.units, rows: [['unit', 'Units', 'seg', three('mm', 'mil')]] },
    { name: 'Grid', pic: PIC.grid, rows: [['boardGrid', 'Board grid', 'list', [0.05, 0.1, 0.25, 0.5, 1.27].map(v => [v, v + ' mm'])]] },
    { name: 'Coordinates', pic: PIC.origin, rows: [['measuredFrom', 'Coordinates from', 'list', [['page', 'Page corner'], ['grid', 'Grid origin'], ['drill', 'Drill origin']]]] },
    { name: 'Symbol grid', pic: PIC.symbolGrid, rows: [['symbolGrid', 'Symbol grid', 'list', [0.25, 0.635, 1.27, 2.54].map(v => [v, v + ' mm'])]] },
    { name: 'Updates and files', rows: [['updates', 'Check for updates at startup', 'switch'], ['', 'Settings file', 'button', 'Show in folder']] }] },
  { id: 'appearance', of: 'app', name: 'Appearance', groups: [
    { name: 'Theme', pic: PIC.theme, rows: [['mode', 'Mode', 'seg', three('System', 'Dark', 'Light')], ['scheme', 'Scheme', 'swatch', Object.entries(SCHEMES).map(([n, s]) => [n, n, s[2]])]] },
    { name: 'Motion', pic: PIC.motion, rows: [['lessMotion', 'Less motion', 'switch']] },
    { name: 'Layer colours', pic: PIC.layers, rows: [['', '', 'layers']] }] },
  { id: 'window', of: 'app', name: 'Window', groups: [
    { name: 'Layout', wide: true, rows: [['layout', 'Layout', 'tiles', Object.keys(LAYOUTS).map(n => [n, n, () => mini(LAYOUTS[n]).replace('class="pic"', 'class="pic mini"')])]] },
    { name: 'Arrangement', pic: v => mini({ compact: v.compact, two: true, stack: v.stack, names: v.toolNames, tools: 6, panels: 2, hot: { compact: 'p0', toolNames: 'tools' }[HOT] }), rows: [['compact', 'Row height', 'seg', [[false, 'Comfortable'], [true, 'Compact']]], ['stack', 'Two drawings', 'seg', [[false, 'Side by side'], [true, 'Stacked']]], ['toolNames', 'Names in the toolbar', 'switch'], ['fold', 'Fold panels to make room', 'switch'], ['byView', 'Separate layout per view', 'switch']] },
    { name: 'Panels', pic: v => mini({ panels: Math.max(1, Object.entries(v.panels).filter(([k, on]) => on && k !== 'Tables').length), right: Object.entries(v.panels).some(([k, on]) => on && k !== 'Tables'), bottom: v.panels.Tables, compact: true, hot: HOT?.startsWith('panels.') ? (HOT === 'panels.Tables' ? 'bottom' : 'p' + Math.max(0, Object.keys(v.panels).filter(k => v.panels[k]).indexOf(HOT.slice(7)))) : '' }), rows: [['panels', '', 'ticks']] },
    { name: 'Board tools', pic: v => mini({ tools: Object.values(v.boardTools).filter(Boolean).length, hot: 'tools', names: true }), rows: [['boardTools', '', 'ticks']] },
    { name: 'Schematic tools', pic: v => mini({ tools: Object.values(v.sheetTools).filter(Boolean).length, hot: 'tools' }), rows: [['sheetTools', '', 'ticks']] },
    { name: 'Tables', pic: () => mini({ bottom: true, hot: 'bottom' }), rows: [['tables', '', 'ticks']] },
    { name: 'Foot of the window', pic: v => mini({ hot: 'foot', foot: Object.values(v.foot).filter(Boolean).length * 43 }), rows: [['foot', '', 'ticks']] }] },
  { id: 'schematic', of: 'app', name: 'Schematic', groups: [
    { name: 'Symbols', pic: PIC.symbolStyle, rows: [['symbols', 'Symbols', 'seg', [['drawn', 'As drawn'], ['european', 'European'], ['american', 'US']], "Your files aren't changed."]] },
    { name: 'Lettering', pic: PIC.letters, rows: [['letters', "KiCad's lettering", 'switch']] },
    { name: 'Wires and buses', pic: PIC.wires, rows: [['wireCorners', 'Corners', 'seg', [['45', '45°'], ['90', '90°'], ['free', 'Any angle']]]] },
    { name: 'Power and ground', isNew: true, pic: PIC.power, rows: [['powerColours', 'In their own colours', 'switch', , 'When off, they look like any other wire.']] },
    { name: 'Break wire', pic: PIC.gap, rows: [['wireGap', 'Gap of Break wire', 'list', [1.27, 2.54, 5.08].map(v => [v, v + ' mm'])]] }] },
  { id: 'board', of: 'app', name: 'Board', groups: [
    { name: 'Layers', pic: PIC.others, rows: [['otherLayers', 'Other layers', 'seg', [['show', 'Show'], ['dim', 'Dim'], ['grey', 'Grey', 1], ['mono', 'Mono', 1], ['hide', 'Hide']]], ['dimmed', 'Strength of dimmed layers', 'slider', [5, 100, '%']], ['through', 'See through the current layer', 'switch', , 'No effect while other layers are hidden.', 1], ['front', 'Strength of the current layer', 'slider', [20, 100, '%'], 'Used when See through is on.', 1]] },
    { name: 'Net colours', pic: PIC.netcol, rows: [['netColours', 'Net colours', 'seg', [['copper', 'All copper'], ['ratsnest', 'Ratsnest'], ['off', 'Off']]]] },
    { name: 'Net colour style', isNew: true, pic: PIC.netfar, rows: [['netStyle', 'Style', 'tiles', [['solid', 'Solid'], ['checks', 'Checks'], ['stripes', 'Stripes'], ['outline', 'Outline'], ['centre', 'Centre line']].map(([k, n]) => [k, n, () => PIC.netstyle(k)])], ['netFar', 'When zoomed out', 'seg', [['solid', 'Turn solid'], ['same', 'Keep the style']]]] },
    { name: 'Copper areas', pic: PIC.refill, rows: [['refill', 'Refill after each edit', 'switch'], ['areaFill', 'Strength of areas', 'slider', [10, 100, '%'], '', 1]] },
    { name: 'Board outline', pic: PIC.outline, rows: [['boardOutline', 'Board outline', 'list', [['box', 'Rectangle'], ['45', 'Lines at 45°'], ['90', 'Lines at 90°'], ['free', 'Lines at any angle'], ['arcs', 'Lines and arcs']]]] },
    { name: 'New areas and shapes', pic: PIC.area, rows: [['areaCorners', 'Corners of areas and lines', 'seg', [['45', '45°'], ['90', '90°'], ['free', 'Any angle']]], ['fillShapes', 'Fill new shapes', 'switch']] },
    { name: 'Mounting holes', pic: PIC.hole, rows: [['holeSize', 'Mounting hole for', 'seg', three('M2', 'M2.5', 'M3', 'M4')], ['holeKind', 'Mounting hole type', 'seg', [['plain', 'Not plated'], ['plated', 'Plated'], ['ring', 'Annular ring']]]] }] },
  { id: 'routing', of: 'app', name: 'Routing', groups: [
    { name: 'While you route', isNew: true, pic: PIC.shade, rows: [['shade', 'Clearance shading', 'seg', [['off', 'Off'], ['near', 'Near the pointer'], ['all', 'Whole view']]], ['shadeStrength', 'Strength of shading', 'slider', [10, 100, '%']], ['ahead', 'Look-ahead', 'switch']] },
    { name: 'Heads-up display', isNew: true, pic: PIC.hud, rows: [['hud', 'Heads-up display', 'switch'], ['gauge', 'Length gauge', 'switch']] },
    { name: 'Tracks', wide: true, rows: [['obstacles', 'At obstacles', 'tiles', [['around', 'Walk around'], ['push', 'Push aside'], ['stop', 'Stop at them'], ['mark', 'Mark clashes']].map(([k, n]) => [k, n, () => PIC.obstacle(k)])], ['trackCorners', 'Corners', 'tiles', [['45', '45°'], ['round', 'Rounded'], ['90', '90°'], ['free', 'Any angle']].map(([k, n]) => [k, n, () => PIC.corner(k)])]] },
    { name: 'Moving parts', pic: PIC.follow, rows: [['follow', 'Move tracks with parts', 'switch']] },
    { name: 'Vias', wide: true, rows: [['viaKind', 'New vias', 'tiles', [['through', 'Through the board'], ['between', 'Between the layers'], ['micro', 'Microvia']].map(([k, n]) => [k, n, () => PIC.span(k)])]] },
    { name: 'Length tuning', wide: true, rows: [['bends', 'Bends', 'tiles', [['accordion', 'Accordion'], ['trombone', 'Trombone'], ['sawtooth', 'Sawtooth']].map(([k, n]) => [k, n, () => PIC.bend(k)])], ['tuned', 'On a pair, tune', 'tiles', [['length', 'Length'], ['skew', 'Skew']].map(([k, n]) => [k, n, () => PIC.pairtune(k)])]] }] },
  { id: 'pointing', of: 'app', name: 'Mouse and trackpad', groups: [
    { name: 'Mouse', pic: PIC.mouse, rows: [['wheel', 'Wheel', 'seg', [['zoom', 'Zoom'], ['pan', 'Pan']], 'With Ctrl held it always zooms. With Shift it pans sideways.'], ['wheelUp', 'Wheel up', 'seg', [['in', 'Zooms in'], ['out', 'Zooms out']]]] },
    { name: 'Trackpad', pic: PIC.pad2, rows: [['trackpad', 'Two fingers', 'seg', [['pan', 'Pan'], ['zoom', 'Zoom']]]] },
    { name: 'Both', pic: PIC.speed, rows: [['zoomSpeed', 'Zoom speed', 'slider', [0, 100, '%']]] }] },
  { id: 'shortcuts', of: 'app', name: 'Shortcuts', groups: [
    { name: 'Shortcuts from', pic: PIC.keys, rows: [['keySet', 'Shortcuts from', 'seg', [['altium', 'Altium Designer'], ['orcad', 'OrCAD'], ['kicad', 'KiCad']]]] },
    { name: 'While routing', wide: true, rows: [['', '', 'keys']] }] },
  { id: 'assistant', of: 'app', name: 'Assistant', groups: [
    { name: 'Assistant', rows: [['useAssistant', 'Use the assistant', 'switch', , 'When off, it has no panel, and nothing runs or is sent.'], ['agent', 'Runs on', 'seg', three('Claude Code', 'Codex', 'Antigravity')], ['', 'Conversations', 'button', 'Show in folder'], ['', 'Datasheets', 'button', 'Show in folder']] },
    { name: 'Answers', pic: PIC.stages, rows: [['stops', 'Stop after each stage', 'switch', , 'You look at the circuit, the placement and the routing before it goes on.']] },
    { name: 'This project', pic: PIC.privacy, rows: [['privateP', 'Keep this project private', 'switch'], ['web', 'Fetch datasheets from the web', 'switch']] }] },

  { id: 'stack', of: 'board', name: 'Layer stack', groups: [
    { name: 'Layers', pic: v => { const L = B.stackup.filter(s => s.t >= 0.03); let c = -1; return PIC.stack({ stack: L.map((s, i) => ({ t: v.stackT[i], cu: s.type === 'copper', core: s.type === 'core', n: s.name, col: s.type === 'copper' ? lookOf('next').copper[++c] : '' })) }); }, rows: [['symmetric', 'Keep symmetric', 'switch'], ['', '', 'stackrows']] },
    { name: 'Impedance', pic: PIC.impedance, ondraw: ['zW', 'zH'], rows: [['zW', 'Track width', 'num', 'mm'], ['zH', 'Height above plane', 'num', 'mm'], ['', 'Impedance', 'z0']] },
    { name: 'Via spans', pic: PIC.spans, rows: [['spans', '', 'ticks', { through: 'Through, 1 to 8', blind: 'Blind, 1 to 3', buried: 'Buried, 2 to 7', micro: 'Microvia, 1 to 2' }]] },
    { name: 'Via rules', pic: PIC.aspect, rows: [['aspect', 'Aspect ratio at most', 'num', ':1'], ['stacked', 'Max stacked microvias', 'num', '']] },
    { name: 'Via-in-pad', wide: true, rows: [['inPad', 'Via-in-pad', 'tiles', [['allowed', 'Allowed'], ['filled', 'Filled and capped'], ['refused', 'Refused']].map(([k, n]) => [k, n, () => PIC.inpad(k)])]] },
    { name: 'Pad corners', isNew: true, wide: true, rows: [['padForm', 'Pad corners', 'tiles', [['footprint', 'As in the footprint'], ['slight', 'Rounded by 10%'], ['square', 'Square']].map(([k, n]) => [k, n, () => PIC.padform(k)]), 'This changes the copper and the solder paste of every rectangular pad on the board.']] }] },
  { id: 'classes', of: 'board', name: 'Net classes', groups: [
    { name: 'Class', pic: PIC.klass, big: true, ondraw: 'classes', rows: [['', '', 'classes']] }] },
  { id: 'between', of: 'board', name: 'Between classes', groups: [
    { name: 'Clearance between classes', pic: v => PIC.between(v), big: true, rows: [['', '', 'matrix']] }] },
  { id: 'areas', of: 'board', name: 'Rule areas', groups: [
    { name: 'Antenna keepout', pic: PIC.area2, rows: [['ra', '', 'ticks', { tracks: 'Tracks allowed', vias: 'Vias allowed', pads: 'Pads allowed', areas: 'Copper areas allowed', parts: 'Parts allowed' }]] }] },
  { id: 'pairs', of: 'board', name: 'Length and pairs', groups: [
    { name: 'Length', pic: PIC.length, ondraw: ['lenMin', 'lenTarget', 'lenMax'], rows: [['lenMin', 'Shortest', 'num', 'mm'], ['lenTarget', 'Target', 'num', 'mm'], ['lenMax', 'Longest', 'num', 'mm'], ['viaCount', 'Vias at most', 'num', '']] },
    { name: 'Differential pair', pic: PIC.pair, ondraw: ['pairGap', 'uncoupled', 'skew'], rows: [['pairGap', 'Pair gap', 'num', 'mm'], ['uncoupled', 'Uncoupled at most', 'num', 'mm'], ['skew', 'Skew at most', 'num', 'mm']] }] },
  { id: 'limits', of: 'board', name: 'Board limits', groups: [
    { name: 'Least figures', pic: PIC.limits, big: true, ondraw: 'limits', rows: [['maker', 'From a board maker', 'list', [['None', 'Own figures'], ['JLCPCB', 'JLCPCB'], ['Multi-CB', 'Multi-CB'], ['AISLER', 'AISLER ENIG']]], ...[['clearance', 'Clearance'], ['track', 'Track width'], ['via', 'Via size'], ['ring', 'Annular ring'], ['hole', 'Hole'], ['holeHole', 'Hole to hole'], ['holeCu', 'Hole to copper'], ['edge', 'Copper to edge']].map(([k, n]) => ['limits.' + k, n, 'num', 'mm'])] }] },
  { id: 'signals', of: 'board', name: 'Signal checks', groups: [
    { name: 'Gaps in planes', pic: PIC.plane, rows: [['gaps', 'Tracks crossing a gap in their plane', 'switch']] },
    { name: 'Return path', pic: PIC.retvia, ondraw: ['retDist'], rows: [['changes', 'Layer changes without a nearby return path', 'switch'], ['retDist', 'Return via or capacitor within', 'num', 'mm']] },
    { name: 'Crosstalk', pic: PIC.xtalk, ondraw: ['xtalk'], rows: [['crosstalk', 'Crosstalk from neighbouring nets', 'switch'], ['xtalk', 'Max crosstalk', 'num', '%']] },
    { name: 'Rise time', pic: PIC.rise, ondraw: ['rise'], rows: [['rise', 'Fastest rise time', 'num', 'ps']] }] },
  { id: 'testing', of: 'board', name: 'Test points', groups: [
    { name: 'Test points', pic: PIC.testp, big: true, ondraw: ['tpGap', 'tpPart'], rows: [['everyNet', 'Every net needs a test point', 'switch'], ['apart', 'Test point spacing', 'switch'], ['clearParts', 'Test point clearance to parts', 'switch'], ['tpGap', 'Spacing, centre to centre', 'num', 'mm'], ['tpPart', 'Test point to part', 'num', 'mm']] }] },
  { id: 'severity', of: 'board', name: 'Check severity', groups: [{ name: '', rows: [['', '', 'severity']] }] },
];
const MAKERS = { JLCPCB: [0.09, 0.09, 0.45, 0.05, 0.2, 0.2, 0.2, 0.2], 'Multi-CB': [0.1, 0.1, 0.4, 0.1, 0.2, null, 0.2, 0.2], AISLER: [0.1, 0.1, 0.45, 0.1, 0.2, 0.3, 0.25, 0.3] };
const LIMIT_KEYS = ['clearance', 'track', 'via', 'ring', 'hole', 'holeHole', 'holeCu', 'edge'];
const ROUTING_KEYS = { altium: [['Flip the corner', 'Space'], ['Next corner or bend style', 'Shift+Space'], ['Add via to next layer', '*'], ['Next track width', '3'], ['Next obstacle mode', 'Shift+R'], ['Undo last corner', 'Backspace'], ['Finish track automatically', 'Ctrl+Enter'], ['Track options', 'Tab'], ['Clearance shading', 'Ctrl+W', 1], ['Look-ahead', '1', 1], ['Length gauge', 'Shift+G', 1], ['Heads-up display', 'Shift+H', 1]] };
ROUTING_KEYS.orcad = ROUTING_KEYS.altium; ROUTING_KEYS.kicad = ROUTING_KEYS.altium.map(([n, k, x]) => [n, { Space: '/', 'Shift+Space': 'Ctrl+/', '*': 'V', 3: 'W', 'Ctrl+Enter': 'F' }[k] || k, x]);
/* name, mark, usual severity: E, W or O */
const CHECK_LIST = {
  Board: [['Electrical', 'Unconnected items,open,E|Short circuit,cross,E|Tracks crossing,cross,E|Copper clearance,gap,E|Creepage distance,gap,E|Via connected on fewer than two layers,via,W|Dangling track,open,W|Not enough thermal relief spokes,area,E|Isolated copper in zone,area,W|Overlapping zones with the same priority,area,E'],
    ['Manufacturing', 'Copper too close to board edge,edge,E|Hole too close to copper,gap,E|Holes too close together,holes,W|Holes in the same position,holes,W|Hole size out of range,via,E|Microvia hole size out of range,via,E|Via diameter out of range,via,E|Annular ring out of range,via,E|Via span not allowed,via,E|Via-in-pad not allowed,pad,E|No thermal vias in exposed pad,pad,W|Too many stacked microvias,via,E|Via aspect ratio too high,via,E|Invalid back drill,via,E|Track connects to a via at a removed ring,via,E|Track width out of range,width,E|Neck-down too long,width,E|Track angle out of range,width,E|Track segment length out of range,width,E|Track not centred on via,via,O|Copper connection too narrow,width,W|Copper sliver,area,W|Solder mask opening exposes two nets,pad,E|Board outline not closed,edge,E|Item on a disabled copper layer,plane,E|Item not allowed here,area,E'],
    ['Parts', "Courtyards overlap,part,E|Missing courtyard,part,O|Courtyard outline not closed,part,E|Plated hole inside another courtyard,part,E|Unplated hole inside another courtyard,part,E|Questionable pad settings,pad,W|Through-hole pad without a hole,pad,E|Footprint error,part,E|Footprint type doesn't match its pads,part,O|Footprint not found in library,lib,W|Footprint differs from library,lib,W|Net without a test point,pad,W|Test points too close together,holes,W|Test point too close to a part,part,W"],
    ['Match with the schematic', "Symbol without a footprint,sch,W|Footprint without a symbol,sch,W|Duplicate footprints for one symbol,part,W|Pad net differs from schematic,sch,W|Footprint settings differ from symbol,sch,W|Footprint fields differ from symbol,sch,W|Footprint doesn't match symbol filters,sch,O"],
    ['Signals', 'Net length out of range,len,E|Length mismatch (skew) out of range,pair,E|Via count out of range,via,E|Differential pair gap out of range,pair,E|Differential pair uncoupled for too long,pair,E|Net class uses a missing tuning profile,len,W|Track crosses a gap in its plane,plane,W|No nearby return path at layer change,plane,W|Crosstalk over the limit,gap,W'],
    ['Texts and silkscreen', "Silkscreen clearance,text,W|Silkscreen clipped by solder mask,text,W|Silkscreen clipped by board edge,edge,W|Text height out of range,text,W|Text thickness out of range,text,W|Mirrored text on front layer,text,W|Text on back layer isn't mirrored,text,W|Text on the board outline layer,edge,E|Unknown text variable,text,E"]],
  Schematic: [['Pins', 'Pin not connected,open,E|Input not driven,sch,E|Power input not driven,sch,E|Conflicting pin types,sch,W|No-connect mark on a connected pin,sch,W|Dangling no-connect mark,open,W|Ground pin not on ground,sch,W|Diode from supply to ground,sch,E|Same pin number on different nets,sch,E|Invalid stacked pin number,sch,W'],
    ['Wires, labels and buses', "Unconnected label,open,E|Label connected to only one pin,open,W|Global label used once,note,O|Local and global label share a name,note,W|Local and global power symbol share a name,note,W|Unconnected wire,open,E|Dangling wire end,open,W|Pin or wire end off grid,open,W|Four-way junction,cross,O|Label connects multiple wires,cross,W|Net has multiple names,note,W|Connected buses have no nets in common,cross,E|Bus connected to a wire,cross,E|Net isn't part of the bus,cross,W|Labels differ only in case,note,W|Power symbols differ only in case,note,W|Label and power symbol differ only in case,note,W"],
    ['Parts and sheets', "Part not numbered,part,E|Duplicate reference,part,E|Units have different values,part,E|Units have different footprints,part,E|Shared pin on different nets,sch,E|Symbol doesn't have this unit,part,E|Unit not placed,part,W|Unplaced unit has input pins,part,W|Unplaced unit has bidirectional pins,part,W|Unplaced unit has power input pins,part,E|Duplicate sheet name,note,E|Sheet pins and hierarchical labels don't match,sch,E"],
    ['Libraries and texts', "Symbol not found in library,lib,W|Symbol differs from library,lib,W|Footprint not found in library,lib,W|Footprint doesn't match symbol filters,lib,O|Simulation model problem,sch,O|Unknown net class,note,E|Unknown text variable,text,E|Field name has leading or trailing spaces,text,W"]],
};
