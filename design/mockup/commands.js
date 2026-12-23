// Commands and their keys, menus, multiple selection, and the library and export windows.
'use strict';
const MAC = /Mac|iPhone|iPad/.test(navigator.platform);
const notBuilt = t => () => flash(`${t} is shown for layout. It is not built in this mockup.`);

/* ---- one list of commands: menus, palette, tooltips and keys all read it ----
   k holds the Altium Designer keys. "P T" means P, then T. "on" limits a command to one view. */
const LAYOUT_NAMES = { Standard: 1, Routing: 1, Review: 1, Focus: 1 }, PANEL_NAMES = { layers: 'Layers', browse: 'Nets and parts', props: 'Properties', health: 'Health', history: 'History', tables: 'Tables' };
const CMDS = [
  { id: 'route', t: 'Route a track', k: 'P T|Ctrl+W', f: () => setTool('route'), on: 'board' },
  { id: 'pair', t: 'Route a differential pair', k: 'P I', f: () => setTool('pair'), on: 'board' },
  { id: 'via', t: 'Place a via', k: 'P V', f: () => setTool('via'), on: 'board' },
  { id: 'part', t: 'Place a part', k: 'P C', f: () => openLibrary(), on: 'board' },
  { id: 'tune', t: 'Tune track length', k: 'U R', f: () => setTool('tune'), on: 'board' },
  { id: 'symbol', t: 'Place a part', k: 'P P', f: () => openLibrary(), on: 'sch' },
  { id: 'power', t: 'Power symbol', k: 'P O', f: () => powerMenu(), on: 'sch' },
  { id: 'mirror', t: 'Mirror left to right', k: 'X', f: () => mirrorSel(), on: 'sch' },
  { id: 'mirrorup', t: 'Mirror top to bottom', k: 'Y', f: () => mirrorSel(true), on: 'sch' },
  { id: 'cut', t: 'Cut', k: 'Ctrl+X', f: () => schCopy(true) },
  { id: 'copy', t: 'Copy', k: 'Ctrl+C', f: () => schCopy() },
  { id: 'paste', t: 'Paste', k: 'Ctrl+V', f: () => schPaste() },
  { id: 'update', t: 'Update board from schematic', k: 'D U', f: () => updateBoard() },
  { id: 'select', t: 'Select', k: '', f: () => setTool('select') },
  { id: 'measure', t: 'Measure', k: 'Ctrl+M|R M', f: () => setTool('measure'), on: 'board' },
  { id: 'find', t: 'Search or run a command', k: 'Ctrl+K', f: () => openPalette(), hide: true },
  { id: 'jumppart', t: 'Jump to a part', k: 'J C', f: () => openPalette('Part') },
  { id: 'jumpnet', t: 'Jump to a net', k: 'J N', f: () => openPalette('Net') },
  { id: 'vsch', t: 'Schematic', k: '', f: () => setView('sch'), is: () => S.view === 'sch' },
  { id: 'vsplit', t: 'Schematic and board', k: '', f: () => { S.side === 'sch' ? setView('split') : setSide('sch'); }, is: () => S.view === 'split' && S.side === 'sch' },
  { id: 'vtwin', t: 'Board in 2D and 3D', k: '', f: () => setSide('3d'), is: () => S.view === 'split' && S.side === '3d' },
  { id: 'vboard', t: 'Board', k: '', f: () => setView('board'), is: () => S.view === 'board' },
  { id: 'd2', t: 'Show the board in 2D', k: '2', f: () => setDim(2), is: () => S.dim === 2 },
  { id: 'd3', t: 'Show the board in 3D', k: '3', f: () => setDim(3), is: () => S.dim === 3 },
  ...[['top', 'top', '0'], ['bottom', 'bottom', '9'], ['iso', 'at an angle', '8'], ['front', 'front', ''], ['back', 'back', ''], ['left', 'left', ''], ['right', 'right', '']].map(([k, t, key]) => ({ id: 'see-' + k, t: `3D: look from ${t === 'at an angle' ? t : 'the ' + t}`, k: key, f: () => view3d.look(k), on: '3d' })),
  { id: 'ortho', t: '3D: perspective', k: '', f: () => view3d.setFlat(!S.d3.flat), is: () => !S.d3.flat, on: '3d' },
  { id: 'bodies', t: '3D: parts', k: 'Shift+Z', f: () => { S.d3.parts = !S.d3.parts; view3d.layout(); view3d.render(); refresh(); }, is: () => S.d3.parts, on: '3d' },
  { id: 'fit', t: 'Fit to view', k: 'V F|Ctrl+PageDown|Home', f: () => fitAll() },
  { id: 'flip', t: 'Flip the board', k: 'V B|Ctrl+F', f: () => flip(), on: 'board' },
  { id: 'viewopts', t: 'What the board shows', k: 'L', f: () => openPop('viewPop'), on: 'board' },
  { id: 'filter', t: 'What can be selected', k: 'F12', f: () => openPop('filterPop'), on: 'board' },
  { id: 'others', t: 'Only this layer, dim others, or all', k: 'Shift+S', f: () => setOthers({ dim: 'hide', hide: 'show', show: 'dim' }[S.others]), on: 'board' },
  { id: 'lall', t: 'All layers', k: '', f: () => setOthers('show'), is: () => S.others === 'show', on: 'board', hide: true },
  { id: 'ldim', t: 'Dim other layers', k: '', f: () => setOthers('dim'), is: () => S.others === 'dim', on: 'board', hide: true },
  { id: 'lonly', t: 'Only this layer', k: '', f: () => setOthers('hide'), is: () => S.others === 'hide', on: 'board', hide: true },
  { id: 'down', t: 'Next layer', k: '+', f: () => stepLayer(1), on: 'board' },
  { id: 'up', t: 'Previous layer', k: '-', f: () => stepLayer(-1), on: 'board' },
  { id: 'rotate', t: 'Rotate the selection', k: 'Space', f: () => rotateSel(90) },
  { id: 'rotateback', t: 'Rotate the other way', k: 'Shift+Space', f: () => rotateSel(-90) },
  { id: 'lock', t: 'Lock or unlock the selected parts', k: '', on: 'board', f: () => lockSel() },
  { id: 'copper', t: 'Select all copper on this net', k: 'Ctrl+H', f: () => selectCopper(), on: 'board' },
  { id: 'similar', t: 'Select similar objects', k: 'Shift+F', f: () => selectSimilar() },
  { id: 'all', t: 'Select everything the filter allows', k: 'Ctrl+A', f: () => selectAll(), on: 'board' },
  { id: 'delete', t: 'Delete the selection', k: 'Delete|Backspace', f: () => deleteSel() },
  { id: 'props', t: 'Edit properties', k: 'F11', f: () => { if (!panelSeen('props')) togglePanel('props', true); const i = $('#right input'); i ? (i.focus(), i.select()) : flash('Select something to edit first.'); } },
  ...[['left', 'Ctrl+Shift+L'], ['right', 'Ctrl+Shift+R'], ['top', 'Ctrl+Shift+T'], ['bottom', 'Ctrl+Shift+B'], ['centre', ''], ['middle', ''], ['across', 'Ctrl+Shift+H'], ['down', 'Ctrl+Shift+V']].map(([k, key]) => ({ id: 'al-' + k, t: ALIGN.find(a => a[0] === k)[1], k: key, f: () => align(k) })),
  { id: 'undo', t: 'Undo', k: 'Ctrl+Z', f: () => undo() },
  { id: 'redo', t: 'Redo', k: 'Ctrl+Y|Ctrl+Shift+Z', f: () => redo() },
  { id: 'follow', t: 'Tracks follow parts that move', k: '', f: () => { S.follow = !S.follow; flash(S.follow ? 'Tracks stay attached to parts you move.' : 'Parts move without their tracks.'); }, is: () => S.follow },
  { id: 'walk', t: 'Walk around obstacles', k: '', f: () => { S.routeMode = 'Walk around'; }, is: () => S.routeMode === 'Walk around' },
  { id: 'mark', t: 'Go through and mark clashes', k: '', f: () => { S.routeMode = 'Highlight'; }, is: () => S.routeMode === 'Highlight' },
  { id: 'drc', t: 'Board checks', k: 'T D', f: () => showDock('drc') },
  { id: 'erc', t: 'Schematic checks', k: '', f: () => showDock('erc') },
  { id: 'nets', t: 'Table of nets', k: '', f: () => showDock('nets') },
  { id: 'rules', t: 'Rules', k: 'D R', f: () => showDock('rules') },
  { id: 'zone', t: 'Copper area', k: 'P G', f: () => setTool('zone'), on: 'board' },
  { id: 'rulearea', t: 'Rule area', k: '', f: () => setTool('rulearea'), on: 'board' },
  { id: 'side', t: 'Move to the other side', k: '', f: () => otherSide(), on: 'board' },
  { id: 'wire', t: 'Wire', k: 'P W', f: () => setTool('wire'), on: 'sch' },
  { id: 'label', t: 'Net label', k: 'P N', f: () => setTool('label'), on: 'sch' },
  { id: 'nc', t: 'No-connect mark', k: '', f: () => setTool('nc'), on: 'sch' },
  { id: 'parts', t: 'Table of parts', k: '', f: () => { S.bom = false; showDock('parts'); } },
  { id: 'stack', t: 'Layer stack and impedance', k: 'D K', f: () => showDock('stack') },
  { id: 'bom', t: 'Bill of materials', k: 'R I', f: () => { S.bom = true; showDock('parts'); } },
  { id: 'export', t: 'Export files', k: 'F F', f: () => openExport() },
  { id: 'image', t: 'Save a picture of the 3D view', k: '', f: () => view3d.picture(), on: '3d' },
  { id: 'simdrop', t: 'Voltage drop', k: '', f: () => openSim('drop'), is: () => S.view === 'sim' && sim.mode === 'drop' },
  { id: 'simcurrent', t: 'Current density', k: '', f: () => openSim('current'), is: () => S.view === 'sim' && sim.mode === 'current' },
  { id: 'simheat', t: 'Heat', k: '', f: () => openSim('heat'), is: () => S.view === 'sim' && sim.mode === 'heat' },
  { id: 'simsig', t: 'Signals, USB pair', k: '', f: () => openSim('signals'), is: () => S.view === 'sim' && sim.mode === 'signals' },
  { id: 'units', t: 'Switch units', k: 'Q', f: () => units() },
  { id: 'bare', t: 'Hide both sides', k: 'F4', f: () => bare() },
  { id: 'sideleft', t: 'Left side', k: 'Alt+1', f: () => toggleSide('left'), is: () => !L.off.left },
  { id: 'sideright', t: 'Right side', k: 'Alt+2', f: () => toggleSide('right'), is: () => !L.off.right },
  { id: 'layout', t: 'Layouts and panels', k: '', f: () => openPop('layoutPop') },
  { id: 'toolbar', t: 'Choose toolbar tools', k: '', f: () => openPop('toolsPop', $('#tools')) },
  ...Object.keys(LAYOUT_NAMES).map(k => ({ id: 'lay-' + k, t: `${k} layout`, k: '', f: () => useLayout({ ...LAYOUTS[k], compact: L.compact }) })),
  ...Object.entries(PANEL_NAMES).map(([k, t]) => ({ id: 'panel-' + k, t: `${t} panel`, k: '', f: () => togglePanel(k), is: () => panelOn(k) })),
  { id: 'theme', t: 'Switch between dark and light', k: '', f: () => theme() },
  { id: 'looks', t: 'Colours and schemes', k: '', f: () => openPop('themePop') },
  { id: 'keys', t: 'Shortcuts', k: '?', f: () => openKeys() },
  { id: 'about', t: 'About this mockup', k: '', f: () => openHelp() },
  // Drawn in the menus so the whole product has a place, but not built here.
  ...Object.entries({
    new: 'New project', open: 'Open', recent: 'Open recent', import: 'Import from Altium, KiCad, OrCAD or Eagle', save: 'Save', saveas: 'Save as', compare: 'Compare with an earlier version', print: 'Print', outputs: 'Output sets',
    pastemany: 'Paste as an array', group: 'Group',
    keepout: 'Keep-out area', hole: 'Mounting hole', text: 'Text', dim: 'Dimension', shape: 'Line or shape', outline: 'Board outline', testpoint: 'Test point', stitch: 'Via stitching',
    multi: 'Route several nets together', fanout: 'Fan out a part', auto: 'Route the selected nets', tidy: 'Tidy tracks', tear: 'Teardrops', refill: 'Refill copper areas', push: 'Push other tracks aside',
    variants: 'Variants', rooms: 'Repeat a layout', back: 'Update schematic from board', annotate: 'Number the parts', library: 'Libraries',
    circuit: 'Circuit simulation', crosstalk: 'Crosstalk', emc: 'Emissions', enclosure: 'Add an enclosure', window2: 'Move view to a new window', script: 'Scripts and plug-ins',
  }).map(([id, t]) => ({ id, t, k: '', f: notBuilt(t), todo: true, on: ['stitch', 'refill', 'enclosure'].includes(id) ? 'board' : undefined })),
  ...Object.entries({ bus: ['Bus', 'P B'], sheet: ['Sheet', 'P S'] }).map(([id, [t, k]]) => ({ id, t, k, f: notBuilt(t), on: 'sch', todo: true })),
];
// The menu bar. On a Mac this is the system's own bar; on Windows and Linux it sits in the title bar.
const MENU_PLACE = [['symbol', 'wire', 'bus', 'label', 'power', 'sheet', 'nc', null, 'text'], ['part', 'via', 'zone', 'rulearea', 'keepout', null, 'text', 'dim', 'shape', 'hole', 'testpoint', null, 'outline', 'enclosure']];
const MENUS = {
  Via: ['about', null, 'looks', 'keys', 'script'],
  File: ['new', 'open', 'recent', 'import', null, 'save', 'saveas', 'compare', null, 'export', 'outputs', 'bom', 'image', 'print'],
  Edit: ['undo', 'redo', null, 'cut', 'copy', 'paste', 'pastemany', 'delete', null, 'all', 'similar', 'copper', 'filter', null, 'rotate', 'mirror', 'mirrorup', 'side', 'lock', 'group', null, 'props', 'find'],
  View: ['vsch', 'vboard', 'vsplit', 'vtwin', null, 'd2', 'd3', 'ortho', 'bodies', null, 'lall', 'ldim', 'lonly', 'viewopts', null, 'fit', 'flip', 'units'],
  Place: () => MENU_PLACE[S.view === 'sch' ? 0 : 1],
  Route: ['route', 'pair', 'multi', 'tune', null, 'walk', 'mark', 'push', 'follow', null, 'fanout', 'auto', 'tidy', 'refill', 'stitch', 'tear'],
  Design: ['nets', 'rules', 'stack', 'variants', null, 'update', 'back', 'annotate', 'rooms', null, 'drc', 'erc', null, 'library', 'parts'],
  Simulate: ['simdrop', 'simcurrent', 'simheat', 'simsig', null, 'circuit', 'crosstalk', 'emc'],
  Window: ['lay-Standard', 'lay-Routing', 'lay-Review', 'lay-Focus', 'layout', null, ...Object.keys(PANEL_NAMES).map(k => 'panel-' + k), null, 'sideleft', 'sideright', 'bare', 'toolbar', 'window2'],
  Help: ['find', 'keys', 'about'],
};
// Other tools people know. Anything not listed keeps its Altium key.
const KEYSETS = {
  altium: {},
  // From the OrCAD Capture quick reference for the schematic, and Allegro's function keys for the board.
  orcad: { route: 'F3', fit: 'F2', props: 'F4|Ctrl+E', measure: 'Shift+F4', bare: '', symbol: 'P', wire: 'W', bus: 'B', label: 'N', power: 'F|G', nc: 'X', mirror: 'H', mirrorup: 'V', rotate: 'R|Ctrl+R', find: 'Ctrl+K|Ctrl+F', flip: 'V B' },
  // From the KiCad 10 manuals.
  kicad: { route: 'X', pair: '6', tune: '7', via: 'V|Ctrl+Shift+X', part: 'A', zone: 'Ctrl+Shift+Z', rulearea: 'Ctrl+Shift+K', side: 'F', lock: 'L', copper: 'U', others: 'H', symbol: 'A', wire: 'W', bus: 'B', label: 'L', power: 'P', sheet: 'S', nc: 'Q', rotate: 'R', rotateback: 'Shift+R', props: 'E', measure: 'Ctrl+Shift+M', units: 'Ctrl+U', d3: 'Alt+3|3', fit: 'Home|Ctrl+Home', update: 'F8', find: 'Ctrl+K|Ctrl+F', redo: 'Ctrl+Y', flip: '', viewopts: '' },
};
// A pair such as R I cannot be typed when R alone already does something in the same place, so it is not offered.
const setKeys = c => (PREFS.keys[c.id] ?? KEYSETS[S.keys][c.id] ?? c.k).split('|').filter(Boolean), sameSpot = (a, b) => !a.on || !b.on || a.on === b.on; let singles = new Map(), singlesFor = '';
function keysOf(c) {
  const now = S.keys + JSON.stringify(PREFS.keys); if (now !== singlesFor) { singlesFor = now; singles = new Map(); for (const q of CMDS) for (const k of setKeys(q)) if (!k.includes(' ')) singles.set(k, [...(singles.get(k) || []), q]); }
  return setKeys(c).filter(k => !k.includes(' ') || !singles.get(k.split(' ')[0])?.some(q => q !== c && sameSpot(q, c)));
}
const cmdHere = c => !c.on || (c.on === '3d' ? view3d.on() : c.on === 'sch' ? schActive() : S.view !== 'sch');
const showKey = k => !k ? '' : k.split(' ').map(s => (MAC ? s.replace(/Ctrl\+(?=(Shift\+)?[KZAY]$)/, '⌘').replace('Ctrl+', '⌃').replace('Alt+', '⌥').replace('Shift+', '⇧') : s.replace(/\+(?=.)/g, ' ')).replace('Delete', MAC ? '⌫' : 'Del').replace('PageDown', 'PgDn').replace(/-$/, '−')).join(' ');
function keyText(id) { const c = CMDS.find(c => c.id === id) || CMDS.find(c => c.id === 'al-' + id); return c ? showKey(keysOf(c)[0]) : ''; }
const runCmd = id => { const c = CMDS.find(c => c.id === id); hint(null); if (SCHTOOLS.includes(id)) { c.f(); return; } if (c.on === 'board' && (S.view === 'sch' || S.view === 'sim')) setView('board'); if (c.on === 'sch' && !schActive()) setView('sch'); if (c.on === '3d' && !view3d.on()) setDim(3); c.f(); };
function setOthers(k) { S.others = k; S.vis[S.layer] = true; flash({ dim: 'Other layers dimmed.', hide: 'One layer at a time. Click a layer, or press + and −, to step through.', show: 'All layers shown.' }[k]); show3(); refresh(); }
const show3 = () => { if (view3d.ready) { view3d.repaint(); } };

function chord(e) {
  let k = e.key === ' ' ? 'Space' : e.key; if (e.altKey && /^Digit/.test(e.code)) k = e.code.slice(5); if (k.length === 1) k = k.toUpperCase();
  return (e.ctrlKey || e.metaKey ? 'Ctrl+' : '') + (e.altKey ? 'Alt+' : '') + (e.shiftKey && (k.length > 1 || /[A-Z]/.test(k)) ? 'Shift+' : '') + k;
}
let held = '', heldTimer;
// After the first key of a pair, show what can follow, so nobody has to memorise the pairs.
function hint(prefix) {
  held = prefix || ''; clearTimeout(heldTimer); const el = $('#hint'); if (!prefix) { el.hidden = true; return; }
  const list = CMDS.filter(cmdHere).flatMap(c => keysOf(c).filter(k => k.startsWith(prefix + ' ')).map(k => [k.slice(prefix.length + 1), c]));
  el.innerHTML = `<b>${prefix}</b>${list.map(([k, c]) => `<button data-cmd="${c.id}"><kbd>${k}</kbd>${c.t}</button>`).join('')}`; el.hidden = false; heldTimer = setTimeout(() => hint(null), 6000);
}
// Returns true when the key was used.
function pressKey(e) {
  if (['Shift', 'Control', 'Alt', 'Meta'].includes(e.key)) return false; const k = chord(e), here = CMDS.filter(cmdHere);
  if (held && k === 'Escape') { hint(null); return true; }
  const find = s => here.find(c => keysOf(c).includes(s)), starts = s => here.some(c => keysOf(c).some(q => q.startsWith(s + ' ')));
  if (held) { const c = find(held + ' ' + k); hint(null); if (c) { c.f(); return true; } }
  const c = find(k); if (c) { c.f(); return true; } if (starts(k)) { hint(k); return true; } return false;
}
// Keys that mean something else while a track is being drawn.
function routeKey(e) {
  const R = S.route, k = chord(e), turn = () => { R.diagFirst = !R.diagFirst; board.moveRoute(...R.to); board.draw(); };
  const f = { Space: turn, 'Shift+Space': turn, '/': turn, '+': () => board.routeVia(Math.min(7, S.layer + 1)), '-': () => board.routeVia(Math.max(0, S.layer - 1)), 2: () => board.routeVia(S.layer), Tab: () => { const i = $('#rw'); i.focus(); i.select(); }, 'Shift+W': () => { const i = $('#rw'); i.focus(); i.select(); }, 3: () => { const w = [...new Set([classOf(R.net).width, 0.15, 0.25, 0.3, 0.5, 0.8])]; R.w = w[(w.indexOf(R.w) + 1) % w.length]; board.moveRoute(...R.to); refresh(); }, Backspace: () => { if (R.trail.length) { const [p, len, l] = R.trail.pop(); goTo(HIST.at - 1); Object.assign(R, { at: p, len, segs: [] }); S.layer = l; board.moveRoute(...R.to); refresh(); } else flash('Nothing drawn yet.'); } }[k];
  if (f) f(); return !!f;
}
function stepLayer(d) { if (S.route) { board.routeVia(clamp(S.layer + d, 0, 7)); return; } if (S.pair) { pairVia(clamp(S.layer + d, 0, 7)); return; } S.layer = (S.layer + d + 8) % 8; S.vis[S.layer] = true; flash(`${B.layers[S.layer]}, ${LAYER_ROLE[S.layer].toLowerCase()}.`); show3(); refresh(); }

/* ---- selecting several things ---- */
const partItem = ref => ({ kind: 'part', ref });
function setItems(items) {
  if (!items.length) { clearSel(); return; } const x = items[0];
  if (items.length === 1) { x.kind === 'part' ? selectPart(x.ref, schActive() ? 'sch' : 'board') : ['wire', 'pwr', 'label'].includes(x.kind) ? (S.sel = x, board.hl = schem.hl = null, refresh()) : selectNet(x.kind === 'track' ? B.tracks[x.i][6] : B.vias[x.i][4], null, 'board', x); return; }
  S.sel = { kind: 'multi', items }; board.hl = schem.hl = null; refresh(); say(`${items.length} selected`);
}
function toggleItem(x) { const now = itemsOf(S.sel), k = itemKey(x); setItems(now.some(y => itemKey(y) === k) ? now.filter(y => itemKey(y) !== k) : [...now, x]); }
const hitItem = h => h.track !== undefined ? { kind: 'track', i: h.track } : h.via !== undefined ? { kind: 'via', i: h.via } : h.part ? partItem(h.part) : null;
// Left to right takes what is wholly inside; right to left takes anything touched.
function boxItems([x0, y0], [x1, y1], touch) {
  const a = [Math.min(x0, x1), Math.min(y0, y1), Math.max(x0, x1), Math.max(y0, y1)], F = S.filter, out = [], side = board.cam.fx < 0 ? 1 : 0;
  const has = b => touch ? b[0] < a[2] && b[2] > a[0] && b[1] < a[3] && b[3] > a[1] : b[0] >= a[0] && b[2] <= a[2] && b[1] >= a[1] && b[3] <= a[3], pt = (x, y) => x > a[0] && x < a[2] && y > a[1] && y < a[3];
  const edges = [[a[0], a[1], a[2], a[1]], [a[2], a[1], a[2], a[3]], [a[2], a[3], a[0], a[3]], [a[0], a[3], a[0], a[1]]];
  if (F.parts && S.op.pads) for (const p of B.parts) if (p.box && p.ref && p.pads.length && p.s === side && has(p.box)) out.push(partItem(p.ref));
  if (F.tracks && S.op.tracks) B.tracks.forEach((t, i) => { if (!seen(t[5])) return; const p = pt(t[0], t[1]), q = pt(t[2], t[3]); if (touch ? p || q || edges.some(e => segSeg(e, t) < t[4] / 2) : p && q) out.push({ kind: 'track', i }); });
  if (F.vias && S.op.vias) B.vias.forEach((v, i) => { if (touch ? pt(v[0], v[1]) : has([v[0] - v[2] / 2, v[1] - v[2] / 2, v[0] + v[2] / 2, v[1] + v[2] / 2])) out.push({ kind: 'via', i }); });
  return out;
}
function addItems(items, add) { if (add) { const m = new Map([...itemsOf(S.sel), ...items].map(x => [itemKey(x), x])); items = [...m.values()]; } setItems(items); }
const selectAll = () => setItems(boxItems([-1e4, -1e4], [1e4, 1e4], true));
function selectCopper(net = board.hl?.net) { if (!net) { flash('Select a net first.'); return; } setItems([...B.tracks.flatMap((t, i) => t[6] === net ? [{ kind: 'track', i }] : []), ...B.vias.flatMap((v, i) => v[4] === net ? [{ kind: 'via', i }] : [])]); }
function selectSimilar() {
  const x = itemsOf(S.sel)[0]; if (!x) { flash('Select a part, track or via first.'); return; }
  if (x.kind === 'part') { const p = partByRef.get(x.ref); setItems(PART_LIST.filter(q => q.val === p.val && q.fp === p.fp).map(q => partItem(q.ref))); }
  else if (x.kind === 'track') { const t = B.tracks[x.i]; setItems(B.tracks.flatMap((q, i) => q[4] === t[4] && q[5] === t[5] ? [{ kind: 'track', i }] : [])); }
  else { const v = B.vias[x.i]; setItems(B.vias.flatMap((q, i) => q[2] === v[2] ? [{ kind: 'via', i }] : [])); }
  const n = itemsOf(S.sel).length; flash(n > 1 ? `${n} alike: ${{ part: 'same value and footprint', track: 'same width and layer', via: 'same size' }[x.kind]}.` : 'Nothing else like it.');
}

/* ---- edits, each undone in one step ---- */
const selParts = () => itemsOf(S.sel).filter(x => x.kind === 'part').map(x => partByRef.get(x.ref)).filter(Boolean);
const netsOf = ps => ps.flatMap(p => p.pads.map(q => q.net));
function editParts(label, ps, fn) { const ends = attached(ps); fn(); pull(ends); board.buildPads(); changed(netsOf(ps)); liveCheck(); pushUndo(label); if (view3d.ready) view3d.moved(); refresh(); }
function movable(ps) { const free = ps.filter(p => !p.locked); if (!free.length) flash(ps.length ? 'Locked. Unlock it to move it.' : 'Select a part first.'); return free; }
function rotateSel(deg = 90) {
  if (S.schGhost) { ghostTurn(deg / 90); return; } if (schActive()) { schTurn(deg / 90); return; } if (S.ghost) { board.turnPart(S.ghost, deg); board.draw(); return; } if (S.view === 'sim') return; const ps = movable(selParts()); if (!ps.length) return;
  const b = ps.reduce((b, p) => [Math.min(b[0], p.x), Math.min(b[1], p.y), Math.max(b[2], p.x), Math.max(b[3], p.y)], [1e9, 1e9, -1e9, -1e9]), X = (b[0] + b[2]) / 2, Y = (b[1] + b[3]) / 2, C = Math.cos(deg * Math.PI / 180), N = Math.sin(deg * Math.PI / 180);
  editParts(`Rotate ${ps.length > 1 ? ps.length + ' parts' : ps[0].ref}`, ps, () => { for (const p of ps) { const dx = p.x - X, dy = p.y - Y; board.movePart(p, X + dx * C + dy * N - p.x, Y - dx * N + dy * C - p.y, true); board.turnPart(p, deg, true); } });
}
function align(how) {
  if (schActive()) { schAlign(how); return; }
  const ps = movable(selParts()); if (ps.length < 2) { if (ps.length) flash('Select two or more parts first.'); return; }
  const i = ['left', 'centre', 'right', 'across'].includes(how) ? 0 : 1, lo = p => p.box[i], hi = p => p.box[i + 2], mid = p => (lo(p) + hi(p)) / 2, go = (p, d) => board.movePart(p, i ? 0 : d, i ? d : 0, true), min = Math.min(...ps.map(lo)), max = Math.max(...ps.map(hi));
  editParts(ALIGN.find(a => a[0] === how)[1], ps, () => {
    if (how === 'across' || how === 'down') { const q = [...ps].sort((a, b) => mid(a) - mid(b)), gap = (max - min - q.reduce((t, p) => t + hi(p) - lo(p), 0)) / (q.length - 1); let at = min; for (const p of q) { const w = hi(p) - lo(p); go(p, at - lo(p)); at += w + gap; } }
    else for (const p of ps) go(p, how === 'left' || how === 'top' ? min - lo(p) : how === 'right' || how === 'bottom' ? max - hi(p) : (min + max) / 2 - mid(p));
  });
}
function lockSel() { const ps = selParts(); if (!ps.length) { flash('Select a part first.'); return; } const on = !ps.every(p => p.locked); for (const p of ps) p.locked = on; pushUndo(on ? 'Lock' : 'Unlock'); flash(`${plural(ps.length, 'part')} ${on ? 'locked' : 'unlocked'}.`); refresh(); }
function editTracks(label, items, fn) { const T = items.map(x => B.tracks[x.i]); T.forEach(fn); changed(T.map(t => t[6])); liveCheck(); pushUndo(label); refresh(); }
function deleteSel() {
  if (schActive()) { schDelete(); return; }
  const it = itemsOf(S.sel), T = it.filter(x => x.kind === 'track').map(x => B.tracks[x.i]), V = it.filter(x => x.kind === 'via').map(x => B.vias[x.i]);
  if (!T.length && !V.length) { flash(it.length ? 'Parts come from the schematic. Delete them there, then update the board.' : 'Select a track or via first.'); return; }
  const goT = new Set(T), goV = new Set(V), nets = [...T.map(t => t[6]), ...V.map(v => v[4])], put = (a, list) => a.splice(0, a.length, ...list); put(B.tracks, B.tracks.filter(t => !goT.has(t))); put(B.vias, B.vias.filter(v => !goV.has(v))); S.sel = board.hl = schem.hl = null; changed(nets); liveCheck();
  pushUndo('Delete copper'); refresh(); const n = unrouted(); flash(`Deleted ${plural(T.length + V.length, 'piece')} of copper.${n ? ` ${plural(n, 'connection')} to route.` : ''}`);
}

/* ---- right-click menus ---- */
const copy = t => navigator.clipboard?.writeText(t).then(() => flash(`Copied ${t}.`), () => flash('The browser did not allow copying.'));
function netMenu(net, at) {
  return [['Route from here', () => { setTool('route'); if (at) board.startRoute(...at); else act('route'); }, keyText('route')], ['Select all its copper', () => selectCopper(net), keyText('copper')], ['Zoom to net', () => { if (S.view === 'sch') setView('split'); selectNet(net); frameNet(net); }], S.view === 'board' && ['Show in schematic', () => { setView('split'); selectNet(net); }], ['Copy net name', () => copy(namePlain(netName(net)))]];
}
function menuFor(h, at) {
  const several = S.sel?.kind === 'multi', x = hitItem(h), inSel = x && itemsOf(S.sel).some(y => itemKey(y) === itemKey(x)); if (several && inSel) { const ps = selParts().length; return [ps && ['Rotate', () => rotateSel(), keyText('rotate')], ps && ['Lock or unlock', lockSel], ps > 1 && null, ...(ps > 1 ? ['left', 'top', 'across', 'down'].map(k => [ALIGN.find(a => a[0] === k)[1], () => align(k), keyText(k)]) : []), itemsOf(S.sel).length > ps && null, itemsOf(S.sel).length > ps && ['Delete copper', deleteSel, keyText('delete')], null, ['Clear selection', clearSel, 'Esc']]; }
  const bad = at && S.view !== 'sch' && !view3d.on() && markNear(...at); if (bad && h.track === undefined && h.via === undefined && !h.pad) { openIssue(bad.x); return [[issueTitle(bad.x)], ['Next like it', () => act('issue:1')], ['Allow it', () => act('allow:one')], bad.need && ['Open the rule', () => openRule((ruleOf(bad.x) || ['classes'])[0])], ['See all errors', () => showDock('drc')]]; }
  if (h.track !== undefined || h.via !== undefined) { selectNet(h.net, at, 'board', x); return [...netMenu(h.net, at), null, h.track !== undefined && ['Change width', () => { $('#tw').focus(); $('#tw').select(); }, keyText('props')], ['Select similar', selectSimilar, keyText('similar')], ['Delete', deleteSel, keyText('delete')]]; }
  if (h.part) {
    selectPart(h.part, S.view === 'sch' ? 'sch' : 'board'); const p = partByRef.get(h.part), y = symOf(p?.like || h.part); if (S.view === 'sch' || (!at && schActive())) return [['Rotate', () => rotateSel(), keyText('rotate')], ['Mirror', () => mirrorSel(), keyText('mirror')], ['Copy', () => schCopy(), keyText('copy')], ['Delete', deleteSel, keyText('delete')], null, p ? ['Show in both views', () => { setView('split'); selectPart(p.ref); }] : ['Update board from schematic', updateBoard, keyText('update')], /^http/.test(y?.ds) && ['Datasheet', () => act('datasheet')], ['Copy part name', () => copy(h.part)]]; if (!p) return [['Copy name', () => copy(h.part)]];
    return [['Rotate', () => rotateSel(), keyText('rotate')], [p.locked ? 'Unlock' : 'Lock', lockSel], S.view !== 'sch' && ['Move to the other side', otherSide, keyText('side')], ['Select similar', selectSimilar, keyText('similar')], null, view3d.on() && ['Hide in 3D', () => { S.hide3.add(p.ref); view3d.layout(); view3d.render(); flash(`${p.ref} is hidden in 3D. Right-click the board to bring it back.`); }], view3d.on() && S.hide3.size > 0 && ['Show all parts in 3D', () => { S.hide3.clear(); view3d.layout(); view3d.render(); }], ['Show in both views', () => { setView('split'); selectPart(p.ref); }], /^http/.test(y?.ds) && ['Datasheet', () => act('datasheet')], ['Copy part name', () => copy(p.ref)], h.pad?.net && null, ...(h.pad?.net && !B.nets[h.pad.net].startsWith('unconnected') ? [[`Pin ${h.pad.n}, ${namePlain(netName(h.pad.net))}`], ...netMenu(h.pad.net, at).slice(0, 3)] : [])];
  }
  if (h.zone?.o) { S.sel = { kind: 'zone', z: h.zone }; refresh(); return [['Delete copper area', () => act('zonedel')]]; }
  if (h.net) { selectNet(h.net, at, 'board'); return netMenu(h.net, at); }
  const c = cmdItem;
  return S.view === 'sch' ? ['symbol', 'wire', 'label', 'power'].map(c).concat([null], [c('fit')]) : [c('route'), c('via'), c('part'), c('measure'), null, c('fit'), c('flip'), c('d3'), null, c('viewopts'), c('filter'), c('all')];
}
let menuRun = [];
const cmdItem = id => { const q = CMDS.find(q => q.id === id); return [q.t, () => runCmd(id), keyText(id), q.is?.(), q.todo]; };
function openMenu(items, x, y) {
  items = items.filter(i => i !== false && i !== undefined && i !== 0).filter((i, k, a) => i || (k && a[k - 1] && k < a.length - 1)); const el = $('#menu'); menuRun = items; if (el.matches(':popover-open')) el.hidePopover();
  el.innerHTML = items.map((i, k) => !i ? '<hr>' : i[1] ? `<button role="menuitem" data-run="${k}" tabindex="-1" class="${i[3] ? 'is' : ''} ${i[4] ? 'todo' : ''}"><span>${esc(i[0])}</span><kbd>${esc(i[2] || '')}</kbd></button>` : `<p>${esc(i[0])}</p>`).join('');
  el.style.left = el.style.top = '0'; el.showPopover(); el.style.left = clamp(x, 4, innerWidth - el.offsetWidth - 6) + 'px'; el.style.top = clamp(y, 4, innerHeight - el.offsetHeight - 6) + 'px'; el.querySelector('button')?.focus();
}
$('#menu').addEventListener('keydown', e => { const b = [...$('#menu').querySelectorAll('button')], i = b.indexOf(document.activeElement), n = { ArrowDown: i + 1, ArrowUp: i - 1 + b.length, Home: 0, End: b.length - 1 }[e.key]; e.stopPropagation(); if (n !== undefined) { e.preventDefault(); b[n % b.length].focus(); } else if (e.key === 'Tab') { e.preventDefault(); $('#menu').hidePopover(); } });
$('#menu').addEventListener('click', e => { const b = e.target.closest('[data-run]'); if (b) { e.stopPropagation(); $('#menu').hidePopover(); menuRun[+b.dataset.run][1](); } });
// The same menus on rows in the lists and tables.
document.addEventListener('contextmenu', e => {
  const r = e.target.closest('#list .row, #right .link, #right .row, #dockBody tr[data-k]'); if (!r) return; const net = r.dataset.net || (S.dock === 'nets' && r.dataset.k), ref = r.dataset.part || (S.dock === 'parts' && !S.bom && r.dataset.k);
  if (net) { e.preventDefault(); if (S.view === 'sim') setView('split'); selectNet(+net); openMenu(netMenu(+net), e.clientX, e.clientY); } else if (ref) { e.preventDefault(); if (S.view === 'sim') setView('split'); openMenu(menuFor({ part: ref }), e.clientX, e.clientY); }
});

/* ---- two small panels: what the board shows, what can be selected ---- */
const PRESETS = { All: () => true, Signals: l => !/Ground/.test(LAYER_ROLE[l]), Ground: l => /Ground/.test(LAYER_ROLE[l]), Outer: l => l === 0 || l === 7 };
const tick = (attr, on, t) => `<label class="tick"><input type="checkbox" ${attr} ${on ? 'checked' : ''}>${t}</label>`;
const slider = (attr, v, t) => `<label class="slide"><span>${t}</span><input type="range" min="0" max="100" value="${Math.round(v * 100)}" style="--v:${v * 100}%" ${attr}><small>${Math.round(v * 100)}%</small></label>`;
const viewState = () => structuredClone({ vis: S.vis, others: S.others, layer: S.layer, op: S.op, show: S.show, dimTo: S.dimTo, d3: S.d3, back: board.cam.fx < 0 });
function useView(v) { Object.assign(S, structuredClone({ vis: v.vis, others: v.others, layer: v.layer, op: v.op, show: v.show, dimTo: v.dimTo, d3: v.d3 })); board.cam.fx = v.back ? -1 : 1; show3(); refresh(); }
const POPS = {
  viewPop: () => `<h2>Layers</h2><div class="btns">${Object.keys(PRESETS).map(k => `<button class="btn" data-preset="${k}">${k}</button>`).join('')}</div>${Object.keys(PREFS.views).map(k => `<div class="only"><button class="row" data-myview="${esc(k)}"><span>${esc(k)}</span></button><button class="quiet" data-dropview="${esc(k)}">Delete</button></div>`).join('')}<div class="save"><input id="viewName" placeholder="Name this view" aria-label="Name this view" autocomplete="off"><button class="btn" data-saveview>Save</button></div>
    <h2>Strength</h2>${[['tracks', 'Tracks'], ['pads', 'Pads'], ['vias', 'Vias'], ['areas', 'Areas']].map(([k, t]) => slider(`data-op="${k}"`, S.op[k], t)).join('')}${slider('data-dimto', S.dimTo, 'Dimmed')}
    <h2>Show</h2>${[['silk', 'Silkscreen'], ['refs', 'Part names'], ['names', 'Net names on copper'], ['courtyard', 'Courtyards'], ['fab', 'Part outlines'], ['mask', 'Mask openings'], ['paste', 'Paste stencil'], ['marks', 'Errors']].map(([k, t]) => tick(`data-show="${k}"`, S.show[k], t)).join('')}
    ${view3d.on() ? `<h2>In 3D</h2>${[['parts', 'Parts'], ['mask', 'Solder mask'], ['body', 'Board material']].map(([k, t]) => tick(`data-d3="${k}"`, S.d3[k], t)).join('')}<h2>Mask colour</h2><div class="dots">${Object.entries(MASKS).map(([k, v]) => `<button data-mask="${k}" style="--c:${v[1]}" aria-label="${k}" title="${k}" aria-pressed="${S.d3.color === k}"></button>`).join('')}</div>` : ''}`,
  filterPop: () => `<h2>Clicks and boxes select</h2>${Object.keys(S.filter).map(k => `<div class="only">${tick(`data-filter="${k}"`, S.filter[k], { areas: 'Copper areas' }[k] || k[0].toUpperCase() + k.slice(1))}<button class="quiet" data-only="${k}">Only</button></div>`).join('')}<button class="btn" data-only="">Everything</button>`,
};
function fillPop(el) { el.innerHTML = POPS[el.id](); }
let popAt = null; // where a window should open from when no button of its own is showing
function openPop(id, at) { const el = $('#' + id), b = $(`[popovertarget="${id}"]`); popAt = at || (b?.offsetWidth ? b : null) || popAt; if (el.matches(':popover-open')) el.hidePopover(); else el.showPopover(); popAt = null; }
for (const id of ['viewPop', 'filterPop', 'layoutPop', 'themePop', 'toolsPop']) $('#' + id).addEventListener('beforetoggle', e => { if (e.newState !== 'open') return; const el = e.target; fillPop(el); const b = popAt || $(`[popovertarget="${id}"]`), r = b?.offsetWidth ? b.getBoundingClientRect() : { left: innerWidth / 2 - 126, bottom: 90, top: 90 }, low = r.top > innerHeight * 0.6; el.style.left = clamp(r.left, 6, innerWidth - 258) + 'px'; el.style.top = low ? 'auto' : r.bottom + 6 + 'px'; el.style.bottom = low ? innerHeight - r.top + 6 + 'px' : 'auto'; });
for (const id in POPS) {
  const el = $('#' + id);
  el.addEventListener('change', e => { const d = e.target.dataset; if (d.show) S.show[d.show] = e.target.checked; if (d.filter) S.filter[d.filter] = e.target.checked; if (d.d3) S.d3[d.d3] = e.target.checked; if (d.show || d.d3) show3(); if (!('op' in d || 'dimto' in d)) refresh(); else show3(); });
  el.addEventListener('input', e => { const t = e.target, d = t.dataset, v = t.value / 100; if (d.op) S.op[d.op] = v; else if ('dimto' in d) S.dimTo = v; else return; t.style.setProperty('--v', t.value + '%'); t.nextElementSibling.textContent = t.value + '%'; board.draw(); });
  el.addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.id === 'viewName') el.querySelector('[data-saveview]').click(); });
  el.addEventListener('click', e => { const d = e.target.closest('button')?.dataset; if (!d) return; e.stopPropagation(); if (d.preset) B.layers.forEach((_, l) => { S.vis[l] = PRESETS[d.preset](l); }), S.vis[S.layer] || (S.layer = S.vis.indexOf(true)), show3(); if (d.myview) useView(PREFS.views[d.myview]); if (d.dropview) { delete PREFS.views[d.dropview]; keep(); } if ('saveview' in d) { const n = $('#viewName').value.trim(); if (!n) { $('#viewName').focus(); return; } PREFS.views[n] = viewState(); keep(); flash(`Saved the view ${n}.`); } if (d.mask) { S.d3.color = d.mask; view3d.paint(); } if ('only' in d) for (const k in S.filter) S.filter[k] = !d.only || k === d.only; fillPop(el); refresh(); });
}

/* ---- library: search, look, place ---- */
let libAt = null;
const library = () => bomRows().map(g => { const p = partByRef.get(g.refs[0]), y = symOf(p.like || p.ref); return { ...g, p, y, hay: [g.val, g.fp, g.about, g.refs.join(' ')].join(' ').toLowerCase() }; });
function openLibrary() { $('#library').showModal(); const i = $('#libInput'); i.value = ''; i.focus(); libList(); }
function libList() {
  const q = $('#libInput').value.toLowerCase().split(/\s+/).filter(Boolean), L = library().filter(g => q.every(w => g.hay.includes(w))); if (!L.some(g => g.p.ref === libAt)) libAt = L[0]?.p.ref ?? null;
  $('#libList').innerHTML = L.map(g => `<button class="row" role="option" data-lib="${g.p.ref}" aria-selected="${g.p.ref === libAt}" ${g.p.ref === libAt ? 'aria-current="true"' : ''}><span>${esc(g.val)}</span><small>${esc(g.fp)}</small></button>`).join('') || '<p class="none">No part matches. This list holds the parts already in the project.</p>'; libShow();
}
function libShow() {
  const g = library().find(g => g.p.ref === libAt), el = $('#libShow'); if (!g) { el.innerHTML = ''; return; } const pads = new Set(g.p.pads.map(q => q.n).filter(Boolean)).size, b = g.p.box;
  el.innerHTML = `<h2>${esc(g.val)}</h2><p>${esc(g.about || 'No description')}</p><div class="pair"><figure><canvas id="libSym"></canvas><figcaption>Symbol</figcaption></figure><figure><canvas id="libFp"></canvas><figcaption>Footprint</figcaption></figure></div>${kv([['Footprint', esc(g.fp)], ['Pads', pads], ['Size', `${fmt(b[2] - b[0], 2)} × ${fmtU(b[3] - b[1], 2)}`], ['Used by', esc(g.refs.join(', '))]])}<div class="btns"><button class="btn main" data-place="${g.p.ref}">${schActive() ? 'Place in the schematic' : 'Place on board'}</button>${/^http/.test(g.y?.ds) ? `<a class="btn" href="${esc(g.y.ds)}" target="_blank" rel="noopener noreferrer">Datasheet</a>` : ''}</div>`;
  preview(g.p, $('#libFp')); const cv = $('#libSym'); if (!g.y) return; const w = cv.clientWidth, h = cv.clientHeight, d = Math.min(devicePixelRatio || 1, 2), c = cv.getContext('2d'), q = schem.symBox(g.y), s = Math.min((w - 40) / (q[2] - q[0]), (h - 40) / (q[3] - q[1]), 14); cv.width = w * d; cv.height = h * d; c.setTransform(d * s, 0, 0, d * s, d * (w / 2 - (q[0] + q[2]) / 2 * s), d * (h / 2 - (q[1] + q[3]) / 2 * s)); c.lineCap = c.lineJoin = 'round';
  schem.symbol(c, { ...g.y, txt: [] }, { sym: css('--sym'), line: css('--symline'), ink: css('--ink'), ink2: css('--ink2'), small: s > 3.2, px: 1 / s });
}
function placePart(like) {
  if (schActive()) { schPart(like); return; }
  const src = partByRef.get(like), p = structuredClone(src), pre = like.match(/^\D+/)[0]; let n = 1; while (partByRef.has(pre + n)) n++;
  p.ref = pre + n; p.like = src.like || like; p.added = true; p.moved = p.locked = false; for (const q of p.pads) { q.net = 0; delete q.ox; delete q.oy; }
  $('#library').close(); if (S.view === 'sch' || S.view === 'sim') setView('board'); if (S.dim === 3) setDim(2); B.parts.push(p); partByRef.set(p.ref, p); PART_LIST.push(p); S.sel = partItem(p.ref); S.tool = 'select'; S.ghost = p; board.hl = schem.hl = null; board.movePart(p, board.cam.x - p.x, board.cam.y - p.y); refresh();
}
function dropGhost(keep) {
  const p = S.ghost;
  S.ghost = null; if (keep) { facts(); liveCheck(); pushUndo('Place ' + p.ref); board.ping(p.x, p.y); flash(`Placed ${p.ref}.`); } else { B.parts.splice(B.parts.indexOf(p), 1); PART_LIST.splice(PART_LIST.indexOf(p), 1); partByRef.delete(p.ref); if (S.sel?.ref === p.ref) S.sel = null; board.buildPads(); facts(); } refresh();
}
$('#libInput').addEventListener('input', libList);
$('#library').addEventListener('keydown', e => { if (e.key === 'Enter' && libAt && e.target.id === 'libInput') { e.preventDefault(); placePart(libAt); return; } const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (!d) return; e.preventDefault(); const r = $$('#libList .row'), i = r.findIndex(b => b.dataset.lib === libAt), n = r[clamp(i + d, 0, r.length - 1)]; if (n) { libAt = n.dataset.lib; libList(); $('#libList [aria-current]').scrollIntoView({ block: 'nearest' }); } });

/* ---- export ---- */
const cell = v => { v = String(v ?? ''); return /[",\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v; };
function save(name, rows) { const a = document.createElement('a'); a.href = URL.createObjectURL(new Blob([rows.map(r => r.map(cell).join(',')).join('\r\n') + '\r\n'], { type: 'text/csv' })); a.download = 'RoyalBlue54L-Feather-' + name + '.csv'; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000); }
function saveTable() { const D = DOCK[S.dock], cols = D.cols(); save(S.bom && S.dock === 'parts' ? 'bom' : S.dock, [cols.map(c => c.t), ...D.rows().map(r => cols.map(c => c.v(r)))]); flash('Saved the table as a CSV file.'); }
const bomCsv = () => [['Qty', 'Parts', 'Value', 'Footprint', 'Description'], ...bomRows().map(g => [g.refs.length, g.refs.join(' '), g.val, g.fp, g.about])];
const placeCsv = () => [['Part', 'Value', 'Footprint', 'X mm', 'Y mm', 'Angle', 'Side'], ...[...PART_LIST].sort((a, b) => byName(a.ref, b.ref)).map(p => [p.ref, p.val, p.fp.split(':')[1] || p.fp, p.x.toFixed(3), p.y.toFixed(3), p.r, p.s ? 'Bottom' : 'Top'])];
const OUT = [['Make the board', [['gerber', 'Gerber X2 and drill files', 'zip', 1], ['ipc', 'IPC-2581', 'xml', 0], ['odb', 'ODB++', 'tgz', 0]]], ['Fit the parts', [['bom', 'Bill of materials', 'csv', 1], ['place', 'Pick and place', 'csv', 1], ['pdf', 'Schematic and assembly drawings', 'pdf', 0]]], ['Fit the box', [['step', 'STEP model', 'step', 0]]]];
function openExport() {
  const e = ISSUES.filter(r => r.x[0] === 'e').length, n = unrouted();
  $('#exportBody').innerHTML = `${e || n ? `<div class="warnline">${mark('e')}<span>${[e && plural(e, 'error'), n && `${plural(n, 'connection')} to route`].filter(Boolean).join(' and ')}. Files made now will include them.</span><button type="button" class="btn" data-cmd="drc">See checks</button></div>` : ''}${OUT.map(([t, l]) => `<h2>${t}</h2>${l.map(([k, name, ext, on]) => `<label class="tick"><input type="checkbox" name="${k}" ${on ? 'checked' : ''}><span>${name}</span><small>${ext}</small></label>`).join('')}`).join('')}`; $('#export').showModal();
}
$('#export form').addEventListener('submit', e => { if (e.submitter?.value !== 'go') return; const on = k => $(`#export [name="${k}"]`).checked, done = []; if (on('bom')) { save('bom', bomCsv()); done.push('bill of materials'); } if (on('place')) { save('pick-and-place', placeCsv()); done.push('pick and place'); } const rest = ['gerber', 'ipc', 'odb', 'pdf', 'step'].some(on); flash((done.length ? `Saved ${done.join(' and ')}. ` : '') + (rest ? 'The other formats are not built in this mockup.' : done.length ? '' : 'Choose at least one file.')); });

/* ---- help and shortcuts ---- */
function openHelp() { $('#help').showModal(); }
function openKeys() { $('#keyFind').value = ''; helpKeys(); $('#shortcuts').showModal(); }
// Grouped the way the menus are, so there is one place to learn where things live.
function helpKeys() {
  const ask = $('#keyFind').value.trim().toLowerCase(), seen = new Set(), groups = [...Object.keys(MENUS).map(k => [k, k === 'Place' ? MENU_PLACE.flat() : typeof MENUS[k] === 'function' ? MENUS[k]() : MENUS[k]]), ['Everything else', CMDS.map(c => c.id)]];
  $('#keyset').value = S.keys; $('#keyList').innerHTML = groups.map(([g, ids]) => {
    const rows = ids.map(id => CMDS.find(c => c.id === id)).filter(c => c && !c.todo && !c.id.startsWith('al-') && (keysOf(c).length || !c.is) && !seen.has(c.id) && seen.add(c.id)).filter(c => !ask || c.t.toLowerCase().includes(ask) || keysOf(c).some(k => k.toLowerCase().startsWith(ask) || showKey(k).toLowerCase() === ask));
    return rows.length ? `<h2>${g}</h2><dl class="keys">${rows.map(c => `<div><dt><button data-rekey="${c.id}" title="Click, then press the new keys">${esc(showKey(keysOf(c)[0])) || '<span class="mut">Set</span>'}</button></dt><dd>${c.t}${PREFS.keys[c.id] !== undefined ? `<button class="quiet" data-unkey="${c.id}">Reset</button>` : ''}</dd></div>`).join('')}</dl>` : '';
  }).join(''); $('#keyReset').hidden = !Object.keys(PREFS.keys).length;
}
$('#keyReset').addEventListener('click', () => { PREFS.keys = {}; keep(); helpKeys(); refresh(); flash('All shortcuts are back to the set you chose.'); });
$('#keyFind').addEventListener('input', helpKeys);
$('#keyset').addEventListener('change', e => { S.keys = e.target.value; try { localStorage.setItem('via-keys', S.keys); } catch {} helpKeys(); refresh(); });
// Click a shortcut, press one key or a pair. Backspace clears it, Escape leaves it alone.
$('#keyList').addEventListener('click', e => {
  const un = e.target.closest('[data-unkey]'); if (un) { delete PREFS.keys[un.dataset.unkey]; keep(); helpKeys(); refresh(); return; }
  const b = e.target.closest('[data-rekey]'); if (!b) return; const id = b.dataset.rekey; let got = [], timer; b.textContent = 'Press keys'; b.classList.add('wait');
  const stop = save => { clearTimeout(timer); document.removeEventListener('keydown', on, true); if (save) { const k = got.join(' '), me = CMDS.find(c => c.id === id), had = CMDS.filter(c => c !== me && !c.todo && keysOf(c).length); for (const c of CMDS) if (c !== me && k && sameSpot(c, me) && setKeys(c).includes(k)) PREFS.keys[c.id] = setKeys(c).filter(q => q !== k).join('|'); PREFS.keys[id] = k; keep(); const lost = had.filter(c => !keysOf(c).length).map(c => c.t), blocked = k.includes(' ') && !keysOf(me).length; flash(blocked ? `${showKey(k.split(' ')[0])} already does something on its own, so ${showKey(k)} cannot be typed.` : lost.length ? `Set. ${lost.slice(0, 2).join(' and ')}${lost.length > 2 ? ` and ${lost.length - 2} more` : ''} lost ${lost.length > 1 ? 'their keys' : 'its key'}.` : k ? 'Shortcut changed.' : 'Shortcut cleared.'); } helpKeys(); refresh(); };
  const on = k => { if (['Shift', 'Control', 'Alt', 'Meta'].includes(k.key)) return; k.preventDefault(); k.stopPropagation(); if (k.key === 'Escape') { stop(false); return; } if (k.key === 'Backspace') { stop(true); return; } got.push(chord(k)); b.textContent = showKey(got.join(' ')); clearTimeout(timer); if (got.length === 2) stop(true); else timer = setTimeout(() => stop(true), 900); }; document.addEventListener('keydown', on, true);
});

/* ---- the menu bar ---- */
let barAt = null;
function openBar(k) { const b = $(`#menubar [data-menu="${k}"]`), m = MENUS[k], r = b.getBoundingClientRect(); popAt = b; openMenu((typeof m === 'function' ? m() : m).map(i => i && cmdItem(i)), r.left, r.bottom + 4); barAt = k; b.setAttribute('aria-expanded', 'true'); }
$('#menubar').innerHTML = Object.keys(MENUS).map(k => `<button role="menuitem" data-menu="${k}" aria-haspopup="menu" aria-expanded="false">${k}</button>`).join('');
let barWas = null; // the menu that was open when the press began, so a second click closes it
$('#menubar').addEventListener('pointerdown', () => { barWas = barAt; });
$('#menubar').addEventListener('click', e => { e.stopPropagation(); const k = e.target.closest('[data-menu]')?.dataset.menu; if (k && (e.detail === 0 || barWas !== k)) openBar(k); barWas = null; });
$('#menubar').addEventListener('pointerover', e => { const k = e.target.closest('[data-menu]')?.dataset.menu; if (k && barAt && k !== barAt) openBar(k); });
$('#menu').addEventListener('toggle', e => { if (e.newState === 'closed' && !$('#menu').matches(':popover-open')) { barAt = null; } $$('#menubar button').forEach(b => b.setAttribute('aria-expanded', b.dataset.menu === barAt)); });
$('#menu').addEventListener('keydown', e => { const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (!d || !barAt) return; e.preventDefault(); const k = Object.keys(MENUS); openBar(k[(k.indexOf(barAt) + d + k.length) % k.length]); });
