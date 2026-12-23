// Selection, views and input.
'use strict';
let flashTimer; function flash(t) { $('#hoverText').textContent = t; say(t); clearTimeout(flashTimer); flashTimer = setTimeout(() => { flashTimer = null; $('#hoverText').textContent = ''; }, 3200); }
const boardOn = () => S.view === 'board' || S.view === 'split' || S.view === 'sim';

/* ---- selection, shared by every view ---- */
function selectNet(net, origin, from, piece) {
  S.sel = piece || { kind: 'net', net }; S.route = null; board.light(net, origin && from === 'board' ? origin : null);
  const name = B.nets[net], i = schem.findNet(name); if (from !== 'sch' && i >= 0 && i !== S.sheet) { S.sheet = i; schem.cam.bounds = schem.bounds(); schem.cam.fit(); }
  schem.light(name, from === 'sch' ? origin : null); if (from !== 'sch' && (S.view === 'split' || S.view === 'sch')) schem.frame(name); if (S.dim === 3) view3d.paint(); if (from !== 'board' && S.dim === 2 && S.view === 'split') frameNet(net); refresh(); say(`Net ${namePlain(netName(net))} selected`);
}
function selectNetByName(name, origin, from) { const n = netIndex(name); if (n > 0) selectNet(n, origin, from); else { S.sel = { kind: 'schnet', name }; board.hl = null; schem.light(name, origin); refresh(); } }
function selectPart(ref, from) {
  S.sel = { kind: 'part', ref }; board.hl = schem.hl = null; const i = schem.findPart(ref), p = partByRef.get(ref);
  if (from !== 'sch' && i >= 0) { if (i !== S.sheet) { S.sheet = i; schem.cam.bounds = schem.bounds(); schem.cam.fit(); } const y = schem.sh.syms.find(y => y.ref === ref), b = schem.symBox(y), t = schem.cam.w ? schem.cam.target(b, Math.min(schem.cam.w, schem.cam.h) * 0.28) : null; if (t && S.view !== 'board') schem.cam.fly({ ...t, s: clamp(t.s, schem.cam.s, 9) }, () => schem.draw()); }
  if (from !== 'board' && p?.box && S.dim === 2 && board.cam.w) { if (p.pads.length && (p.s === 1) !== (board.cam.fx < 0)) board.cam.fx *= -1; const t = board.cam.target(p.box, Math.min(board.cam.w, board.cam.h) * 0.3); board.cam.fly({ ...t, s: Math.min(t.s, 60) }, () => board.draw()); }
  if (S.dim === 3) view3d.paint(); refresh(); say(`Part ${ref} selected`);
}
function frameNet(net) { const b = [1e9, 1e9, -1e9, -1e9], a = (x, y) => { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y); }; for (const t of B.tracks) if (t[6] === net) { a(t[0], t[1]); a(t[2], t[3]); } for (const p of B.parts) for (const q of p.pads) if (q.net === net) a(q.x, q.y); if (b[0] > b[2] || !board.cam.w) return; const t = board.cam.target([b[0] - 2, b[1] - 2, b[2] + 2, b[3] + 2], 50), f = board.cam.target(); board.cam.fly({ ...t, s: clamp(t.s, f.s, 34) }, () => board.draw()); }
function lookAt(x, y, s) { if (S.view === 'sch') setView('board'); if (S.dim === 3) return; board.cam.fly({ x, y, s: Math.max(s, board.cam.s) }, () => board.draw()); }
function clearSel() { S.sel = null; board.hl = schem.hl = null; S.measure = null; if (S.dim === 3) view3d.paint(); refresh(); }
function pushUndo(label, fn) { S.undo.push({ label, fn }); $('#saveState').textContent = 'Edited'; }
function undo() { const u = S.undo.pop(); if (!u) { flash('Nothing to undo.'); return; } u.fn(); if (!S.undo.length) $('#saveState').textContent = 'Saved'; refresh(); flash(`Undid: ${u.label[0].toLowerCase()}${u.label.slice(1)}.`); }

function openIssue(x) {
  S.sel = { kind: 'issue', issue: x }; board.hl = schem.hl = null; const q = x[3][0];
  if (x[4] && x[4] !== 1) { const name = x[4].split('/')[1] || '', i = name ? SCH.sheets.findIndex(s => s.name === name) : 0; if (S.view === 'board' || S.view === 'sim') setView('sch'); schem.go(i, false); schem.cam.fly({ x: q[1], y: q[2], s: 7 }, () => schem.draw()); }
  else { if (S.view === 'sch' || S.view === 'sim') setView('board'); if (S.dim === 3) setDim(2); const m = q[0].match(/ on ([FB]\.Cu|In\d\.Cu)/); if (m) S.layer = B.layers.indexOf(m[1]); board.cam.fly({ x: q[1], y: q[2], s: x[1].includes('courtyard') || x[1].startsWith('lib') ? 34 : 90 }, () => board.draw()); } refresh();
}

/* ---- palette ---- */
let palItems = [], palAt = 0;
let palKind = '';
function openPalette(kind = '') { palKind = kind; $('#palette').showModal(); const i = $('#palInput'); i.value = ''; i.placeholder = kind ? `Jump to a ${kind.toLowerCase()}` : 'Search or run a command'; i.focus(); palette(); }
function palette() {
  const q = $('#palInput').value.trim().toLowerCase(), score = s => { s = s.toLowerCase(); const i = s.indexOf(q); return i < 0 ? -1 : i === 0 ? 3 : /[\s_./+-]/.test(s[i - 1]) ? 2 : 1; };
  const all = [...CMDS.filter(c => !c.hide && cmdHere(c)).map(c => ({ t: c.t, k: showKey(keysOf(c)[0]), f: c.f, kind: 'Command' })), ...PART_LIST.map(p => ({ t: p.ref, sub: p.val, f: () => { if (S.view === 'sim') setView('board'); selectPart(p.ref); }, kind: 'Part' })), ...NET_LIST.map(n => ({ t: namePlain(n.name), sub: `${n.pins.length} pins`, f: () => { if (S.view === 'sim') setView('split'); selectNet(n.i); if (S.view === 'board' && S.dim === 2) frameNet(n.i); }, kind: 'Net' })), ...SCH.sheets.map((s, i) => ({ t: s.name, f: () => { if (S.view === 'board' || S.view === 'sim') setView('sch'); schem.go(i); }, kind: 'Sheet' }))].filter(x => !palKind || x.kind === palKind);
  palItems = (q ? all.map(x => [Math.max(score(x.t), score(x.sub || '') - 0.5), x]).filter(x => x[0] > 0).sort((a, b) => b[0] - a[0] || a[1].t.length - b[1].t.length).map(x => x[1]) : all).slice(0, 40); palAt = 0;
  $('#palList').innerHTML = palItems.length ? palItems.map((x, i) => `<li role="option" id="pal-${i}" data-i="${i}" aria-selected="${i === 0}"><span class="t">${esc(x.t)}</span>${x.sub ? `<small>${esc(x.sub)}</small>` : ''}${x.k ? `<kbd>${esc(x.k)}</kbd>` : ''}<small>${x.kind}</small></li>`).join('') : '<li>No match</li>'; $('#palInput').setAttribute('aria-activedescendant', palItems.length ? 'pal-0' : '');
}
function palMove(d) { if (!palItems.length) return; palAt = (palAt + d + palItems.length) % palItems.length; $$('#palList li').forEach((l, i) => l.setAttribute('aria-selected', i === palAt)); $('#pal-' + palAt).scrollIntoView({ block: 'nearest' }); $('#palInput').setAttribute('aria-activedescendant', 'pal-' + palAt); }
function palRun(i) { const x = palItems[i]; $('#palette').close(); x?.f(); }

/* ---- views and tools ---- */
const boardViews = v => v === 'sim' ? (sim.mode === 'signals' ? 'signals' : 'board') : v;
function runSim(soon) {
  sim.result = null; if (sim.mode === 'signals') { signals.render(); refresh(); return; } if (soon) { properties(); legend(); }
  setTimeout(() => { if (S.view !== 'sim') return; sim.run(); if (soon && sim.mode !== 'heat') { const area = sim.result.fields.map(f => f.reduce((t, v) => t + (v === v ? 1 : 0), 0)); S.layer = area.indexOf(Math.max(...area)); } if (S.dim === 3) view3d.paint(); refresh(); }, soon ? 30 : 0);
}
function legend() {
  const el = $('#legend'), R = S.view === 'sim' && sim.mode !== 'signals' && sim.result; el.hidden = !R; if (!R) return; const T = [4, 3, 2, 1, 0].map(k => R.lo + (R.top - R.lo) * k / 4);
  el.innerHTML = `<i style="background:${RAMP_CSS.replace('90deg', '0deg').replace('to right', 'to top')}"></i><div>${T.map((v, i) => `<span>${i === 0 && sim.mode === 'current' ? '≥ ' : ''}${sim.show(v)}</span>`).join('')}</div>`;
}
function setView(v) {
  if (v === S.view) return; const was = S.view; S.view = v; $('#work').dataset.view = boardViews(v);
  board.cam.bounds = v === 'sim' ? [EDGE_BOX[0], EDGE_BOX[1], EDGE_BOX[2] + 7, EDGE_BOX[3]] : EDGE_BOX; // room for the scale
  if (v === 'sim') { S.route = null; if (S.ghost) dropGhost(false); S.tool = 'select'; S.measure = null; S.sel = board.hl = schem.hl = null; board.cam.home = null; runSim(true); } if (was === 'sim') { sim.result = null; if (S.dim === 3) requestAnimationFrame(() => view3d.paint()); } sizeAll(); refresh(); slide(boardViews(was), boardViews(v));
}
// The final layout is set first, so cameras aim at the right size, then the panes slide into it.
const SHARE = { sch: '1fr 0fr', split: '1fr 1fr', board: '0fr 1fr' };
function slide(a, b) { if (a !== b && SHARE[a] && SHARE[b] && innerWidth > 620 && !matchMedia('(prefers-reduced-motion: reduce)').matches) $('#panes').animate([{ gridTemplateColumns: SHARE[a] }, { gridTemplateColumns: SHARE[b] }], { duration: 260, easing: 'cubic-bezier(.3, .7, .2, 1)' }); }
function openSim(m) { sim.mode = m; if (S.view !== 'sim') { setView('sim'); return; } $('#work').dataset.view = boardViews('sim'); sizeAll(); runSim(true); }
function setTool(t) { if (S.view === 'sch' || S.view === 'sim') setView('board'); if (S.dim === 3) setDim(2); S.tool = t; S.route = null; S.measure = null; if (t === 'route') { board.hl = schem.hl = null; S.sel = null; flash('Route: click a pad, via or track to start.'); } else if (!S.sel) board.hl = schem.hl = null; refresh(); }
function setDim(d) {
  if (d === S.dim) return; if (S.view === 'sch' || (S.view === 'sim' && sim.mode === 'signals')) setView('board');
  if (d === 3) { S.route = null; S.tool = 'select'; S.dim = 3; for (const a of $('#panes').getAnimations()) a.finish(); if (!view3d.enter()) { S.dim = 2; flash('3D needs WebGL and a connection to load its library.'); } refresh(); } else { view3d.setSpread(0); $('#spread').value = 0; view3d.leave(() => { S.dim = 2; refresh(); }); }
}
function flip() { if (S.dim === 3) return; board.cam.fx *= -1; S.layer = board.cam.fx < 0 ? 7 : 0; refresh(); }
function fitAll() { for (const c of [board.cam, schem.cam]) c.home = c.target(); if (S.dim === 3) { const d = [0.85, -0.42, view3d.fitDist(), 0, 0]; view3d.tween(d, d); } else board.cam.fly(board.cam.home, () => board.draw()); schem.cam.fly(schem.cam.home, () => schem.draw()); }
function units() { S.unit = S.unit === 'mm' ? 'mil' : 'mm'; $('#unitBtn').textContent = S.unit; if (S.view === 'sim' && sim.mode === 'signals') signals.render(); refresh(); }
function theme() { S.theme = S.theme === 'dark' ? 'light' : 'dark'; document.documentElement.dataset.theme = S.theme; try { localStorage.setItem('via-theme', S.theme); } catch {} if (view3d.ready) view3d.paint(); if (S.view === 'sim' && sim.mode === 'signals') signals.render(); refresh(); }
function bare() { $('#work').classList.toggle('bare'); sizeAll(); }
function showDock(k) { S.dock = k; refresh(); sizeAll(); }
function refresh() {
  const flat = S.view === 'sch' || (S.view === 'sim' && sim.mode === 'signals');
  $$('.views button').forEach(b => b.dataset.view === S.view ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current')); $$('[data-dim]').forEach(b => b.setAttribute('aria-pressed', +b.dataset.dim === S.dim)); $('#spreadBox').hidden = S.dim !== 3; $('#flipBtn').hidden = S.dim === 3; $('.viewctl .seg').hidden = flat; if (flat) $('#spreadBox').hidden = $('#flipBtn').hidden = true;
  $('#sheetSel').innerHTML = SCH.sheets.map((s, i) => `<option value="${i}" ${i === S.sheet ? 'selected' : ''}>${esc(s.name)}</option>`).join(''); $('#sheetSel').hidden = S.view !== 'split'; $('#gridSel').innerHTML = [0.025, 0.05, 0.1, 0.25, 0.5, 1.27].map(g => `<option value="${g}" ${g === S.grid ? 'selected' : ''}>${fmt(g, 3)}</option>`).join('');
  $('#boardCanvas').style.cursor = S.tool === 'select' ? 'default' : 'crosshair'; dock(); leftPanel(); properties(); toolStrip(); routeBar(); legend(); board.draw(); schem.draw(); zoomText();
  const e = ISSUES.filter(r => r.x[0] === 'e').length; $('#issuesBtn').innerHTML = `${mark('e')}${plural(e, 'error')} ${mark('w')}${plural(ISSUES.length - e, 'warning')}`;
}
const zoomText = () => { const c = S.view === 'sch' ? schem.cam : board.cam; $('#zoomText').textContent = S.dim === 3 && S.view !== 'sch' ? '3D' : Math.round(c.s / 3.7795 * 100) + '%'; };
function sizeAll() { schem.cam.resize(); board.cam.resize(); view3d.resize(); if (S.view === 'sim' && sim.mode === 'signals' && signals.cam) { signals.cam.home = null; signals.cam.resize(); signals.map(); } board.draw(); schem.draw(); zoomText(); }

/* ---- pointer input ---- */
function wire(canvas, view, hooks) {
  let drag = null, touches = new Map(), pinch = null; const pos = e => { const r = canvas.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; }, cam = () => view.cam;
  canvas.addEventListener('wheel', e => { e.preventDefault(); cancelAnimationFrame(cam().raf); const [x, y] = pos(e); if (e.ctrlKey || e.metaKey || (e.deltaMode === 1 || (!e.deltaX && Math.abs(e.deltaY) >= 100))) cam().zoomAt(x, y, Math.exp(-clamp(e.deltaY, -120, 120) * (e.ctrlKey ? 0.012 : 0.0025))); else { cam().x += e.deltaX / cam().s / cam().fx; cam().y += e.deltaY / cam().s; } view.draw(); zoomText(); }, { passive: false });
  canvas.addEventListener('pointerdown', e => { cancelAnimationFrame(cam().raf); canvas.setPointerCapture(e.pointerId); const p = pos(e); touches.set(e.pointerId, p); if (touches.size === 2) { const [a, b] = [...touches.values()]; pinch = Math.hypot(a[0] - b[0], a[1] - b[1]); drag = null; return; } tip(null); drag = { p, last: p, pan: e.button === 1 || e.button === 2 || e.pointerType === 'touch', moved: false, item: e.button === 0 && !e.ctrlKey && e.pointerType !== 'touch' ? hooks.grab?.(cam().toWorld(...p), e) : null }; drag.box = !drag.pan && !drag.item && hooks.boxed && S.tool === 'select' && S.view !== 'sim' && !S.ghost && cam().toWorld(...p); });
  canvas.addEventListener('pointermove', e => {
    const p = pos(e); if (touches.has(e.pointerId)) touches.set(e.pointerId, p); if (touches.size === 2 && pinch) { const [a, b] = [...touches.values()], d = Math.hypot(a[0] - b[0], a[1] - b[1]); cam().zoomAt((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, d / pinch); pinch = d; view.draw(); return; } const w = cam().toWorld(...p);
    if (drag) { if (Math.hypot(p[0] - drag.p[0], p[1] - drag.p[1]) > 4) drag.moved = true; if (drag.moved) { if (drag.item) hooks.drag(drag.item, w); else if (drag.box) { S.box = { a: drag.box, b: w, touch: p[0] < drag.p[0], sch: view === schem }; view.draw(); } else { cam().x -= (p[0] - drag.last[0]) / cam().s / cam().fx; cam().y -= (p[1] - drag.last[1]) / cam().s; view.draw(); } drag.last = p; } } if (!drag || S.route) hooks.move(w, !!drag); coords(w); tip(drag ? null : e);
  });
  const up = e => { touches.delete(e.pointerId); if (touches.size < 2) pinch = null; if (!drag) return; const d = drag; drag = null; if (d.moved) { if (d.item) hooks.drop(d.item); else if (S.box) { const b = S.box; S.box = null; hooks.boxed(b, e.shiftKey); } return; } const w = cam().toWorld(...d.p); if (e.button === 2 || (MAC && e.ctrlKey && e.button === 0)) hooks.menu(w, e); else if (!d.pan || e.pointerType === 'touch') { mark0 = w; hooks.click(w, e); } }; canvas.addEventListener('pointerup', up); canvas.addEventListener('pointercancel', e => { touches.delete(e.pointerId); drag = S.box = null; view.draw(); }); canvas.addEventListener('contextmenu', e => e.preventDefault()); canvas.addEventListener('pointerleave', () => { tip(null); if (S.hover) { S.hover = null; view.draw(); } }); if (hooks.dbl) canvas.addEventListener('dblclick', e => hooks.dbl(cam().toWorld(...pos(e))));
  canvas.addEventListener('keydown', e => { const k = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key], c = cam(); if (k) { c.x += k[0] * 40 / c.s * c.fx; c.y += k[1] * 40 / c.s; } else if (e.key === 'PageUp' && !e.ctrlKey) c.zoomAt(c.w / 2, c.h / 2, 1.25); else if (e.key === 'PageDown' && !e.ctrlKey) c.zoomAt(c.w / 2, c.h / 2, 0.8); else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) { const r = canvas.getBoundingClientRect(), x = itemsOf(S.sel)[0]; openMenu(menuFor(x?.kind === 'part' ? { part: x.ref } : x?.kind === 'track' ? { track: x.i, net: B.tracks[x.i][6] } : x?.kind === 'via' ? { via: x.i, net: B.vias[x.i][4] } : {}), r.left + r.width / 2, r.top + r.height / 2); e.preventDefault(); return; } else return; e.preventDefault(); e.stopPropagation(); view.draw(); zoomText(); });
}
// Position, and distance from the last click.
let mark0 = null;
function coords(w) { $('#coords').innerHTML = `${fmt(w[0], 2)}, ${fmt(w[1], 2)}${mark0 ? `<i>Δ ${fmt(w[0] - mark0[0], 2)}, ${fmt(w[1] - mark0[1], 2)}</i>` : ''}`; }
const hoverSame = (a, b) => a?.net === b?.net && a?.part === b?.part && a?.sheet === b?.sheet;
// Details appear at the pointer, not in a far corner.
let under = null;
function hoverText(t, sub) { under = t ? [t, sub] : null; }
function tip(e) { const el = $('#tip'); if (!under || !e || e.pointerType === 'touch') { el.hidden = true; return; } el.hidden = false; el.innerHTML = `<b>${esc(under[0])}</b>${under[1] ? `<span>${esc(under[1])}</span>` : ''}`; const w = el.offsetWidth, h = el.offsetHeight; el.style.transform = `translate(${e.clientX + 16 + w > innerWidth ? e.clientX - w - 12 : e.clientX + 16}px, ${e.clientY + 18 + h > innerHeight ? e.clientY - h - 12 : e.clientY + 18}px)`; }
wire($('#boardCanvas'), board, {
  // Press and drag moves a part, or every selected part when it is one of them.
  grab([x, y], e) {
    if (S.tool !== 'select' || S.view === 'sim' || S.ghost || e.shiftKey || !S.filter.parts) return null; const h = board.hit(x, y, S.filter), p = h.part && h.track === undefined && partByRef.get(h.part); if (!p) return null;
    const many = selParts(), ps = (many.includes(p) ? many : [p]).filter(q => !q.locked); return { p, ps, was: ps.map(q => [q, q.x, q.y]), x: p.x, y: p.y, ox: x - p.x, oy: y - p.y, nets: netsOf(ps).filter(n => n && !B.zones.some(z => z.n === n)) };
  },
  drag(d, [x, y]) {
    if (!d.on) { d.on = true; if (!d.ps.length) flash(`${d.p.ref} is locked.`); else if (!itemsOf(S.sel).some(q => q.ref === d.p.ref)) selectPart(d.p.ref, 'board'); } if (!d.ps.length) return;
    const g = S.grid, dx = Math.round((x - d.ox) / g) * g - d.p.x, dy = Math.round((y - d.oy) / g) * g - d.p.y; if (!dx && !dy) return; for (const p of d.ps) board.movePart(p, dx, dy, true); board.buildPads(); for (const n of new Set(d.nets)) NET[n].rats = ratsOf(n); board.draw(); properties();
  },
  drop(d) { if (!d.ps.length) return; const back = d.was, nets = netsOf(d.ps); changed(nets); pushUndo(`Move ${d.ps.length > 1 ? d.ps.length + ' parts' : d.p.ref}`, () => { for (const [p, x, y] of back) board.movePart(p, x - p.x, y - p.y, true); board.buildPads(); changed(nets); }); refresh(); },
  boxed(b, add) { addItems(boxItems(b.a, b.b, b.touch), add); },
  menu(w, e) { if (S.view === 'sim') return; if (S.route || S.ghost) { cancel(); return; } openMenu(menuFor(board.hit(...w, S.filter), w), e.clientX, e.clientY); },
  move([x, y], dragging) {
    if (S.ghost) { const g = S.grid, p = S.ghost; board.movePart(p, Math.round(x / g) * g - p.x, Math.round(y / g) * g - p.y); hoverText(''); board.draw(); return; }
    if (S.route) { hoverText(''); board.moveRoute(x, y); board.draw(); return; } if (S.measure && !S.measure.done) { S.measure.b = [x, y]; board.draw(); }
    if (S.view === 'sim') { const v = sim.sample(x, y); v ? hoverText(sim.show(v.v), sim.mode === 'heat' ? '' : B.layers[v.l] + (sim.mode === 'drop' ? `, ${(RAILS[sim.rail].volts - v.v).toFixed(4)} V left` : '')) : hoverText(''); return; } if (dragging) return;
    const h = board.hit(x, y, S.filter), nh = h.net || h.part ? { net: h.net, part: h.pad || !h.net ? h.part : undefined } : null, changed = !hoverSame(nh, S.hover); S.hover = nh; if (changed) { board.draw(); if (S.view === 'split') schem.draw(); }
    const n = h.net && namePlain(netName(h.net)); if (h.pad) hoverText(`${h.part} pin ${h.pad.n}`, n); else if (h.track !== undefined) hoverText(n, `${B.layers[B.tracks[h.track][5]]}, ${fmtU(B.tracks[h.track][4], 3)} wide`); else if (h.via !== undefined) hoverText(n, `Via, ${fmtU(B.vias[h.via][2], 2)}`); else if (h.part) hoverText(h.part, partByRef.get(h.part).val); else hoverText(h.net ? n : '', h.net ? `Copper area, ${B.layers[S.layer]}` : '');
  },
  click([x, y], e) {
    if (S.ghost) { dropGhost(true); return; }
    if (S.tool === 'route') { if (!S.route) { board.startRoute(x, y); if (S.route) flash('Click to place a corner. Esc to stop.'); } else { board.moveRoute(x, y); board.commitRoute(); } return; } if (S.tool === 'measure') { if (!S.measure || S.measure.done) S.measure = { a: [x, y] }; else { S.measure.b = [x, y]; S.measure.done = true; } board.draw(); return; }
    if (S.view === 'sim') { const v = sim.sample(x, y); if (v) flash(sim.show(v.v) + (sim.mode === 'heat' ? '' : ' on ' + B.layers[v.l])); return; }
    const h = board.hit(x, y, S.filter); if (e.shiftKey) { const x = hitItem(h); if (x) toggleItem(x); return; } if (h.pad?.net && (e.metaKey || e.ctrlKey || !S.filter.parts)) { selectNet(h.net, [x, y], 'board'); return; }
    if (h.track !== undefined) selectNet(h.net, [x, y], 'board', { kind: 'track', i: h.track }); else if (h.via !== undefined) selectNet(h.net, [x, y], 'board', { kind: 'via', i: h.via }); else if (h.pad && h.net && S.sel?.kind === 'part' && S.sel.ref === h.part) selectNet(h.net, [x, y], 'board'); else if (h.part) selectPart(h.part, 'board'); else if (h.net) selectNet(h.net, [x, y], 'board'); else clearSel();
  },
  dbl() { if (S.route) { S.route = null; refresh(); } },
});
wire($('#schCanvas'), schem, {
  move([x, y], dragging) { if (dragging) return; const h = schem.hit(x, y), n = h.netName ? Math.max(0, netIndex(h.netName)) : 0, nh = h.part || n || h.sheet ? { net: n || undefined, part: h.netName ? undefined : h.part, sheet: h.sheet } : null, changed = !hoverSame(nh, S.hover); S.hover = nh; if (changed) { schem.draw(); if (S.view === 'split') board.draw(); } $('#schCanvas').style.cursor = h.sheet ? 'pointer' : 'default'; h.sheet ? hoverText(h.sheet, 'Open sheet') : h.netName ? hoverText(namePlain(netShort(h.netName)), n ? `${NET[n].pins.length} pins, ${fmtU(NET[n].len, 1)} on the board` : '') : h.part ? hoverText(h.part, schem.sh.syms.find(s => s.ref === h.part).val) : hoverText(''); },
  boxed(b, add) { const x0 = Math.min(b.a[0], b.b[0]), x1 = Math.max(b.a[0], b.b[0]), y0 = Math.min(b.a[1], b.b[1]), y1 = Math.max(b.a[1], b.b[1]); addItems(schem.sh.syms.filter(y => { if (y.pw || !partByRef.has(y.ref)) return false; const q = schem.symBox(y); return b.touch ? q[0] < x1 && q[2] > x0 && q[1] < y1 && q[3] > y0 : q[0] > x0 && q[2] < x1 && q[1] > y0 && q[3] < y1; }).map(y => partItem(y.ref)), add); },
  menu([x, y], e) { const h = schem.hit(x, y); openMenu(menuFor(h.netName && netIndex(h.netName) > 0 ? { net: netIndex(h.netName) } : h.netName ? {} : { part: h.part }), e.clientX, e.clientY); },
  click([x, y], e) { const h = schem.hit(x, y); if (e.shiftKey) { if (h.part && !h.netName) toggleItem(partItem(h.part)); return; } if (h.sheet) schem.go(SCH.sheets.findIndex(s => s.name === h.sheet)); else if (h.netName) selectNetByName(h.netName, [x, y], 'sch'); else if (h.part) selectPart(h.part, 'sch'); else clearSel(); },
});

/* ---- clicks and keys ---- */
function act(a) {
  const [k, v] = a.split(':'), s = S.sel, net = board.hl?.net;
  if (k === 'rotate') rotateSel(); else if (k === 'lock') lockSel(); else if (k === 'delete') deleteSel(); else if (k === 'align') align(v); else if (k === 'schematic') { setView('split'); s.kind === 'part' ? selectPart(s.ref) : selectNet(net, null, null, s); } else if (k === 'board') { setView('split'); s.kind === 'part' ? selectPart(s.ref) : selectNet(net); } else if (k === '3d') setDim(3); else if (k === 'heat') openSim('heat'); else if (k === 'signals') openSim('signals'); else if (k === 'rail') { sim.rail = +v; openSim('drop'); }
  else if (k === 'route') { setTool('route'); const q = NET[net].pins[0]?.[1]; if (q) { if (q.l >= 0) S.layer = q.l; board.startRoute(q.x, q.y); lookAt(q.x, q.y, 30); } } else if (k === 'datasheet') window.open(symOf(partByRef.get(s.ref)?.like || s.ref).ds, '_blank', 'noopener'); else if (k === 'fix') flash('Shown for layout. Fixes are not built in this mockup.');
  else if (k === 'issue') { const r = ISSUES.find(r => r.x === s.issue), g = ISSUES.filter(q => q.x[1] === r.x[1] && q.erc === r.erc); openIssue(g[(g.indexOf(r) + +v + g.length) % g.length].x); }
  else if (k === 'hot') { const [x, y, l] = sim.result.at; if (sim.mode !== 'heat') S.layer = l; if (S.dim === 3) setDim(2); board.cam.fly({ x, y, s: 45 }, () => board.draw()); refresh(); }
}
document.addEventListener('click', e => {
  const b = e.target.closest('button, li[data-i]'); if (!b) return; const d = b.dataset; if (d.act) { act(d.act); return; }
  if (d.view) setView(d.view); else if (d.layer) { if (S.route) { board.routeVia(+d.layer); return; } S.layer = +d.layer; S.vis[S.layer] = true; refresh(); } else if (d.eye) { S.vis[d.eye] = !S.vis[d.eye]; refresh(); if (view3d.ready) { view3d.layout(); view3d.render(); } } else if (d.cmd) { b.closest('dialog')?.close(); runCmd(d.cmd); } else if (d.pick) setItems(d.pick.split(' ').map(partItem)); else if (d.rail) { sim.rail = +d.rail; runSim(true); } else if (d.lib) { libAt = d.lib; libList(); } else if (d.place) placePart(d.place); else if ('bom' in d) { S.bom = !S.bom; delete SORT.parts; refresh(); } else if ('csv' in d) saveTable();
  else if (d.list) { S.list = d.list; $('#listFilter').value = ''; leftPanel(); } else if (d.kind) { dockKind = d.kind; const g = ISSUES.filter(r => r.x[1] === d.kind); if (!S.dock || (S.dock !== 'drc' && S.dock !== 'erc') || g[0].erc !== (S.dock === 'erc')) S.dock = g[0].erc ? 'erc' : 'drc'; openIssue(g[0].x); sizeAll(); } else if ('allpins' in d) { S.allPins = true; properties(); } else if (d.shut) { S.shut.has(d.shut) ? S.shut.delete(d.shut) : S.shut.add(d.shut); properties(); }
  else if (d.sort) { const [id, c] = d.sort.split(':'), o = SORT[id]; SORT[id] = { c: +c, d: o?.c === +c ? -o.d : 1 }; dockTable(); $(`[data-sort="${d.sort}"]`)?.focus(); }
  else if (d.dock) { if (d.dock === S.dock && b.closest('.status')) { S.dock = null; refresh(); sizeAll(); } else showDock(d.dock); } else if ('dockClose' in d) { S.dock = null; refresh(); sizeAll(); }
  else if (d.net) { if (S.view === 'sim') setView('split'); selectNet(+d.net); if (S.view === 'board' && S.dim === 2) frameNet(+d.net); } else if (d.part) { if (S.view === 'sim') { const p = partByRef.get(d.part); if (S.dim === 2) board.cam.fly({ ...board.cam.target(p.box, Math.min(board.cam.w, board.cam.h) * 0.34) }, () => board.draw()); } else selectPart(d.part); } else if (d.sheet) { if (S.view === 'board') setView('sch'); schem.go(+d.sheet); }
  else if (d.tool) runCmd(d.tool); else if (d.dim) setDim(+d.dim); else if (d.sim) openSim(d.sim); else if (d.issue) openIssue(ISSUES.find(r => r.id === d.issue).x);
  else if (d.i) palRun(+d.i);
  else if (d.try) { $('#help').close(); ({ net: () => { setView('split'); selectNet(netIndex('/Connectors/SPI.SCK')); }, '3d': () => { setView('board'); setDim(3); }, route: () => setTool('route'), issues: () => { setView('board'); showDock('drc'); }, signals: () => openSim('signals'), drop: () => openSim('drop'), heat: () => openSim('heat') })[d.try](); }
  if (innerWidth <= 900 && (d.net || d.part)) leftOpen(false);
});
function leftOpen(on) { $('#left').classList.toggle('open', on); $('#toggleLeft').setAttribute('aria-expanded', on); }
$('#toggleLeft').onclick = () => leftOpen(!$('#left').classList.contains('open')); $('#openPalette').onclick = () => openPalette(); $('#exportBtn').onclick = openExport; $('#themeBtn').onclick = theme; $('#helpBtn').onclick = openHelp; $('#flipBtn').onclick = flip; $('#fitBtn').onclick = fitAll; $('#unitBtn').onclick = units; $('#spread').oninput = e => view3d.setSpread(e.target.value / 100);
$('#palInput').addEventListener('input', palette); $('#palInput').addEventListener('keydown', e => { if (e.key === 'ArrowDown') palMove(1); else if (e.key === 'ArrowUp') palMove(-1); else if (e.key === 'Enter') palRun(palAt); else return; e.preventDefault(); }); $('#palList').addEventListener('pointermove', e => { const l = e.target.closest('li[data-i]'); if (l && +l.dataset.i !== palAt) palMove(+l.dataset.i - palAt); }); for (const d of $$('dialog')) d.addEventListener('click', e => { if (e.target === d) d.close(); });
$('#listFilter').addEventListener('input', sideList); $('#sheetSel').addEventListener('change', e => schem.go(+e.target.value));
$('#dockHead').addEventListener('input', e => { if (e.target.id === 'dockFilter') { dockFilter[S.dock] = e.target.value; dockTable(); } if (e.target.id === 'dockKind') { dockKind = e.target.value; dockTable(); } });
$('#gridSel').addEventListener('change', e => { S.grid = +e.target.value; e.target.blur(); refresh(); });
{ const g = $('#grip'), size = h => { $('#dock').style.setProperty('--dock', clamp(h, 90, innerHeight * 0.6) + 'px'); sizeAll(); }; g.addEventListener('pointerdown', e => { g.setPointerCapture(e.pointerId); const y = e.clientY, h = $('#dock').offsetHeight; g.onpointermove = m => size(h + y - m.clientY); }); g.addEventListener('pointerup', () => g.onpointermove = null); g.addEventListener('keydown', e => { const d = { ArrowUp: 20, ArrowDown: -20 }[e.key]; if (d) { e.preventDefault(); size($('#dock').offsetHeight + d); } }); }
$('#right').addEventListener('change', e => {
  const t = e.target, d = t.dataset; if (t.id === 'routeMode') { if (t.value !== 'Highlight') { flash(`${t.value} is not built in this mockup.`); t.value = 'Highlight'; } return; }
  if (t.id === 'tl') { editTracks('Change layer', itemsOf(S.sel).filter(x => x.kind === 'track'), q => { q[5] = +t.value; }); return; }
  if (d.class) { const n = B.nets[+d.class], was = B.assign[n], put = v => { if (v && v !== 'Default') B.assign[n] = v; else delete B.assign[n]; }; put(t.value); pushUndo('Change class', () => put(was)); refresh(); return; }
  if (d.load !== undefined || 'ambient' in d) { const v = Number(t.value), bad = !t.value.trim() || !isFinite(v) || ('ambient' in d ? v < -60 || v > 150 : v < 0 || v > 50); t.setAttribute('aria-invalid', bad); if (bad) { flash(`Enter a number from ${'ambient' in d ? '−60 to 150' : '0 to 50'}. Nothing was changed.`); return; } if ('ambient' in d) HEAT.ambient = v; else if (sim.mode === 'heat') HEAT.parts[+d.load][1] = v; else RAILS[sim.rail].loads[+d.load][2] = v; runSim(); return; }
  const bad = () => { t.setAttribute('aria-invalid', 'true'); flash('Not a usable number. Try 12.7, 100 mil or 2.54*3.'); }, v = d.field === 'pr' ? (t.value.trim() === '' ? NaN : Number(t.value)) : evalLength(t.value.trim());
  if (d.cls) { const [name, key] = d.cls.split(':'), c = B.classes.find(c => c.name === name), was = c[key]; if (v === null || !(v > 0) || v > 20) { bad(); return; } c[key] = v; pushUndo(`Change ${name} ${key}`, () => { c[key] = was; }); refresh(); return; }
  if (!d.field) return; if (v === null || !isFinite(v) || Math.abs(v) > 2000) { bad(); return; }
  if (d.field === 'rw' || d.field === 'tw') { if (v < 0.05 || v > 20) { bad(); return; } if (d.field === 'tw') editTracks('Change width', itemsOf(S.sel).filter(x => x.kind === 'track'), q => { q[4] = v; }); else { S.route.w = v; board.moveRoute(...S.route.to); board.draw(); refresh(); } return; }
  const p = partByRef.get(S.sel.ref); if (p.locked) { flash('Locked. Unlock it to move it.'); refresh(); return; } editParts('Edit ' + p.ref, [p], () => { if (d.field === 'px') board.movePart(p, v - p.x, 0, true); if (d.field === 'py') board.movePart(p, 0, v - p.y, true); if (d.field === 'pr') board.turnPart(p, v - p.r, true); });
});
$('#right').addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.tagName === 'INPUT') e.target.blur(); });
function cancel() { if (S.ghost) dropGhost(false); else if (S.route) { S.route = null; board.hl = schem.hl = null; refresh(); } else if (S.tool !== 'select') { S.measure = null; setTool('select'); } else clearSel(); }
document.addEventListener('keydown', e => {
  const typing = /INPUT|SELECT|TEXTAREA/.test(e.target.tagName) && !/range|checkbox/.test(e.target.type), onButton = e.target.closest?.('button, [popover]') && (e.key === ' ' || e.key === 'Enter');
  if ($('dialog[open]') || (typing && !(e.key.toLowerCase() === 'k' && (e.metaKey || e.ctrlKey))) || onButton) return;
  if (S.route && routeKey(e)) { e.preventDefault(); return; } if (pressKey(e)) { e.preventDefault(); return; } if (e.key === 'Escape') cancel();
});

/* ---- start ---- */
try { S.theme = localStorage.getItem('via-theme') || 'dark'; } catch {} document.documentElement.dataset.theme = S.theme; try { const k = localStorage.getItem('via-keys'); if (KEYSETS[k]) S.keys = k; } catch {} $('#palKey').textContent = showKey('Ctrl+K');
S.sheet = SCH.sheets.findIndex(s => s.name === 'nPM1300'); board.cam = new Camera($('#boardCanvas'), EDGE_BOX, 22); schem.cam = new Camera($('#schCanvas'), schem.bounds(), 16);
{ const o = new ResizeObserver(sizeAll); for (const p of $$('.pane')) o.observe(p); } sizeAll(); refresh(); document.fonts?.ready.then(() => { board.draw(); schem.draw(); }); matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', () => refresh());
// #sim-heat, #board, #schematic and so on open that view directly.
function route() { const h = location.hash.slice(1); ({ schematic: () => setView('sch'), board: () => setView('board'), '3d': () => { setView('board'); setDim(3); }, 'show-issues': () => { setView('board'); showDock('drc'); }, 'sim-drop': () => openSim('drop'), 'sim-current': () => openSim('current'), 'sim-heat': () => openSim('heat'), 'sim-signals': () => openSim('signals') })[h]?.(); } route(); addEventListener('hashchange', route);
if (!location.hash) selectNet(netIndex('VSYS'), null, 'board'); // open on something lit, so the first view shows what linking looks like
