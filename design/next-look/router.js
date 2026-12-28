// Finds a way for a track past everything it has to keep clear of, on a fine grid, and pulls it straight.
'use strict';
const STEP = 0.08;
/** What a new track of this net may not come near on a layer: each shape and the gap it asks for. */
function obstaclesOf(net, layer) {
  const out = []; for (const it of ITEMS) if (it.net !== net || !net) if (onLayer(it, layer)) out.push({ it, shape: it.shape, gap: it.kind === 'hole' ? 0.2 : clearance(net, it.net) });
  EDGE.forEach((p, i) => { const q = EDGE[(i + 1) % EDGE.length]; out.push({ edge: true, shape: { pts: [p, q], r: 0 }, gap: 0.25 }); }); return out;
}
class Field {
  constructor(net, layer, width) {
    this.net = net; this.layer = layer; this.width = width; this.things = obstaclesOf(net, layer);
    this.x0 = BOUNDS[0]; this.y0 = BOUNDS[1]; this.nx = Math.ceil((BOUNDS[2] - BOUNDS[0]) / STEP) + 1; this.ny = Math.ceil((BOUNDS[3] - BOUNDS[1]) / STEP) + 1; this.bad = new Uint8Array(this.nx * this.ny);
    for (const o of this.things) {
      const g = width / 2 + o.gap - 0.004, xs = o.shape.pts.map(p => p[0]), ys = o.shape.pts.map(p => p[1]), m = g + o.shape.r, i0 = Math.max(0, Math.floor((Math.min(...xs) - m - this.x0) / STEP)), i1 = Math.min(this.nx - 1, Math.ceil((Math.max(...xs) + m - this.x0) / STEP)), j0 = Math.max(0, Math.floor((Math.min(...ys) - m - this.y0) / STEP)), j1 = Math.min(this.ny - 1, Math.ceil((Math.max(...ys) + m - this.y0) / STEP));
      for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) { const k = j * this.nx + i; if (!this.bad[k] && shapeDist(this.x0 + i * STEP, this.y0 + j * STEP, o.shape) < g) this.bad[k] = 1; }
    }
  }
  cell(x, y) { return [clamp(Math.round((x - this.x0) / STEP), 0, this.nx - 1), clamp(Math.round((y - this.y0) / STEP), 0, this.ny - 1)]; }
  /** The free place nearest to a point. */
  free(x, y) { const [i, j] = this.cell(x, y); for (let r = 0; r < 60; r++) { let best = null, bd = 1e9; for (let b = -r; b <= r; b++) for (let a = -r; a <= r; a++) { if (Math.max(Math.abs(a), Math.abs(b)) !== r) continue; const u = i + a, v = j + b; if (u < 0 || v < 0 || u >= this.nx || v >= this.ny || this.bad[v * this.nx + u]) continue; const d = a * a + b * b; if (d < bd) { bd = d; best = [u, v]; } } if (best) return best; } return null; }
  clear(a, b) { const n = Math.max(1, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / (STEP * 0.5))); for (let i = 0; i <= n; i++) { const [u, v] = this.cell(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n); if (this.bad[v * this.nx + u]) return false; } return true; }
  /** The nearest thing to a line, and how much of its gap is left. */
  nearest(pts) { let best = null; for (let i = 1; i < pts.length; i++) { const s = { pts: [pts[i - 1], pts[i]], r: this.width / 2 }; for (const o of this.things) { const [p] = o.shape.pts, reach = Math.min(...s.pts.map(q => Math.hypot(p[0] - q[0], p[1] - q[1]))); if (reach > 9 && !o.edge) continue; const g = gapBetween(s, o.shape), room = g.gap - o.gap; if (!best || room < best.room) best = { ...g, room, o }; } } return best; }
}
/** Two pieces at 45 degree steps between two points: straight first, or slanted first. */
function twoLegs(a, b, slantFirst) { const dx = b[0] - a[0], dy = b[1] - a[1], k = Math.min(Math.abs(dx), Math.abs(dy)), sx = Math.sign(dx), sy = Math.sign(dy); const m = slantFirst ? [a[0] + sx * k, a[1] + sy * k] : [b[0] - sx * k, b[1] - sy * k]; return [a, m, b].filter((p, i, all) => !i || Math.hypot(p[0] - all[i - 1][0], p[1] - all[i - 1][1]) > 1e-4); }
const clearAll = (f, pts) => pts.every((p, i) => !i || f.clear(pts[i - 1], p));
function findWay(f, from, to) {
  const start = f.free(...from), end = f.free(...to); if (!start || !end) return null;
  for (const slant of [false, true]) { const legs = twoLegs(from, to, slant); if (clearAll(f, legs)) return legs; }
  const { nx, ny, bad } = f, N = nx * ny, cost = new Float32Array(N).fill(1e9), came = new Int32Array(N).fill(-1), dir = new Int8Array(N).fill(-1), D = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
  const h = (i, j) => { const a = Math.abs(i - end[0]), b = Math.abs(j - end[1]); return Math.max(a, b) + 0.414 * Math.min(a, b); }, heap = [], push = (p, k) => { let i = heap.push([p, k]) - 1; while (i) { const u = (i - 1) >> 1; if (heap[u][0] <= heap[i][0]) break; [heap[u], heap[i]] = [heap[i], heap[u]]; i = u; } }, pop = () => { const top = heap[0], last = heap.pop(); if (heap.length) { heap[0] = last; let i = 0; for (;;) { let m = i; for (const k of [2 * i + 1, 2 * i + 2]) if (k < heap.length && heap[k][0] < heap[m][0]) m = k; if (m === i) break; [heap[m], heap[i]] = [heap[i], heap[m]]; i = m; } } return top; };
  const s = start[1] * nx + start[0], goal = end[1] * nx + end[0]; cost[s] = 0; push(h(...start), s); let seen = 0;
  while (heap.length && seen++ < 120000) {
    const [p, k] = pop(); if (k === goal) break; const i = k % nx, j = (k / nx) | 0; if (p > cost[k] + h(i, j) + 0.01) continue;
    for (let d = 0; d < 8; d++) { const u = i + D[d][0], v = j + D[d][1]; if (u < 0 || v < 0 || u >= nx || v >= ny) continue; const q = v * nx + u; if (bad[q]) continue; const turn = dir[k] < 0 ? 0 : Math.min((d - dir[k] + 8) % 8, (dir[k] - d + 8) % 8), c = cost[k] + (d % 2 ? 1.414 : 1) + turn * 1.2; if (c < cost[q] - 1e-4) { cost[q] = c; came[q] = k; dir[q] = d; push(c + h(u, v), q); } }
  }
  if (came[goal] < 0 && goal !== s) return null;
  let pts = []; for (let k = goal; k >= 0; k = came[k]) pts.push([f.x0 + (k % nx) * STEP, f.y0 + ((k / nx) | 0) * STEP]); pts.reverse(); pts[0] = from.slice(); if (f.clear(pts.at(-1), to)) pts[pts.length - 1] = to.slice();
  pts = pts.filter((p, i) => !i || i === pts.length - 1 || Math.abs((p[0] - pts[i - 1][0]) * (pts[i + 1][1] - p[1]) - (p[1] - pts[i - 1][1]) * (pts[i + 1][0] - p[0])) > 1e-7);
  // Pull it straight: replace the longest stretch that two pieces can cover, over and over.
  for (let i = 0; i < pts.length - 2; i++) for (let j = pts.length - 1; j > i + 1; j--) { const legs = [false, true].map(k => twoLegs(pts[i], pts[j], k)).filter(l => l.length - 1 < j - i + 0 || l.length === 2).find(l => clearAll(f, l)); if (legs) { pts.splice(i, j - i + 1, ...legs); break; } }
  return pts;
}
const lengthOf = pts => pts.reduce((n, p, i) => i ? n + Math.hypot(p[0] - pts[i - 1][0], p[1] - pts[i - 1][1]) : 0, 0);
