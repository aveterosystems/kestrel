// Shared state and helpers for the mockup.
'use strict';
const $ = s => document.querySelector(s);
const $$ = s => [...document.querySelectorAll(s)];
const B = window.BOARD, SCH = window.SCH;
const REDUCED = matchMedia('(prefers-reduced-motion: reduce)');

const LAYER_COLORS = {
  dark: ['#e2533f', '#5dbb63', '#b18af0', '#35b7cb', '#e477b5', '#b2bd40', '#8a97f7', '#3f86f2'],
  light: ['#c4472a', '#2a8a4a', '#7a4cc2', '#17809a', '#b03f7f', '#667a16', '#5061c8', '#1b62c2'],
};
const LAYER_ROLE = ['Top', 'Ground', 'Power', 'Ground', 'Power', 'Ground', 'Ground', 'Bottom'];
const S = {
  view: 'board', dim: 2, theme: 'dark', unit: 'mm', grid: 0.1, list: 'nets', dock: null, shut: new Set(['Copper by layer', 'Stackup', 'Library', 'Rules', 'Method']),
  layer: 0, vis: B.layers.map(() => true), show: { silk: true, courtyard: false, fab: false, mask: false, paste: false, refs: true, names: true, marks: true }, others: 'dim', dimTo: 0.26, peek: null, // others: show, dim or hide
  op: { tracks: 1, pads: 1, vias: 1, areas: 1 }, d3: { parts: true, mask: true, body: true, flat: false, color: 'blue', cut: 0 }, hide3: new Set(), side: 'sch',
  sel: null,        // {kind:'net',net,origin} | {kind:'part',ref} | {kind:'track'|'via',i} | {kind:'issue',issue}
  hover: null, tool: 'select', route: null, measure: null, sheet: 2,
  filter: { parts: true, pads: true, tracks: true, vias: true, areas: true }, box: null, ghost: null, bom: false, keys: 'altium',
};
// The file's net classes still hold KiCad's untouched 0.8 mm via. Every via on this board is 0.35 to 0.45 mm, so the mockup starts from that.
for (const c of B.classes) Object.assign(c, { via: 0.45, drill: 0.2, z: c.name === 'USB_DIFF' ? 90 : 100, skew: 0.5 });
// The file lost its via hole sizes. They are taken as 0.2 mm, so the first list of errors is about the design and not the file.
for (const v of B.vias) v[3] = v[3] || 0.2;
Object.assign(B, { lengths: [], between: {}, areas: [], allowed: {}, limits: { track: 0.1, hole: 0.2, ring: 0.05, edge: 0.127 } });
// {kind:'multi', items} holds parts, tracks and vias together; single selections read the same way.
const itemsOf = s => s?.kind === 'multi' ? s.items : ['part', 'track', 'via', 'wire', 'pwr', 'label'].includes(s?.kind) ? [s] : [];
const itemKey = x => x.kind + (x.ref ?? x.i);
const FONT = '"IBM Plex Sans Condensed", system-ui, sans-serif';
const css = n => getComputedStyle(document.documentElement).getPropertyValue(n).trim();
const MYCOLORS = { dark: {}, light: {} }; // layer colours the user changed
const lc = i => MYCOLORS[S.theme][i] || LAYER_COLORS[S.theme][i];
const seen = l => S.peek !== null ? l === S.peek : S.vis[l] && (S.others !== 'hide' || l === S.layer);
const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
// KiCad writes active-low names as ~{RESET}.
const nameHtml = s => esc(s).replace(/~\{([^}]*)\}/g, '<span class="over">$1</span>').replace(/_\{([^}]*)\}/g, '<sub>$1</sub>').replace(/\^\{([^}]*)\}/g, '<sup>$1</sup>');
const namePlain = s => String(s).replace('^{2}', '²').replace(/[~_^]\{([^}]*)\}/g, '$1');
const netShort = n => n.replace(/^\/[^/]*\//, '').replace(/^\//, '') || 'No net';
// KiCad writes a slash inside a name as {slash}, and names loose pins unconnected-(U5-Pad21).
const netWord = i => i ? namePlain(netName(i)) : 'a loose pad'; // for messages about what is in the way
const netName = i => B.nets[i] ? netShort(B.nets[i]).replace(/\{slash\}/g, '/').replace(/^unconnected-\((\w+)-(?:.*-)?Pad(\w+)\)$/, '$1 pin $2') : 'No net';
const netIndex = name => B.nets.indexOf(name);
const fmt = (mm, d = 2) => S.unit === 'mm' ? mm.toFixed(d) : (mm / 0.0254).toFixed(d > 2 ? 1 : 0);
const fmtU = (mm, d = 2) => fmt(mm, d) + ' ' + S.unit;
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const classOf = net => B.classes.find(c => c.name === (B.assign[B.nets[net]] || 'Default'));
const clearance = (a, b) => { const p = classOf(a), q = classOf(b); return B.between[[p.name, q.name].sort().join('|')] ?? Math.max(p.clearance, q.clearance); };
const partByRef = new Map(B.parts.map(p => [p.ref, p]));
const say = t => { $('#live').textContent = t; };

// "2.54*3", "100 mil", "1in + 2" -> millimetres, or null. A small parser, so no eval.
function evalLength(src, unit = S.unit) {
  const toks = src.toLowerCase().match(/\d*\.?\d+|mm|mil|in|[-+*/()]/g);
  if (!toks || toks.join('') !== src.toLowerCase().replace(/\s+/g, '')) return null;
  const K = { mm: 1, mil: 0.0254, in: 25.4 };
  let i = 0, sawUnit = false;
  const atom = () => {
    if (toks[i] === '-') { i++; return -atom(); }
    let v;
    if (toks[i] === '(') { i++; v = sum(); if (toks[i++] !== ')') throw 0; }
    else { v = parseFloat(toks[i++]); if (!isFinite(v)) throw 0; }
    if (K[toks[i]]) { v *= K[toks[i++]]; sawUnit = true; }
    return v;
  };
  const prod = () => { let v = atom(); while (toks[i] === '*' || toks[i] === '/') v = toks[i++] === '*' ? v * atom() : v / atom(); return v; };
  const sum = () => { let v = prod(); while (toks[i] === '+' || toks[i] === '-') v = toks[i++] === '+' ? v + prod() : v - prod(); return v; };
  try { const v = sum(); if (i !== toks.length || !isFinite(v)) return null; return sawUnit ? v : v * K[unit]; } catch { return null; }
}
console.assert(evalLength('2.54*3', 'mm') === 7.62 && Math.abs(evalLength('100 mil', 'mm') - 2.54) < 1e-9 && evalLength('2+', 'mm') === null && evalLength('alert(1)', 'mm') === null, 'evalLength');

// A pan and zoom camera over a canvas, in millimetres.
class Camera {
  constructor(canvas, bounds, pad = 40) {
    this.canvas = canvas; this.ctx = canvas.getContext('2d'); this.bounds = bounds; this.pad = pad;
    this.x = 0; this.y = 0; this.s = 1; this.fx = 1; this.w = this.h = 0; this.home = null;
  }
  resize() {
    const r = this.canvas.getBoundingClientRect(); if (!r.width || !r.height) return false;
    this.dpr = Math.min(devicePixelRatio || 1, 2); this.w = r.width; this.h = r.height;
    this.canvas.width = Math.round(r.width * this.dpr); this.canvas.height = Math.round(r.height * this.dpr);
    if (!this.home || (this.x === this.home.x && this.y === this.home.y && this.s === this.home.s)) this.fit(); return true; // stay fitted until someone pans or zooms
  }
  target(b = this.bounds, pad = this.pad) {
    const s = Math.min((this.w - pad * 2) / (b[2] - b[0]), (this.h - pad * 2) / (b[3] - b[1]));
    return { x: (b[0] + b[2]) / 2, y: (b[1] + b[3]) / 2, s: clamp(s, 1, 400) };
  }
  get away() { return this.canvas.getBoundingClientRect().width < 1; }
  fit() { this.home = this.target(); Object.assign(this, this.home); }
  toWorld(px, py) { return [(px - this.w / 2) / (this.s * this.fx) + this.x, (py - this.h / 2) / this.s + this.y]; }
  toScreen(x, y) { return [(x - this.x) * this.s * this.fx + this.w / 2, (y - this.y) * this.s + this.h / 2]; }
  apply(ctx = this.ctx) {
    const d = this.dpr, s = this.s;
    ctx.setTransform(d * s * this.fx, 0, 0, d * s, d * (this.w / 2 - this.x * s * this.fx), d * (this.h / 2 - this.y * s));
  }
  zoomAt(px, py, k) {
    const [wx, wy] = this.toWorld(px, py); this.s = clamp(this.s * k, 1.5, 900);
    this.x = wx - (px - this.w / 2) / (this.s * this.fx); this.y = wy - (py - this.h / 2) / this.s;
  }
  fly(to, redraw, ms = 420) {
    cancelAnimationFrame(this.raf);
    if (this.away) return; // out of sight it has no size to aim with, and is fitted when it shows
    if (REDUCED.matches || !this.w) { Object.assign(this, to); redraw(); return; }
    const a = { x: this.x, y: this.y, s: this.s }, t0 = performance.now();
    const step = t => {
      const k = clamp((t - t0) / ms, 0, 1), e = 1 - Math.pow(1 - k, 3);
      this.s = a.s * Math.pow(to.s / a.s, e); this.x = a.x + (to.x - a.x) * e; this.y = a.y + (to.y - a.y) * e; redraw();
      if (k < 1) this.raf = requestAnimationFrame(step); else { Object.assign(this, to); redraw(); }
    };
    this.raf = requestAnimationFrame(step);
  }
}

// Distance from where you clicked to every segment of a net, so it can light up outward.
// segs: [x1,y1,x2,y2,layerOrNull]; links: points that join layers (vias, through pads).
function spreadFrom(segs, links, origin) {
  const key = (x, y, l) => `${Math.round(x * 50)},${Math.round(y * 50)},${l}`;
  const adj = new Map(), pts = [];
  const node = (x, y, l) => { const k = key(x, y, l); if (!adj.has(k)) { adj.set(k, []); pts.push([k, x, y]); } return k; };
  const edge = (a, b, w) => { adj.get(a).push([b, w]); adj.get(b).push([a, w]); };
  const ends = segs.map(s => { const a = node(s[0], s[1], s[4] ?? 0), b = node(s[2], s[3], s[4] ?? 0); edge(a, b, Math.hypot(s[2] - s[0], s[3] - s[1])); return [a, b]; });
  for (const [x, y, r] of links) {
    const near = pts.filter(p => Math.hypot(p[1] - x, p[2] - y) <= r);
    for (let i = 1; i < near.length; i++) edge(near[0][0], near[i][0], 0.05);
  }
  const dist = new Map(); let best = null, bd = Infinity;
  for (const [k, x, y] of pts) { const d = Math.hypot(x - origin[0], y - origin[1]); if (d < bd) { bd = d; best = k; } }
  const q = best ? [[0, best]] : [];
  while (q.length) {
    let m = 0; for (let i = 1; i < q.length; i++) if (q[i][0] < q[m][0]) m = i;
    const [d, k] = q.splice(m, 1)[0]; if (dist.has(k)) continue; dist.set(k, d);
    for (const [n, w] of adj.get(k)) if (!dist.has(n)) q.push([d + w, n]);
  }
  let max = 0;
  const out = segs.map((s, i) => {
    const f = (k, x, y) => dist.get(k) ?? Math.hypot(x - origin[0], y - origin[1]);
    const r = [f(ends[i][0], s[0], s[1]), f(ends[i][1], s[2], s[3])]; max = Math.max(max, r[0], r[1]); return r;
  });
  return { d: out, max: max || 1 };
}
// Adds the lit part of a segment to a path, given how far the light has travelled.
function litSegment(path, s, d, front) {
  let [x1, y1, x2, y2] = s, [a, b] = d;
  if (a > b) { [x1, y1, x2, y2] = [x2, y2, x1, y1]; [a, b] = [b, a]; }
  if (front <= a) return;
  const k = b - a < 1e-6 ? 1 : clamp((front - a) / (b - a), 0, 1);
  path.moveTo(x1, y1); path.lineTo(x1 + (x2 - x1) * k, y1 + (y2 - y1) * k);
}
function segDist(px, py, x1, y1, x2, y2) {
  const dx = x2 - x1, dy = y2 - y1, L = dx * dx + dy * dy, t = L ? clamp(((px - x1) * dx + (py - y1) * dy) / L, 0, 1) : 0;
  return Math.hypot(px - x1 - t * dx, py - y1 - t * dy);
}
function segSeg(a, b) {
  const o = (x1, y1, x2, y2, x, y) => (x2 - x1) * (y - y1) - (y2 - y1) * (x - x1);
  if (o(a[0], a[1], a[2], a[3], b[0], b[1]) * o(a[0], a[1], a[2], a[3], b[2], b[3]) < 0 && o(b[0], b[1], b[2], b[3], a[0], a[1]) * o(b[0], b[1], b[2], b[3], a[2], a[3]) < 0) return 0;
  return Math.min(segDist(a[0], a[1], ...b), segDist(a[2], a[3], ...b), segDist(b[0], b[1], ...a), segDist(b[2], b[3], ...a));
}
console.assert(segSeg([0, 0, 2, 0], [1, -1, 1, 1]) === 0 && segSeg([0, 0, 2, 0], [0, 1, 2, 1]) === 1, 'segSeg');
