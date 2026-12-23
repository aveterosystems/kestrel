// 2D board: drawing, hit testing, routing, moving parts.
'use strict';
const EDGE_BOX = (() => { let b = [1e9, 1e9, -1e9, -1e9]; for (const e of B.edge) for (let i = 0; i < e.length; i += 2) { b[0] = Math.min(b[0], e[i]); b[1] = Math.min(b[1], e[i + 1]); b[2] = Math.max(b[2], e[i]); b[3] = Math.max(b[3], e[i + 1]); } return b; })();
// The outline arrives as loose lines and arcs: chain them end to end.
const OUTLINE = (() => {
  const left = B.edge.map(e => { const p = []; for (let i = 0; i < e.length; i += 2) p.push([e[i], e[i + 1]]); return p; });
  const out = left.shift().slice(), near = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.02;
  while (left.length) {
    const end = out[out.length - 1], i = left.findIndex(p => near(p[0], end) || near(p[p.length - 1], end)); if (i < 0) break;
    const p = left.splice(i, 1)[0]; if (!near(p[0], end)) p.reverse(); out.push(...p.slice(1));
  }
  return out;
})();
const outlinePath = () => { const p = new Path2D(); OUTLINE.forEach((q, i) => i ? p.lineTo(...q) : p.moveTo(...q)); p.closePath(); return p; };
const polyPath = (p, a) => { p.moveTo(a[0], a[1]); for (let i = 2; i < a.length; i += 2) p.lineTo(a[i], a[i + 1]); p.closePath(); };

function padShape(pad, grow = 0) {
  const p = new Path2D(), w = pad.w + grow * 2, h = pad.h + grow * 2;
  if (pad.sh === 'circle') p.arc(0, 0, w / 2, 0, 7);
  else if (pad.sh === 'oval') p.roundRect(-w / 2, -h / 2, w, h, Math.min(w, h) / 2);
  else if (pad.sh === 'roundrect') p.roundRect(-w / 2, -h / 2, w, h, Math.min(w, h) * (pad.rr || 0.25));
  else p.rect(-w / 2, -h / 2, w, h);
  if (pad.poly) for (const a of pad.poly) polyPath(p, a);
  return p;
}
const addPad = (path, pad, grow) => path.addPath(padShape(pad, grow), new DOMMatrix().translate(pad.x, pad.y).rotate(-pad.a));
const onLayer = (pad, l) => pad.l === l || pad.l === -1;

const board = {
  cam: null, paths: null, hl: null, drills: null,
  build() {
    const mk = () => ({ tracks: new Map(), pour: new Path2D(), tear: new Path2D(), pads: new Path2D() });
    const P = B.layers.map(mk);
    for (const [x1, y1, x2, y2, w, l] of B.tracks) { let t = P[l].tracks.get(w); if (!t) P[l].tracks.set(w, t = new Path2D()); t.moveTo(x1, y1); t.lineTo(x2, y2); }
    for (const z of B.zones) polyPath(z.t ? P[z.l].tear : P[z.l].pour, z.p);
    this.paths = P; this.buildPads();
  },
  buildPads() {
    for (const L of this.paths) L.pads = new Path2D();
    this.through = new Path2D(); this.holes = new Path2D(); this.viaRings = new Path2D(); this.viaHoles = new Path2D();
    this.silk = [new Path2D(), new Path2D()]; this.silkFill = [new Path2D(), new Path2D()]; this.court = new Path2D(); this.fab = new Path2D();
    for (const p of B.parts) {
      for (const q of p.pads) {
        if (q.l === -1) addPad(this.through, q); else if (q.l >= 0) addPad(this.paths[q.l].pads, q);
        if (q.d) this.holes.addPath((() => { const h = new Path2D(), [a, b] = q.d; h.roundRect(-a / 2, -b / 2, a, b, Math.min(a, b) / 2); return h; })(), new DOMMatrix().translate(q.x, q.y).rotate(-q.a));
      }
      for (const g of p.g) {
        if (g[1] === 't') continue;
        const a = g.slice(3), t = g[0][1] === 's' ? (g[1] === 'f' ? this.silkFill : this.silk)[g[0][0] === 'f' ? 0 : 1] : g[0][1] === 'c' ? this.court : this.fab;
        t.moveTo(a[0], a[1]); for (let i = 2; i < a.length; i += 2) t.lineTo(a[i], a[i + 1]);
      }
    }
    for (const [x, y, d] of B.vias) { this.viaRings.moveTo(x + d / 2, y); this.viaRings.arc(x, y, d / 2, 0, 7); this.viaHoles.moveTo(x + d / 4.5, y); this.viaHoles.arc(x, y, d / 4.5, 0, 7); }
  },
  paintLayer(c, l, color, aPour, aTrack) {
    const L = this.paths[l]; c.fillStyle = c.strokeStyle = color; c.lineCap = c.lineJoin = 'round';
    if (aPour) { c.globalAlpha = aPour; c.fill(L.pour); }
    c.globalAlpha = aTrack; c.fill(L.tear); for (const [w, p] of L.tracks) { c.lineWidth = w; c.stroke(p); } c.fill(L.pads); c.globalAlpha = 1;
  },
  // Everything that belongs to one net on one layer.
  paintNetLayer(c, net, l, color, aPour = 0.35) {
    c.fillStyle = c.strokeStyle = color; c.lineCap = 'round';
    c.globalAlpha = aPour; for (const z of B.zones) if (z.n === net && z.l === l && !z.t) { const p = new Path2D(); polyPath(p, z.p); c.fill(p); }
    c.globalAlpha = 1; for (const z of B.zones) if (z.n === net && z.l === l && z.t) { const p = new Path2D(); polyPath(p, z.p); c.fill(p); }
    for (const t of B.tracks) if (t[6] === net && t[5] === l) { c.lineWidth = t[4]; c.beginPath(); c.moveTo(t[0], t[1]); c.lineTo(t[2], t[3]); c.stroke(); }
    const pp = new Path2D(); for (const p of B.parts) for (const q of p.pads) if (q.net === net && onLayer(q, l)) addPad(pp, q); c.fill(pp);
  },
  light(net, origin) {
    const segs = B.tracks.filter(t => t[6] === net).map(t => [t[0], t[1], t[2], t[3], t[5], t[4]]);
    const links = B.vias.filter(v => v[4] === net).map(v => [v[0], v[1], v[2] / 2]);
    for (const p of B.parts) for (const q of p.pads) if (q.net === net) links.push([q.x, q.y, Math.max(q.w, q.h) / 2]);
    this.hl = { net, segs, sp: spreadFrom(segs, links, origin || (links[0] ? links[0] : [0, 0])), t0: performance.now() };
    const tick = () => { this.draw(); if (this.hl && this.front() < 1) requestAnimationFrame(tick); }; requestAnimationFrame(tick);
  },
  front() { return REDUCED.matches ? 1 : clamp((performance.now() - this.hl.t0) / 620, 0, 1); },

  draw() {
    const cam = this.cam, c = cam.ctx; if (!cam.w || S.dim === 3 || S.view === 'sch') return;
    c.setTransform(1, 0, 0, 1, 0, 0); c.fillStyle = css('--ground'); c.fillRect(0, 0, c.canvas.width, c.canvas.height);
    this.grid(c, cam); cam.apply(); const px = 1 / cam.s, simOn = S.view === 'sim' && window.sim && sim.result;
    const out = this.outline || (this.outline = outlinePath());
    c.fillStyle = css('--board'); c.fill(out);
    c.save(); c.clip(out);
    // Copper, bottom to top, with the active layer last.
    const order = [7, 6, 5, 4, 3, 2, 1, 0].filter(l => l !== S.layer).concat(S.layer);
    for (const l of order) {
      if (!S.vis[l]) continue; const act = l === S.layer;
      if (!act && (S.others === 'hide' || simOn)) continue;
      const dim = S.others === 'dim' && !act;
      this.paintLayer(c, l, lc(l), act ? (simOn ? 0.1 : 0.24) : dim ? 0 : 0.07, act ? (simOn ? 0.25 : 1) : dim ? 0.26 : 0.8);
    }
    if (simOn) sim.paint(c);
    c.restore();
    const ring = S.theme === 'dark' ? '#d9a640' : '#b98412', ghost = simOn ? 0.35 : 1;
    c.globalAlpha = ghost; c.fillStyle = ring; c.fill(this.through); c.globalAlpha = 0.8 * ghost; c.fill(this.viaRings); c.globalAlpha = 1;
    c.fillStyle = css('--ground'); c.fill(this.viaHoles); c.fill(this.holes);
    const side = cam.fx < 0 ? 1 : 0;
    if (S.show.silk) {
      c.strokeStyle = c.fillStyle = css('--silk'); c.lineWidth = 0.12; c.lineCap = 'round'; c.globalAlpha = simOn ? 0.4 : 0.85;
      c.stroke(this.silk[side]); c.fill(this.silkFill[side]);
      for (const t of B.texts) if (t[5] === (side ? 'B.SilkS' : 'F.SilkS')) this.text(c, namePlain(t[0]), t[1], t[2], t[3], t[4], t[6]);
      c.globalAlpha = 1;
    }
    if (S.show.courtyard) { c.strokeStyle = css('--ink3'); c.lineWidth = px; c.stroke(this.court); }
    if (S.show.fab) { c.strokeStyle = css('--ink3'); c.lineWidth = px * 0.8; c.stroke(this.fab); }
    c.strokeStyle = css('--ink'); c.lineWidth = 1.5 * px; c.stroke(out);
    if (this.hl) this.paintLight(c, px);
    this.labels(c, cam, side);
    this.overlay(c, cam, px);
  },
  grid(c, cam) {
    let g = S.grid; while (g * cam.s < 11) g *= 5; // the snap grid, or every fifth line of it
    const [x0, y0] = cam.toWorld(cam.fx > 0 ? 0 : cam.w, 0), [x1, y1] = cam.toWorld(cam.fx > 0 ? cam.w : 0, cam.h);
    c.setTransform(cam.dpr, 0, 0, cam.dpr, 0, 0); c.fillStyle = css('--line'); c.globalAlpha = 0.75;
    for (let x = Math.ceil(x0 / g) * g; x < x1; x += g) for (let y = Math.ceil(y0 / g) * g; y < y1; y += g) { const [a, b] = cam.toScreen(x, y), f = Math.min(a, cam.w - a, b, cam.h - b) / 90; if (f <= 0) continue; c.globalAlpha = 0.9 * Math.min(1, f); c.fillRect(a - 0.5, b - 0.5, 1, 1); } // dots fade out at the edge, so the canvas has no border
    c.globalAlpha = 1;
  },
  text(c, s, x, y, ang, size, align = 'center', weight = 500) {
    c.save(); c.translate(x, y); if (this.cam.fx < 0) c.scale(-1, 1); c.rotate(-ang * Math.PI / 180);
    // Canvas text below about 1px misbehaves, so draw large and scale down.
    c.scale(size / 20, size / 20); c.font = `${weight} 26px ${FONT}`; c.textAlign = align; c.textBaseline = 'middle'; c.fillText(s, 0, 1); c.restore();
  },
  paintLight(c, px) {
    const H = this.hl, f = this.front(), front = f * H.sp.max;
    c.save(); c.globalAlpha = 0.68 * Math.min(1, f * 3); c.fillStyle = css('--ground'); c.fill(this.outline); c.globalAlpha = 1;
    for (let l = 7; l >= 0; l--) {
      if (!S.vis[l]) continue; const col = lc(l);
      c.fillStyle = col; c.globalAlpha = (l === S.layer ? 0.42 : 0.2) * f; for (const z of B.zones) if (z.n === H.net && z.l === l) { const p = new Path2D(); polyPath(p, z.p); c.fill(p); }
      c.globalAlpha = 1; c.lineCap = 'round'; const by = new Map();
      H.segs.forEach((s, i) => { if (s[4] !== l) return; let p = by.get(s[5]); if (!p) by.set(s[5], p = new Path2D()); litSegment(p, s, H.sp.d[i], front); });
      const glow = S.theme === 'dark' ? '#fff3cf' : '#13211f';
      for (const [w, p] of by) { c.strokeStyle = glow; c.lineWidth = w + 2.4 * px; c.stroke(p); }
      for (const [w, p] of by) { c.strokeStyle = col; c.lineWidth = w; c.stroke(p); }
    }
    const pads = new Path2D(); let any = false;
    for (const p of B.parts) for (const q of p.pads) if (q.net === H.net) { addPad(pads, q); any = true; }
    if (any) { c.globalAlpha = f; c.fillStyle = css('--gold'); c.fill(pads); c.globalAlpha = 1; }
    c.fillStyle = css('--gold'); for (const v of B.vias) if (v[4] === H.net) { c.beginPath(); c.arc(v[0], v[1], v[2] / 2, 0, 7); c.fill(); }
    c.fillStyle = css('--ground'); for (const v of B.vias) if (v[4] === H.net) { c.beginPath(); c.arc(v[0], v[1], v[2] / 4.5, 0, 7); c.fill(); }
    c.fill(this.holes); c.restore();
  },
  labels(c, cam, side) {
    if (S.show.refs && cam.s > 9) {
      c.fillStyle = css('--ink');
      for (const p of B.parts) {
        if (p.s !== side || !p.ref || p.pads.length < 2 || !p.box) continue;
        const w = (p.box[2] - p.box[0]) * cam.s, h = (p.box[3] - p.box[1]) * cam.s, size = Math.min(p.pads.length > 6 ? 1.1 : 0.55, 16 / cam.s, (Math.max(w, h) / p.ref.length) * 1.5 / cam.s);
        if (size * cam.s < 7) continue; const [x, y] = [(p.box[0] + p.box[2]) / 2, (p.box[1] + p.box[3]) / 2];
        c.strokeStyle = css('--ground'); this.halo(c, p.ref, x, y, h > w * 1.2 ? 90 : 0, size);
      }
    }
    if (S.view === 'sim') return; const dark = S.theme === 'dark', seen = (x, y) => { const [a, b] = cam.toScreen(x, y); return a > -60 && b > -60 && a < cam.w + 60 && b < cam.h + 60; };
    // Net names along the copper, on the active layer and on whatever is lit.
    if (cam.s > 24 && S.show.names) for (const t of B.tracks) {
      const lit = this.hl?.net === t[6]; if (!S.vis[t[5]] || (!lit && (t[5] !== S.layer || this.hl))) continue; const n = namePlain(netName(t[6])), size = Math.min(t[4] * 0.72, 13 / cam.s), px = size * cam.s; if (px < 5.5) continue;
      const L = Math.hypot(t[2] - t[0], t[3] - t[1]), need = n.length * size * 0.66 + size; if (L < need || !seen((t[0] + t[2]) / 2, (t[1] + t[3]) / 2)) continue;
      let a = Math.atan2(t[1] - t[3], t[2] - t[0]) * 180 / Math.PI; if (a > 90.01) a -= 180; if (a < -89.99) a += 180; if (cam.fx < 0) a = -a;
      const k = Math.min(6, Math.max(1, Math.floor(L / (need * 3)))); c.fillStyle = dark ? '#0d0e10' : '#fff'; for (let i = 0; i < k; i++) { const f = (i + 0.5) / k; this.text(c, n, t[0] + (t[2] - t[0]) * f, t[1] + (t[3] - t[1]) * f, a, size, 'center', 600); }
    }
    if (cam.s > 26) for (const p of B.parts) for (const q of p.pads) {
      if (!onLayer(q, S.layer) || !q.n || !seen(q.x, q.y) || (q.d && p.pads.some(o => o !== q && o.n === q.n && !o.d))) continue; // no label on each hole under a chip
       const v = Math.abs(((q.a % 180) + 180) % 180 - 90) < 45, w = v ? q.h : q.w, h = v ? q.w : q.h, up = h > w * 1.15, long = Math.max(w, h), short = Math.min(w, h), n = q.net ? namePlain(netName(q.net)).replace(/^\w+ pin \w+$/, 'NC') : '', ang = up ? 90 : 0; c.fillStyle = q.l === -1 || dark ? '#0d0e10' : '#fff';
      const two = n && short * cam.s > 26, s1 = Math.min(short * (two ? 0.34 : 0.62), 15 / cam.s), s2 = Math.min(short * 0.34, long / Math.max(3, n.length) * 1.45, 15 / cam.s), off = two ? short * 0.2 : 0, at = d => up ? [q.x + d, q.y] : [q.x, q.y + d];
      if (s1 * cam.s >= 5.5 && !q.d) this.text(c, q.n, ...at(-off), ang, Math.min(s1, long / q.n.length * 1.3), 'center', 700); if (two && s2 * cam.s >= 5.5) this.text(c, n, ...at(q.d ? short * 0.32 : off), ang, s2, 'center', 500);
    }
  },
  halo(c, s, x, y, ang, size) {
    c.save(); c.translate(x, y); if (this.cam.fx < 0) c.scale(-1, 1); c.rotate(-ang * Math.PI / 180); c.scale(size / 20, size / 20);
    c.font = `600 26px ${FONT}`; c.textAlign = 'center'; c.textBaseline = 'middle'; c.lineWidth = 7; c.lineJoin = 'round'; c.globalAlpha = 0.75; c.strokeText(s, 0, 1); c.globalAlpha = 1; c.fillText(s, 0, 1); c.restore();
  },
  overlay(c, cam, px) {
    const gold = css('--gold'), err = css('--err');
    const boxed = (p, col, w) => { const g = 0.15 + 2 * px, b = p.box; c.strokeStyle = col; c.lineWidth = w * px; c.strokeRect(b[0] - g, b[1] - g, b[2] - b[0] + g * 2, b[3] - b[1] + g * 2); };
    // Connections still to route: a line across the gap between two islands of the same net.
    if (S.view !== 'sim') { const p = new Path2D(); for (const n of NET) for (const r of n.rats) { p.moveTo(r[0], r[1]); p.lineTo(r[2], r[3]); } c.strokeStyle = css('--ground'); c.lineWidth = 4 * px; c.stroke(p); c.strokeStyle = css('--ink'); c.lineWidth = 1.5 * px; c.stroke(p); }
    for (const it of itemsOf(S.sel)) {
      if (it.kind === 'part') { const p = partByRef.get(it.ref); if (p?.box) boxed(p, gold, 2); continue; }
      c.strokeStyle = gold; c.lineWidth = 2 * px; c.lineCap = 'round';
      if (it.kind === 'via') { const v = B.vias[it.i]; c.beginPath(); c.arc(v[0], v[1], v[2] / 2 + 3 * px, 0, 7); c.stroke(); }
      else { const t = B.tracks[it.i], a = Math.atan2(t[3] - t[1], t[2] - t[0]), r = t[4] / 2 + 3 * px; c.beginPath(); c.arc(t[0], t[1], r, a + Math.PI / 2, a - Math.PI / 2); c.arc(t[2], t[3], r, a - Math.PI / 2, a + Math.PI / 2); c.closePath(); c.stroke(); }
    }
    if (S.hover?.part && S.tool === 'select') { const p = partByRef.get(S.hover.part); if (p?.box) boxed(p, css('--ink2'), 1.2); }
    if (S.hover?.net && S.hover.net !== this.hl?.net) { const p = new Path2D(); c.lineCap = 'round'; c.strokeStyle = css('--ink'); c.globalAlpha = 0.55; for (const t of B.tracks) if (t[6] === S.hover.net && S.vis[t[5]]) { p.moveTo(t[0], t[1]); p.lineTo(t[2], t[3]); } c.lineWidth = 2.5 * px; c.stroke(p); c.globalAlpha = 1; }
    if (S.sel?.kind === 'issue') for (const it of S.sel.issue[3]) { c.strokeStyle = err; c.lineWidth = 2.5 * px; c.beginPath(); c.arc(it[1], it[2], Math.max(0.35, 12 * px), 0, 7); c.stroke(); }
    if (S.route) this.paintRoute(c, cam, px);
    if (S.box && !S.box.sch) paintBox(c, px);
    if (S.measure) {
      const [a, b] = [S.measure.a, S.measure.b || S.measure.a]; c.strokeStyle = gold; c.fillStyle = gold; c.lineWidth = 1.5 * px; c.beginPath(); c.moveTo(...a); c.lineTo(...b); c.stroke();
      for (const p of [a, b]) { c.beginPath(); c.arc(p[0], p[1], 3 * px, 0, 7); c.fill(); }
      this.tag(c, cam, (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, fmtU(Math.hypot(b[0] - a[0], b[1] - a[1]), 3));
    }
  },
  tag(c, cam, x, y, s, bad) {
    const [sx, sy] = cam.toScreen(x, y); c.save(); c.setTransform(cam.dpr, 0, 0, cam.dpr, 0, 0); c.font = `600 12px ${FONT}`;
    const w = c.measureText(s).width + 14, X = clamp(sx + 12, 4, cam.w - w - 4), Y = clamp(sy - 34, 4, cam.h - 28); c.fillStyle = bad ? css('--err') : css('--gold'); c.beginPath(); c.roundRect(X, Y, w, 24, 4); c.fill();
    c.fillStyle = bad && S.theme === 'light' ? '#fff' : '#1d1503'; c.textBaseline = 'middle'; c.textAlign = 'left'; c.fillText(s, X + 7, Y + 12.5); c.restore();
  },

  boxes() { for (const p of B.parts) { let b = [1e9, 1e9, -1e9, -1e9]; const add = (x, y) => { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y); }; for (const q of p.pads) { const r = Math.abs(((q.a % 180) + 180) % 180 - 90) < 45, w = (r ? q.h : q.w) / 2, h = (r ? q.w : q.h) / 2; add(q.x - w, q.y - h); add(q.x + w, q.y + h); } for (const g of p.g) if (g[0][1] === 'f' && g[1] !== 't') for (let i = 3; i < g.length; i += 2) add(g[i], g[i + 1]); p.box = b[0] < 1e9 ? b : null; } },
  padHit(x, y, q, grow = 0) { const a = q.a * Math.PI / 180, dx = x - q.x, dy = y - q.y, lx = dx * Math.cos(a) - dy * Math.sin(a), ly = dx * Math.sin(a) + dy * Math.cos(a); return Math.abs(lx) <= q.w / 2 + grow && Math.abs(ly) <= q.h / 2 + grow; },
  hit(x, y, F = ALL) {
    const tol = 4 / this.cam.s, side = this.cam.fx < 0 ? 7 : 0, r = {};
    if (F.pads || F.parts) for (const p of B.parts) for (const q of p.pads) if ((q.l === -1 || q.l === side) && this.padHit(x, y, q)) { if (F.pads) { r.pad = q; r.net = q.net; } if (F.parts || F.pads) r.part = p.ref; return r; }
    if (F.vias) B.vias.forEach((v, i) => { if (Math.hypot(v[0] - x, v[1] - y) < v[2] / 2 + tol / 2) { r.via = i; r.net = v[4]; } }); if (r.via !== undefined) return r;
    let best = tol, on = [S.layer, ...B.layers.keys()].filter(l => S.vis[l] && (l === S.layer || S.others !== 'hide'));
    if (F.tracks) B.tracks.forEach((t, i) => { if (!on.includes(t[5])) return; const d = segDist(x, y, t[0], t[1], t[2], t[3]) - t[4] / 2 - (t[5] === S.layer ? tol * 0.6 : 0); if (d < best && d < tol) { best = d; r.track = i; r.net = t[6]; } });
    if (r.track !== undefined) return r;
    let area = 1e9; if (F.parts) for (const p of B.parts) if (p.box && (p.s ? 7 : 0) === side && x > p.box[0] && x < p.box[2] && y > p.box[1] && y < p.box[3]) { const a = (p.box[2] - p.box[0]) * (p.box[3] - p.box[1]); if (a < area) { area = a; r.part = p.ref; } }
    if (r.part) return r;
    if (F.areas && S.vis[S.layer]) for (const z of B.zones) if (z.l === S.layer && !z.t && inPoly(x, y, z.p)) { r.zone = z; r.net = z.n; return r; }
    return r;
  },

  // Routing: two 45-degree legs from the last point to the pointer.
  legs(a, b) {
    const dx = b[0] - a[0], dy = b[1] - a[1], m = Math.min(Math.abs(dx), Math.abs(dy)), sx = Math.sign(dx), sy = Math.sign(dy);
    const k = S.route.diagFirst ? [a[0] + sx * m, a[1] + sy * m] : [b[0] - sx * m, b[1] - sy * m];
    return [[...a, ...k], [...k, ...b]].filter(s => Math.hypot(s[2] - s[0], s[3] - s[1]) > 1e-4);
  },
  startRoute(x, y) {
    const h = this.hit(x, y); if (!h.net) { flash('Start on a pad, via or track.'); return; }
    if (h.pad && h.pad.l >= 0) S.layer = h.pad.l; if (h.track !== undefined) S.layer = B.tracks[h.track][5];
    const p = h.pad ? [h.pad.x, h.pad.y] : h.via !== undefined ? B.vias[h.via].slice(0, 2) : [x, y];
    S.route = { net: h.net, w: classOf(h.net).width, at: p, start: p, to: p, diagFirst: true, mode: 'Highlight', done: 0 }; this.light(h.net, p); refresh();
  },
  conflicts(segs) {
    const R = S.route, out = []; let worst = null;
    const see = (gap, need, net, draw) => { if (gap < need - 1e-6) { out.push(draw); if (!worst || gap - need < worst.gap - worst.need) worst = { gap: Math.max(0, gap), need, net }; } };
    for (const s of segs) {
      for (const t of B.tracks) if (t[5] === S.layer && t[6] !== R.net) { const d = segSeg(s, t) - t[4] / 2 - R.w / 2; see(d, clearance(R.net, t[6]), t[6], { t }); }
      for (const v of B.vias) if (v[4] !== R.net) see(segDist(v[0], v[1], ...s) - v[2] / 2 - R.w / 2, clearance(R.net, v[4]), v[4], { v });
      for (const p of B.parts) for (const q of p.pads) if (onLayer(q, S.layer) && q.net !== R.net) {
        const lx = Math.cos(q.a * Math.PI / 180), ly = -Math.sin(q.a * Math.PI / 180), r = Math.min(q.w, q.h) / 2, L = (Math.max(q.w, q.h) / 2 - r), ax = q.w >= q.h ? [lx, ly] : [-ly, lx];
        see(segSeg(s, [q.x - ax[0] * L, q.y - ax[1] * L, q.x + ax[0] * L, q.y + ax[1] * L]) - r - R.w / 2, q.net ? clearance(R.net, q.net) : classOf(R.net).clearance, q.net, { q });
      }
    }
    return { out, worst };
  },
  moveRoute(x, y) {
    const g = S.grid / 2, h = this.hit(x, y), R = S.route; R.to = h.pad && h.net === R.net ? [h.pad.x, h.pad.y] : [Math.round(x / g) * g, Math.round(y / g) * g];
    R.segs = this.legs(R.at, R.to); const c = this.conflicts(R.segs); R.bad = c.out; R.worst = c.worst; routeBar();
  },
  commitRoute() {
    const R = S.route; if (!R.segs?.length) return; const segs = R.segs.map(s => [...s, R.w, S.layer, R.net]); B.tracks.push(...segs); let issue = null;
    if (R.worst) { issue = ['e', 'clearance', `Clearance violation ( clearance ${R.worst.need} mm; actual ${R.worst.gap.toFixed(4)} mm)`, [[`New track [${B.nets[R.net]}] on ${B.layers[S.layer]}`, R.to[0], R.to[1]]], 1]; B.issues.unshift(issue); }
    const was = R.at; R.at = R.to; R.done++; R.len = (R.len || 0) + segs.reduce((t, s) => t + Math.hypot(s[2] - s[0], s[3] - s[1]), 0); changed([R.net]); pushUndo('Route', () => { for (const s of segs) B.tracks.splice(B.tracks.indexOf(s), 1); changed([segs[0][6]]); if (issue) B.issues.splice(B.issues.indexOf(issue), 1); if (S.route) S.route.at = was; }); R.segs = []; refresh();
  },
  // A via at the last corner, then carry on routing on another layer.
  routeVia(to) {
    const R = S.route, c = classOf(R.net); if (R.segs?.length) this.commitRoute(); const [x, y] = R.at, r = c.via / 2; if (to === S.layer && B.vias.some(v => v[4] === R.net && Math.hypot(v[0] - x, v[1] - y) < 0.01)) return;
    let near = null; const see = (gap, net) => { const need = net ? clearance(R.net, net) : c.clearance; if (gap < need - 1e-6 && (!near || gap < near.gap)) near = { gap: Math.max(0, gap), net }; };
    if (!B.vias.some(v => v[4] === R.net && Math.hypot(v[0] - x, v[1] - y) < 0.01)) {
      for (const t of B.tracks) if (t[6] !== R.net) see(segDist(x, y, t[0], t[1], t[2], t[3]) - t[4] / 2 - r, t[6]);
      for (const v of B.vias) if (v[4] !== R.net) see(Math.hypot(v[0] - x, v[1] - y) - v[2] / 2 - r, v[4]);
      for (const p of B.parts) for (const q of p.pads) if (q.net !== R.net && q.l > -2) see(segDist(x, y, ...padAxis(q)) - Math.min(q.w, q.h) / 2 - r, q.net);
      if (near) { flash(`No room for a via: ${fmtU(near.gap, 2)} to ${namePlain(netName(near.net))}.`); return; }
      const v = [x, y, c.via, c.drill, R.net]; B.vias.push(v); changed([R.net]); pushUndo('Via', () => { B.vias.splice(B.vias.indexOf(v), 1); changed([v[4]]); });
    }
    S.layer = to; S.vis[to] = true; R.segs = []; this.moveRoute(...R.to); refresh();
  },
  paintRoute(c, cam, px) {
    const R = S.route; c.lineCap = 'round';
    for (const s of R.segs || []) { c.strokeStyle = R.worst ? css('--err') : css('--gold'); c.globalAlpha = 0.22; c.lineWidth = R.w + classOf(R.net).clearance * 2; c.beginPath(); c.moveTo(s[0], s[1]); c.lineTo(s[2], s[3]); c.stroke(); c.globalAlpha = 1; }
    for (const s of R.segs || []) { c.strokeStyle = lc(S.layer); c.lineWidth = R.w; c.beginPath(); c.moveTo(s[0], s[1]); c.lineTo(s[2], s[3]); c.stroke(); }
    c.fillStyle = c.strokeStyle = css('--err'); for (const b of R.bad || []) { if (b.t) { c.lineWidth = b.t[4] + 2 * px; c.beginPath(); c.moveTo(b.t[0], b.t[1]); c.lineTo(b.t[2], b.t[3]); c.stroke(); } if (b.v) { c.beginPath(); c.arc(b.v[0], b.v[1], b.v[2] / 2, 0, 7); c.fill(); } if (b.q) { const p = new Path2D(); addPad(p, b.q); c.fill(p); } }
    c.fillStyle = css('--gold'); c.beginPath(); c.arc(R.to[0], R.to[1], 3.5 * px, 0, 7); c.fill();
    if (R.worst) this.tag(c, cam, R.to[0], R.to[1], `${fmtU(R.worst.gap, 3)} to ${netName(R.worst.net)}, needs ${fmtU(R.worst.need, 3)}`, true);
  },
  movePart(p, dx, dy, quiet) {
    for (const q of p.pads) { if (q.ox === undefined) { q.ox = q.x; q.oy = q.y; } q.x += dx; q.y += dy; }
    for (const g of p.g) if (g[1] === 't') { g[3] += dx; g[4] += dy; } else for (let i = 3; i < g.length; i += 2) { g[i] += dx; g[i + 1] += dy; }
    p.x += dx; p.y += dy; if (p.box) p.box = [p.box[0] + dx, p.box[1] + dy, p.box[2] + dx, p.box[3] + dy];
    p.moved = p.pads.some(q => Math.hypot(q.x - q.ox, q.y - q.oy) > 0.005); if (!quiet) this.buildPads();
  },
  turnPart(p, deg, quiet) {
    const a = deg * Math.PI / 180, C = Math.cos(a), N = Math.sin(a), f = (x, y) => [p.x + (x - p.x) * C + (y - p.y) * N, p.y - (x - p.x) * N + (y - p.y) * C];
    for (const q of p.pads) { if (q.ox === undefined) { q.ox = q.x; q.oy = q.y; } [q.x, q.y] = f(q.x, q.y); q.a += deg; }
    for (const g of p.g) if (g[1] === 't') { [g[3], g[4]] = f(g[3], g[4]); g[5] += deg; } else for (let i = 3; i < g.length; i += 2) [g[i], g[i + 1]] = f(g[i], g[i + 1]);
    p.r = (((p.r + deg) % 360) + 360) % 360; p.moved = p.pads.some(q => Math.hypot(q.x - q.ox, q.y - q.oy) > 0.005); this.boxes(); if (!quiet) this.buildPads();
  },
};
const ALL = { parts: true, pads: true, tracks: true, vias: true, areas: true };
// The centre line of a pad's long side, so a pad can be measured like a short fat track.
function padAxis(q) { const a = q.a * Math.PI / 180, L = (Math.max(q.w, q.h) - Math.min(q.w, q.h)) / 2, [x, y] = q.w >= q.h ? [Math.cos(a), -Math.sin(a)] : [Math.sin(a), Math.cos(a)]; return [q.x - x * L, q.y - y * L, q.x + x * L, q.y + y * L]; }
function paintBox(c, px) { const b = S.box; if (!b) return; const touch = b.touch; c.strokeStyle = css('--act'); c.fillStyle = css('--act'); c.lineWidth = 1.2 * px; if (touch) c.setLineDash([5 * px, 4 * px]); c.globalAlpha = 0.1; c.fillRect(b.a[0], b.a[1], b.b[0] - b.a[0], b.b[1] - b.a[1]); c.globalAlpha = 1; c.strokeRect(b.a[0], b.a[1], b.b[0] - b.a[0], b.b[1] - b.a[1]); c.setLineDash([]); }

// Which pads of a net are joined by copper, and the shortest lines that would join the rest.
function ratsOf(net) {
  const N = []; for (const p of B.parts) for (const q of p.pads) if (q.net === net && q.l > -2) N.push({ pad: q, ax: padAxis(q), r: Math.min(q.w, q.h) / 2, on: l => onLayer(q, l), pts: [[q.x, q.y]] });
  if (N.length < 2) return [];
  for (const t of B.tracks) if (t[6] === net) N.push({ ax: t.slice(0, 4), r: t[4] / 2, on: l => l === t[5], l: t[5], pts: [[t[0], t[1]], [t[2], t[3]]] });
  for (const v of B.vias) if (v[4] === net) N.push({ ax: [v[0], v[1], v[0], v[1]], r: v[2] / 2, on: () => true, pts: [[v[0], v[1]]] });
  const up = N.map((_, i) => i), find = i => { while (up[i] !== i) i = up[i] = up[up[i]]; return i; }, join = (a, b) => { up[find(a)] = find(b); };
  const share = (a, b) => a.l !== undefined ? b.on(a.l) : b.l !== undefined ? a.on(b.l) : a.pad && b.pad ? a.pad.l === -1 || b.pad.l === -1 || a.pad.l === b.pad.l : true;
  for (let i = 0; i < N.length; i++) for (let j = 0; j < i; j++) if (find(i) !== find(j) && share(N[i], N[j]) && segSeg(N[i].ax, N[j].ax) <= N[i].r + N[j].r + 1e-3) join(i, j);
  for (const z of B.zones) if (z.n === net) {
    let first = -1; N.forEach((n, i) => {
      if (!n.on(z.l) || (first >= 0 && find(i) === find(first))) return; const g = n.r + 0.06, a = n.ax, x0 = Math.min(a[0], a[2]) - g, x1 = Math.max(a[0], a[2]) + g, y0 = Math.min(a[1], a[3]) - g, y1 = Math.max(a[1], a[3]) + g; let on = n.pts.some(p => inPoly(p[0], p[1], z.p));
      if (!on) for (let k = 0; k < z.p.length; k += 2) { const x = z.p[k], y = z.p[k + 1]; if (x > x0 && x < x1 && y > y0 && y < y1 && segDist(x, y, ...a) <= g) { on = true; break; } } // thermal spokes end inside the pad
      if (on) { if (first < 0) first = i; else join(i, first); }
    });
  }
  const groups = new Map(); N.forEach((n, i) => { const r = find(i); if (!groups.has(r)) groups.set(r, { pads: 0, pts: [] }); const g = groups.get(r); g.pads += n.pad ? 1 : 0; g.pts.push(...n.pts); });
  const left = [...groups.values()].filter(g => g.pads), out = []; if (left.length < 2) return out; let have = left.shift().pts;
  while (left.length) { let best = null; left.forEach((g, i) => { for (const a of have) for (const b of g.pts) { const d = (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2; if (!best || d < best.d) best = { d, i, l: [...a, ...b] }; } }); out.push(best.l); have = have.concat(left.splice(best.i, 1)[0].pts); }
  return out;
}
function inPoly(x, y, p) { let r = false; for (let i = 0, j = p.length - 2; i < p.length; j = i, i += 2) if ((p[i + 1] > y) !== (p[j + 1] > y) && x < (p[j] - p[i]) * (y - p[i + 1]) / (p[j + 1] - p[i + 1]) + p[i]) r = !r; return r; }
board.build(); board.boxes();
