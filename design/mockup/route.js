// Routing tools beyond a plain track: walk around, vias, pairs, length tuning. Also tracks that stay
// attached to moving parts, the live clearance check, and the history that undo steps through.
'use strict';
S.routeMode = 'Walk around'; S.follow = true;

/* ---- walk around: find a way past other copper on a fine grid ---- */
const WALK = { key: '', bad: null };
// Marks every grid point where this track would be too close to something. Kept until something changes.
function obstacles(a, R) {
  const h = 0.1, key = [S.layer, R.net, R.mate, R.w, a, HIST.at, HIST.list.length, B.parts.length].join('|'); if (WALK.key === key) return WALK;
  const x0 = a[0] - Math.ceil((a[0] - EDGE_BOX[0]) / h) * h, y0 = a[1] - Math.ceil((a[1] - EDGE_BOX[1]) / h) * h, nx = Math.ceil((EDGE_BOX[2] - x0) / h) + 1, ny = Math.ceil((EDGE_BOX[3] - y0) / h) + 1, bad = new Uint8Array(nx * ny);
  const mark = (s, r, net) => {
    const g = r + R.w / 2 + need(R.net, net, (s[0] + s[2]) / 2, (s[1] + s[3]) / 2) + 0.006, i0 = Math.max(0, Math.floor((Math.min(s[0], s[2]) - g - x0) / h)), i1 = Math.min(nx - 1, Math.ceil((Math.max(s[0], s[2]) + g - x0) / h)), j0 = Math.max(0, Math.floor((Math.min(s[1], s[3]) - g - y0) / h)), j1 = Math.min(ny - 1, Math.ceil((Math.max(s[1], s[3]) + g - y0) / h));
    for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) if (!bad[j * nx + i] && segDist(x0 + i * h, y0 + j * h, ...s) < g) bad[j * nx + i] = 1;
  };
  for (const t of B.tracks) if (t[5] === S.layer && t[6] !== R.net && t[6] !== R.mate) mark(t.slice(0, 4), t[4] / 2, t[6]);
  for (const v of B.vias) if (v[4] !== R.net && v[4] !== R.mate) mark([v[0], v[1], v[0], v[1]], v[2] / 2, v[4]);
  for (const p of B.parts) for (const q of p.pads) if (onLayer(q, S.layer) && q.net !== R.net && (!R.mate || q.net !== R.mate)) mark(padAxis(q), Math.min(q.w, q.h) / 2, q.net);
  const m = Math.ceil((R.w / 2 + 0.13) / h); for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) if (i < m || j < m || i >= nx - m || j >= ny - m) bad[j * nx + i] = 1;
  return Object.assign(WALK, { key, h, x0, y0, nx, ny, bad });
}
function walk(a, b, free, R = S.route) {
  const G = obstacles(a, R), { h, x0, y0, nx, ny, bad } = G, cell = p => [clamp(Math.round((p[0] - x0) / h), 0, nx - 1), clamp(Math.round((p[1] - y0) / h), 0, ny - 1)], [ai, aj] = cell(a), [bi, bj] = cell(b), start = aj * nx + ai, goal = bj * nx + bi;
  const at = k => [x0 + (k % nx) * h, y0 + Math.floor(k / nx) * h], near = (i, j) => Math.hypot(i - ai, j - aj) < 7 || (!free && Math.hypot(i - bi, j - bj) < 7), cost = new Float32Array(nx * ny).fill(Infinity), from = new Int32Array(nx * ny).fill(-1), done = new Uint8Array(nx * ny);
  const guess = (i, j) => { const x = Math.abs(i - bi), y = Math.abs(j - bj); return Math.max(x, y) + 0.4142 * Math.min(x, y); }, heap = [], put = (k, f) => { let i = heap.push([f, k]) - 1; while (i) { const p = (i - 1) >> 1; if (heap[p][0] <= heap[i][0]) break; [heap[p], heap[i]] = [heap[i], heap[p]]; i = p; } };
  const take = () => { const top = heap[0], last = heap.pop(); if (heap.length) { heap[0] = last; let i = 0; for (;;) { let c = 2 * i + 1; if (c >= heap.length) break; if (c + 1 < heap.length && heap[c + 1][0] < heap[c][0]) c++; if (heap[i][0] <= heap[c][0]) break; [heap[c], heap[i]] = [heap[i], heap[c]]; i = c; } } return top[1]; };
  const cap = 3 * guess(ai, aj) + 8 / h; // past this a detour is longer than anyone would want
  cost[start] = 0; put(start, guess(ai, aj)); let best = start, bestD = guess(ai, aj), n = 0;
  while (heap.length && n++ < 60000) {
    const k = take(); if (done[k]) continue; done[k] = 1; const i = k % nx, j = (k - i) / nx, d = guess(i, j); if (d < bestD && !bad[k]) { bestD = d; best = k; } if (k === goal) { best = k; break; } if (cost[k] > cap) continue;
    for (let v = -1; v <= 1; v++) for (let u = -1; u <= 1; u++) {
      if (!u && !v) continue; const x = i + u, y = j + v, q = y * nx + x; if (x < 0 || y < 0 || x >= nx || y >= ny || done[q] || (bad[q] && !near(x, y))) continue;
      const turn = from[k] >= 0 && (i - from[k] % nx !== u || j - Math.floor(from[k] / nx) !== v) ? 0.6 : 0, g = cost[k] + (u && v ? 1.4142 : 1) + turn + (bad[q] ? 6 : 0); if (g < cost[q]) { cost[q] = g; from[q] = k; put(q, g + guess(x, y)); }
    }
  }
  let path = []; for (let k = best; k >= 0; k = from[k]) path.unshift(at(k)); path = path.filter((p, i, P) => !i || i === P.length - 1 || Math.abs((p[0] - P[i - 1][0]) * (P[i + 1][1] - p[1]) - (p[1] - P[i - 1][1]) * (P[i + 1][0] - p[0])) > 1e-9);
  // Pull it tight: swap any run of corners for two plain legs when those are clear.
  const clear = s => { const L = Math.hypot(s[2] - s[0], s[3] - s[1]), m = Math.ceil(L / h * 2); for (let i = 0; i <= m; i++) { const [x, y] = cell([s[0] + (s[2] - s[0]) * i / m, s[1] + (s[3] - s[1]) * i / m]); if (bad[y * nx + x] && !near(x, y)) return false; } return true; };
  const out = []; let i = 0; while (i < path.length - 1) { let got = null, j = path.length - 1; for (; j > i + 1; j--) { got = [true, false].map(f => legs(path[i], path[j], f)).find(L => L.every(clear)); if (got) break; } got ||= [[...path[i], ...path[j = i + 1]]]; out.push(...got); i = j; }
  if (best === goal && !free && out.length) { const e = out.at(-1).slice(2); if (Math.hypot(e[0] - b[0], e[1] - b[1]) > 1e-4) landOn(out, b, h); } if (!out.length && !free) return legs(a, b, true); return out;
}
// The grid rarely lines up with the pad. Slide the last corner so the last leg meets it squarely, with no kink.
function landOn(out, b, h) {
  const z = out.at(-1), y = out.at(-2), u = [z[2] - z[0], z[3] - z[1]], v = y && [y[2] - y[0], y[3] - y[1]], c = y && v[0] * u[1] - v[1] * u[0]; if (!y || Math.abs(c) < 1e-9 || Math.hypot(...u) < 2 * h) { out.push([z[2], z[3], ...b]); return; }
  const t = ((b[0] - y[0]) * u[1] - (b[1] - y[1]) * u[0]) / c; if (t <= 0.05) { out.push([z[2], z[3], ...b]); return; } const k = [y[0] + v[0] * t, y[1] + v[1] * t]; out[out.length - 2] = [y[0], y[1], ...k]; out[out.length - 1] = [...k, ...b];
}
// Two legs at 45 degrees between two points.
function legs(a, b, diagFirst) { const dx = b[0] - a[0], dy = b[1] - a[1], m = Math.min(Math.abs(dx), Math.abs(dy)), sx = Math.sign(dx), sy = Math.sign(dy), k = diagFirst ? [a[0] + sx * m, a[1] + sy * m] : [b[0] - sx * m, b[1] - sy * m]; return [[...a, ...k], [...k, ...b]].filter(s => Math.hypot(s[2] - s[0], s[3] - s[1]) > 1e-4); }

/* ---- the via tool ---- */
const snapTo = (x, y, g = S.grid) => [Math.round(x / g) * g, Math.round(y / g) * g];
function placeVia(x, y) {
  const h = board.hit(x, y), net = h.net || S.viaNet || board.hl?.net; if (!net) { flash('Place it on a track, pad or copper area, so it knows its net.'); return; }
  const p = h.track !== undefined ? alongTrack(B.tracks[h.track], x, y) : snapTo(x, y), near = board.viaRoom(...p, net); if (near) { flash(`No room: ${fmtU(near.gap, 2)} to ${netWord(near.net)}.`); return; }
  const c = classOf(net); B.vias.push([...p, c.via, c.drill, net]); S.viaNet = net; changed([net]); pushUndo('Place via'); board.ping(...p); refresh(); flash(`Via on ${namePlain(netName(net))}. Click again to place more, Esc to stop.`);
}
const alongTrack = (t, x, y) => { const dx = t[2] - t[0], dy = t[3] - t[1], L = dx * dx + dy * dy, k = L ? clamp(((x - t[0]) * dx + (y - t[1]) * dy) / L, 0, 1) : 0; return [t[0] + dx * k, t[1] + dy * k]; };

/* ---- differential pairs ---- */
function mateOf(net) { const n = B.nets[net] || ''; for (const [a, b] of [['+', '-'], ['_P', '_N'], ['DP', 'DM'], ['P', 'N']]) for (const [u, v] of [[a, b], [b, a]]) if (n.endsWith(u)) { const i = netIndex(n.slice(0, -u.length) + v); if (i > 0) return i; } return 0; }
const pairPads = (h, nets) => { const p = partByRef.get(h.part), of = n => p.pads.filter(q => q.net === n && q.l > -2), all = of(nets[0]).flatMap(a => of(nets[1]).map(b => [a, b])).filter(([a, b]) => a === h.pad || b === h.pad); return all.sort((a, b) => Math.hypot(a[0].x - a[1].x, a[0].y - a[1].y) - Math.hypot(b[0].x - b[1].x, b[0].y - b[1].y))[0]; };
function startPair(x, y) {
  const h = board.hit(x, y), mate = h.pad && mateOf(h.net); if (!mate) { flash(h.net ? `${namePlain(netName(h.net))} has no partner. Pairs end in + and −, or P and N.` : 'Start on a pad of a pair, such as D+ or D−.'); return; }
  const nets = [h.net, mate], pads = pairPads(h, nets); if (!pads) { flash('Its partner is not on this part.'); return; } const c = classOf(h.net), w = c.dpw || c.width, g = c.dpg || c.clearance, tight = part => { const p = partByRef.get(part), own = p.pads.filter(q => nets.includes(q.net)); return p.pads.filter(q => !nets.includes(q.net) && own.some(o => segSeg(padAxis(o), padAxis(q)) - (Math.min(o.w, o.h) + Math.min(q.w, q.h)) / 2 < need(o.net, q.net, q.x, q.y) + 0.05)); }; if (h.pad.l >= 0) S.layer = h.pad.l;
  S.pair = { nets, a: pads, b: null, c: [[(pads[0].x + pads[1].x) / 2, (pads[0].y + pads[1].y) / 2]], w, g, diag: false, tight, skip: new Set(tight(h.part)), laid: { t: [], v: [] } }; board.hl = schem.hl = null; S.sel = null; movePair(x, y); refresh(); flash('Click to place corners. Click a pad of the pair, or press Enter, to finish.');
}
function movePair(x, y) {
  const P = S.pair, h = board.hit(x, y); P.b = h.pad && P.nets.includes(h.net) && !P.a.includes(h.pad) && onLayer(h.pad, S.layer) ? pairPads(h, P.nets) : null; P.to = P.b ? [(P.b[0].x + P.b[1].x) / 2, (P.b[0].y + P.b[1].y) / 2] : snapTo(x, y);
  P.free = P.skip; if (P.b) P.skip = new Set([...P.skip, ...P.tight(h.part)]); const from = P.c.at(-1), goal = P.to, go = (a, b) => S.routeMode === 'Walk around' ? walk(a, b, !P.b, { net: P.nets[0], mate: P.nets[1], w: 2 * P.w + P.g }) : legs(a, b, P.diag), use = way => { P.way = way; if (way.length && !P.b) P.to = way.at(-1).slice(2); P.lines = offsetPair([...P.c, ...way.map(s => s.slice(2))], P); checkPair(P); return !P.worst; }, first = go(from, P.to);
  // If the sides would cross, leave or arrive on the other side of the pads.
  if (!use(first) && (P.b || P.c.length < 2) && S.routeMode === 'Walk around') {
    const out = (pads, m) => [[1, 0], [-1, 0], [0, 1], [0, -1]].map(u => { const d = Math.max(...pads.map(q => (q.x - m[0]) * u[0] + (q.y - m[1]) * u[1])) + 0.6; return [m[0] + u[0] * d, m[1] + u[1] * d]; }), side = (a, b, q) => Math.sign((b[0] - a[0]) * (q.y - a[1]) - (b[1] - a[1]) * (q.x - a[0])), ways = [];
    for (const a of P.c.length > 1 ? [null] : out(P.a, from)) for (const b of P.b ? out(P.b, goal) : [null]) { const s = a ? side(from, a, P.a[0]) : side(P.c[0], P.c[1], P.a[0]); const z = b || goal; if (s && (!b || s === side(b, goal, P.b[0]))) ways.push([Math.hypot((a || from)[0] - z[0], (a || from)[1] - z[1]), a, b]); }
    if (!ways.sort((a, b) => a[0] - b[0]).some(([, a, b]) => use([...(a ? [[...from, ...a]] : []), ...go(a || from, b || goal), ...(b ? [[...b, ...goal]] : [])]))) use(first);
  }
  P.skip = P.free;
}
function checkPair(P) {
  P.worst = null; P.bad = [];
  P.lines.forEach((segs, i) => { const q = board.conflicts(segs, { net: P.nets[i], mate: P.nets[1 - i], w: P.w, skip: P.skip }); P.bad.push(...q.out); if (q.worst && (!P.worst || q.worst.gap < P.worst.gap)) P.worst = q.worst; });
  // The two sides also have to clear each other, and each other's pads and vias.
  const [n, m] = P.nets, space = Math.min(P.g, need(n, m, ...P.c[0])), see = (gap, lim, net) => { if (gap < lim - 2e-3 && (!P.worst || gap < P.worst.gap)) P.worst = { gap: Math.max(0, gap), need: lim, net, self: true }; };
  for (const a of P.lines[0]) for (const b of P.lines[1]) see(segSeg(a, b) - P.w, space, m);
  for (const e of [P.a, P.b]) if (e) { const r = q => q.w ? Math.min(q.w, q.h) / 2 : classOf(n).via / 2, ax = q => q.w ? padAxis(q) : [q.x, q.y, q.x, q.y], own = segSeg(ax(e[0]), ax(e[1])) - r(e[0]) - r(e[1]); [0, 1].forEach(i => { for (const s of P.lines[i]) see(segSeg(s, ax(e[1 - i])) - P.w / 2 - r(e[1 - i]), Math.min(space, own + r(e[i]) - P.w / 2), P.nets[1 - i]); }); } P.len = P.lines.map((L, i) => (P.sofar?.[i] || 0) + L.reduce((t, s) => t + Math.hypot(s[2] - s[0], s[3] - s[1]), 0));
}
// Two parallel lines either side of a centre line, joined to the pads at each end.
function offsetPair(line, P) {
  line = line.filter((p, i) => !i || Math.hypot(p[0] - line[i - 1][0], p[1] - line[i - 1][1]) > 1e-4); if (line.length < 2) return [[], []]; const d = (P.w + P.g) / 2, dir = (a, b) => { const L = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; return [(b[0] - a[0]) / L, (b[1] - a[1]) / L]; }, U = line.slice(1).map((p, i) => dir(line[i], p)), n0 = [-U[0][1], U[0][0]], side = Math.sign((P.a[0].x - line[0][0]) * n0[0] + (P.a[0].y - line[0][1]) * n0[1]) || 1;
  // From each pad straight out until past both pads, then in to the pair's spacing.
  const lead = (pads, i, o, u, room) => { const n = [-u[1], u[0]], at = pads.map(q => [(q.x - o[0]) * u[0] + (q.y - o[1]) * u[1], (q.x - o[0]) * n[0] + (q.y - o[1]) * n[1]]), far = q => { const x = q.w ? padAxis(q) : [q.x, q.y, q.x, q.y]; return Math.abs((x[2] - x[0]) * u[0] + (x[3] - x[1]) * u[1]) / 2 + (q.w ? Math.min(q.w, q.h) / 2 : 0); }, S = Math.min(room * 0.8, Math.max(...at.map((p, k) => p[0] + far(pads[k])))), e = Math.min(S + Math.max(0, Math.abs(at[0][1]) - d, Math.abs(at[1][1]) - d) + 0.05, room * 0.9); return { e, pts: [[pads[i].x, pads[i].y], ...(at[i][0] < S - 0.05 ? [[o[0] + u[0] * S + n[0] * at[i][1], o[1] + u[1] * S + n[1] * at[i][1]]] : [])] }; };
  return [side, -side].map((s, i) => {
    const pts = line.map((p, k) => { const a = U[Math.max(0, k - 1)], b = U[Math.min(U.length - 1, k)], na = [-a[1], a[0]], nb = [-b[1], b[0]], m = [na[0] + nb[0], na[1] + nb[1]], q = m[0] * na[0] + m[1] * na[1] || 1; return [p[0] + m[0] / q * d * s, p[1] + m[1] / q * d * s]; });
    const A = lead(P.a, i, line[0], U[0], Math.hypot(line[1][0] - line[0][0], line[1][1] - line[0][1])); pts[0] = [pts[0][0] + U[0][0] * A.e, pts[0][1] + U[0][1] * A.e]; pts.unshift(...A.pts);
    if (P.b) { const u = U.at(-1).map(v => -v), k = pts.length - 1, L = line.length, Z = lead(P.b, i, line[L - 1], u, Math.hypot(line[L - 1][0] - line[L - 2][0], line[L - 1][1] - line[L - 2][1])); pts[k] = [pts[k][0] + u[0] * Z.e, pts[k][1] + u[1] * Z.e]; pts.push(...Z.pts.reverse()); }
    return pts.slice(1).map((p, k) => [...pts[k], ...p]).filter(q => Math.hypot(q[2] - q[0], q[3] - q[1]) > 1e-4);
  });
}
function clickPair() { const P = S.pair; if (pairBlocked()) return; if (P.b) { endPair(); return; } for (const s of P.way) P.c.push(s.slice(2)); board.ping(...P.to); board.draw(); }
// Both sides change layer together: two vias side by side at the nearest place with room for both.
// The leg up to them follows the path on show, and in Walk around it has to be clear.
function pairVia(to) {
  const P = S.pair, k = classOf(P.nets[0]); if (to === S.layer || !P.to) return; const apart = Math.max(P.w + P.g, k.via + k.clearance), from = P.c.at(-1), aim = P.to, clear = S.routeMode === 'Walk around', seen = P.way.slice(0, -1).map(s => s.slice(2)); let walks = 0, looks = 0;
  const lay = (x, y, leg) => {
    const line = [...P.c, ...leg]; if (line.length < 2 || Math.hypot(line.at(-1)[0] - x, line.at(-1)[1] - y) > 0.01) return false; const [a, b] = line.slice(-2), L = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, n = [-(b[1] - a[1]) / L, (b[0] - a[0]) / L], f = line[1], L0 = Math.hypot(f[0] - line[0][0], f[1] - line[0][1]) || 1, n0 = [-(f[1] - line[0][1]) / L0, (f[0] - line[0][0]) / L0], side = Math.sign((P.a[0].x - line[0][0]) * n0[0] + (P.a[0].y - line[0][1]) * n0[1]) || 1;
    P.b = [side, -side].map(s => ({ x: x + n[0] * s * apart / 2, y: y + n[1] * s * apart / 2, l: -1 })); if (P.b.some((q, i) => board.viaRoom(q.x, q.y, P.nets[i], k.via)) || ++looks > 250) return false; P.lines = offsetPair(line, P); checkPair(P); return !clear || !P.worst;
  };
  const spot = board.nearest(aim, (x, y) => {
    if (Math.hypot(x - from[0], y - from[1]) < apart || (x !== aim[0] && Math.round(x * 20) % 2) || (y !== aim[1] && Math.round(y * 20) % 2)) return false; const ends = q => legs(q, [x, y], P.diag).map(s => s.slice(2));
    return lay(x, y, [...seen, ...ends(seen.at(-1) || from)]) || (seen.length > 0 && lay(x, y, [...seen.slice(0, -1), ...ends(seen.at(-2) || from)])) || (clear && walks++ < 2 && lay(x, y, walk(from, [x, y], false, { net: P.nets[0], mate: P.nets[1], w: 2 * P.w + P.g }).map(s => s.slice(2))));
  });
  if (!spot) { P.b = null; movePair(...aim); flash(`No clear place for two ${fmtU(k.via, 2)} vias within 1.5 mm of here. Move on and try again.`); return; }
  const vias = P.b; P.lines.forEach((L, i) => P.laid.t.push(...L.map(s => [...s, P.w, S.layer, P.nets[i]]))); P.laid.v.push(...vias.map((q, i) => [q.x, q.y, k.via, k.drill, P.nets[i]])); P.sofar = [...P.len]; board.ping(...spot);
  Object.assign(P, { a: vias, b: null, c: [spot] }); S.layer = to; S.vis[to] = true; movePair(...spot); refresh(); flash(`Two vias. Now on ${B.layers[to]}.`);
}
const pairBlocked = () => { const P = S.pair; if (!P.worst || S.routeMode !== 'Walk around') return false; flash(P.worst.self ? 'Not placed: the two sides would touch each other. Add a corner so they arrive the other way round, or change layer with +.' : `Not placed: ${fmtU(P.worst.gap, 3)} to ${netWord(P.worst.net)}, needs ${fmtU(P.worst.need, 3)}.`); return true; };
function endPair() {
  if (pairBlocked()) return; const P = S.pair; S.pair = null; if (!P.lines?.[0].length && !P.laid.t.length) { refresh(); return; } B.tracks.push(...P.laid.t); B.vias.push(...P.laid.v); P.lines.forEach((L, i) => B.tracks.push(...L.map(s => [...s, P.w, S.layer, P.nets[i]]))); changed(P.nets); liveCheck(); pushUndo('Route pair'); refresh(); flash(`Pair placed. The two sides differ by ${fmtU(Math.abs(P.len[0] - P.len[1]), 3)}${Math.abs(P.len[0] - P.len[1]) > classOf(P.nets[0]).skew ? `, over the ${fmtU(classOf(P.nets[0]).skew, 2)} limit. Tune the shorter side (${keyText('tune')})` : ''}.`);
}

/* ---- length tuning: replace part of a straight track with a snake ---- */
function startTune(x, y) { const h = board.hit(x, y); if (h.track === undefined) { flash('Click a straight track to add length to it.'); return; } const t = B.tracks[h.track], a = alongTrack(t, x, y); S.tune = { t, a, segs: [], w: t[4] }; S.layer = t[5]; refresh(); }
function moveTune(x, y) {
  const T = S.tune, t = T.t, L = Math.hypot(t[2] - t[0], t[3] - t[1]) || 1; let u = [(t[2] - t[0]) / L, (t[3] - t[1]) / L]; const along = (x - T.a[0]) * u[0] + (y - T.a[1]) * u[1]; if (along < 0) u = [-u[0], -u[1]]; const n = [-u[1], u[0]], off = (x - T.a[0]) * n[0] + (y - T.a[1]) * n[1], side = Math.sign(off) || 1;
  const end = along < 0 ? [t[0], t[1]] : [t[2], t[3]], room = Math.hypot(end[0] - T.a[0], end[1] - T.a[1]), low = Math.max(2 * T.w, classOf(t[6]).clearance + T.w), gap = Math.max(low, TUNE.gap || Math.max(3 * T.w, low)), want = Math.max(low, TUNE.high || Math.abs(off)), step = gap * 2, most = Math.max(0, Math.floor(Math.min(Math.abs(along), room) / step)), P = (s, o) => [T.a[0] + u[0] * s + n[0] * o * side, T.a[1] + u[1] * s + n[1] * o * side];
  const make = (N, amp) => { const c = Math.min(gap / 2.5, amp / 2.5), pts = [T.a]; for (let i = 0; i < N; i++) { const s = i * step; pts.push(P(s, amp - c), P(s + c, amp), P(s + gap - c, amp), P(s + gap, amp - c), P(s + gap, 0), P(s + step, 0)); } const segs = pts.slice(1).map((p, i) => [...pts[i], ...p]).filter(s => Math.hypot(s[2] - s[0], s[3] - s[1]) > 1e-4); return { segs, end: pts.at(-1), more: segs.reduce((q, s) => q + Math.hypot(s[2] - s[0], s[3] - s[1]), 0) - N * step }; };
  // With a target, stop adding exactly when the length is right.
  const goal = lengthGoal(t[6]), left = goal ? goal.len - NET[t[6]].len : Infinity; let N = most, amp = want, M = make(N, amp); if (left > 0 && M.more > left) { while (N > 1 && make(N - 1, amp).more >= left) N--; let lo = 0.02, hi = amp; for (let k = 0; k < 24; k++) { const m = (lo + hi) / 2; make(N, m).more > left ? hi = m : lo = m; } amp = lo; M = make(N, amp); }
  // Lower the waves until they clear whatever is beside them.
  const hits = m => board.conflicts(m.segs, { net: t[6], w: T.w }); if (S.routeMode === 'Walk around' && hits(M).worst && !hits(make(N, 0.1)).worst) { let lo = 0.1, hi = amp; for (let k = 0; k < 9; k++) { const m = (lo + hi) / 2; hits(make(N, m)).worst ? hi = m : lo = m; } M = make(N, lo); }
  Object.assign(T, { segs: M.segs, end: M.end, more: M.more, goal, rest: end, start: along < 0 ? [t[2], t[3]] : [t[0], t[1]] }); const q = hits(M); T.bad = q.out; T.worst = q.worst;
}
const TUNE = { gap: 0, high: 0 }; // 0 follows the pointer or the rules
// How long a net should be: from its length group, or its partner in a pair.
function lengthGoal(net) { const g = B.lengths.find(g => g.nets.includes(B.nets[net])); if (g) return { len: g.target, tol: g.tol, from: g.name }; const m = mateOf(net); return m && NET[m].len > NET[net].len ? { len: NET[m].len, tol: classOf(net).skew, from: namePlain(netName(m)) } : null; }
function endTune() {
  const T = S.tune; if (T.worst && S.routeMode === 'Walk around') { flash(`Not placed: too close to ${netWord(T.worst.net)}. Make the waves smaller or move along.`); return; } S.tune = null; if (!T.segs.length) { refresh(); return; } const t = T.t, add = [[...T.start, ...T.a], ...T.segs, [...T.end, ...T.rest]].filter(s => Math.hypot(s[2] - s[0], s[3] - s[1]) > 1e-4).map(s => [...s, t[4], t[5], t[6]]);
  B.tracks.splice(B.tracks.indexOf(t), 1, ...add); changed([t[6]]); liveCheck(); pushUndo('Tune length'); refresh(); flash(`Added ${fmtU(T.more, 2)}. ${namePlain(netName(t[6]))} is now ${fmtU(NET[t[6]].len, 2)}.`);
}
const tuneText = T => { const now = NET[T.t[6]].len + (T.more || 0), g = T.goal || lengthGoal(T.t[6]), d = g && now - g.len; return `+${fmtU(T.more || 0, 2)}, net ${fmtU(now, 2)}${g ? Math.abs(d) <= g.tol ? `, matches ${g.from}` : `, ${fmtU(Math.abs(d), 2)} too ${d < 0 ? 'short' : 'long'} for ${g.from}` : ''}`; };

/* ---- what the tools draw ---- */
function paintTool(c, cam, px) {
  const line = (segs, w, col) => { c.strokeStyle = col; c.lineWidth = w; c.lineCap = c.lineJoin = 'round'; c.beginPath(); for (const s of segs) { c.moveTo(s[0], s[1]); c.lineTo(s[2], s[3]); } c.stroke(); }, hurt = list => { for (const b of list || []) { c.fillStyle = css('--err'); if (b.t) line([b.t], b.t[4] + 2 * px, css('--err')); if (b.v) { c.beginPath(); c.arc(b.v[0], b.v[1], b.v[2] / 2, 0, 7); c.fill(); } if (b.q) { const p = new Path2D(); addPad(p, b.q); c.fill(p); } } };
  if (S.tool === 'via' && S.at) { const h = board.hit(...S.at), net = h.net || S.viaNet || board.hl?.net, k = classOf(net || 0), p = h.track !== undefined ? alongTrack(B.tracks[h.track], ...S.at) : snapTo(...S.at), near = net && board.viaRoom(...p, net); c.fillStyle = near ? css('--err') : css('--gold'); c.globalAlpha = net ? 0.9 : 0.4; c.beginPath(); c.arc(p[0], p[1], k.via / 2, 0, 7); c.fill(); c.fillStyle = css('--ground'); c.beginPath(); c.arc(p[0], p[1], k.via / 4.5, 0, 7); c.fill(); c.globalAlpha = 0.5; c.lineWidth = 1.2 * px; c.strokeStyle = near ? css('--err') : css('--gold'); c.beginPath(); c.arc(p[0], p[1], k.via / 2 + k.clearance, 0, 7); c.stroke(); c.globalAlpha = 1; }
  const P = S.pair; if (P?.laid) { for (const t of P.laid.t) line([t], t[4], lc(t[5])); for (const v of P.laid.v) { c.fillStyle = css('--gold'); c.beginPath(); c.arc(v[0], v[1], v[2] / 2, 0, 7); c.fill(); c.fillStyle = css('--ground'); c.beginPath(); c.arc(v[0], v[1], v[2] / 4.5, 0, 7); c.fill(); } } if (P?.lines) { hurt(P.bad); for (const L of P.lines) { c.globalAlpha = 0.18; line(L, P.w + classOf(P.nets[0]).clearance * 2, css(P.worst ? '--err' : '--gold')); c.globalAlpha = 1; line(L, P.w, lc(S.layer)); } board.tag(c, cam, ...P.to, P.worst?.self ? 'The two sides would touch' : P.worst ? `${fmtU(P.worst.gap, 3)} to ${netWord(P.worst.net)}, needs ${fmtU(P.worst.need, 3)}` : `${fmtU(P.len[0], 2)} and ${fmtU(P.len[1], 2)}`, !!P.worst); }
  const T = S.tune; if (T) { hurt(T.bad); line(T.segs, T.w, css(T.worst ? '--err' : '--gold')); c.fillStyle = css('--gold'); c.beginPath(); c.arc(T.a[0], T.a[1], 3.5 * px, 0, 7); c.fill(); if (T.end) board.tag(c, cam, ...T.end, T.worst ? 'Too close to ' + netWord(T.worst.net) : tuneText(T), !!T.worst); }
}

/* ---- tracks stay attached when a part moves ---- */
function attached(ps) { if (!S.follow) return []; const out = []; for (const p of ps) for (const q of p.pads) if (q.net && q.l > -2) for (const t of B.tracks) if (t[6] === q.net && onLayer(q, t[5])) for (const e of [0, 2]) if (board.padHit(t[e], t[e + 1], q, 0.01) && !out.some(o => o.t === t && o.e === e)) out.push({ t, e, q, x: q.x, y: q.y }); return out; }
function pull(ends) { for (const o of ends) { o.t[o.e] += o.q.x - o.x; o.t[o.e + 1] += o.q.y - o.y; o.x = o.q.x; o.y = o.q.y; } }

/* ---- live clearance check: tracks, vias and pads against each other ---- */
// shortcut: pads are measured as rounded bars, so a corner can read up to 0.05 mm too far; use true shapes in the real app.
function clearances() {
  const items = [], add = (ax, r, net, on, name) => items.push({ ax, r, net, on, name, x0: Math.min(ax[0], ax[2]) - r, x1: Math.max(ax[0], ax[2]) + r, y0: Math.min(ax[1], ax[3]) - r, y1: Math.max(ax[1], ax[3]) + r });
  for (const t of B.tracks) add(t, t[4] / 2, t[6], t[5], () => `Track [${B.nets[t[6]]}] on ${B.layers[t[5]]}`); for (const v of B.vias) add([v[0], v[1], v[0], v[1]], v[2] / 2, v[4], -1, () => `Via [${B.nets[v[4]]}]`);
  for (const p of B.parts) for (const q of p.pads) if (q.l > -2 && !q.poly) add(padAxis(q), Math.min(q.w, q.h) / 2, q.net, q.l, () => `Pad ${q.n} [${B.nets[q.net] || ''}] of ${p.ref}${q.l >= 0 ? ' on ' + B.layers[q.l] : ''}`), items.at(-1).p = p;
  items.sort((a, b) => a.x0 - b.x0); const out = [], M = Math.max(...B.classes.map(c => c.clearance), ...Object.values(B.between), ...B.areas.map(a => a.clearance));
  for (let i = 0; i < items.length; i++) for (let j = i + 1, a = items[i]; j < items.length && items[j].x0 < a.x1 + M; j++) { const b = items[j]; if (a.net === b.net || (a.on !== b.on && a.on !== -1 && b.on !== -1) || b.y0 > a.y1 + M || a.y0 > b.y1 + M) continue; const m = b.on === -1 ? b : a, lim = need(a.net, b.net, (m.ax[0] + m.ax[2]) / 2, (m.ax[1] + m.ax[3]) / 2), gap = segSeg(a.ax, b.ax) - a.r - b.r; if (gap < lim - 2e-4) out.push({ a, b, gap: Math.max(0, gap), need: lim }); }
  return out;
}
// Where two pieces of copper come closest, one point on each.
function closest(a, b) {
  const on = (p, s) => { const dx = s[2] - s[0], dy = s[3] - s[1], L = dx * dx + dy * dy, t = L ? clamp(((p[0] - s[0]) * dx + (p[1] - s[1]) * dy) / L, 0, 1) : 0; return [s[0] + dx * t, s[1] + dy * t]; }, c = (a[2] - a[0]) * (b[3] - b[1]) - (a[3] - a[1]) * (b[2] - b[0]);
  if (segSeg(a, b) === 0 && Math.abs(c) > 1e-9) { const t = clamp(((b[0] - a[0]) * (b[3] - b[1]) - (b[1] - a[1]) * (b[2] - b[0])) / c, 0, 1), p = [a[0] + (a[2] - a[0]) * t, a[1] + (a[3] - a[1]) * t]; return [p, p]; }
  return [...[[a[0], a[1]], [a[2], a[3]]].map(p => [p, on(p, b)]), ...[[b[0], b[1]], [b[2], b[3]]].map(p => [on(p, a), p])].sort((m, n) => Math.hypot(m[0][0] - m[1][0], m[0][1] - m[1][1]) - Math.hypot(n[0][0] - n[1][0], n[0][1] - n[1][1]))[0];
}
{ const q = closest([0, 0, 4, 0], [3, 1, 3, 5]); console.assert(q[0].join() === '3,0' && q[1].join() === '3,1' && closest([0, 0, 2, 2], [0, 2, 2, 0])[0].join() === '1,1', 'closest'); }
let KNOWN = null; const gapKey = g => [g.a, g.b].map(q => q.ax.slice(0, 4).map(v => v.toFixed(2))).sort().join();
// The file's own findings stay as KiCad reported them. Anything new since opening is added on top.
function liveCheck() {
  for (let i = B.issues.length - 1; i >= 0; i--) if (B.issues[i][5]) B.issues.splice(i, 1); const now = clearances(), keys = new Set(now.map(gapKey)), boxes = yards(), pair = x => x[3].map(q => q[0].replace('Footprint ', '')).sort().join();
  // The file's findings that no longer hold go away.
  for (let i = B.issues.length - 1; i >= 0; i--) { const x = B.issues[i]; if (LINK.has(x) ? !keys.has(LINK.get(x)) : x[1] === 'courtyards_overlap' && FIRSTYARDS.has(pair(x)) && !boxes.has(pair(x))) B.issues.splice(i, 1); }
  for (const g of now) if (!KNOWN.has(gapKey(g)) || (LINKED.has(gapKey(g)) && !B.issues.some(x => LINK.get(x) === gapKey(g)))) { const [m, n] = closest(g.a.ax, g.b.ax); B.issues.unshift(['e', 'clearance', `Clearance violation ( clearance ${g.need} mm; actual ${g.gap.toFixed(4)} mm)`, [[g.a.name(), ...m], [g.b.name(), ...n]], 1, true]); }
  const have = new Set(B.issues.filter(x => x[1] === 'courtyards_overlap').map(pair)); for (const [k, at] of boxes) if (!have.has(k) && (!FIRSTYARDS.has(k) || YARDFILE.has(k))) B.issues.push(['e', 'courtyards_overlap', 'Courtyards overlap', at, 1, true]);
  for (const f of [...limitFindings(), ...lengthFindings()]) if (!KNOWN.has(f.key)) B.issues.push(f.x);
}
// Parts whose keep-clear boxes overlap on the same side.
// shortcut: uses the box round each courtyard, so L-shaped ones can be flagged early; use the true outline in the real app.
function yards() {
  const list = B.parts.filter(p => p.ref && p.pads.length).map(p => { const b = [1e9, 1e9, -1e9, -1e9]; for (const g of p.g) if (g[0][1] === 'c' && g[1] !== 't') for (let i = 3; i < g.length; i += 2) { b[0] = Math.min(b[0], g[i]); b[1] = Math.min(b[1], g[i + 1]); b[2] = Math.max(b[2], g[i]); b[3] = Math.max(b[3], g[i + 1]); } return [p, b]; }), out = new Map();
  for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) { const [p, a] = list[i], [q, b] = list[j]; if (p.s === q.s && a[0] < b[2] - 0.01 && a[2] > b[0] + 0.01 && a[1] < b[3] - 0.01 && a[3] > b[1] + 0.01) out.set([p.ref, q.ref].sort().join(), [['Footprint ' + p.ref, p.x, p.y], ['Footprint ' + q.ref, q.x, q.y]]); } return out;
}
let LINK = new Map(), LINKED = new Set(), FIRSTYARDS = new Set(), YARDFILE = new Set();
// Ties each finding in the file to the copper it is about.
function linkIssues() {
  const same = (q, it) => (B.nets[q.net] || '') === (it[0].match(/\[([^\]]*)\]/)?.[1] ?? '') && segDist(it[1], it[2], ...q.ax.slice(0, 4)) < q.r + 0.05; for (const g of clearances()) { const x = B.issues.find(x => x[1] === 'clearance' && !LINK.has(x) && ((same(g.a, x[3][0]) && same(g.b, x[3][1])) || (same(g.b, x[3][0]) && same(g.a, x[3][1])))); if (x) { LINK.set(x, gapKey(g)); LINKED.add(gapKey(g)); } }
  FIRSTYARDS = new Set(yards().keys()); YARDFILE = new Set(B.issues.filter(x => x[1] === 'courtyards_overlap').map(x => x[3].map(q => q[0].replace('Footprint ', '')).sort().join()));
}

/* ---- history: each step holds the board after it, so any step can be opened again ---- */
const HIST = { list: [], at: 0 };
const snapshot = () => ({ t: B.tracks.map(t => [...t]), v: B.vias.map(v => [...v]), p: B.parts.map(p => [p, p.x, p.y, p.r, p.locked, p.s, p.pads.map(q => q.net)]), z: B.zones.map(z => z.o ? { ...z } : z), b: { ...B.between }, r: structuredClone(B.areas), m: { ...B.limits }, l: structuredClone(B.lengths), w: { ...B.allowed }, d: SCH.sheets.map(s => ['wires', 'labels', 'junc', 'nc', 'syms'].map(k => [...s[k]])), k: structuredClone(B.classes), a: { ...B.assign }, s: structuredClone(B.stackup), i: [...B.issues], f: FILED.map(z => z.n) });
function pushUndo(label, flips) { const news = schCheck(); schem.relight(); HIST.list.length = HIST.at + 1; HIST.list.push({ label, flips, s: snapshot() }); if (HIST.list.length > 200) HIST.list.splice(1, 1); HIST.at = HIST.list.length - 1; saved(); return news; }
const saved = () => { $('#saveState').textContent = HIST.at ? 'Edited' : 'Saved'; };
function goTo(i, force) {
  if (i < 0 || i >= HIST.list.length || (i === HIST.at && !force)) return false; HIST.at = i; const s = HIST.list[i].s, put = (a, b) => a.splice(0, a.length, ...b); put(B.tracks, s.t.map(t => [...t])); put(B.vias, s.v.map(v => [...v])); put(B.issues, s.i); put(B.stackup, structuredClone(s.s)); put(B.classes, structuredClone(s.k)); put(B.zones, s.z.map(z => z.o ? { ...z } : z)); put(B.areas, structuredClone(s.r)); B.between = { ...s.b }; B.limits = { ...s.m }; B.lengths = structuredClone(s.l); B.allowed = { ...s.w }; dockStamp = ''; s.d.forEach((d, i) => ['wires', 'labels', 'junc', 'nc', 'syms'].forEach((k, j) => put(SCH.sheets[i][k], d[j]))); for (const k in B.assign) delete B.assign[k]; Object.assign(B.assign, s.a); for (const sh of SCH.sheets) schCheck(sh);
  const has = new Set(s.p.map(q => q[0])); for (const p of B.parts.filter(p => !has.has(p))) { if (PART_LIST.includes(p)) PART_LIST.splice(PART_LIST.indexOf(p), 1); partByRef.delete(p.ref); } put(B.parts, s.p.map(q => q[0]));
  if (FILED.some((z, k) => z.n !== s.f[k])) { FILED.forEach((z, k) => { z.n = s.f[k]; }); CUTS.clear(); }
  for (const [p, x, y, r, locked, side, nets] of s.p) { p.pads.forEach((q, k) => { q.net = nets[k]; }); if (p.s !== side) mirrorPart(p); if (p.r !== r) board.turnPart(p, r - p.r, true); if (p.x !== x || p.y !== y) board.movePart(p, x - p.x, y - p.y, true); p.locked = locked; if (p.pads.length && p.ref && !partByRef.has(p.ref)) { partByRef.set(p.ref, p); PART_LIST.push(p); } }
  const n = B.tracks.length, m = B.vias.length, keep = itemsOf(S.sel).filter(x => x.kind === 'part' ? partByRef.has(x.ref) : x.kind === 'track' ? x.i < n : x.kind === 'via' && x.i < m); if (itemsOf(S.sel).length !== keep.length) S.sel = null; if (S.sel?.kind === 'zone') S.sel = null; if (S.sel?.kind === 'issue' && !B.issues.includes(S.sel.issue)) S.sel = null;
  changed(B.nets.map((_, k) => k)); schem.relight(); schem.cam.bounds = schem.bounds(); if (view3d.ready) view3d.moved(); saved(); refresh(); return true;
}
const turnBack = h => { if (h?.flips && S.dim === 2 && S.view !== 'sch') flip(); }; // a step that turned the board over turns it back
function undo() { const h = HIST.list[HIST.at], was = h?.label; if (goTo(HIST.at - 1)) { turnBack(h); flash(`Undid: ${was[0].toLowerCase()}${was.slice(1)}.`); } else flash('Nothing to undo.'); }
function redo() { if (goTo(HIST.at + 1)) { turnBack(HIST.list[HIST.at]); const l = HIST.list[HIST.at].label; flash(`Redid: ${l[0].toLowerCase()}${l.slice(1)}.`); } else flash('Nothing to redo.'); }
