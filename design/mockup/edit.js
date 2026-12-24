// Editing by hand: moving symbols, wires and labels in the schematic, sending new parts to the board,
// and dragging tracks and vias on the board.
'use strict';

/* ---- schematic: pick up, move, turn, delete, copy ---- */
// Edits go to the drawing last clicked, so Space turns the symbol in one half of a split and the footprint in the other.
const schActive = () => S.view === 'sch' || (S.view === 'split' && S.side === 'sch' && S.focus === 'sch');
const put = (a, list) => a.splice(0, a.length, ...list), r4 = v => Math.round(v * 1e4) / 1e4, onG = v => Math.round(v / G) * G, at2 = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.02;
const schItem = h => h.part ? partItem(h.part) : h.wire ? { kind: 'wire', i: schem.sh.wires.indexOf(h.wire), net: netIndex(h.netName) } : h.sym ? { kind: 'pwr', i: schem.sh.syms.indexOf(h.sym), net: netIndex(h.netName) } : h.label ? { kind: 'label', i: schem.sh.labels.indexOf(h.label), net: netIndex(h.netName) } : null;
function schPicked(items = itemsOf(S.sel)) { const sh = schem.sh, refs = new Set(items.filter(x => x.kind === 'part').map(x => x.ref)), of = (k, a) => items.filter(x => x.kind === k).map(x => a[x.i]).filter(Boolean); return { syms: new Set([...sh.syms.filter(y => !y.pw && refs.has(y.ref)), ...of('pwr', sh.syms)]), wires: new Set(of('wire', sh.wires)), labels: new Set(of('label', sh.labels)) }; }
// A turned two-pin part gets its name and value beside it, or above and below, so they never sit on it.
function mapSym(y, f) {
  const o = mapped(y, f); if (y.pw || y.pins.length !== 2 || y.txt.length > 2) return o; if (wayOf(o) === wayOf(y)) return o;
  const b = bodyOf(o), up = Math.abs(o.pins[0][0] - o.pins[1][0]) < 0.02, mx = (b[0] + b[2]) / 2, my = (b[1] + b[3]) / 2; o.txt = o.txt.map((t, i) => { const q = [...t]; [q[1], q[2]] = up ? [b[2] + 0.6, my + (i ? 1 : -1) * (o.txt.length > 1 ? 0.95 : 0)] : [mx, i ? b[3] + 1.2 : b[1] - 1.2]; q[3] = 0; q[5] = up ? 'left' : 'center'; q[7] = 'middle'; return q; }); return o;
}
const wayOf = s => [Math.sign(r4(s.pins[1][0] - s.pins[0][0])), Math.sign(r4(s.pins[1][1] - s.pins[0][1]))].join();
// Of the places beside a turned part, its name and value take the one that covers the fewest wires, pins and symbols.
function seatText(y, old, sh) {
  if (y.pw || y.pins.length !== 2 || y.txt.length > 2 || wayOf(y) === wayOf(old)) return; const b = bodyOf(y), up = wayOf(y).startsWith('0'), mx = (b[0] + b[2]) / 2, my = (b[1] + b[3]) / 2, two = y.txt.length > 1, at = [], xs = [b[0], b[2], ...y.pins.map(p => p[0])], side = d => [Math.max(...xs) + d, Math.min(...xs) - d].forEach((x, k) => at.push([[x, my - (two ? 0.95 : 0), k ? 'right' : 'left'], [x, my + 0.95, k ? 'right' : 'left']])), over = d => at.push([[mx, b[1] - d - (two ? 1.9 : 0), 'center'], [mx, b[1] - d, 'center']], [[mx, b[3] + d, 'center'], [mx, b[3] + d + 1.9, 'center']]);
  if (!up) at.push([[mx, b[1] - 1.2, 'center'], [mx, b[3] + 1.2, 'center']]); for (const d of [0, 1.27, 2.54, 5.08]) { if (!up) over(1.2 + d); side(0.6 + d); }
  const rects = [...sh.wires.map(w => [Math.min(w[0], w[2]), Math.min(w[1], w[3]), Math.max(w[0], w[2]), Math.max(w[1], w[3])]), ...sh.syms.filter(q => q !== y).flatMap(q => [...(q.g.length ? [bodyOf(q)] : []), ...q.txt.map(boxOf)]), ...sh.labels.map(l => [l[1] - 0.6, l[2] - 0.6, l[1] + 0.6, l[2] + 0.6])], cost = p => p.slice(0, y.txt.length).reduce((t, [x, z, al], i) => { const r = boxOf([y.txt[i][0], x, z, 0, y.txt[i][4], al]); return t + rects.filter(q => q[0] < r[2] && q[2] > r[0] && q[1] < r[3] && q[3] > r[1]).length; }, 0);
  const best = at.map(p => [cost(p), p]).sort((p, q) => p[0] - q[0])[0][1]; y.txt = y.txt.map((t, i) => { const q = [...t]; [q[1], q[2], q[5]] = best[i]; q[3] = 0; q[7] = 'middle'; return q; });
}
// Roughly the space a piece of upright text takes.
const boxOf = t => { const w = String(t[0]).length * t[4] * 0.55, x = t[5] === 'left' ? 0 : t[5] === 'right' ? w : w / 2, h = t[4] * 0.6; return t[3] % 180 ? [t[1] - h, t[2] - w, t[1] + h, t[2] + w] : [t[1] - x, t[2] - h, t[1] - x + w, t[2] + h]; };
const mapped = (y, f) => ({ ...y, box: null, ...(([x, z]) => ({ x, y: z }))(f(y.x, y.y)), pins: y.pins.map(p => { const q = [...p]; for (const i of [0, 2, 7]) [q[i], q[i + 1]] = f(p[i], p[i + 1]); return q; }), g: y.g.map(g => { const q = [...g]; for (let i = 1; i < g.length; i += 2) [q[i], q[i + 1]] = f(g[i], g[i + 1]); return q; }), txt: y.txt.map(t => { const q = [...t]; [q[1], q[2]] = f(t[1], t[2]); return q; }) });
const mapWire = (w, f) => [...f(w[0], w[1]), ...f(w[2], w[3]), w[4]], mapLabel = (l, f, deg = 0) => { const q = [...l]; [q[1], q[2]] = f(l[1], l[2]); q[3] = (l[3] + deg + 360) % 360; return q; };
// Remembers the sheet, so each step of a drag starts from the same place.
function schGrab(sel) { const sh = schem.sh; return { sh, sel, joined: joined(sh), was: Object.fromEntries(['syms', 'wires', 'labels', 'junc', 'nc'].map(k => [k, [...sh[k]]])) }; }
// Moves what is picked with f(x, y). Wires that end on it are drawn again from where they start, so nothing comes undone.
function schPut(D, f, deg) {
  const { sh, sel, was } = D, moving = [], still = was.syms.filter(y => !sel.syms.has(y)).flatMap(y => y.pins); for (const y of sel.syms) for (const p of y.pins) if (!moving.some(m => at2(m, p))) moving.push([p[0], p[1], p[6]]); for (const w of sel.wires) for (const e of [0, 2]) if (!moving.some(m => at2(m, [w[e], w[e + 1]]))) moving.push([w[e], w[e + 1], w[4]]);
  const mv = p => moving.find(m => at2(m, p)), ends = w => [[w[0], w[1]], [w[2], w[3]]], pinsAt = [...still, ...was.labels.map(l => [l[1], l[2]])];
  // Something that stays put also joins here, so a new piece of wire goes between them.
  const held = new Set(moving.filter(m => still.some(p => at2(p, m)) || was.wires.some(w => !sel.wires.has(w) && !ends(w).some(p => at2(m, p)) && onWire(m, w)))), jobs = [], gone = new Set(), kept = [];
  const redo = new Set(was.wires.filter(w => AUTO.has(w) && !sel.wires.has(w) && ends(w).some(e => { const m = mv(e); return m && !held.has(m); })).map(w => AUTO.get(w))); // paths about to be drawn afresh
  for (const w of was.wires) {
    if (sel.wires.has(w)) continue; const [p, q] = ends(w), a = mv(p), b = mv(q), A = a && !held.has(a), Z = b && !held.has(b); if (!A === !Z) continue; const end = A ? a : b; let from = A ? q : p; gone.add(w);
    // A path drawn by an earlier move is taken back to where it began, unless something has been joined to it since.
    const run = AUTO.get(w), all = run ? was.wires.filter(k => AUTO.get(k) === run) : [w], tap = k => all.some(q => onWire(k, q)) && !at2(k, end) && !at2(k, run ? run.from : from), others = [...pinsAt, ...was.wires.filter(k => !AUTO.has(k)).filter(k => k !== w).flatMap(ends), ...was.wires.map(k => AUTO.get(k)).filter(q => q && q !== run && !redo.has(q)).map(q => q.from)].filter(tap);
    if (run && !others.length) { for (const k of all) gone.add(k); from = run.from; }
    else { const k = [...others, ...(run ? was.wires.filter(k => k !== w).flatMap(ends) : [])].filter(k => onWire(k, w) && !at2(k, p) && !at2(k, q)).sort((m, n) => Math.hypot(m[0] - end[0], m[1] - end[1]) - Math.hypot(n[0] - end[0], n[1] - end[1]))[0]; if (k) { kept.push([...from, k[0], k[1], w[4]]); from = [k[0], k[1]]; } }
    jobs.push([from, end, w[4]]);
  }
  for (const m of held) jobs.push([[m[0], m[1]], m, m[2] || still.find(p => at2(p, m))?.[6] || was.wires.find(w => onWire(m, w))?.[4] || '']);
  const free = p => { const m = mv(p); return m && !held.has(m); }, turned = w => mapWire(w, f);
  put(sh.syms, was.syms.map(y => sel.syms.has(y) ? mapSym(y, f) : y)); put(sh.wires, [...was.wires.filter(w => !gone.has(w)).map(w => sel.wires.has(w) || ends(w).every(free) ? turned(w) : w), ...kept]); put(sh.labels, was.labels.map(l => sel.labels.has(l) || free([l[1], l[2]]) ? mapLabel(l, f, sel.labels.has(l) ? deg : 0) : l)); put(sh.nc, was.nc.map(j => free(j) ? f(...j) : j)); put(sh.junc, was.junc.map(j => free(j) ? f(...j) : j));
  const bodies = sh.syms.filter(y => y.g.length).map(y => bodyOf(y, -0.15)), dots = [], starts = jobs.map(([p, , n]) => [p[0], p[1], n]); for (const [from, end, net] of jobs) { const to = f(end[0], end[1]); if (linked(from, to, net, sh)) continue; const path = lane(from, to, net, sh, bodies, starts), at = path[0]?.slice(0, 2), run = { from: at && sh.wires.some(w => w[4] === net && !AUTO.has(w) && onWire(at, w)) ? at : from }; for (const w of path) { AUTO.set(w, run); sh.wires.push(w); } dots.push(run.from, to); }
  // A dot belongs where three or more pieces of wire meet.
  const meet = p => sh.wires.reduce((t, w) => t + (ends(w).some(e => at2(e, p)) ? 1 : onWire(p, w) ? 2 : 0), 0); prune(sh); dots.push(...heal(sh, D.joined, bodies)); for (const y of was.syms) if (sel.syms.has(y)) seatText(sh.syms[was.syms.indexOf(y)], y, sh); for (const p of dots) if (meet(p) > 2 && !sh.junc.some(j => at2(j, p))) sh.junc.push([p[0], p[1]]); put(sh.junc, sh.junc.filter(j => meet(j) + sh.syms.reduce((t, y) => t + y.pins.filter(p => at2(p, j)).length, 0) > 2)); schem.relight();
}
function schDone(label) {
  const sh = schem.sh, items = itemsOf(S.sel), objs = items.map(x => x.kind === 'wire' ? sh.wires[x.i] : null); put(sh.wires, sh.wires.filter(w => !at2(w, [w[2], w[3]]))); // empty pieces go, so picked wires may have a new place in the list
  const now = items.map((x, k) => x.kind === 'wire' ? { ...x, i: sh.wires.indexOf(objs[k]) } : x).filter(x => x.i !== -1); S.sel = !now.length ? (items.length ? null : S.sel) : now.length === 1 ? now[0] : { kind: 'multi', items: now }; schem.cam.bounds = schem.bounds(); const news = pushUndo(label); refresh(); if (news) flash(news);
}
const schName = sel => { const n = sel.syms.size + sel.wires.size + sel.labels.size; return n > 1 ? `${n} things` : sel.syms.size ? [...sel.syms].map(y => y.pw ? y.val : y.ref)[0] : sel.wires.size ? 'wire' : 'label'; };
const turnAbout = ([cx, cy], n, mir) => (x, y) => { let u = x - cx, v = y - cy; if (mir) u = -u; for (let i = 0; i < ((n % 4) + 4) % 4; i++) [u, v] = [v, -u]; return [r4(cx + u), r4(cy + v)]; };
const midOf = sel => { const b = [1e9, 1e9, -1e9, -1e9], add = (x, y) => { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y); }; for (const y of sel.syms) for (const p of y.pins.length ? y.pins : [[y.x, y.y]]) add(p[0], p[1]); for (const w of sel.wires) { add(w[0], w[1]); add(w[2], w[3]); } for (const l of sel.labels) add(l[1], l[2]); return [onG((b[0] + b[2]) / 2), onG((b[1] + b[3]) / 2)]; };
const nothing = () => { flash('Select something in the schematic first.'); };
function schTurn(n, mir) { const sel = schPicked(); if (!(sel.syms.size + sel.wires.size + sel.labels.size)) { nothing(); return; } schPut(schGrab(sel), turnAbout(midOf(sel), n, mir), n * 90); schDone(`${mir ? 'Mirror' : 'Rotate'} ${schName(sel)}`); }
function mirrorSel(up) { if (S.drag?.flip) { S.drag.flip(up); return; } if (S.schGhost) { ghostTurn(up ? 2 : 0, true); return; } schTurn(up ? 2 : 0, true); }
// Picks a thing up; the hooks in app.js call these as the pointer moves.
function schDrag(items, x, y) {
  const sel = schPicked(items), D = schGrab(sel), c = midOf(sel); let n = 0, mir = false, dx = 0, dy = 0; if (!(sel.syms.size + sel.wires.size + sel.labels.size)) return null;
  const go = () => { const f = turnAbout(c, n, mir); schPut(D, (a, b) => { const p = f(a, b); return [r4(p[0] + dx), r4(p[1] + dy)]; }, n * 90); schem.draw(); };
  return { step(p) { if (!this.on) { this.on = true; S.sel = items.length === 1 ? items[0] : { kind: 'multi', items }; if (items[0].kind === 'part') board.hl = schem.hl = null; refresh(); } const a = onG(p[0] - x), b = onG(p[1] - y); if (a !== dx || b !== dy) { dx = a; dy = b; go(); } }, turn(deg) { n += deg / 90; go(); }, flip(up) { mir = !mir; if (up) n += 2; go(); }, end() { if (dx || dy || n % 4 || mir) schDone(`Move ${schName(sel)}`); else refresh(); } };
}
function schAlign(how) {
  const i = ['left', 'centre', 'right', 'across'].includes(how) ? 0 : 1, box = r => schem.symBox(schem.sh.syms.find(y => y.ref === r)), refs = [...schPicked().syms].map(y => y.ref); if (refs.length < 2) { flash('Select two or more symbols first.'); return; }
  const lo = r => box(r)[i], hi = r => box(r)[i + 2], mid = r => (lo(r) + hi(r)) / 2, min = Math.min(...refs.map(lo)), max = Math.max(...refs.map(hi)), go = (r, d) => { d = onG(d); if (d) schPut(schGrab({ syms: new Set([schem.sh.syms.find(y => y.ref === r)]), wires: new Set(), labels: new Set() }), (x, y) => i ? [x, r4(y + d)] : [r4(x + d), y]); };
  if (how === 'across' || how === 'down') { const q = refs.sort((a, b) => mid(a) - mid(b)), a = mid(q[0]), z = mid(q.at(-1)); q.forEach((r, k) => go(r, a + (z - a) * k / (q.length - 1) - mid(r))); } else for (const r of refs) go(r, how === 'left' || how === 'top' ? min - lo(r) : how === 'right' || how === 'bottom' ? max - hi(r) : (min + max) / 2 - mid(r)); schDone(ALIGN.find(a => a[0] === how)[1]);
}
function schDelete() {
  const sel = schPicked(), sh = schem.sh, parts = [...sel.syms].filter(y => !y.pw && partByRef.has(y.ref)), name = schName(sel); if (!(sel.syms.size + sel.wires.size + sel.labels.size)) { nothing(); return; }
  put(sh.syms, sh.syms.filter(y => !sel.syms.has(y))); put(sh.wires, sh.wires.filter(w => !sel.wires.has(w))); put(sh.labels, sh.labels.filter(l => !sel.labels.has(l))); put(sh.junc, sh.junc.filter(j => sh.wires.filter(w => segDist(j[0], j[1], w[0], w[1], w[2], w[3]) < 0.02).length > 1)); S.sel = board.hl = schem.hl = null; schDone(`Delete ${name}`); flash(`Deleted ${name}.${parts.length ? ` Still on the board until you update it (${keyText('update')}).` : ''}`);
}
function schCopy(cut) { if (!schActive()) { flash('Copying works in the schematic in this mockup, not on the board yet.'); return; } const sel = schPicked(); if (!(sel.syms.size + sel.wires.size + sel.labels.size)) { nothing(); return; } S.clip = { syms: [...sel.syms], wires: [...sel.wires], labels: [...sel.labels], cut }; if (cut) schDelete(); else flash(`Copied ${schName(sel)}. ${keyText('paste')} to paste.`); }
function schPaste() { if (!S.clip) { flash('Copy something in the schematic first.'); return; } schGhost(S.clip); }

/* ---- schematic: things that follow the pointer until placed ---- */
const refsUsed = () => new Set([...partByRef.keys(), ...SCH.sheets.flatMap(s => s.syms.map(y => y.ref))]);
function schGhost(from) {
  if (!schActive()) setView('sch'); S.focus = 'sch'; const used = refsUsed(), drawn = new Set(SCH.sheets.flatMap(s => s.syms.map(y => y.ref))), fresh = ref => { if (from.cut && !drawn.has(ref)) return ref; // cut and paste is a move, so names stay
    const pre = ref.match(/^\D+/)[0]; let n = 1; while (used.has(pre + n)) n++; used.add(pre + n); return pre + n; };
  const syms = from.syms.map(y => { const ref = fresh(y.ref); return { ...structuredClone({ ...y, box: null }), ref, like: y.like || y.ref, txt: y.txt.map(t => { const q = [...t]; if (q[0] === y.ref) q[0] = ref; return q; }), pins: y.pins.map(p => { const q = [...p]; if (!y.pw) q[6] = ''; return q; }) }; });
  S.schGhost = { syms, wires: from.wires.map(w => [...w.slice(0, 4), '']), labels: from.labels.map(l => [...l]) }; const g = S.schGhost; g.c = midOf({ syms: new Set(g.syms), wires: new Set(g.wires), labels: new Set(g.labels) }); g.d = [onG(schem.cam.x) - g.c[0], onG(schem.cam.y) - g.c[1]]; S.tool = 'select'; S.sel = board.hl = schem.hl = null; refresh(); flash('Click to place. Space turns it, X and Y mirror it, Esc stops.');
}
function ghostTurn(n, mir) { const g = S.schGhost, f = turnAbout(g.c, n, mir); g.syms = g.syms.map(y => mapSym(y, f)); g.wires = g.wires.map(w => mapWire(w, f)); g.labels = g.labels.map(l => mapLabel(l, f, n * 90)); schem.draw(); }
function ghostPlace() {
  const g = S.schGhost, sh = schem.sh, f = (x, y) => [r4(x + g.d[0]), r4(y + g.d[1])], syms = g.syms.map(y => mapSym(y, f)), wires = g.wires.map(w => mapWire(w, f)); S.schGhost = null;
  // Pins dropped on a wire, a pin or a power symbol take its net.
  const netAt = (p, me) => sh.wires.find(w => w[4] && segDist(p[0], p[1], w[0], w[1], w[2], w[3]) < 0.02)?.[4] || [...sh.syms, ...syms].filter(y => y !== me).flatMap(y => y.pins.map(q => [q[0], q[1], q[6] || (y.pw ? y.val : '')])).find(q => q[2] && at2(q, p))?.[2] || '';
  for (const y of syms) if (!y.pw) for (const p of y.pins) p[6] ||= netAt(p, y); for (const y of syms) if (y.pw) nameAt(y.pins[0], y.val, sh); sh.syms.push(...syms); sh.wires.push(...wires); sh.labels.push(...g.labels.map(l => mapLabel(l, f)));
  joinUp(sh, syms, wires);
  const i = SCH.sheets.indexOf(sh), parts = syms.filter(y => !y.pw); for (const y of parts) SHEET_OF.set(y.ref, i); const items = syms.map(y => y.pw ? { kind: 'pwr', i: sh.syms.indexOf(y), net: netIndex(y.val) } : partItem(y.ref)); S.sel = items.length === 1 ? items[0] : items.length ? { kind: 'multi', items } : null; const name = syms.length === 1 ? syms[0].pw ? syms[0].val : syms[0].ref : `${syms.length + wires.length + g.labels.length} things`; schDone('Place ' + name);
  flash(parts.length ? `Placed ${name}. ${keyText('wire')} wires it up, ${keyText('update')} sends it to the board.` : `Placed ${name}.`);
}
// Pasted pieces that touch share a net: from a label, a power symbol or whatever they were dropped on.
function joinUp(sh, syms, wires) {
  const left = new Set(wires), ends = w => [[w[0], w[1]], [w[2], w[3]]], pins = syms.flatMap(y => y.pins.map(p => [y, p])), on = (p, w) => segDist(p[0], p[1], w[0], w[1], w[2], w[3]) < 0.02;
  while (left.size) {
    const run = [left.values().next().value]; left.delete(run[0]); for (const w of run) for (const q of left) if (ends(w).some(p => on(p, q)) || ends(q).some(p => on(p, w))) { run.push(q); left.delete(q); }
    const hit = p => run.some(w => on(p, w)), mine = pins.filter(([, p]) => hit(p)), net = sh.labels.find(l => l[6] && hit([l[1], l[2]]))?.[6] || mine.map(([y, p]) => p[6] || (y.pw ? y.val : '')).find(Boolean) || sh.wires.find(w => w[4] && !run.includes(w) && run.some(q => ends(q).some(p => on(p, w)) || ends(w).some(p => on(p, q))))?.[4] || sh.syms.filter(y => !syms.includes(y)).flatMap(y => y.pins).find(p => p[6] && hit(p))?.[6];
    if (net) { for (const w of run) w[4] = net; for (const [, p] of mine) p[6] ||= net; }
  }
}
// Gives pins without a net at this point the name.
function nameAt(p, name, sh = schem.sh) { put(sh.syms, sh.syms.map(y => y.pw || !y.pins.some(q => !q[6] && at2(q, p)) ? y : { ...y, pins: y.pins.map(q => !q[6] && at2(q, p) ? Object.assign([...q], { 6: name }) : q) })); }
function schPart(like) { const y = symOf(partByRef.get(like)?.like || like); if (y) schGhost({ syms: [y], wires: [], labels: [] }); }
function powerMenu() { const b = $('#tools [data-tool="power"]') || $('#tools'), r = b.getBoundingClientRect(), all = new Map(SCH.sheets.flatMap(s => s.syms).filter(y => y.pw).map(y => [y.val, y])); openMenu([...all].map(([v, y]) => [v, () => schGhost({ syms: [y], wires: [], labels: [] })]), r.left, r.bottom + 4); }
function paintGhost(c, k) { const g = S.schGhost; if (!g) return; c.save(); c.translate(...g.d); c.globalAlpha = 0.8; c.strokeStyle = css('--wire'); c.lineWidth = Math.max(0.17, 1.1 * k.px); c.beginPath(); for (const w of g.wires) { c.moveTo(w[0], w[1]); c.lineTo(w[2], w[3]); } c.stroke(); for (const y of g.syms) schem.symbol(c, { ...y }, k); for (const l of g.labels) schem.label(c, l, css('--wire')); c.restore(); }
function paintPicked(c, px) { const sel = schPicked(), gold = css('--gold'); c.strokeStyle = gold; c.lineCap = 'round'; c.lineWidth = 0.25 + 2.6 * px; for (const w of sel.wires) { c.beginPath(); c.moveTo(w[0], w[1]); c.lineTo(w[2], w[3]); c.stroke(); } c.lineWidth = 2 * px; for (const y of sel.syms) if (y.pw) { const b = schem.symBox(y); c.strokeRect(b[0] - 0.6, b[1] - 0.6, b[2] - b[0] + 1.2, b[3] - b[1] + 1.2); } for (const l of sel.labels) schem.label(c, l, gold); }

/* ---- update the board from the schematic: add new parts, take away deleted ones, join pins that gained a net ---- */
// What the board needs to match the schematic. Nothing changes until it is accepted in the list.
function boardChanges() {
  const all = SCH.sheets.flatMap(s => s.syms).filter(y => !y.pw), syms = all.filter(y => y.pins.length), refs = new Set(all.map(y => y.ref)), out = [], seen = new Set();
  for (const y of syms) if (!partByRef.has(y.ref) && (partByRef.has(y.like) || TEMPLATE.has(y.like)) && !seen.has(y.ref)) { seen.add(y.ref); out.push({ kind: 'Add', t: y.ref, note: y.val, y }); }
  for (const p of B.parts) if (p.ref && p.pads.length && SHEET_OF.has(p.ref) && !refs.has(p.ref)) out.push({ kind: 'Remove', t: p.ref, note: p.val || symOf(p.ref)?.val || '', p });
  const said = n => namePlain(netShort(n)); for (const c of pinChanges()) if (!FROMFILE.has(c.key)) out.push({ ...c, kind: !c.have ? 'Connect' : c.want ? 'Change net' : 'Disconnect', t: `${c.p.ref} pin ${c.q.n}`, note: c.have && c.want ? `${said(c.have)} to ${said(c.want)}` : said(c.want || c.have) }); return out;
}
function updateBoard() {
  const out = boardChanges(); if (!out.length) { flash('The board already matches the schematic.'); return; }
  $('#reviewBody').innerHTML = ['Add', 'Remove', 'Connect', 'Change net', 'Disconnect'].map(k => { const list = out.map((c, i) => [c, i]).filter(q => q[0].kind === k); return list.length ? `<h2>${k}<small>${list.length}</small></h2>` + list.map(([c, i]) => `<label class="tick"><input type="checkbox" data-change="${i}" checked><span>${esc(c.t)}</span><small>${esc(c.note)}</small></label>`).join('') : ''; }).join(''); reviewCount(); $('#review').showModal(); $('#review .main').focus();
}
const reviewCount = () => { const n = $('#review').querySelectorAll('[data-change]:checked').length, b = $('#review .main'); b.disabled = !n; b.textContent = n ? `Make ${plural(n, 'change')}` : 'Nothing chosen'; };
$('#review').addEventListener('change', reviewCount);
$('#review form').addEventListener('submit', e => { if (e.submitter?.value === 'go') applyChanges(new Set([...$('#review').querySelectorAll('[data-change]:checked')].map(b => +b.dataset.change))); });
// When every pad of a net has gone to one other net, its copper and rules go with them.
function carryNet(old, now) {
  const a = B.nets[old], b = B.nets[now]; for (const t of B.tracks) if (t[6] === old) t[6] = now; for (const v of B.vias) if (v[4] === old) v[4] = now; for (const z of new Set([...FILED, ...B.zones])) if (z.n === old) z.n = now; CUTS.clear();
  if (B.assign[a]) { B.assign[b] ||= B.assign[a]; delete B.assign[a]; } for (const g of B.lengths) g.nets = [...new Set(g.nets.map(n => n === a ? b : n))];
}
function applyChanges(yes) {
  const out = boardChanges(), pick = k => out.filter((c, i) => yes.has(i) && c.kind === k), added = [], nets = [], gone = pick('Remove').map(c => c.p);
  const netFor = name => { let i = netIndex(name); if (i < 0) { i = B.nets.push(name) - 1; const n = { i, name: netName(i), rats: [] }; NET.push(n); NET_LIST.push(n); } return i; };
  for (const { y } of pick('Add')) {
    const src = partByRef.get(y.like) || TEMPLATE.get(y.like).p, p = structuredClone(src); Object.assign(p, { ref: y.ref, like: y.like, added: true, moved: false, locked: false }); for (const q of p.pads) { q.net = 0; delete q.ox; delete q.oy; } if (p.s) mirrorPart(p); B.parts.push(p); partByRef.set(p.ref, p); PART_LIST.push(p); board.movePart(p, EDGE_BOX[0] + 4 + added.length * 4 - p.x, EDGE_BOX[3] + 5 - p.y, true); added.push(p);
    for (const q of p.pads) { const net = pinFor(y, q)?.[6]; if (!looseNet(net)) { q.net = netFor(net); nets.push(q.net); } }
  }
  const moves = new Map(); for (const c of pick('Change net')) (moves.get(c.q.net) || moves.set(c.q.net, new Set()).get(c.q.net)).add(c.want);
  for (const c of ['Connect', 'Change net', 'Disconnect'].flatMap(pick)) { nets.push(c.q.net); c.q.net = c.want ? netFor(c.want) : 0; nets.push(c.q.net); }
  for (const p of gone) { nets.push(...p.pads.map(q => q.net)); B.parts.splice(B.parts.indexOf(p), 1); PART_LIST.splice(PART_LIST.indexOf(p), 1); partByRef.delete(p.ref); }
  for (const [old, want] of moves) if (want.size === 1 && !B.parts.some(p => p.pads.some(q => q.net === old))) carryNet(old, netFor([...want][0]));
  // Copper left with no pads of its own joins the net it touches, so wiring a part up again brings its tracks back.
  const pads = B.parts.flatMap(p => p.pads), live = new Set(pads.map(q => q.net)); for (const old of new Set(B.tracks.map(t => t[6]))) { if (!old || live.has(old)) continue; const on = new Set(B.tracks.filter(t => t[6] === old).flatMap(t => pads.filter(q => q.net && onLayer(q, t[5]) && [[t[0], t[1]], [t[2], t[3]]].some(e => segDist(...e, ...padAxis(q)) < Math.min(q.w, q.h) / 2)).map(q => q.net))); if (on.size === 1) { const [now] = on; carryNet(old, now); nets.push(old, now); } }
  changed(nets); liveCheck(); S.sel = null; pushUndo('Update board from schematic'); if (S.view === 'sch' || S.view === 'sim') setView('split'); if (S.dim === 3) setDim(2); S.focus = 'board'; if (added.length) { setItems(added.map(p => partItem(p.ref))); const b = added.map(p => p.box); board.cam.fly(board.cam.target([EDGE_BOX[0], EDGE_BOX[1], EDGE_BOX[2], Math.max(...b.map(q => q[3])) + 1], 30), () => board.draw()); } refresh();
  const n = unrouted(); flash([added.length && `Added ${added.map(p => p.ref).join(', ')}`, gone.length && `removed ${gone.map(p => p.ref).join(', ')}`].filter(Boolean).join(' and ').replace(/^r/, 'R') + `${added.length || gone.length ? '. ' : 'Nets updated. '}${n ? `${plural(n, 'connection')} to route.` : 'Nothing left to route.'}`);
}

/* ---- dragging a track: it slides sideways, its neighbours stretch, and it stops at other copper ---- */
const touching = (t, P, list) => list.filter(q => q !== t && q[6] === t[6] && q[5] === t[5] && (at2(q, P) || at2([q[2], q[3]], P)));
function slideTrack(i, x, y) {
  const base = [...B.tracks], t = base[i], L = Math.hypot(t[2] - t[0], t[3] - t[1]); if (L < 0.05) return null; const u = [(t[2] - t[0]) / L, (t[3] - t[1]) / L], n = [-u[1], u[0]], P = [[t[0], t[1]], [t[2], t[3]]], fixedAt = p => B.vias.some(v => v[4] === t[6] && at2(v, p)) || B.parts.some(q => q.pads.some(d => d.net === t[6] && onLayer(d, t[5]) && board.padHit(p[0], p[1], d, 0.01)));
  const ends = P.map(p => { const q = touching(t, p, base); return !fixedAt(p) && q.length === 1 ? { q: q[0], k: at2(q[0], p) ? 0 : 2 } : null; }), inside = p => segDist(p[0], p[1], ...t.slice(0, 4)) < 0.02 && !at2(p, P[0]) && !at2(p, P[1]), stubs = [...B.vias.filter(v => v[4] === t[6]), ...base.filter(q => q !== t && q[6] === t[6] && q[5] === t[5]).flatMap(q => [[q[0], q[1]], [q[2], q[3]]])].filter(inside);
  const build = d => {
    const swap = new Map(), add = [], at = P.map((p, k) => {
      const e = ends[k]; if (e) { const F = [e.q[2 - e.k], e.q[3 - e.k]], v = [p[0] - F[0], p[1] - F[1]], c = v[0] * n[0] + v[1] * n[1], l = Math.hypot(...v); if (Math.abs(c) > 0.1 * l) { const s = ((p[0] - F[0]) * n[0] + (p[1] - F[1]) * n[1] + d) / c; if (s * l > 0.02) { const z = [F[0] + v[0] * s, F[1] + v[1] * s], q = [...e.q]; q[e.k] = z[0]; q[e.k + 1] = z[1]; swap.set(e.q, q); return z; } } }
      const s = Math.min(Math.abs(d), L * 0.45) * (k ? -1 : 1), z = [p[0] + n[0] * d + u[0] * s, p[1] + n[1] * d + u[1] * s]; if (Math.abs(d) > 1e-4) add.push([...p, ...z, t[4], t[5], t[6]]); return z;
    });
    if ((at[1][0] - at[0][0]) * u[0] + (at[1][1] - at[0][1]) * u[1] < 0.02) return null; for (const p of Math.abs(d) > 1e-4 ? stubs : []) add.push([p[0], p[1], p[0] + n[0] * d, p[1] + n[1] * d, t[4], t[5], t[6]]); swap.set(t, [...at[0], ...at[1], t[4], t[5], t[6]]); return { swap, add };
  };
  const hits = b => { const all = [...b.swap.values(), ...b.add], q = [...new Set(all.map(s => s[4]))].map(w => board.conflicts(all.filter(s => s[4] === w).map(s => s.slice(0, 4)), { net: t[6], w })); return { out: q.flatMap(r => r.out), worst: q.map(r => r.worst).filter(Boolean).sort((a, b) => a.gap - a.need - b.gap + b.need)[0] }; }, id = o => o.t || o.v || o.q; let last = 0, done = false, known;
  const clear = d => { const b = build(d); return b && hits(b).out.every(o => known.has(id(o))); };
  return { step([a, b]) {
    if (!this.on) { this.on = true; S.layer = t[5]; S.sel = { kind: 'track', i }; board.hl = schem.hl = null; known = new Set(hits(build(0)).out.map(id)); refresh(); } const g = S.grid / 2, want = Math.round(((a - x) * n[0] + (b - y) * n[1]) / g) * g; let d = want; S.slide = null;
    if (S.routeMode === 'Walk around' && !clear(want)) { let lo = last, hi = want; for (let k = 0; k < 9; k++) { const m = (lo + hi) / 2; clear(m) ? lo = m : hi = m; } d = lo; const w = build(hi) && hits(build(hi)).worst; S.slide = [(t[0] + t[2]) / 2 + n[0] * d, (t[1] + t[3]) / 2 + n[1] * d, w ? `Stopped at ${netWord(w.net)}` : 'No further']; }
    const q = build(d); if (!q) return; last = d; done = Math.abs(d) > 1e-4; put(B.tracks, [...base.map(s => q.swap.get(s) || s), ...q.add]); board.build(); board.draw();
  }, end() { S.slide = null; if (!done) { refresh(); return; } changed([t[6]]); liveCheck(); pushUndo('Move track'); refresh(); } };
}
function slideVia(i, x, y) {
  const v = [...B.vias[i]], base = [...B.tracks], ends = base.flatMap(t => t[6] !== v[4] ? [] : [0, 2].filter(e => at2([t[e], t[e + 1]], v)).map(e => [t, e])); let done = false;
  return { step([a, b]) {
    if (!this.on) { this.on = true; S.sel = { kind: 'via', i }; board.hl = schem.hl = null; refresh(); } const p = snapTo(v[0] + a - x, v[1] + b - y), near = S.routeMode === 'Walk around' && board.viaRoom(...p, v[4], v[2]), swap = new Map(); S.slide = null; if (near) { S.slide = [...p, `No room, ${fmtU(near.gap, 2)} to ${netWord(near.net)}`]; board.draw(); return; }
    for (const [t, e] of ends) { const q = swap.get(t) || [...t]; q[e] = p[0]; q[e + 1] = p[1]; swap.set(t, q); } done = !at2(p, v); B.vias[i] = [...p, ...v.slice(2)]; put(B.tracks, base.map(t => swap.get(t) || t)); board.build(); board.draw();
  }, end() { S.slide = null; if (!done) { refresh(); return; } changed([v[4]]); const n = B.issues.length; liveCheck(); pushUndo('Move via'); refresh(); if (B.issues.length > n) flash(`${plural(B.issues.length - n, 'new error')}, marked on the board.`); } };
}

/* ---- errors shown where they are ---- */
function paintMarks(c, px) {
  if (!S.show.marks || S.view === 'sim') return; const err = css('--err'), live = S.live ? S.live.map(g => closest(g.a.ax, g.b.ax)) : null, list = ISSUES.filter(r => !r.erc && r.x[0] === 'e' && !(live && r.x[5])).map(r => [r.x[5], r.x[3].map(q => [q[1], q[2]])]); for (const q of live || []) list.push([true, q]);
  const near = []; c.fillStyle = c.strokeStyle = err; for (const [fresh, at] of list) { const x = at.reduce((t, p) => t + p[0], 0) / at.length, y = at.reduce((t, p) => t + p[1], 0) / at.length; c.globalAlpha = board.hl ? 0.45 : 1; if (!fresh) { c.beginPath(); c.arc(x, y, 2.6 * px, 0, 7); c.fill(); continue; } if (near.some(q => Math.hypot(q[0] - x, q[1] - y) < 12 * px)) continue; near.push([x, y]); c.lineWidth = 1.6 * px; c.beginPath(); if (at[1]) { c.moveTo(...at[0]); c.lineTo(...at[1]); } c.stroke(); c.globalAlpha *= 0.25; c.beginPath(); c.arc(x, y, 9 * px, 0, 7); c.fill(); c.globalAlpha = 1; c.lineWidth = 3.4 * px; c.strokeStyle = css('--ground'); c.beginPath(); c.arc(x, y, 5 * px, 0, 7); c.stroke(); c.lineWidth = 1.7 * px; c.strokeStyle = css('--ink'); c.stroke(); c.beginPath(); c.arc(x, y, 2.4 * px, 0, 7); c.fill(); c.strokeStyle = err; } c.globalAlpha = 1;
}
const markNear = (x, y) => S.show.marks && ISSUES.filter(r => !r.erc && r.x[0] === 'e').map(r => [Math.hypot(r.x[3].reduce((t, q) => t + q[1], 0) / r.x[3].length - x, r.x[3].reduce((t, q) => t + q[2], 0) / r.x[3].length - y), r]).filter(q => q[0] < 9 / board.cam.s).sort((a, b) => a[0] - b[0])[0]?.[1];
