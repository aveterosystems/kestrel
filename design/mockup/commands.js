// Commands and their keys, menus, multiple selection, and the library and export windows.
'use strict';
const MAC = /Mac|iPhone|iPad/.test(navigator.platform);
const notBuilt = t => () => flash(`${t} is shown for layout. It is not built in this mockup.`);

/* ---- one list of commands: menus, palette, tooltips and keys all read it ----
   k holds the Altium Designer keys. "P T" means P, then T. "on" limits a command to one view. */
const CMDS = [
  { id: 'route', t: 'Route a track', k: 'P T|Ctrl+W', f: () => setTool('route'), on: 'board' },
  { id: 'pair', t: 'Route a differential pair', k: 'P I', f: notBuilt('Route pair'), on: 'board' },
  { id: 'via', t: 'Place a via', k: 'P V', f: notBuilt('Via'), on: 'board' },
  { id: 'zone', t: 'Draw a copper area', k: 'P G', f: notBuilt('Copper area'), on: 'board' },
  { id: 'part', t: 'Place a part', k: 'P C', f: () => openLibrary(), on: 'board' },
  { id: 'tune', t: 'Tune track length', k: '', f: notBuilt('Tune length'), on: 'board' },
  { id: 'wire', t: 'Draw a wire', k: 'P W', f: notBuilt('Wire'), on: 'sch' },
  { id: 'bus', t: 'Draw a bus', k: 'P B', f: notBuilt('Bus'), on: 'sch' },
  { id: 'label', t: 'Place a net label', k: 'P N', f: notBuilt('Net label'), on: 'sch' },
  { id: 'symbol', t: 'Place a part', k: 'P P', f: () => openLibrary(), on: 'sch' },
  { id: 'power', t: 'Place a power symbol', k: 'P O', f: notBuilt('Power'), on: 'sch' },
  { id: 'sheet', t: 'Place a sheet', k: 'P S', f: notBuilt('Sheet'), on: 'sch' },
  { id: 'nc', t: 'Mark a pin not connected', k: '', f: notBuilt('No-connect'), on: 'sch' },
  { id: 'select', t: 'Select', k: '', f: () => setTool('select') },
  { id: 'measure', t: 'Measure', k: 'Ctrl+M|R M', f: () => setTool('measure') },
  { id: 'find', t: 'Search or run a command', k: 'Ctrl+K', f: () => openPalette(), hide: true },
  { id: 'jumppart', t: 'Jump to a part', k: 'J C', f: () => openPalette('Part') },
  { id: 'jumpnet', t: 'Jump to a net', k: 'J N', f: () => openPalette('Net') },
  { id: 'd2', t: 'Show the board in 2D', k: '2', f: () => setDim(2) },
  { id: 'd3', t: 'Show the board in 3D', k: '3', f: () => setDim(3) },
  { id: 'fit', t: 'Fit to view', k: 'V F|Ctrl+PageDown|Home', f: () => fitAll() },
  { id: 'flip', t: 'Flip the board', k: 'V B|Ctrl+F', f: () => flip() },
  { id: 'viewopts', t: 'Choose what the board shows', k: 'L', f: () => openPop('viewPop'), on: 'board' },
  { id: 'filter', t: 'Choose what can be selected', k: 'F12', f: () => openPop('filterPop'), on: 'board' },
  { id: 'others', t: 'Dim, hide or show other layers', k: 'Shift+S', f: () => { S.others = { dim: 'hide', hide: 'show', show: 'dim' }[S.others]; flash(`Other layers ${{ dim: 'dimmed', hide: 'hidden', show: 'shown' }[S.others]}.`); refresh(); }, on: 'board' },
  { id: 'down', t: 'Next layer', k: '+', f: () => stepLayer(1), on: 'board' },
  { id: 'up', t: 'Previous layer', k: '-', f: () => stepLayer(-1), on: 'board' },
  { id: 'rotate', t: 'Rotate the selection', k: 'Space', f: () => rotateSel(90) },
  { id: 'rotateback', t: 'Rotate the other way', k: 'Shift+Space', f: () => rotateSel(-90) },
  { id: 'lock', t: 'Lock or unlock the selected parts', k: '', f: () => lockSel() },
  { id: 'copper', t: 'Select all copper on this net', k: 'Ctrl+H', f: () => selectCopper(), on: 'board' },
  { id: 'similar', t: 'Select similar objects', k: 'Shift+F', f: () => selectSimilar() },
  { id: 'all', t: 'Select everything the filter allows', k: 'Ctrl+A', f: () => selectAll(), on: 'board' },
  { id: 'delete', t: 'Delete selected copper', k: 'Delete|Backspace', f: () => deleteSel() },
  { id: 'props', t: 'Edit properties', k: 'F11', f: () => { const i = $('#right input'); i ? (i.focus(), i.select()) : flash('Select something to edit first.'); } },
  ...[['left', 'Ctrl+Shift+L'], ['right', 'Ctrl+Shift+R'], ['top', 'Ctrl+Shift+T'], ['bottom', 'Ctrl+Shift+B'], ['centre', ''], ['middle', ''], ['across', 'Ctrl+Shift+H'], ['down', 'Ctrl+Shift+V']].map(([k, key]) => ({ id: 'al-' + k, t: ALIGN.find(a => a[0] === k)[1], k: key, f: () => align(k), on: 'board' })),
  { id: 'undo', t: 'Undo', k: 'Ctrl+Z', f: () => undo() },
  { id: 'drc', t: 'Board checks', k: 'T D', f: () => showDock('drc') },
  { id: 'erc', t: 'Schematic checks', k: '', f: () => showDock('erc') },
  { id: 'nets', t: 'Table of nets and rules', k: 'D R', f: () => showDock('nets') },
  { id: 'parts', t: 'Table of parts', k: '', f: () => showDock('parts') },
  { id: 'bom', t: 'Bill of materials', k: 'R I', f: () => { S.bom = true; showDock('parts'); } },
  { id: 'export', t: 'Export files', k: 'F F', f: () => openExport() },
  { id: 'simdrop', t: 'Simulate voltage drop', k: '', f: () => openSim('drop') },
  { id: 'simcurrent', t: 'Simulate current', k: '', f: () => openSim('current') },
  { id: 'simheat', t: 'Simulate heat', k: '', f: () => openSim('heat') },
  { id: 'simsig', t: 'Check the USB pair', k: '', f: () => openSim('signals') },
  { id: 'units', t: 'Switch units', k: 'Q', f: () => units() },
  { id: 'bare', t: 'Hide or show the side panels', k: 'F4', f: () => bare() },
  { id: 'theme', t: 'Switch between dark and light', k: '', f: () => theme() },
  { id: 'keys', t: 'Shortcuts and help', k: '?', f: () => openHelp() },
];
// Other tools people know. Anything not listed keeps its Altium key.
const KEYSETS = {
  altium: {},
  orcad: { route: 'F3', fit: 'F2', props: 'F4', measure: 'Shift+F4', bare: '' },
  kicad: { route: 'X', part: 'A', symbol: 'A', wire: 'W', rotate: 'R', rotateback: 'Shift+R', flip: '', fit: 'Home', props: 'E', measure: 'Ctrl+Shift+M', d3: 'Alt+3', others: 'Ctrl+H', copper: 'U' },
};
const keysOf = c => (KEYSETS[S.keys][c.id] ?? c.k).split('|').filter(Boolean);
const cmdHere = c => !c.on || (c.on === 'sch') === (S.view === 'sch');
const showKey = k => !k ? '' : k.split(' ').map(s => (MAC ? s.replace(/Ctrl\+(?=[KZA]$)/, '⌘').replace('Ctrl+', '⌃').replace('Alt+', '⌥').replace('Shift+', '⇧') : s.replace(/\+(?=.)/g, ' ')).replace('Delete', MAC ? '⌫' : 'Del').replace('PageDown', 'PgDn').replace(/-$/, '−')).join(' ');
function keyText(id) { const c = CMDS.find(c => c.id === id) || CMDS.find(c => c.id === 'al-' + id); return c ? showKey(keysOf(c)[0]) : ''; }
const runCmd = id => { const c = CMDS.find(c => c.id === id); hint(null); if (S.view === 'sim' && c.on) setView('board'); c.f(); };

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
  const f = { Space: turn, 'Shift+Space': turn, '/': turn, '+': () => board.routeVia(Math.min(7, S.layer + 1)), '-': () => board.routeVia(Math.max(0, S.layer - 1)), 2: () => board.routeVia(S.layer), Tab: () => { const i = $('#rw'); i.focus(); i.select(); }, 'Shift+W': () => { const i = $('#rw'); i.focus(); i.select(); }, 3: () => { const w = [...new Set([classOf(R.net).width, 0.15, 0.25, 0.3, 0.5, 0.8])]; R.w = w[(w.indexOf(R.w) + 1) % w.length]; board.moveRoute(...R.to); refresh(); }, Backspace: () => { if (R.done) { R.done--; undo(); board.moveRoute(...R.to); board.draw(); } else flash('Nothing drawn yet.'); } }[k];
  if (f) f(); return !!f;
}
function stepLayer(d) { if (S.route) { board.routeVia(clamp(S.layer + d, 0, 7)); return; } S.layer = (S.layer + d + 8) % 8; S.vis[S.layer] = true; flash(`${B.layers[S.layer]}, ${LAYER_ROLE[S.layer].toLowerCase()}.`); refresh(); }

/* ---- selecting several things ---- */
const partItem = ref => ({ kind: 'part', ref });
function setItems(items) {
  if (!items.length) { clearSel(); return; } const x = items[0];
  if (items.length === 1) { x.kind === 'part' ? selectPart(x.ref, 'board') : selectNet(x.kind === 'track' ? B.tracks[x.i][6] : B.vias[x.i][4], null, 'board', x); return; }
  S.sel = { kind: 'multi', items }; board.hl = schem.hl = null; refresh(); say(`${items.length} selected`);
}
function toggleItem(x) { const now = itemsOf(S.sel), k = itemKey(x); setItems(now.some(y => itemKey(y) === k) ? now.filter(y => itemKey(y) !== k) : [...now, x]); }
const hitItem = h => h.track !== undefined ? { kind: 'track', i: h.track } : h.via !== undefined ? { kind: 'via', i: h.via } : h.part ? partItem(h.part) : null;
// Left to right takes what is wholly inside; right to left takes anything touched.
function boxItems([x0, y0], [x1, y1], touch) {
  const a = [Math.min(x0, x1), Math.min(y0, y1), Math.max(x0, x1), Math.max(y0, y1)], F = S.filter, out = [], side = board.cam.fx < 0 ? 1 : 0;
  const has = b => touch ? b[0] < a[2] && b[2] > a[0] && b[1] < a[3] && b[3] > a[1] : b[0] >= a[0] && b[2] <= a[2] && b[1] >= a[1] && b[3] <= a[3], pt = (x, y) => x > a[0] && x < a[2] && y > a[1] && y < a[3];
  const edges = [[a[0], a[1], a[2], a[1]], [a[2], a[1], a[2], a[3]], [a[2], a[3], a[0], a[3]], [a[0], a[3], a[0], a[1]]];
  if (F.parts) for (const p of B.parts) if (p.box && p.ref && p.pads.length && p.s === side && has(p.box)) out.push(partItem(p.ref));
  if (F.tracks) B.tracks.forEach((t, i) => { if (!S.vis[t[5]] || (S.others === 'hide' && t[5] !== S.layer)) return; const p = pt(t[0], t[1]), q = pt(t[2], t[3]); if (touch ? p || q || edges.some(e => segSeg(e, t) < t[4] / 2) : p && q) out.push({ kind: 'track', i }); });
  if (F.vias) B.vias.forEach((v, i) => { if (touch ? pt(v[0], v[1]) : has([v[0] - v[2] / 2, v[1] - v[2] / 2, v[0] + v[2] / 2, v[1] + v[2] / 2])) out.push({ kind: 'via', i }); });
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
function editParts(label, ps, fn) {
  const was = ps.map(p => [p, p.x, p.y, p.r]); fn(); board.buildPads(); changed(netsOf(ps));
  pushUndo(label, () => { for (const [p, x, y, r] of was) { board.turnPart(p, r - p.r, true); board.movePart(p, x - p.x, y - p.y, true); } board.buildPads(); changed(netsOf(ps)); }); refresh();
}
function movable(ps) { const free = ps.filter(p => !p.locked); if (!free.length) flash(ps.length ? 'Locked. Unlock it to move it.' : 'Select a part first.'); return free; }
function rotateSel(deg = 90) {
  if (S.ghost) { board.turnPart(S.ghost, deg); board.draw(); return; } if (S.view === 'sim') return; const ps = movable(selParts()); if (!ps.length) return;
  const b = ps.reduce((b, p) => [Math.min(b[0], p.x), Math.min(b[1], p.y), Math.max(b[2], p.x), Math.max(b[3], p.y)], [1e9, 1e9, -1e9, -1e9]), X = (b[0] + b[2]) / 2, Y = (b[1] + b[3]) / 2, C = Math.cos(deg * Math.PI / 180), N = Math.sin(deg * Math.PI / 180);
  editParts(`Rotate ${ps.length > 1 ? ps.length + ' parts' : ps[0].ref}`, ps, () => { for (const p of ps) { const dx = p.x - X, dy = p.y - Y; board.movePart(p, X + dx * C + dy * N - p.x, Y - dx * N + dy * C - p.y, true); board.turnPart(p, deg, true); } });
}
function align(how) {
  const ps = movable(selParts()); if (ps.length < 2) { if (ps.length) flash('Select two or more parts first.'); return; }
  const i = ['left', 'centre', 'right', 'across'].includes(how) ? 0 : 1, lo = p => p.box[i], hi = p => p.box[i + 2], mid = p => (lo(p) + hi(p)) / 2, go = (p, d) => board.movePart(p, i ? 0 : d, i ? d : 0, true), min = Math.min(...ps.map(lo)), max = Math.max(...ps.map(hi));
  editParts(ALIGN.find(a => a[0] === how)[1], ps, () => {
    if (how === 'across' || how === 'down') { const q = [...ps].sort((a, b) => mid(a) - mid(b)), gap = (max - min - q.reduce((t, p) => t + hi(p) - lo(p), 0)) / (q.length - 1); let at = min; for (const p of q) { const w = hi(p) - lo(p); go(p, at - lo(p)); at += w + gap; } }
    else for (const p of ps) go(p, how === 'left' || how === 'top' ? min - lo(p) : how === 'right' || how === 'bottom' ? max - hi(p) : (min + max) / 2 - mid(p));
  });
}
function lockSel() { const ps = selParts(); if (!ps.length) { flash('Select a part first.'); return; } const on = !ps.every(p => p.locked); for (const p of ps) p.locked = on; flash(`${plural(ps.length, 'part')} ${on ? 'locked' : 'unlocked'}.`); refresh(); }
function editTracks(label, items, fn) { const T = items.map(x => B.tracks[x.i]), was = T.map(t => [t[4], t[5]]), nets = T.map(t => t[6]); T.forEach(fn); changed(nets); pushUndo(label, () => { T.forEach((t, k) => { [t[4], t[5]] = was[k]; }); changed(nets); }); refresh(); }
function deleteSel() {
  const it = itemsOf(S.sel), T = it.filter(x => x.kind === 'track').map(x => B.tracks[x.i]), V = it.filter(x => x.kind === 'via').map(x => B.vias[x.i]);
  if (!T.length && !V.length) { flash(it.length ? 'Parts come from the schematic. Delete them there.' : 'Select a track or via first.'); return; }
  const wasT = B.tracks.slice(), wasV = B.vias.slice(), nets = [...T.map(t => t[6]), ...V.map(v => v[4])], put = (a, list) => a.splice(0, a.length, ...list), goT = new Set(T), goV = new Set(V);
  put(B.tracks, wasT.filter(t => !goT.has(t))); put(B.vias, wasV.filter(v => !goV.has(v))); S.sel = board.hl = schem.hl = null; changed(nets);
  pushUndo('Delete copper', () => { put(B.tracks, wasT); put(B.vias, wasV); S.sel = null; changed(nets); }); refresh(); const n = unrouted(); flash(`Deleted ${plural(T.length + V.length, 'piece')} of copper.${n ? ` ${plural(n, 'connection')} to route.` : ''}`);
}

/* ---- right-click menus ---- */
const copy = t => navigator.clipboard?.writeText(t).then(() => flash(`Copied ${t}.`), () => flash('The browser did not allow copying.'));
function netMenu(net, at) {
  return [['Route from here', () => { setTool('route'); if (at) board.startRoute(...at); else act('route'); }, keyText('route')], ['Select all its copper', () => selectCopper(net), keyText('copper')], ['Zoom to net', () => { if (S.view === 'sch') setView('split'); selectNet(net); frameNet(net); }], S.view === 'board' && ['Show in schematic', () => { setView('split'); selectNet(net); }], ['Copy net name', () => copy(namePlain(netName(net)))]];
}
function menuFor(h, at) {
  const several = S.sel?.kind === 'multi', x = hitItem(h), inSel = x && itemsOf(S.sel).some(y => itemKey(y) === itemKey(x)); if (several && inSel) { const ps = selParts().length; return [ps && ['Rotate', () => rotateSel(), keyText('rotate')], ps && ['Lock or unlock', lockSel], ps > 1 && null, ...(ps > 1 ? ['left', 'top', 'across', 'down'].map(k => [ALIGN.find(a => a[0] === k)[1], () => align(k), keyText(k)]) : []), itemsOf(S.sel).length > ps && null, itemsOf(S.sel).length > ps && ['Delete copper', deleteSel, keyText('delete')], null, ['Clear selection', clearSel, 'Esc']]; }
  if (h.track !== undefined || h.via !== undefined) { selectNet(h.net, at, 'board', x); return [...netMenu(h.net, at), null, h.track !== undefined && ['Change width', () => { $('#tw').focus(); $('#tw').select(); }, keyText('props')], ['Select similar', selectSimilar, keyText('similar')], ['Delete', deleteSel, keyText('delete')]]; }
  if (h.part) {
    selectPart(h.part, S.view === 'sch' ? 'sch' : 'board'); const p = partByRef.get(h.part), y = symOf(p?.like || h.part); if (!p) return [['Copy name', () => copy(h.part)]];
    return [['Rotate', () => rotateSel(), keyText('rotate')], [p.locked ? 'Unlock' : 'Lock', lockSel], ['Select similar', selectSimilar, keyText('similar')], null, ['Show in both views', () => { setView('split'); selectPart(p.ref); }], /^http/.test(y?.ds) && ['Datasheet', () => act('datasheet')], ['Copy part name', () => copy(p.ref)], h.pad?.net && null, ...(h.pad?.net && !B.nets[h.pad.net].startsWith('unconnected') ? [[`Pin ${h.pad.n}, ${namePlain(netName(h.pad.net))}`], ...netMenu(h.pad.net, at).slice(0, 3)] : [])];
  }
  if (h.net) { selectNet(h.net, at, 'board'); return netMenu(h.net, at); }
  const c = id => { const q = CMDS.find(q => q.id === id); return [q.t, () => runCmd(id), keyText(id)]; };
  return S.view === 'sch' ? ['symbol', 'wire', 'label', 'power'].map(c).concat([null], [c('fit')]) : [c('route'), c('part'), c('measure'), null, c('fit'), c('flip'), c('d3'), null, c('viewopts'), c('filter'), c('all')];
}
let menuRun = [];
function openMenu(items, x, y) {
  items = items.filter(i => i !== false && i !== undefined && i !== 0).filter((i, k, a) => i || (k && a[k - 1] && k < a.length - 1)); const el = $('#menu'); menuRun = items; if (el.matches(':popover-open')) el.hidePopover();
  el.innerHTML = items.map((i, k) => !i ? '<hr>' : i[1] ? `<button role="menuitem" data-run="${k}" tabindex="-1"><span>${esc(i[0])}</span><kbd>${esc(i[2] || '')}</kbd></button>` : `<p>${esc(i[0])}</p>`).join('');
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
const POPS = {
  viewPop: () => `<h2>Layers</h2><div class="btns">${Object.keys(PRESETS).map(k => `<button class="btn" data-preset="${k}">${k}</button>`).join('')}</div><h2>Other layers <kbd>${keyText('others')}</kbd></h2><div class="seg wide" role="group">${[['dim', 'Dim'], ['hide', 'Hide'], ['show', 'Show']].map(([k, t]) => `<button data-others="${k}" aria-pressed="${S.others === k}">${t}</button>`).join('')}</div><h2>Show</h2>${[['silk', 'Silkscreen'], ['refs', 'Part names'], ['names', 'Net names on copper'], ['courtyard', 'Courtyards'], ['fab', 'Part outlines']].map(([k, t]) => tick(`data-show="${k}"`, S.show[k], t)).join('')}`,
  filterPop: () => `<h2>Clicks and boxes select</h2>${Object.keys(S.filter).map(k => `<div class="only">${tick(`data-filter="${k}"`, S.filter[k], { areas: 'Copper areas' }[k] || k[0].toUpperCase() + k.slice(1))}<button class="quiet" data-only="${k}">Only</button></div>`).join('')}<button class="btn" data-only="">Everything</button>`,
};
function fillPop(el) { el.innerHTML = POPS[el.id](); }
function openPop(id) { const el = $('#' + id), b = $(`[popovertarget="${id}"]`); b ? b.click() : el.togglePopover(); }
for (const id in POPS) {
  const el = $('#' + id); el.addEventListener('beforetoggle', e => { if (e.newState === 'open') { fillPop(el); const r = $(`[popovertarget="${id}"]`)?.getBoundingClientRect(); if (r) { el.style.left = clamp(r.left, 6, innerWidth - 236) + 'px'; el.style.top = r.bottom + 5 + 'px'; } } });
  el.addEventListener('change', e => { const d = e.target.dataset; if (d.show) S.show[d.show] = e.target.checked; if (d.filter) S.filter[d.filter] = e.target.checked; refresh(); });
  el.addEventListener('click', e => { const d = e.target.closest('button')?.dataset; if (!d) return; e.stopPropagation(); if (d.preset) B.layers.forEach((_, l) => { S.vis[l] = PRESETS[d.preset](l); }), S.vis[S.layer] || (S.layer = S.vis.indexOf(true)), view3d.ready && (view3d.layout(), view3d.render()); if (d.others) S.others = d.others; if ('only' in d) for (const k in S.filter) S.filter[k] = !d.only || k === d.only; fillPop(el); refresh(); });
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
  el.innerHTML = `<h2>${esc(g.val)}</h2><p>${esc(g.about || 'No description')}</p><div class="pair"><figure><canvas id="libSym"></canvas><figcaption>Symbol</figcaption></figure><figure><canvas id="libFp"></canvas><figcaption>Footprint</figcaption></figure></div>${kv([['Footprint', esc(g.fp)], ['Pads', pads], ['Size', `${fmt(b[2] - b[0], 2)} × ${fmtU(b[3] - b[1], 2)}`], ['Used by', esc(g.refs.join(', '))]])}<div class="btns"><button class="btn main" data-place="${g.p.ref}">Place on board</button>${/^http/.test(g.y?.ds) ? `<a class="btn" href="${esc(g.y.ds)}" target="_blank" rel="noopener noreferrer">Datasheet</a>` : ''}</div>`;
  preview(g.p, $('#libFp')); const cv = $('#libSym'); if (!g.y) return; const w = cv.clientWidth, h = cv.clientHeight, d = Math.min(devicePixelRatio || 1, 2), c = cv.getContext('2d'), q = schem.symBox(g.y), s = Math.min((w - 40) / (q[2] - q[0]), (h - 40) / (q[3] - q[1]), 14); cv.width = w * d; cv.height = h * d; c.setTransform(d * s, 0, 0, d * s, d * (w / 2 - (q[0] + q[2]) / 2 * s), d * (h / 2 - (q[1] + q[3]) / 2 * s)); c.lineCap = c.lineJoin = 'round';
  schem.symbol(c, { ...g.y, txt: [] }, { sym: css('--sym'), line: css('--symline'), ink: css('--ink'), ink2: css('--ink2'), small: s > 3.2, px: 1 / s });
}
function placePart(like) {
  const src = partByRef.get(like), p = structuredClone(src), pre = like.match(/^\D+/)[0]; let n = 1; while (partByRef.has(pre + n)) n++;
  p.ref = pre + n; p.like = src.like || like; p.added = true; p.moved = p.locked = false; for (const q of p.pads) { q.net = 0; delete q.ox; delete q.oy; }
  $('#library').close(); if (S.view === 'sch' || S.view === 'sim') setView('board'); if (S.dim === 3) setDim(2); B.parts.push(p); partByRef.set(p.ref, p); PART_LIST.push(p); S.sel = partItem(p.ref); S.tool = 'select'; S.ghost = p; board.hl = schem.hl = null; board.movePart(p, board.cam.x - p.x, board.cam.y - p.y); refresh();
}
function dropGhost(keep) {
  const p = S.ghost, gone = () => { B.parts.splice(B.parts.indexOf(p), 1); PART_LIST.splice(PART_LIST.indexOf(p), 1); partByRef.delete(p.ref); if (S.sel?.ref === p.ref) S.sel = null; board.buildPads(); facts(); };
  S.ghost = null; if (keep) { pushUndo('Place ' + p.ref, gone); flash(`Placed ${p.ref}.`); } else gone(); refresh();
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
function openHelp() { helpKeys(); $('#help').showModal(); }
function helpKeys() { $('#keyset').value = S.keys; $('#keyList').innerHTML = CMDS.filter(c => keysOf(c).length && !c.id.startsWith('al-')).map(c => `<div><dt>${esc(showKey(keysOf(c)[0]))}</dt><dd>${c.t}</dd></div>`).join(''); }
$('#keyset').addEventListener('change', e => { S.keys = e.target.value; try { localStorage.setItem('via-keys', S.keys); } catch {} helpKeys(); refresh(); });
