// What the schematic's wires really join. After each edit this names every piece of wire again, finds
// nets that touch, and lets the board be compared with the drawing pin by pin.
'use strict';
const looseNet = n => !n || n.startsWith('unconnected-');
const onWire = (p, w) => segDist(p[0], p[1], w[0], w[1], w[2], w[3]) < 0.02;
const joins = (a, b) => onWire(a, b) || onWire([a[2], a[3]], b) || onWire(b, a) || onWire([b[2], b[3]], a);
// Groups of wires, pins and labels that are joined on a sheet.
function netGroups(sh) {
  const N = [...sh.wires.map((w, i) => ({ w, i })), ...sh.syms.flatMap((y, i) => y.pins.map((p, k) => ({ y, i, k, p, at: p, id: `${y.ref}:${p.at(-1)}` }))), ...sh.labels.map((l, i) => ({ l, i, at: [l[1], l[2]] }))], up = N.map((_, i) => i), find = i => { while (up[i] !== i) i = up[i] = up[up[i]]; return i; }, dots = sh.junc;
  for (let i = 0; i < N.length; i++) for (let j = 0; j < i; j++) { const a = N[i], b = N[j]; if (a.w && b.w ? joins(a.w, b.w) || dots.some(d => onWire(d, a.w) && onWire(d, b.w)) : a.w ? onWire(b.at, a.w) : b.w ? onWire(a.at, b.w) : at2(a.at, b.at)) up[find(i)] = find(j); }
  const out = new Map(); N.forEach((n, i) => { const r = find(i); if (!out.has(r)) out.set(r, { wires: [], pins: [], labels: [] }); out.get(r)[n.w ? 'wires' : n.y ? 'pins' : 'labels'].push(n); }); return [...out.values()];
}
// The full name behind a label's short text.
function labelNet(l, old, sh) { const s = l[0]; return LABELS.get(sh.name + '|' + s) || old.find(n => netShort(n) === s) || (l[6] && netShort(l[6]) === s ? l[6] : '') || [...sh.wires.map(w => w[4]), ...sh.labels.map(q => q[6])].find(n => n && netShort(n) === s) || B.nets.find(n => n && netShort(n) === s) || `/${sh.name}/${s}`; }
const LABELS = new Map(), HOLD = new Set(), TOUCHOK = new Set(); // names and touches that were in the file, which depend on things not drawn here
function schCheck(sh = schem.sh, learn) {
  const G = netGroups(sh), touch = [], merged = []; for (const g of G) {
    const old = [...g.wires.map(n => n.w[4]), ...g.pins.map(n => n.p[6])].filter(n => !looseNet(n)); g.old = old; g.strong = [...new Set([...g.pins.filter(n => n.y.pw && n.y.lib !== 'power:PWR_FLAG').map(n => n.y.val), ...g.labels.filter(n => !/[{]/.test(n.l[0].replace(/~\{[^}]*\}/g, ''))).map(n => labelNet(n.l, old, sh))])]; g.n = g.pins.filter(n => !n.y.pw).length;
    g.top = [...new Set(old)].sort((a, b) => old.filter(n => n === b).length - old.filter(n => n === a).length)[0] || '';
  }
  const owner = new Map(); for (const g of G) for (const n of g.strong) owner.set(n, g); for (const g of [...G].sort((a, b) => b.n - a.n)) if (!g.strong.length && g.top && !owner.has(g.top)) owner.set(g.top, g);
  for (const g of G) {
    let name; if (g.strong.length > 1) { if (learn) TOUCHOK.add(g.strong.join()); else if (!TOUCHOK.has(g.strong.join())) touch.push(g); continue; }
    if (g.strong.length) name = g.strong[0]; else if (g.pins.some(n => HOLD.has(n.id)) || !g.wires.length && g.pins.every(n => looseNet(n.p[6]))) continue; else if (g.n < 2 && g.pins.length === g.n) name = ''; else if (owner.get(g.top) === g) name = g.top; else { const p = g.pins.find(n => !n.y.pw); name = `Net-(${p.y.ref}-Pad${p.p.at(-1)})`; }
    if (learn) { if (!g.strong.length && g.pins.some(n => !looseNet(n.p[6]) && n.p[6] !== name)) for (const n of g.pins) HOLD.add(n.id); continue; }
    const were = [...new Set(g.old)]; if (were.length > 1) merged.push(were);
    for (const { w } of g.wires) if (w[4] !== name) { const i = sh.wires.indexOf(w), q = [...w.slice(0, 4), name]; if (AUTO.has(w)) AUTO.set(q, AUTO.get(w)); sh.wires[i] = q; } for (const { l } of g.labels) if (l[6] !== name) sh.labels[sh.labels.indexOf(l)] = Object.assign([...l], { 6: name });
    for (const n of g.pins) if ((n.p[6] || '') !== name && !(looseNet(n.p[6]) && !name)) { const y = sh.syms[n.i]; sh.syms[n.i] = { ...y, pins: y.pins.map((p, k) => k === n.k ? Object.assign([...p], { 6: name }) : p) }; }
  }
  if (learn) return; const path = SCH.sheets.indexOf(sh) ? `/${sh.name}/` : '/', short = n => namePlain(netShort(n));
  put(SCH.erc, SCH.erc.filter(x => !(x[5] && x[4] === path))); for (const g of touch) { const at = g.wires.find(n => AUTO.has(n.w))?.w || g.wires[0]?.w || g.pins[0].p; SCH.erc.unshift(['e', 'nets_touch', `${g.strong.map(short).join(' and ')} touch`, g.strong.slice(0, 2).map(n => [`Net [${n}]`, at[0], at[1]]), path, true]); }
  // What the last edit joined, in words.
  const said = g => { const n = g.slice(0, 2).map(short); return `${n[0]} and ${n[1]}`; }; return touch.length ? `${said(touch[0].strong)} now touch. Move it clear, or undo.` : merged.length ? `This joined ${said(merged[0])}.` : '';
}
// Wires drawn to follow a moved symbol. When it moves again they are drawn afresh, not added to.
const AUTO = new WeakMap();
// Whether wires of this net already run from one point to the other.
function linked(a, b, net, sh) { const W = sh.wires.filter(w => w[4] === net), run = W.filter(w => onWire(a, w)); for (const w of run) { if (onWire(b, w)) return true; for (const q of W) if (!run.includes(q) && joins(w, q)) run.push(q); } return false; }
// Drawn paths lose any part that leads nowhere or lies on another wire of the same net.
function prune(sh) {
  for (let again = true; again;) {
    again = false; const spots = [...sh.syms.flatMap(y => y.pins), ...sh.labels.map(l => [l[1], l[2]])]; for (const w of sh.wires.filter(w => AUTO.has(w))) {
      const rest = sh.wires.filter(q => q !== w), ends = [[w[0], w[1]], [w[2], w[3]]], swap = q => { if (q) AUTO.set(q, AUTO.get(w)); sh.wires.splice(sh.wires.indexOf(w), 1, ...(q ? [q] : [])); again = true; }; if (rest.some(q => q[4] === w[4] && ends.every(e => onWire(e, q)))) { swap(); break; }
      const k = ends.findIndex(e => !rest.some(q => onWire(e, q)) && !spots.some(p => at2(p, e))); if (k < 0) continue; const e = ends[k], o = ends[1 - k], tap = [...rest.flatMap(q => [[q[0], q[1]], [q[2], q[3]]]), ...spots].filter(p => onWire(p, w) && !at2(p, o)).sort((a, b) => Math.hypot(a[0] - e[0], a[1] - e[1]) - Math.hypot(b[0] - e[0], b[1] - e[1]))[0]; swap(tap && [...o, tap[0], tap[1], w[4]]); break;
    }
  }
}
// Which pins and labels a sheet's wires join, by place in the list, so a move can be checked against it.
const netOf = n => n.l ? n.l[6] : n.p[6] || (n.y.pw ? n.y.val : ''), keyOf = n => n.l ? 'l' + n.i : `${n.i}.${n.k}`;
const joined = sh => netGroups(sh).flatMap(g => { const by = new Map(); for (const n of [...g.pins, ...g.labels]) by.set(netOf(n), [...(by.get(netOf(n)) || []), keyOf(n)]); return [...by].filter(([net, k]) => net && k.length > 1).map(([net, keys]) => ({ net, keys })); });
// Draws a new path for anything a move left behind, so moving a symbol never undoes a connection. Gives back where it joined.
function heal(sh, before, bodies) {
  const G = netGroups(sh), at = new Map(), out = []; for (const g of G) for (const n of [...g.pins, ...g.labels]) at.set(keyOf(n), g);
  for (const { net, keys } of before) {
    const parts = [...new Set(keys.map(k => at.get(k)))]; if (parts.length < 2) continue; const spots = g => [...g.pins, ...g.labels].filter(n => netOf(n) === net).map(n => [n.at[0], n.at[1]]).concat(g.wires.filter(n => n.w[4] === net).flatMap(({ w }) => [[w[0], w[1]], [w[2], w[3]]])), main = spots(parts.shift());
    for (const g of parts) { const mine = spots(g); let best = null, low = Infinity; for (const a of main) for (const b of mine) { const d = Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]); if (d < low) { low = d; best = [a, b]; } } const run = { from: best[0] }; for (const w of lane(...best, net, sh, bodies)) { AUTO.set(w, run); sh.wires.push(w); } out.push(...best); main.push(...mine); }
  }
  return out;
}
// A path for a wire, square and clear of other nets' wires, pins and symbols where there is one.
function lane(from, to, net, sh, bodies, more = []) {
  if (at2(from, to)) return []; const [x, y] = from, [X, Y] = to, P = [[[x, Y]], [[X, y]]], pts = []; for (let k = 1; k < 9; k++) for (const s of [1, -1]) { const d = k * 1.27 * s; P.push([[x + d, y], [x + d, Y]], [[X + d, y], [X + d, Y]], [[x, y + d], [X, y + d]], [[x, Y + d], [X, Y + d]]); }
  for (const c of P) { const line = [from, ...c, to].filter((p, i, a) => !i || !at2(p, a[i - 1])); pts.push(line.slice(1).map((p, i) => [...line[i], ...p].map(r4)).filter(s => !at2(s, [s[2], s[3]]))); }
  const other = sh.wires.filter(w => w[4] !== net), pins = [...more, ...sh.syms.flatMap(q => q.pins.map(p => [p[0], p[1], p[6] || (q.pw ? q.val : '')]))], cost = L => { let t = L.length * 2; for (const s of L) { t += Math.hypot(s[2] - s[0], s[3] - s[1]) * 0.1; for (const w of other) if (joins(s, w)) t += 200; for (const p of pins) if (onWire(p, s) && !at2(p, from) && !at2(p, to)) t += p[2] === net && net ? 1 : 200; for (const b of bodies) { const hit = Math.max(Math.min(s[0], s[2]), b[0]) < Math.min(Math.max(s[0], s[2]), b[2]) + 1e-6 && Math.max(Math.min(s[1], s[3]), b[1]) < Math.min(Math.max(s[1], s[3]), b[3]) + 1e-6; if (hit) t += 40; } } return t; };
  let best = null, low = Infinity; for (const L of pts) { const c = cost(L); if (c < low) { low = c; best = L; } } // Where it starts out along a wire of its own net, only the part past that wire is new.
  for (;;) { const s = best[0]; if (!s) return []; const L = Math.hypot(s[2] - s[0], s[3] - s[1]), u = [(s[2] - s[0]) / L, (s[3] - s[1]) / L], far = Math.max(0, ...sh.wires.filter(w => w[4] === net && onWire(s, w) && onWire([s[0] + u[0] * 0.1, s[1] + u[1] * 0.1], w)).flatMap(w => [[w[0], w[1]], [w[2], w[3]]]).map(p => (p[0] - s[0]) * u[0] + (p[1] - s[1]) * u[1])); if (far < 0.02) break; if (far > L - 0.02) best = best.slice(1); else best = [[r4(s[0] + u[0] * far), r4(s[1] + u[1] * far), s[2], s[3]], ...best.slice(1)]; }
  return best.map(s => [...s, net]);
}
for (const sh of SCH.sheets) { for (const g of netGroups(sh)) { const n = [...g.wires.map(q => q.w[4]), ...g.pins.map(q => q.p[6])].find(q => !looseNet(q)); if (n) for (const { l } of g.labels) LABELS.set(sh.name + '|' + l[0], n); } schCheck(sh, true); schCheck(sh); }
// Differences between the drawing and the board that were already in the file; the checks list those.
const pinFor = (y, q) => y.pins.find(k => [k[9], k[5], k.at(-1)].some(v => String(v) === String(q.n)));
function pinChanges() { const out = []; for (const y of SCH.sheets.flatMap(s => s.syms)) { const p = !y.pw && partByRef.get(y.ref); if (p) for (const q of p.pads) { const k = q.n && pinFor(y, q); if (!k) continue; const want = looseNet(k[6]) ? '' : k[6], have = looseNet(B.nets[q.net]) ? '' : B.nets[q.net]; if (want !== have) out.push({ y, p, q, want, have, key: `${y.ref}.${q.n}:${want}` }); } } return out; }
const FROMFILE = new Set(pinChanges().map(c => c.key));
