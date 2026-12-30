// What is drawn over the board in each scene: routing, checks and nets, as the app does today and as proposed.
'use strict';
const cam = new Camera(), pointer = { at: [163.2, 104.3], px: [0, 0], over: false };

/* ---- marks in pixels, on top of the drawing ---- */
const flat = c => c.setTransform(cam.dpr, 0, 0, cam.dpr, 0, 0);
/** A small note: lines of text, the first one stronger. Returns its size. */
/** Where the side being drawn begins, so that no note runs over the line between the two. */
let noteFrom = 0;
function note(c, lines, x, y, { edge, fill, ink, side = 1, below = true, room } = {}) {
  flat(c); c.font = `600 13px ${FONT}`; const w = Math.max(...lines.map(l => c.measureText(l).width)) + 20, h = lines.length * 17 + 10; if (side > 0 && x + w > (room ?? cam.w) - 6) side = -1; if (side < 0 && x - w < noteFrom + 6) side = 1; const X = clamp(side > 0 ? x : x - w, noteFrom + 6, Math.max(noteFrom + 6, (room ?? cam.w) - w - 6)), Y = clamp(below ? y : y - h, 6, cam.h - h - 6);
  c.fillStyle = fill || css('--float'); c.beginPath(); c.roundRect(X, Y, w, h, 7); c.shadowColor = 'rgb(0 0 0 / .4)'; c.shadowBlur = 12 * cam.dpr; c.shadowOffsetY = 3 * cam.dpr; c.fill(); c.shadowColor = 'transparent'; c.lineWidth = 1; c.strokeStyle = edge || css('--frame'); c.stroke();
  c.textAlign = 'left'; c.textBaseline = 'middle'; lines.forEach((l, i) => { c.fillStyle = i ? css('--ink2') : ink || css('--ink'); c.font = `${i ? 400 : 600} 13px ${FONT}`; c.fillText(l, X + 9, Y + 14 + i * 17); }); return [X, Y, w, h];
}
function stripes(colour, gap = 5, wide = 2.2) {
  const k = cam.dpr, n = Math.max(3, Math.round(gap * k * 1.414)), t = document.createElement('canvas'); t.width = t.height = n; const x = t.getContext('2d'); x.strokeStyle = colour; x.lineWidth = wide * k; x.beginPath(); for (const d of [-n, 0, n]) { x.moveTo(d - 2, n + 2); x.lineTo(d + n + 2, -2); } x.stroke();
  const p = x.createPattern(t, 'repeat'); p.setTransform(new DOMMatrix().scale(1 / (cam.s * k))); return p;
}
const line = (c, pts) => { c.beginPath(); pts.forEach((p, i) => i ? c.lineTo(...p) : c.moveTo(...p)); };
/** The gap between two objects as a dimension: both faces carried out sideways, with the figure at their end. */
function gapMark(c, g, lines, colour, opts = {}) {
  const a = cam.screen(...g.from), b = cam.screen(...g.to), d = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; let u = [(b[0] - a[0]) / d, (b[1] - a[1]) / d]; if (g.gap < 0.003) u = [0, 1]; let n = [-u[1], u[0]]; if (n[0] < -0.01 || (Math.abs(n[0]) < 0.01 && n[1] > 0)) n = [-n[0], -n[1]];
  flat(c); c.lineCap = 'round'; c.strokeStyle = css('--ground'); for (const pass of [0, 1]) { c.lineWidth = pass ? 1.5 : 4; if (pass) c.strokeStyle = colour; const out = 34; for (const p of [a, b]) line(c, [[p[0] - n[0] * 4, p[1] - n[1] * 4], [p[0] + n[0] * out, p[1] + n[1] * out]]), c.stroke(); const k = out - 8, p = [a[0] + n[0] * k, a[1] + n[1] * k], q = [b[0] + n[0] * k, b[1] + n[1] * k]; line(c, [[p[0] - u[0] * 11, p[1] - u[1] * 11], [q[0] + u[0] * 11, q[1] + u[1] * 11]]); c.stroke();
    if (pass) for (const [e, s] of [[p, -1], [q, 1]]) { c.beginPath(); c.moveTo(...e); c.lineTo(e[0] + (u[0] * 6 + n[0] * 3) * s, e[1] + (u[1] * 6 + n[1] * 3) * s); c.lineTo(e[0] + (u[0] * 6 - n[0] * 3) * s, e[1] + (u[1] * 6 - n[1] * 3) * s); c.fillStyle = colour; c.fill(); } }
  const m = [(a[0] + b[0]) / 2 + n[0] * 42, (a[1] + b[1]) / 2 + n[1] * 42]; return note(c, lines, m[0], m[1] - 8 + (n[1] < -0.5 ? -36 : 0), { edge: colour, ...opts });
}

/* ---- routing ---- */
const TRIPS = [
  { id: 'swdio', say: 'SWDIO, U6 to U1', net: '/Debugger/SWD_TRG.SWDIO', from: ['U6', '11'], to: ['U1', 'J3'], at: [165.05, 109.9], width: 0.2, limits: [10, 14, 18], view: [154.6, 101.4, 170.2, 111.6] },
  { id: 'vbus', say: 'VBUS, wide', net: 'VBUS', from: ['C6', '1'], to: ['U5', '9'], at: [141.1, 104.9], width: 0.4, limits: [6, 12, 20], view: [135.4, 98.6, 148.2, 109.6] },
  { id: 'usb', say: 'D+, USB class', net: '/Debugger/D+', from: ['U3', '4'], to: ['U5', '13'], at: [136.7, 103.4], width: 0.125, limits: [16, 18, 20], view: [126, 100.6, 140.8, 109.6] },
];
const route = { net: 0, layer: 0, width: 0.2, laid: [], vias: [], from: null, way: [], goal: null, limits: [0, 0, 0], mode: 'around', reach: 'near', strength: 0.55 };
const fields = new Map();
const fieldNow = () => { const k = [route.net, route.layer, route.width].join(); if (!fields.has(k)) { if (fields.size > 8) fields.clear(); fields.set(k, new Field(route.net, route.layer, route.width)); } return fields.get(k); };
const pinOf = ([ref, n]) => ITEMS.find(i => i.kind === 'pad' && i.part.ref === ref && i.pad.n === n);
function startTrip(id) { const t = TRIPS.find(t => t.id === id), a = pinOf(t.from), b = pinOf(t.to); Object.assign(route, { trip: id, net: B.nets.indexOf(t.net), layer: 0, width: t.width, laid: [], vias: [], from: [a.pad.x, a.pad.y], first: a, goal: b, limits: t.limits }); S.layer = 0; pointer.at = t.at.slice(); steer(); }
function startAt(it) { const rest = ITEMS.filter(i => i.kind === 'pad' && i.net === it.net && i !== it && i.part !== it.part), far = i => Math.hypot(i.pad.x - it.pad.x, i.pad.y - it.pad.y), goal = rest.sort((a, b) => far(a) - far(b))[0]; const l = netFigures(it.net).length || 10; Object.assign(route, { trip: null, net: it.net, layer: it.l < 0 ? S.layer : it.l, width: classOf(it.net).width > 0.2 ? 0.2 : classOf(it.net).width, laid: [], vias: [], from: [it.pad.x, it.pad.y], first: it, goal, limits: [l * 0.8, l, l * 1.2].map(v => +v.toFixed(1)) }); S.layer = route.layer; steer(); }
/** Finds the way from the last laid point to the pointer again. */
function steer() {
  if (!route.from) return; const f = fieldNow(), at = pointer.at; let way = null; route.stuck = false;
  if (route.mode === 'around') way = findWay(f, route.from, at); else { way = [true, false].map(s => twoLegs(route.from, at, s)).sort((a, b) => clearAll(f, b) - clearAll(f, a))[0]; if (route.mode === 'stop' && !clearAll(f, way)) { const out = [way[0]]; for (let i = 1; i < way.length; i++) { if (f.clear(way[i - 1], way[i])) { out.push(way[i]); continue; } let lo = 0, hi = 1; for (let n = 0; n < 9; n++) { const m = (lo + hi) / 2, p = [0, 1].map(k => way[i - 1][k] + (way[i][k] - way[i - 1][k]) * m); if (f.clear(way[i - 1], p)) lo = m; else hi = m; } out.push([0, 1].map(k => way[i - 1][k] + (way[i][k] - way[i - 1][k]) * lo)); break; } way = out; } }
  if (!way) { route.stuck = true; way = route.way.length ? route.way : [route.from, route.from]; } route.way = way; route.near = way.length > 1 && lengthOf(way) > 0.01 ? f.nearest(way) : null; route.clash = route.near && route.near.room < -0.012;
}
const laidLength = () => route.laid.reduce((n, p) => n + lengthOf(p.pts), 0), routeLength = () => laidLength() + lengthOf(route.way);
/** Lays what is on the pointer. With look-ahead, the last piece stays on it. */
function layDown(all) { let w = route.way; if (w.length < 2 || lengthOf(w) < 0.02 || (route.clash && route.mode !== 'mark')) return; if (!all && S.mode !== 'today' && S.on.has('ahead') && w.length > 2) w = w.slice(0, -1); route.laid.push({ pts: w, l: route.layer }); route.from = w.at(-1); steer(); }
function changeLayer(l) { if (!route.from || l === route.layer) return; if (lengthOf(route.way) > 0.05) layDown(true); route.vias.push([...route.from, route.layer, l]); route.layer = S.layer = l; steer(); }
function stepBack() { if (route.vias.length && (!route.laid.length || route.laid.at(-1).l !== route.layer)) { const v = route.vias.pop(); route.layer = S.layer = v[2]; } else if (route.laid.length) route.from = route.laid.pop().pts[0]; steer(); }

let shadeKey = '', shadeOf = null; const layerCanvas = () => { const o = document.createElement('canvas'); o.width = Math.round(cam.w * cam.dpr); o.height = Math.round(cam.h * cam.dpr); return o; };
/** The room every other object needs, as one picture: a light fill with a line at the limit. */
function shading() {
  const key = [cam.key, route.net, route.layer, route.width, S.theme].join('|'); if (key === shadeKey) return shadeOf; shadeKey = key;
  const things = fieldNow().things.filter(o => o.edge || cam.sees(...o.shape.pts[0], 12)), px = 1 / cam.s, tint = S.theme === 'dark' ? '#f4f7ff' : '#1c2638', A = layerCanvas(), R = layerCanvas(), M = layerCanvas(), a = A.getContext('2d'), r = R.getContext('2d'), m = M.getContext('2d');
  cam.apply(a); a.fillStyle = tint; for (const o of things) fillGrown(a, o.shape, o.gap); r.drawImage(A, 0, 0); cam.apply(r); r.globalCompositeOperation = 'destination-out'; for (const o of things) fillGrown(r, o.shape, o.gap - 1.4 * px);
  a.globalCompositeOperation = 'destination-out'; for (const o of things) if (!o.edge) fillGrown(a, o.shape, 0); a.globalCompositeOperation = 'destination-in'; a.fill(EDGE_PATH); r.globalCompositeOperation = 'destination-in'; r.fill(EDGE_PATH);
  m.globalAlpha = 0.36; m.drawImage(A, 0, 0); m.globalAlpha = 1; m.drawImage(R, 0, 0); return shadeOf = M;
}
let spare = null;
function paintShading(c) {
  const m = shading(); flat(c); let from = m; if (route.reach === 'near') { if (!spare || spare.width !== m.width || spare.height !== m.height) spare = layerCanvas(); const x = spare.getContext('2d'), [px, py] = cam.screen(...route.way.at(-1)), d = cam.dpr, r = clamp(Math.min(cam.w, cam.h) * 0.42, 130, 260) * d; x.globalCompositeOperation = 'copy'; x.drawImage(m, 0, 0); x.globalCompositeOperation = 'destination-in'; const g = x.createRadialGradient(px * d, py * d, r * 0.3, px * d, py * d, r); g.addColorStop(0, '#000'); g.addColorStop(1, 'transparent'); x.fillStyle = g; x.fillRect(0, 0, spare.width, spare.height); from = spare; }
  c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = route.strength; c.drawImage(from, 0, 0); c.restore();
}
function paintRoute(c, side, room) {
  const L = lookOf(side), R = route, px = 1 / cam.s; if (!R.from) return; const col = L.copper[R.layer], w = R.width, way = R.way, end = way.at(-1), ahead = has(side, 'ahead') && way.length > 2;
  if (has(side, 'shade') && R.reach !== 'off') paintShading(c);
  cam.apply(c); c.lineCap = c.lineJoin = 'round';
  for (const p of R.laid) { c.strokeStyle = L.copper[p.l]; c.lineWidth = w; line(c, p.pts); c.stroke(); }
  if (R.goal) { const [x, y] = [R.goal.pad.x, R.goal.pad.y]; c.setLineDash([5 * px, 4 * px]); c.strokeStyle = alpha(L.ink, 0.6); c.lineWidth = px * 1.2; line(c, [end, [x, y]]); c.stroke(); c.setLineDash([]); c.strokeStyle = L.gold; c.lineWidth = 1.6 * px; c.stroke(grownPath(R.goal.shape, 5 * px)); }
  if (R.clash && !has(side, 'holds')) { c.strokeStyle = L.err; c.lineWidth = 2 * px; if (!R.near.o.edge) c.stroke(grownPath(R.near.o.shape, 2 * px)); }
  if (!has(side, 'shade') && way.length > 1) { const cl = classOf(R.net).clearance, ring = layerCanvas(), x = ring.getContext('2d'); cam.apply(x); x.lineCap = x.lineJoin = 'round'; x.strokeStyle = R.clash ? L.err : L.gold; x.lineWidth = w + cl * 2; line(x, way); x.stroke(); x.globalCompositeOperation = 'destination-out'; x.lineWidth = w + cl * 2 - 2.4 * px; line(x, way); x.stroke(); c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = 0.85; c.drawImage(ring, 0, 0); c.restore(); cam.apply(c); c.lineCap = c.lineJoin = 'round'; }
  const now = ahead ? way.slice(0, -1) : way, bad = R.clash ? L.err : col;
  if (ahead) { const last = way.slice(-2); c.strokeStyle = bad; c.lineWidth = w; line(c, last); c.stroke(); c.strokeStyle = mix(L.board, bad, 0.14); c.lineWidth = Math.max(px, w - 3 * px); line(c, last); c.stroke(); }
  if (has(side, 'hatch')) { c.strokeStyle = mix(bad, '#ffffff', L.dark ? 0.25 : 0); c.lineWidth = w; line(c, now); c.stroke(); c.strokeStyle = mix(L.board, bad, 0.3); c.lineWidth = Math.max(px, w - 2.6 * px); line(c, now); c.stroke(); c.strokeStyle = stripes(bad); line(c, now); c.stroke(); } else { c.strokeStyle = bad; c.lineWidth = w; line(c, now); c.stroke(); }
  for (const v of R.vias) { c.fillStyle = L.ring; c.beginPath(); c.arc(v[0], v[1], 0.225, 0, 7); c.fill(); c.fillStyle = L.hole; c.beginPath(); c.arc(v[0], v[1], 0.1, 0, 7); c.fill(); }
  c.fillStyle = L.gold; c.beginPath(); c.arc(...end, 4 * px, 0, 7); c.fill();
  if (has(side, 'holds') && R.near && R.near.room < 0.05 && !R.near.o.edge) { const g = R.near, o = g.o; c.strokeStyle = R.clash ? L.err : L.gold; c.lineWidth = 1.8 * px; c.stroke(grownPath(o.shape, o.gap)); const who = o.it.net ? netName(o.it.net) : o.it.name, cl = [className(R.net), className(o.it.net)].sort((a, b) => B.classes.find(c => c.name === b).clearance - B.classes.find(c => c.name === a).clearance)[0]; gapMark(c, g, [`${mm(Math.max(0, g.gap))} to ${who}`, `Clearance ${+o.gap.toFixed(3)}, class ${cl}`], R.clash ? L.err : L.gold, { room }); }
  if (!has(side, 'hud')) { const [x, y] = cam.screen(...end), go = R.goal ? Math.hypot(end[0] - R.goal.pad.x, end[1] - R.goal.pad.y) : 0; note(c, [`${R.width.toFixed(2)} mm, ${B.layers[R.layer]}`, `${mm(routeLength())}, ${mm(go)} to go`, ...(R.clash ? ['Too close to ' + (R.near.o.it ? netName(R.near.o.it.net) : 'the board edge')] : [])], x + 16, y + 16, { room }); }
}

/* ---- checks ---- */
const RULE_OF = { clearance: ['Clearance', 'gap'], annular_width: ['Annular ring', 'ring'], courtyards_overlap: ['Courtyards overlap', 'court'], copper_edge_clearance: ['Copper to edge', 'edge'], holes_co_located: ['Holes in the same position', 'holes'], net_conflict: ['Pad net differs from schematic', 'net'] };
const FAULTS = B.issues.filter(i => RULE_OF[i[1]]).map((i, id) => {
  const nums = [...i[2].matchAll(/([\d.]+) mm/g)].map(m => +m[1]), things = i[3].map(([says, x, y]) => {
    let m; if ((m = says.match(/[Pp]ad (\S+) .*of (\w+)/))) return { says: `${m[2]} pin ${m[1]}`, x, y, it: ITEMS.filter(o => o.kind === 'pad' && o.part.ref === m[2] && o.pad.n === m[1]).sort((a, b) => Math.hypot(a.pad.x - x, a.pad.y - y) - Math.hypot(b.pad.x - x, b.pad.y - y))[0] };
    if ((m = says.match(/^Footprint (\w+)/))) return { says: m[1], x, y, part: B.parts.find(p => p.ref === m[1]) }; if (/Edge/.test(says)) return { says: 'Board edge', x, y, edge: true };
    const via = /via/i.test(says); return { says: (via ? 'Via' : 'Track') + (says.match(/\[(.*?)\]/) ? ' of ' + plainName(says.match(/\[(.*?)\]/)[1]).replace(/^.*\//, '') : ''), x, y, it: ITEMS.filter(o => o.kind === (via ? 'via' : 'track')).sort((a, b) => shapeDist(x, y, a.shape) - shapeDist(x, y, b.shape))[0] };
  });
  const [a, b] = things; let g = null; if (a?.it && b?.it && a.it !== b.it) g = gapBetween(a.it.shape, b.it.shape); if (a?.edge && b?.it) { const p = b.it.pad; g = EDGE.map((e, k) => gapBetween({ pts: [e, EDGE[(k + 1) % EDGE.length]], r: 0 }, b.it.shape)).sort((u, v) => u.gap - v.gap)[0]; if (p.y > 105) g = EDGE.map((e, k) => gapBetween({ pts: [e, EDGE[(k + 1) % EDGE.length]], r: 0 }, b.it.shape)).sort((u, v) => u.gap - v.gap)[0]; }
  const court = things.every(t => t.part) ? things.map(t => courtOf(t.part)) : null, lap = court && [Math.max(court[0][0], court[1][0]), Math.max(court[0][1], court[1][1]), Math.min(court[0][2], court[1][2]), Math.min(court[0][3], court[1][3])];
  const at = lap ? [(lap[0] + lap[2]) / 2, (lap[1] + lap[3]) / 2] : g && g.gap > -0.01 ? [(g.from[0] + g.to[0]) / 2, (g.from[1] + g.to[1]) / 2] : [things.at(-1).x, things.at(-1).y];
  return { id, error: i[0] === 'e', kind: i[1], title: RULE_OF[i[1]][0], need: nums[0], got: nums[1], things, g, court, lap, at };
}).filter((f, i, all) => all.findIndex(o => o.kind === f.kind && Math.hypot(o.at[0] - f.at[0], o.at[1] - f.at[1]) < 0.02) === i);
function courtOf(p) { const b = [1e9, 1e9, -1e9, -1e9]; for (const [k, , , ...pts] of p.g) if (k === 'fc' || k === 'bc') for (let i = 0; i < pts.length; i += 2) { b[0] = Math.min(b[0], pts[i]); b[1] = Math.min(b[1], pts[i + 1]); b[2] = Math.max(b[2], pts[i]); b[3] = Math.max(b[3], pts[i + 1]); } return b[0] > b[2] ? [p.x - 1, p.y - 1, p.x + 1, p.y + 1] : b; }
const checks = { pick: Math.max(0, FAULTS.findIndex(f => f.kind === 'clearance' && f.things.some(t => t.says === 'U5 pin 13'))), hidden: new Set() };
const faultsShown = () => FAULTS.filter(f => !checks.hidden.has(f.kind));
function paintChecks(c, side, room) {
  const L = lookOf(side), px = 1 / cam.s, now = FAULTS[checks.pick], shown = faultsShown(); cam.apply(c);
  if (has(side, 'stripes')) {
    const done = new Set(); for (const f of shown) { const col = f.error ? L.err : L.warn; for (const t of f.things) if (t.it && !done.has(t.it) && cam.sees(t.x, t.y, 4)) { done.add(t.it); const p = grownPath(t.it.shape, 0); c.save(); c.clip(p); c.fillStyle = alpha(col, 0.16); c.fill(p); c.fillStyle = stripes(col, 5, 2); c.fill(p); c.restore(); c.strokeStyle = col; c.lineWidth = (f === now ? 2.4 : 1.4) * px; c.stroke(p); }
      if (f.lap) { const [x, y, u, v] = f.lap; c.fillStyle = stripes(alpha(col, 0.9), 7, 1.6); c.fillRect(x, y, u - x, v - y); c.strokeStyle = col; c.lineWidth = (f === now ? 2.2 : 1.2) * px; c.strokeRect(x, y, u - x, v - y); if (f === now) { c.setLineDash([4 * px, 3 * px]); for (const q of f.court) c.strokeRect(q[0], q[1], q[2] - q[0], q[3] - q[1]); c.setLineDash([]); } } }
  } else if (now?.court && shown.includes(now)) { c.strokeStyle = L.err; c.lineWidth = 1.4 * px; for (const q of now.court) c.strokeRect(q[0], q[1], q[2] - q[0], q[3] - q[1]); }
  flat(c); const pts = shown.map(f => ({ f, p: cam.screen(...f.at) })).filter(q => q.p[0] > -20 && q.p[1] > -20 && q.p[0] < cam.w + 20 && q.p[1] < cam.h + 20);
  if (has(side, 'group') && cam.s < 34) {
    const left = [...pts]; while (left.length) { const a = left.shift(), near = [a]; for (let i = left.length - 1; i >= 0; i--) if (Math.hypot(left[i].p[0] - a.p[0], left[i].p[1] - a.p[1]) < 30) near.push(...left.splice(i, 1)); const x = near.reduce((n, q) => n + q.p[0], 0) / near.length, y = near.reduce((n, q) => n + q.p[1], 0) / near.length, col = near.some(q => q.f.error) ? L.err : L.warn, r = near.length > 1 ? 11 + Math.min(4, near.length / 6) : 5; c.beginPath(); c.arc(x, y, r + 2.5, 0, 7); c.fillStyle = css('--ground'); c.fill(); c.beginPath(); c.arc(x, y, r, 0, 7); c.fillStyle = col; c.fill(); if (near.length > 1) { c.fillStyle = S.theme === 'dark' ? '#1a0b08' : '#fff'; c.font = `700 13px ${FONT}`; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillText(near.length, x, y + 1); } }
  } else if (!has(side, 'stripes') || cam.s < 34) for (const { f, p } of pts) { c.beginPath(); c.arc(...p, 3.6, 0, 7); if (f.error) { c.fillStyle = L.err; c.fill(); } else { c.strokeStyle = L.warn; c.lineWidth = 1.6; c.stroke(); } }
  if (now && shown.includes(now) && now.g && now.need !== undefined && cam.s > 18) { const g = { ...now.g }; if (g.gap < 0) g.to = g.from; if (has(side, 'gapdim')) gapMark(c, g, [`${mm(now.got, 3)} now`, `${mm(now.need, 3)} required`], L.err, { ink: L.err, room }); else { const a = cam.screen(...g.from), b = cam.screen(...g.to); c.strokeStyle = L.err; c.lineWidth = 2; line(c, [a, b]); c.stroke(); note(c, [mm(now.got, 3)], b[0] + 12, b[1] + 10, { room }); } }
}

/* ---- nets ---- */
const nets = { lit: B.nets.indexOf('/Debugger/nRF52_VDD'), hover: 0, item: null, way: 'mask', strength: 0.8, others: 'dim' };
function strokeNet(c, net, use) { for (const l of [7, 6, 5, 4, 3, 2, 1, 0]) eachOfNet(net, it => { if (it.kind === 'track' && it.l === l) use(it, l); }); eachOfNet(net, it => { if (it.kind !== 'track') use(it, it.l < 0 ? S.layer : it.l); }); }
/** A line round a whole net at one distance from its copper. */
function outlineNet(c, net, colour, wide, out) { const o = layerCanvas(), x = o.getContext('2d'), px = 1 / cam.s; cam.apply(x); x.fillStyle = colour; eachOfNet(net, it => fillGrown(x, it.shape, (out + wide) * px)); x.globalCompositeOperation = 'destination-out'; eachOfNet(net, it => fillGrown(x, it.shape, out * px)); c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.drawImage(o, 0, 0); c.restore(); }
function paintNets(c, side, room) {
  const L = lookOf(side), px = 1 / cam.s, N = nets;
  if (N.lit) {
    c.save(); c.setTransform(1, 0, 0, 1, 0, 0); const next = has(side, 'mask'); if (next && N.way === 'mask') { c.globalCompositeOperation = 'saturation'; c.fillStyle = '#808080'; c.fillRect(0, 0, c.canvas.width, c.canvas.height); c.globalCompositeOperation = 'source-over'; } c.globalAlpha = next ? N.strength * (N.way === 'mask' ? 0.72 : 0.92) : 0.8; c.fillStyle = L.ground; c.fillRect(0, 0, c.canvas.width, c.canvas.height); c.restore(); cam.apply(c);
    if (!next) { c.globalAlpha = 0.28; c.fillStyle = L.dark ? '#fff3cf' : '#13211f'; eachOfNet(N.lit, it => it.kind === 'track' && fillGrown(c, it.shape, 0.09)); c.globalAlpha = 1; }
    strokeNet(c, N.lit, (it, l) => { c.fillStyle = it.kind === 'track' ? L.copper[l] : next ? (it.kind === 'via' ? L.ring : L.copper[l]) : L.gold; fillGrown(c, it.shape, 0); if (it.kind === 'via' || it.pad?.d) { c.fillStyle = L.hole; c.beginPath(); c.arc(...it.shape.pts[0], (it.hole || it.shape.r) / 2, 0, 7); c.fill(); } });
    if (next) outlineNet(c, N.lit, alpha(L.ink, 0.85), 1.1, 1);
    for (const it of ITEMS) if (it.kind === 'pad' && it.net === N.lit && it.l >= 0 && cam.sees(it.pad.x, it.pad.y)) { const k = Math.min(it.pad.w, it.pad.h); cam.apply(c); if (k * cam.s > 9) text(c, it.pad.n, it.pad.x, it.pad.y, k * 0.6, { fill: next ? '#ffffff' : '#1b1206' }); }
  }
  const h = N.item; if (h && pointer.over) {
    if (has(side, 'trace') && h.net) outlineNet(c, h.net, L.ink, 1.8, 1.5); else { cam.apply(c); c.strokeStyle = L.ink; c.lineWidth = 1.6 * px; c.stroke(grownPath(h.shape, 2 * px)); }
    const [x, y] = cam.screen(...pointer.at), f = netFigures(h.net); if (has(side, 'netinfo') && h.net) { const bad = FAULTS.filter(q => q.things.some(t => t.it?.net === h.net)).length; note(c, [netName(h.net), `${mm(f.length, 1)}, ${f.vias} ${f.vias === 1 ? 'via' : 'vias'}, ${f.pads} pads`, `Class ${className(h.net)}, clearance ${+classOf(h.net).clearance.toFixed(3)}`, f.layers.map(l => B.layers[l]).join(', ') || 'No tracks', ...(bad ? [`${bad} ${bad === 1 ? 'error' : 'errors'}`] : [])], x + 18, y + 18, { room }); } else note(c, [netName(h.net), h.kind === 'via' ? 'Via' : h.kind === 'track' ? B.layers[h.l] : h.name], x + 18, y + 18, { room });
  }
}
