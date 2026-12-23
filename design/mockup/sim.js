// Power and heat. A small finite-volume solver on this board's real copper, to make the design believable.
// shortcut: 0.2 mm square cells and a flat, lumped heat model. Good enough to judge the interface,
// not to sign off a board. The product needs a refined mesh, return paths and checks against reference cases.
'use strict';
const CELL = 0.2, RHO = 1.72e-8, T_CU = 35e-6, SHEET = T_CU / RHO; // metres, ohm-metres, siemens per square
const NX = Math.ceil((EDGE_BOX[2] - EDGE_BOX[0]) / CELL), NY = Math.ceil((EDGE_BOX[3] - EDGE_BOX[1]) / CELL);
const LAYER_Z = (() => { const z = []; let d = 0; for (const s of B.stackup) { if (s.type === 'copper') z.push(d); d += s.t; } return z; })(); // mm from the top

// Conjugate gradient for a network of conductances. edges: Int32 pairs with weights; diag: path to ground.
function solveNetwork(n, ea, eb, eg, diag, rhs, tol = 1e-7) {
  const x = new Float64Array(n), r = Float64Array.from(rhs), z = new Float64Array(n), p = new Float64Array(n), q = new Float64Array(n), m = Float64Array.from(diag);
  for (let e = 0; e < ea.length; e++) { m[ea[e]] += eg[e]; m[eb[e]] += eg[e]; }
  let rz = 0, r0 = 0; for (let i = 0; i < n; i++) { z[i] = r[i] / m[i]; p[i] = z[i]; rz += r[i] * z[i]; r0 += r[i] * r[i]; }
  if (!r0) return { x, it: 0, ok: true };
  let it = 0, rr = r0;
  for (; it < 6000 && rr > tol * tol * r0; it++) {
    for (let i = 0; i < n; i++) q[i] = diag[i] * p[i];
    for (let e = 0; e < ea.length; e++) { const a = ea[e], b = eb[e], f = eg[e] * (p[a] - p[b]); q[a] += f; q[b] -= f; }
    let pq = 0; for (let i = 0; i < n; i++) pq += p[i] * q[i]; const al = rz / pq; let nz = 0; rr = 0;
    for (let i = 0; i < n; i++) { x[i] += al * p[i]; r[i] -= al * q[i]; z[i] = r[i] / m[i]; nz += r[i] * z[i]; rr += r[i] * r[i]; }
    const be = nz / rz; rz = nz; for (let i = 0; i < n; i++) p[i] = z[i] + be * p[i];
  }
  return { x, it, ok: rr <= tol * tol * r0 };
}
// Check against a case with a known answer: 100 squares of 35 um copper carrying 1 A drops 49.1 mV.
(() => { const n = 101, a = [], b = [], g = []; for (let i = 0; i < 100; i++) { a.push(i); b.push(i + 1); g.push(SHEET); } const d = new Float64Array(n), r = new Float64Array(n); d[0] = 1e9; r[100] = 1; const v = solveNetwork(n, a, b, g, d, r).x[100]; console.assert(Math.abs(v - 100 / SHEET) < 1e-5, 'solver', v); })();

const RAILS = [
  { net: 'VDD', label: 'VDD, 3.3 V logic', volts: 3.3, src: ['JP1', ['2']], loads: [['J1', ['2'], 0.5, 'header'], ['J5', ['2'], 0.15, 'I²C port'], ['U1', ['B8', 'C8'], 0.03, 'radio module'], ['U4', ['8'], 0.015, 'flash'], ['U6', ['15'], 0.002, 'level shifter']] },
  { net: 'VSYS', label: 'VSYS, system', volts: 4.7, src: ['U2', ['20']], loads: [['J2', ['3'], 0.8, 'header'], ['U2', ['4', '1'], 0.3, 'buck input'], ['D3', ['1'], 0.02, 'RGB LED']] },
  { net: '+BATT', label: '+BATT, battery', volts: 3.7, src: ['J4', ['1']], loads: [['U2', ['19'], 0.8, 'charger'], ['J2', ['1'], 0.2, 'header']] },
  { net: '/Debugger/USB.VBUS', label: 'USB VBUS, 5 V', volts: 5, src: ['J3', ['A4', 'A9', 'B4', 'B9']], loads: [['U2', ['21'], 0.9, 'charger input']] },
];
const HEAT = { ambient: 25, h: 10, parts: [['U2', 0.32, 'PMIC'], ['L1', 0.05, 'inductor'], ['U1', 0.06, 'radio module'], ['U5', 0.04, 'debugger'], ['U4', 0.02, 'flash'], ['D3', 0.03, 'RGB LED']] };
const RAMP = [[27, 58, 110], [84, 72, 168], [178, 70, 146], [236, 104, 78], [252, 212, 110]];
const ramp = t => { t = clamp(t, 0, 1) * 4; const i = Math.min(3, Math.floor(t)), f = t - i; return RAMP[i].map((v, k) => v + (RAMP[i + 1][k] - v) * f); };
const RAMP_CSS = `linear-gradient(90deg, ${RAMP.map(c => `rgb(${c})`).join(', ')})`;

window.sim = {
  mode: 'drop', rail: 0, result: null, cache: new Map(),
  raster(paint) { const c = document.createElement('canvas'); c.width = NX; c.height = NY; const x = c.getContext('2d', { willReadFrequently: true }); x.setTransform(1 / CELL, 0, 0, 1 / CELL, -EDGE_BOX[0] / CELL, -EDGE_BOX[1] / CELL); paint(x); const d = x.getImageData(0, 0, NX, NY).data, a = new Float32Array(NX * NY); for (let i = 0; i < a.length; i++) a[i] = d[i * 4 + 3] / 255; return a; },
  cells(pad) { const out = [], r = Math.max(pad.w, pad.h) / 2, x0 = Math.floor((pad.x - r - EDGE_BOX[0]) / CELL), x1 = Math.floor((pad.x + r - EDGE_BOX[0]) / CELL), y0 = Math.floor((pad.y - r - EDGE_BOX[1]) / CELL), y1 = Math.floor((pad.y + r - EDGE_BOX[1]) / CELL); for (let j = Math.max(0, y0); j <= Math.min(NY - 1, y1); j++) for (let i = Math.max(0, x0); i <= Math.min(NX - 1, x1); i++) if (board.padHit(EDGE_BOX[0] + (i + 0.5) * CELL, EDGE_BOX[1] + (j + 0.5) * CELL, pad, CELL * 0.3)) out.push(j * NX + i); return out; },

  solvePower(R) {
    const net = netIndex(R.net), N = NX * NY, cov = B.layers.map((_, l) => this.raster(x => board.paintNetLayer(x, net, l, '#fff', 1)));
    const id = new Int32Array(N * 8).fill(-1); let n = 0; const where = [];
    for (let l = 0; l < 8; l++) for (let k = 0; k < N; k++) if (cov[l][k] > 0.12) { id[l * N + k] = n++; where.push(l * N + k); }
    const ea = [], eb = [], eg = [], link = (a, b, g) => { if (a >= 0 && b >= 0 && a !== b) { ea.push(a); eb.push(b); eg.push(g); } };
    for (let l = 0; l < 8; l++) for (let j = 0; j < NY; j++) for (let i = 0; i < NX; i++) { const k = j * NX + i, a = id[l * N + k]; if (a < 0) continue; const c = cov[l][k]; if (i + 1 < NX && id[l * N + k + 1] >= 0) { const d = cov[l][k + 1]; link(a, id[l * N + k + 1], SHEET * 2 * c * d / (c + d)); } if (j + 1 < NY && id[l * N + k + NX] >= 0) { const d = cov[l][k + NX]; link(a, id[l * N + k + NX], SHEET * 2 * c * d / (c + d)); } }
    // Barrels join layers: 25 um plating. These vias have no drill size in the file, so 0.2 mm is assumed.
    const barrel = (x, y, dia, reach) => {
      const area = Math.PI * dia * 1e-3 * 25e-6; let prev = null;
      for (let l = 0; l < 8; l++) { let best = -1, bd = reach; const ci = Math.floor((x - EDGE_BOX[0]) / CELL), cj = Math.floor((y - EDGE_BOX[1]) / CELL), w = Math.ceil(reach / CELL); for (let j = Math.max(0, cj - w); j <= Math.min(NY - 1, cj + w); j++) for (let i = Math.max(0, ci - w); i <= Math.min(NX - 1, ci + w); i++) { const a = id[l * N + j * NX + i]; if (a < 0) continue; const d = Math.hypot(EDGE_BOX[0] + (i + 0.5) * CELL - x, EDGE_BOX[1] + (j + 0.5) * CELL - y); if (d < bd) { bd = d; best = a; } } if (best < 0) continue; if (prev) link(prev.a, best, area / (RHO * (LAYER_Z[l] - LAYER_Z[prev.l]) * 1e-3)); prev = { a: best, l }; }
    };
    for (const v of B.vias) if (v[4] === net) barrel(v[0], v[1], v[3] || 0.2, v[2] / 2 + 0.15);
    const pads = (ref, names) => (partByRef.get(ref)?.pads || []).filter(p => names.includes(p.n) && p.net === net);
    for (const p of B.parts) for (const q of p.pads) if (q.net === net && q.d) barrel(q.x, q.y, q.d[0], Math.max(q.w, q.h) / 2);
    const nodesOf = ps => ps.flatMap(p => { const ls = p.l === -1 ? [0, 7] : [p.l]; return ls.flatMap(l => this.cells(p).map(k => id[l * N + k]).filter(a => a >= 0)); });
    const src = nodesOf(pads(...R.src)), diag = new Float64Array(n), rhs = new Float64Array(n);
    // Only copper that reaches the source takes part.
    const head = new Int32Array(n).fill(-1), next = new Int32Array(ea.length * 2), seen = new Uint8Array(n); ea.forEach((a, e) => { next[e * 2] = head[a]; head[a] = e * 2; next[e * 2 + 1] = head[eb[e]]; head[eb[e]] = e * 2 + 1; });
    const q = [...src]; q.forEach(a => seen[a] = 1); while (q.length) { const a = q.pop(); for (let h = head[a]; h >= 0; h = next[h]) { const e = h >> 1, b = h & 1 ? ea[e] : eb[e]; if (!seen[b]) { seen[b] = 1; q.push(b); } } }
    for (let i = 0; i < n; i++) if (!seen[i]) diag[i] = 1; src.forEach(a => diag[a] += 1e6);
    let total = 0; const at = R.loads.map(([ref, names, amps]) => { const ns = nodesOf(pads(ref, names)).filter(a => seen[a]); ns.forEach(a => rhs[a] += amps / ns.length); if (ns.length) total += amps; return ns; });
    const s = solveNetwork(n, ea, eb, eg, diag, rhs), V = s.x;
    const drop = R.loads.map((_, i) => at[i].length ? at[i].reduce((t, a) => t + V[a], 0) / at[i].length : null);
    const fx = new Float64Array(n), fy = new Float64Array(n); let loss = 0;
    for (let e = 0; e < ea.length; e++) { const f = eg[e] * (V[eb[e]] - V[ea[e]]), d = where[eb[e]] - where[ea[e]]; loss += f * (V[eb[e]] - V[ea[e]]); if (d === 1) { fx[ea[e]] += f / 2; fx[eb[e]] += f / 2; } else if (d === NX) { fy[ea[e]] += f / 2; fy[eb[e]] += f / 2; } }
    const mk = f => { const F = cov.map(() => new Float32Array(N).fill(NaN)); for (let i = 0; i < n; i++) if (seen[i]) F[Math.floor(where[i] / N)][where[i] % N] = f(i); return F; };
    return { net, drop, total, loss, n, it: s.it, ok: s.ok, V: mk(i => V[i]), J: mk(i => Math.hypot(fx[i], fy[i]) / (CELL * 0.035 * Math.max(0.25, cov[Math.floor(where[i] / N)][where[i] % N]))) }; // A per mm2
  },
  solveHeat() {
    const N = NX * NY, inside = this.raster(x => { x.fillStyle = '#fff'; x.fill(outlinePath()); }); if (!this.copper) { this.copper = new Float32Array(N); for (let l = 0; l < 8; l++) { const a = this.raster(x => board.paintLayer(x, l, '#fff', 1, 1)); for (let i = 0; i < N; i++) this.copper[i] += a[i]; } }
    const id = new Int32Array(N).fill(-1), where = []; for (let k = 0; k < N; k++) if (inside[k] > 0.4) { id[k] = where.length; where.push(k); }
    const n = where.length, G = k => this.copper[k] * T_CU * 390 + 1.6e-3 * 0.8, ea = [], eb = [], eg = []; for (let i = 0; i < n; i++) { const k = where[i]; for (const d of [1, NX]) { if (d === 1 && k % NX === NX - 1) continue; const b = id[k + d]; if (b >= 0) { ea.push(i); eb.push(b); const g = G(k), h = G(k + d); eg.push(2 * g * h / (g + h)); } } }
    const diag = new Float64Array(n).fill(2 * HEAT.h * (CELL * 1e-3) ** 2), rhs = new Float64Array(n); let total = 0;
    const areas = HEAT.parts.map(([ref, w]) => { const b = partByRef.get(ref).box, ks = []; for (let j = Math.floor((b[1] - EDGE_BOX[1]) / CELL); j < (b[3] - EDGE_BOX[1]) / CELL; j++) for (let i = Math.floor((b[0] - EDGE_BOX[0]) / CELL); i < (b[2] - EDGE_BOX[0]) / CELL; i++) if (i >= 0 && j >= 0 && i < NX && j < NY && id[j * NX + i] >= 0) ks.push(id[j * NX + i]); ks.forEach(a => rhs[a] += w / ks.length); total += w; return ks; });
    const s = solveNetwork(n, ea, eb, eg, diag, rhs), F = new Float32Array(N).fill(NaN); for (let i = 0; i < n; i++) F[where[i]] = HEAT.ambient + s.x[i];
    return { F, total, n, it: s.it, ok: s.ok, temps: areas.map(ks => HEAT.ambient + ks.reduce((m, a) => Math.max(m, s.x[a]), 0)) };
  },
  run() {
    if (this.mode === 'signals') { this.result = null; return; }
    const t0 = performance.now(), heat = this.mode === 'heat', key = heat ? 'heat' + JSON.stringify(HEAT) : this.rail + JSON.stringify(RAILS[this.rail]); let r = this.cache.get(key);
    if (!r) { r = heat ? this.solveHeat() : this.solvePower(RAILS[this.rail]); r.ms = performance.now() - t0; this.cache.set(key, r); }
    const fields = heat ? [r.F] : this.mode === 'drop' ? r.V : r.J; let lo = Infinity, hi = -Infinity, at = null; const all = [];
    fields.forEach((f, l) => { for (let i = 0; i < f.length; i++) { const v = f[i]; if (!(v === v)) continue; all.push(v); if (v < lo) lo = v; if (v > hi) { hi = v; at = [EDGE_BOX[0] + (i % NX + 0.5) * CELL, EDGE_BOX[1] + (Math.floor(i / NX) + 0.5) * CELL, l]; } } });
    // A few cells next to pads carry very dense current, so the colour scale stops at the 99.5th percentile.
    let top = hi; if (this.mode === 'current') { all.sort((a, b) => a - b); top = all[Math.floor(all.length * 0.995)]; } if (!heat) lo = 0;
    this.result = { ...r, heat, fields, lo, hi, top: top > lo ? top : lo + 1e-9, at }; this.render();
  },
  render() {
    const R = this.result, K = 22, W = Math.round((EDGE_BOX[2] - EDGE_BOX[0]) * K), H = Math.round((EDGE_BOX[3] - EDGE_BOX[1]) * K);
    R.images = R.fields.map((f, l) => {
      if (!R.heat && !f.some(v => v === v)) return null;
      const g = Float32Array.from(f); for (let pass = 0; pass < 3; pass++) { const o = Float32Array.from(g); for (let j = 0; j < NY; j++) for (let i = 0; i < NX; i++) { const k = j * NX + i; if (o[k] === o[k]) continue; let s = 0, c = 0; for (const [a, b] of [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [-1, -1], [1, -1], [-1, 1]]) { const x = i + a, y = j + b; if (x < 0 || y < 0 || x >= NX || y >= NY) continue; const v = o[y * NX + x]; if (v === v) { s += v; c++; } } if (c) g[k] = s / c; } }
      const small = document.createElement('canvas'); small.width = NX; small.height = NY; const sx = small.getContext('2d'), im = sx.createImageData(NX, NY);
      for (let i = 0; i < g.length; i++) { if (!(g[i] === g[i])) continue; const c = ramp((g[i] - R.lo) / (R.top - R.lo)); im.data[i * 4] = c[0]; im.data[i * 4 + 1] = c[1]; im.data[i * 4 + 2] = c[2]; im.data[i * 4 + 3] = 255; } sx.putImageData(im, 0, 0);
      const c = document.createElement('canvas'); c.width = W; c.height = H; const x = c.getContext('2d'); x.setTransform(K, 0, 0, K, -EDGE_BOX[0] * K, -EDGE_BOX[1] * K);
      if (R.heat) { x.fillStyle = '#fff'; x.fill(outlinePath()); } else board.paintNetLayer(x, R.net, l, '#fff', 1);
      x.setTransform(1, 0, 0, 1, 0, 0); x.globalCompositeOperation = 'source-in'; x.imageSmoothingQuality = 'high'; x.drawImage(small, 0, 0, NX * CELL * K, NY * CELL * K); return c;
    });
    R.contours = R.heat ? this.contours(R.fields[0], R.lo, R.hi) : null;
  },
  contours(f, lo, hi) {
    const step = [0.5, 1, 2, 5, 10, 20].find(s => (hi - lo) / s <= 12) || 50, p = new Path2D(); this.step = step;
    for (let v = Math.ceil(lo / step) * step; v < hi; v += step) for (let j = 0; j < NY - 1; j++) for (let i = 0; i < NX - 1; i++) {
      const k = j * NX + i, a = f[k], b = f[k + 1], c = f[k + NX + 1], d = f[k + NX]; if (!(a + b + c + d === a + b + c + d)) continue; const pts = [], cut = (x1, y1, v1, x2, y2, v2) => { if ((v1 < v) !== (v2 < v)) { const t = (v - v1) / (v2 - v1); pts.push([EDGE_BOX[0] + (i + 0.5 + x1 + (x2 - x1) * t) * CELL, EDGE_BOX[1] + (j + 0.5 + y1 + (y2 - y1) * t) * CELL]); } };
      cut(0, 0, a, 1, 0, b); cut(1, 0, b, 1, 1, c); cut(1, 1, c, 0, 1, d); cut(0, 1, d, 0, 0, a); for (let q = 0; q + 1 < pts.length; q += 2) { p.moveTo(...pts[q]); p.lineTo(...pts[q + 1]); }
    } return p;
  },
  paint(c) {
    const R = this.result, [x, y, x2, y2] = EDGE_BOX, put = (im, a) => { if (im) { c.globalAlpha = a; c.imageSmoothingEnabled = true; c.drawImage(im, x, y, x2 - x, y2 - y); c.globalAlpha = 1; } };
    if (R.heat) { put(R.images[0], 0.9); c.strokeStyle = '#fff'; c.globalAlpha = 0.5; c.lineWidth = 1.1 / board.cam.s; c.stroke(R.contours); c.globalAlpha = 1; }
    else { for (let l = 7; l >= 0; l--) if (l !== S.layer && S.vis[l] && S.others !== 'hide') put(R.images[l], 0.3); if (S.vis[S.layer]) put(R.images[S.layer], 1); }
  },
  sample(x, y) {
    const R = this.result; if (!R) return null; const i = Math.floor((x - EDGE_BOX[0]) / CELL), j = Math.floor((y - EDGE_BOX[1]) / CELL); if (i < 0 || j < 0 || i >= NX || j >= NY) return null; const k = j * NX + i;
    for (const l of R.heat ? [0] : [S.layer, 0, 1, 2, 3, 4, 5, 6, 7]) { const v = R.fields[l][k]; if (v === v) return { v, l }; } return null;
  },
  show(v) { return this.mode === 'heat' ? v.toFixed(1) + ' °C' : this.mode === 'drop' ? (v * 1000).toFixed(v < 0.01 ? 2 : 1) + ' mV' : v.toFixed(1) + ' A/mm²'; },
};
