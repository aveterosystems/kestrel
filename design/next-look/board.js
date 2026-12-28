// The board: its copper as paths, and drawing it as the app does today or as proposed.
'use strict';
const N_LAYERS = 8;
const poly = (p, a) => { p.moveTo(a[0], a[1]); for (let i = 2; i < a.length; i += 2) p.lineTo(a[i], a[i + 1]); p.closePath(); };
const EDGE = (() => {
  const near = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.02, left = B.edge.map(e => { const p = []; for (let i = 0; i < e.length; i += 2) p.push([e[i], e[i + 1]]); return p; }), out = left.shift().slice();
  while (left.length) { const end = out.at(-1), i = left.findIndex(p => near(p[0], end) || near(p.at(-1), end)); if (i < 0) break; const p = left.splice(i, 1)[0]; if (!near(p[0], end)) p.reverse(); out.push(...p.slice(1)); }
  return out;
})();
const EDGE_PATH = new Path2D(); poly(EDGE_PATH, EDGE.flat());
const BOUNDS = [Math.min(...EDGE.map(p => p[0])), Math.min(...EDGE.map(p => p[1])), Math.max(...EDGE.map(p => p[0])), Math.max(...EDGE.map(p => p[1]))];

/* Every piece of copper, as one list: kind, net, shape, the layers it is on, and what it is called. */
const ITEMS = [];
B.tracks.forEach((t, i) => ITEMS.push({ kind: 'track', i, net: t[6], shape: { pts: [[t[0], t[1]], [t[2], t[3]]], r: t[4] / 2 }, l: t[5], name: 'Track' }));
B.vias.forEach((v, i) => ITEMS.push({ kind: 'via', i, net: v[4], shape: { pts: [[v[0], v[1]]], r: v[2] / 2 }, l: -1, from: v[5], to: v[6], hole: v[3] || 0.2, name: 'Via' }));
for (const p of B.parts) for (const q of p.pads) if (q.l !== -2) ITEMS.push({ kind: q.k === 'np_thru_hole' ? 'hole' : 'pad', pad: q, part: p, net: q.net, shape: padShape(q), crisp: padShape(q, true), l: q.l, name: `${p.ref} pin ${q.n}` });
const onLayer = (it, l) => it.l === l || it.l === -1;
function shapePath(path, s, grow = 0) {
  if (s.pts.length === 1) { const [x, y] = s.pts[0], r = Math.max(0.001, s.r + grow); path.moveTo(x + r, y); path.arc(x, y, r, 0, 7); }
  else if (s.pts.length === 2) { const [a, b] = s.pts, r = Math.max(0, s.r + grow), t = Math.atan2(b[1] - a[1], b[0] - a[0]); path.moveTo(a[0] + r * Math.cos(t + Math.PI / 2), a[1] + r * Math.sin(t + Math.PI / 2)); path.arc(...a, r, t + Math.PI / 2, t + Math.PI * 1.5); path.arc(...b, r, t - Math.PI / 2, t + Math.PI / 2); path.closePath(); }
  else poly(path, s.pts.flat());
}
/** The outline of a shape grown by some length, with round corners. */
function grownPath(s, grow, p = new Path2D()) {
  const r = s.r + grow, n = s.pts.length; if (n < 3 || r <= 1e-6) { shapePath(p, s, n < 3 ? grow : 0); return p; }
  let area = 0; s.pts.forEach((a, i) => { const b = s.pts[(i + 1) % n]; area += a[0] * b[1] - b[0] * a[1]; }); const pts = area > 0 ? s.pts : [...s.pts].reverse();
  pts.forEach((a, i) => { const z = pts[(i + n - 1) % n], b = pts[(i + 1) % n], u = Math.atan2(a[1] - z[1], a[0] - z[0]) - Math.PI / 2, v = Math.atan2(b[1] - a[1], b[0] - a[0]) - Math.PI / 2, x = a[0] + r * Math.cos(u), y = a[1] + r * Math.sin(u); i ? p.lineTo(x, y) : p.moveTo(x, y); const turn = ((v - u) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI); if (turn < Math.PI) p.arc(...a, r, u, v); }); p.closePath(); return p;
}
/** A polygon grown by some length, with square corners. */
function mitred(c, s, g) { const p = s.pts, n = p.length; let area = 0; p.forEach((a, i) => { const b = p[(i + 1) % n]; area += a[0] * b[1] - b[0] * a[1]; }); const k = area > 0 ? 1 : -1; if (n !== 4) return; p.forEach((a, i) => { const z = p[(i + n - 1) % n], b = p[(i + 1) % n], u = Math.hypot(a[0] - z[0], a[1] - z[1]), v = Math.hypot(b[0] - a[0], b[1] - a[1]), x = a[0] + g * ((a[1] - z[1]) / u + (b[1] - a[1]) / v) * k, y = a[1] - g * ((a[0] - z[0]) / u + (b[0] - a[0]) / v) * k; i ? c.lineTo(x, y) : c.moveTo(x, y); }); c.closePath(); }
const fillGrown = (c, s, grow) => c.fill(grownPath(s, grow));

const PATHS = Array.from({ length: N_LAYERS }, (_, l) => {
  const areas = new Path2D(), drops = new Path2D(), tracks = new Map(), pads = [];
  for (const z of B.zones) if (z.l === l) { const to = z.t ? drops : areas; poly(to, z.p); }
  for (const it of ITEMS) { if (it.kind === 'track' && it.l === l) { const t = B.tracks[it.i]; if (!tracks.has(t[4])) tracks.set(t[4], new Path2D()); const p = tracks.get(t[4]); p.moveTo(t[0], t[1]); p.lineTo(t[2], t[3]); } if (it.kind === 'pad' && it.l === l) pads.push(it); }
  return { areas, drops, tracks, pads };
});
const SILK = { f: new Map(), b: new Map() }, FAB = [];
for (const p of B.parts) for (const [kind, shape, w, ...pts] of p.g) if (kind === 'fs' || kind === 'bs') { const m = SILK[kind[0]], key = shape === 'f' ? 'fill' : w; if (!m.has(key)) m.set(key, new Path2D()); const q = m.get(key); q.moveTo(pts[0], pts[1]); for (let i = 2; i < pts.length; i += 2) q.lineTo(pts[i], pts[i + 1]); }

function text(c, s, x, y, high, { turn = 0, halo, fill, align = 'center', weight = 500 } = {}) {
  c.save(); c.translate(x, y); if (turn) c.rotate(turn); c.scale(high / 20, high / 20); c.font = `${weight} 27px ${FONT}`; c.textAlign = align; c.textBaseline = 'middle';
  if (halo) { c.strokeStyle = halo; c.lineWidth = 7; c.lineJoin = 'round'; c.strokeText(s, 0, 1); } c.fillStyle = fill; c.fillText(s, 0, 1); c.restore();
}
const upright = a => { a = ((a + Math.PI / 2) % Math.PI + Math.PI) % Math.PI - Math.PI / 2; return a; };

/** The colours of one side of the picture. */
function lookOf(side) {
  const base = COLOURS.today[S.theme], next = COLOURS.next[S.theme], dark = S.theme === 'dark';
  return { ...base, ...(has(side, 'flat') ? { ground: next.ground, board: next.board, hole: next.hole, copper: next.copper } : {}), dark, label: next.label, silk: has(side, 'silk') ? next.silk : base.silk, silkA: has(side, 'silk') ? 0.8 : 0.9 };
}
/** How strongly a layer that isn't in front is drawn, and in which colour. */
function farColour(side, look, l, others) {
  const c = look.copper[l];
  if (others === 'grey') return mix(look.board, grey(c), look.dark ? 0.42 : 0.4);
  if (others === 'mono') return mix(look.board, look.dark ? '#7d8a99' : '#8794a3', 0.36);
  if (others === 'all') return c;
  return has(side, 'far') ? mix(look.board, mix(c, grey(c), 0.45), dimmed + (look.dark ? 0.04 : 0)) : mix(look.board, c, 0.26);
}
let dimmed = 0.26;
let areaStrength = 0.86;
/** The shape of a piece of copper on one side of the picture. */
const formOf = (side, it) => it.crisp && has(side, 'square') ? it.crisp : it.shape;
/** Nets that belong together, and their colour. The groups are samples; the nets are the board's own. */
const GROUPS = [['Power', '#e9dcc0', /^(\+BATT|VSYS|VBUS|VDD)$|USB\.VBUS|nRF52_VDD/], ['USB', '#6f9bff', /\/D[+-]$/], ['SPI and flash', '#f0e24a', /SPI\.|_FLASH$/], ['I2C', '#e256e8', /I2C\.|NPM1300\.S/], ['SWD', '#4fdc55', /SWD|TRG_/], ['UART', '#4fd0c4', /UART/], ['Analogue', '#e8a53a', /ANALOG/], ['Digital pins', '#b9a4ea', /DIG\./]].map(([name, colour, test]) => ({ name, colour, on: true, nets: B.nets.map((n, i) => test.test(n) ? i : 0).filter(Boolean) }));
/** How net colours are drawn: the style, and whether it turns solid when the board is far away. */
const netStyle = { style: 'checks', far: 'solid' };
const colourOfNet = net => GROUPS.find(g => g.on && g.nets.includes(net))?.colour;
/** Two colours in checks, fixed to the board so that they don't swim when it moves. */
function checks2(cam, a, b) { const n = Math.max(3, Math.round(clamp(0.075 * cam.s, 3, 14) * cam.dpr)), t = document.createElement('canvas'); t.width = t.height = n * 2; const x = t.getContext('2d'); x.fillStyle = b; x.fillRect(0, 0, n * 2, n * 2); x.fillStyle = a; x.fillRect(0, 0, n, n); x.fillRect(n, n, n, n); const p = x.createPattern(t, 'repeat'); p.setTransform(new DOMMatrix().scale(1 / (cam.s * cam.dpr))); return p; }
function bands(cam, a, b) { const n = Math.max(6, Math.round(clamp(0.2 * cam.s, 6, 26) * cam.dpr)), t = document.createElement('canvas'); t.width = t.height = n; const x = t.getContext('2d'); x.fillStyle = b; x.fillRect(0, 0, n, n); x.strokeStyle = a; x.lineWidth = n * 0.36; for (const d of [-n, 0, n]) { x.beginPath(); x.moveTo(d - n, n * 2); x.lineTo(d + n * 2, -n); x.stroke(); } const p = x.createPattern(t, 'repeat'); p.setTransform(new DOMMatrix().scale(1 / (cam.s * cam.dpr))); return p; }
const LIFTED = new Map();
/** The tracks of a layer as one path for each width, without those of one net. */
function tracksOf(l, skip) {
  if (skip < 0) return PATHS[l].tracks; const key = l + '/' + skip; if (LIFTED.has(key)) return LIFTED.get(key); const m = new Map();
  for (const t of B.tracks) if (t[5] === l && t[6] !== skip) { if (!m.has(t[4])) m.set(t[4], new Path2D()); const p = m.get(t[4]); p.moveTo(t[0], t[1]); p.lineTo(t[2], t[3]); } LIFTED.set(key, m); return m;
}
/** Draws the whole board. `skip` is a net whose tracks and vias are lifted off. */
function paintBoard(c, cam, side, { others = 'dim', layer = S.layer, skip = -1, names = true, silk = true, tints = false, front = 1 } = {}) {
  const L = lookOf(side), solid = has(side, 'areas'), px = 1 / cam.s, board = c;
  c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = 1; c.fillStyle = L.ground; c.fillRect(0, 0, c.canvas.width, c.canvas.height); cam.apply(c);
  c.fillStyle = L.board; c.fill(EDGE_PATH); c.lineCap = c.lineJoin = 'round';
  const paint = (l, near, c = board) => {
    // The clearer the layer in front, the more colour the ones behind it get.
    const p = PATHS[l], col = near || others === 'all' ? L.copper[l] : front < 1 && others === 'dim' ? mix(farColour(side, L, l, others), L.copper[l], clamp((1 - front) * 1.6, 0, 0.9)) : farColour(side, L, l, others), flat = others === 'mono' || others === 'grey';
    if (near && solid) { c.fillStyle = mix(L.board, col, areaStrength); c.fill(p.areas, 'evenodd'); if (has(side, 'square')) { if (c !== board) c.globalCompositeOperation = 'destination-out'; c.fillStyle = L.board; c.beginPath(); for (const it of p.pads) if (it.crisp.r === 0 && it.net !== 1) mitred(c, it.crisp, clearance(1, it.net)); c.fill(); c.globalCompositeOperation = 'source-over'; } }
    else { c.globalAlpha = near || others === 'all' ? 0.24 : flat ? 0.08 : 0.035; c.fillStyle = L.copper[l]; if (flat) c.fillStyle = col; c.fill(p.areas, 'evenodd'); c.globalAlpha = 1; }
    c.fillStyle = c.strokeStyle = col;
    for (const [w, path] of tracksOf(l, skip)) { c.lineWidth = w; c.stroke(path); }
    if (skip < 0) c.fill(p.drops); else for (const z of B.zones) if (z.t && z.l === l && z.n !== skip) { const d = new Path2D(); poly(d, z.p); c.fill(d); }
    for (const it of p.pads) fillGrown(c, formOf(side, it), 0);
    if (near && tints) for (const g of GROUPS) { if (!g.on) continue; const style = !has(side, 'netcol') || (netStyle.far === 'solid' && cam.s < 24) ? 'solid' : netStyle.style; c.fillStyle = style === 'checks' ? checks2(cam, g.colour, col) : style === 'stripes' ? bands(cam, g.colour, col) : g.colour;
      for (const it of ITEMS) if (it.l === l && it.net !== skip && (it.kind === 'track' || it.kind === 'pad') && g.nets.includes(it.net)) { const s = formOf(side, it); if (style === 'centre') { if (it.kind === 'track') fillGrown(c, { pts: s.pts, r: s.r * 0.3 }, 0); else { c.strokeStyle = g.colour; c.lineWidth = Math.min(it.pad.w, it.pad.h) * 0.14; c.stroke(grownPath({ pts: s.pts, r: 0 }, 0)); } } else fillGrown(c, s, 0); }
      if (style === 'outline') { c.fillStyle = col; for (const it of ITEMS) if (it.l === l && it.net !== skip && (it.kind === 'track' || it.kind === 'pad') && g.nets.includes(it.net)) { const s = formOf(side, it), t = Math.max(0.035, 1.6 * px); if (s.r > t) fillGrown(c, s, -t); else if (it.pad) { const q = it.pad; fillGrown(c, padShape({ ...q, poly: undefined, sh: 'rect', w: Math.max(0.02, q.w - 2 * t), h: Math.max(0.02, q.h - 2 * t) }), 0); } } } }
  };
  const order = []; for (let l = N_LAYERS - 1; l >= 0; l--) if (l !== layer) order.push(l);
  if (others !== 'only') order.forEach(l => paint(l, false));
  if (front >= 1) paint(layer, true);
  else { // The layer is drawn by itself first, so that it is clear as one sheet and not piece by piece.
    const own = document.createElement('canvas'); own.width = c.canvas.width; own.height = c.canvas.height; const o = own.getContext('2d'); cam.apply(o); o.lineCap = o.lineJoin = 'round'; paint(layer, true, o);
    c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = front; c.drawImage(own, 0, 0); c.restore();
  }
  c.strokeStyle = L.ink; c.lineWidth = Math.max(0.1, 1.5 * px); c.stroke(EDGE_PATH);
  if (silk && layer === 0) { c.globalAlpha = L.silkA; c.strokeStyle = c.fillStyle = L.silk; const thin = has(side, 'silk') ? 0.65 : 1; for (const [w, p] of SILK.f) if (w === 'fill') c.fill(p); else { c.lineWidth = Math.max(px, w * thin); c.stroke(p); }
    for (const t of B.texts) if (t[5] === 'F.SilkS' && cam.sees(t[1], t[2], 6)) text(c, plainName(t[0]).replace(/\^2/, '²'), t[1], t[2], t[4] * (has(side, 'silk') ? 0.92 : 1), { turn: -t[3] * Math.PI / 180, fill: L.silk, align: t[6] === 'left' ? 'left' : t[6] === 'right' ? 'right' : 'center', weight: has(side, 'silk') ? 400 : 600 }); c.globalAlpha = 1; }
  for (const it of ITEMS) {
    if (it.kind === 'hole' || (it.kind === 'pad' && it.l === -1)) { const q = it.pad; if (it.kind === 'pad') { c.fillStyle = has(side, 'vias') && q.w < 0.7 ? mix(L.copper[layer], L.board, 0.3) : L.ring; fillGrown(c, formOf(side, it), 0); } const d = q.d ? (Array.isArray(q.d) ? q.d[0] : q.d) : Math.min(q.w, q.h) * 0.6; c.beginPath(); c.arc(q.x, q.y, d / 2, 0, 7); c.fillStyle = L.hole; c.fill(); if (it.kind === 'hole') { c.strokeStyle = L.faint; c.lineWidth = Math.max(px, 0.05); c.stroke(); } }
    if (it.kind === 'via' && it.net !== skip) {
      const [x, y] = it.shape.pts[0], r = it.shape.r;
      if (has(side, 'vias')) { c.beginPath(); c.arc(x, y, r, 0, 7); c.fillStyle = L.copper[layer]; c.fill(); c.lineWidth = Math.max(px, 0.035); c.strokeStyle = mix(L.copper[layer], L.board, 0.55); c.stroke(); c.beginPath(); c.arc(x, y, it.hole / 2, 0, 7); c.fillStyle = mix(L.board, '#8f8a2c', 0.55); c.fill(); continue; }
      else { c.beginPath(); c.arc(x, y, r, 0, 7); c.fillStyle = L.ring; c.fill(); }
      c.beginPath(); c.arc(x, y, it.hole / 2, 0, 7); c.fillStyle = L.hole; c.fill();
    }
  }
  if (names) paintNames(c, cam, side, L, layer, skip, tints);
}
function paintNames(c, cam, side, L, layer, skip, tints) {
  // In the proposed look no name is written over another. What comes first here keeps its place.
  const tidy = has(side, 'padnames'), taken = [];
  const put = (s, x, y, high, opts = {}, must = false) => {
    if (!s || high * cam.s < 4) return true;
    c.font = `500 27px ${FONT}`; const long = c.measureText(s).width * high / 40, t = opts.turn || 0, w = Math.abs(Math.cos(t)) * long + Math.abs(Math.sin(t)) * high * 0.5, h = Math.abs(Math.sin(t)) * long + Math.abs(Math.cos(t)) * high * 0.5, r = [x - w, y - h, x + w, y + h];
    if (tidy && !must && taken.some(q => r[0] < q[2] && r[2] > q[0] && r[1] < q[3] && r[3] > q[1])) return false;
    taken.push(r); text(c, s, x, y, high, opts); return true;
  };
  const halo = net => tidy && tints && colourOfNet(net) ? alpha('#101216', 0.72) : undefined, white = '#ffffff';
  for (const it of ITEMS) {
    if (it.kind !== 'pad' || !onLayer(it, layer) || !it.pad.n) continue;
    const q = it.pad, [x, y] = [q.x, q.y]; if (!cam.sees(x, y, 2)) continue;
    const quarter = Math.abs(Math.round(q.a / 90)) % 2, w = quarter ? q.h : q.w, h = quarter ? q.w : q.h, up = h > w * 1.15, short = Math.min(w, h), long = Math.max(w, h);
    if (short * cam.s < 9 || (it.l === -1 && q.w < 0.7)) continue;
    const two = short * cam.s > 26 && q.net && !B.nets[q.net].startsWith("unconnected"), turn = up ? -Math.PI / 2 : 0, fit = (s, high) => Math.min(high, long * 1.45 / Math.max(1, s.length));
    if (it.l === -1) { put(q.n, x, y, fit(q.n, Math.min(0.62, short * 0.4)), { fill: L.ink, halo: L.hole }); continue; }
    const net = netName(q.net), k = short * 0.24, at = (d, s, high) => put(s, x + (up ? d : 0), y + (up ? 0 : d), high, { turn, fill: white, halo: halo(it.net) });
    if (two && tidy) { const s = `${q.n} : ${net}`; if (long > short * 1.5 || s.length < 9) at(0, s, Math.min(short * 0.62, long * 1.45 / s.length)); else { at(-k, q.n, fit(q.n, short * 0.4)); at(k, net, Math.min(short * 0.36, long * 1.45 / net.length)); } }
    else if (two) { at(-k, q.n, fit(q.n, short * 0.36)); at(k, net, fit(net, short * 0.3)); } else at(0, q.n, fit(q.n, short * 0.6));
  }
  const refs = layer === 0 && cam.s > 9;
  if (refs) for (const p of B.parts) {
    if (p.s !== 0 || !cam.sees(p.x, p.y, 4) || (has(side, 'refs') && !nameShows(p))) continue; const big = /^[UJ]/.test(p.ref);
    if (!tidy) { const high = big ? 1 : 0.62; if (high * cam.s > 9) text(c, p.ref, p.x, p.y, has(side, 'silk') ? high * 0.85 : high, { fill: L.ink, halo: alpha(L.board, 0.8), weight: 500 }); continue; }
    if (!has(side, 'refs') && (!/^[A-Z]+\d/.test(p.ref) || /^(LOGO|TP|H)/.test(p.ref))) continue;
    const high = big ? 0.7 : 0.45; if (high * cam.s < 9) continue;
    const [x0, y0, x1, y1] = partBox(p), mx = (x0 + x1) / 2, my = (y0 + y1) / 2, beside = p.ref.length * high * 0.34 + 0.12, style = { fill: L.ink, halo: alpha(L.board, 0.75) };
    [[mx, y0 - high * 0.62], [mx, y1 + high * 0.62], [x0 - beside, my], [x1 + beside, my], [mx, my]].some(([x, y]) => put(p.ref, x, y, high, style)) || (cam.s > 26 && put(p.ref, mx, y0 - high * 0.62, high, style, true));
  }
  if (has(side, 'vias')) for (const it of ITEMS) {
    if (it.kind !== 'via' || !it.net || it.net === skip) continue; const [x, y] = it.shape.pts[0], r = it.shape.r; if (r * cam.s <= 13 || !cam.sees(x, y, 1)) continue;
    const n = netName(it.net); if (put(`${it.from + 1}-${it.to + 1}`, x, y - r * 0.34, r * 0.6, { fill: L.label })) put(n, x, y + r * 0.34, Math.min(r * 0.6, r * 3.4 / n.length), { fill: L.label });
  }
  for (const it of ITEMS) {
    if (it.kind !== 'track' || it.l !== layer || it.net === skip || !it.net) continue;
    const [a, b] = it.shape.pts, len = Math.hypot(b[0] - a[0], b[1] - a[1]), w = it.shape.r * 2; if (w * cam.s < 11) continue; const s = netName(it.net); if (len < s.length * w * 0.45) continue;
    const x = (a[0] + b[0]) / 2, y = (a[1] + b[1]) / 2; if (cam.sees(x, y, 3)) put(s, x, y, w * 0.62, { turn: upright(Math.atan2(b[1] - a[1], b[0] - a[0])), fill: white, halo: halo(it.net) });
  }
}

/** The box round the pads of a part. */
function partBox(p) { if (p.box) return p.box; const b = [1e9, 1e9, -1e9, -1e9]; for (const q of p.pads) for (const [x, y] of padShape(q, true).pts) { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y); } return p.box = b; }
/** One net on every layer, as one path for each width, for lighting and outlining it. */
function eachOfNet(net, use) { for (const it of ITEMS) if (it.net === net && net) use(it); }
function netFigures(net) {
  let length = 0, vias = 0, pads = 0; const layers = new Set(), parts = new Set();
  eachOfNet(net, it => { if (it.kind === 'track') { const [a, b] = it.shape.pts; length += Math.hypot(a[0] - b[0], a[1] - b[1]); layers.add(it.l); } if (it.kind === 'via') vias++; if (it.kind === 'pad') { pads++; parts.add(it.part.ref); } });
  return { length, vias, pads, layers: [...layers].sort((a, b) => a - b), parts: [...parts] };
}
/** What is under a point: a pad first, then a via, then a track. */
function hitBoard(x, y, tol, skip = -1) {
  const rank = { pad: 0, hole: 0, via: 1, track: 2 }; let best = null, at = [9, 1e9];
  for (const it of ITEMS) { if (it.net === skip && it.kind !== 'pad') continue; const d = shapeDist(x, y, it.shape); if (d > tol) continue; const far = it.l >= 0 && it.l !== S.layer ? 3 : 0, r = rank[it.kind] + far; if (r < at[0] || (r === at[0] && d < at[1])) { at = [r, d]; best = it; } }
  return best;
}
