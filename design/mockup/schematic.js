// Schematic: drawing, hit testing, sheet navigation, net highlight.
'use strict';
// The drawn body of a symbol, without its pins.
function bodyOf(y, g = 0) { const b = [1e9, 1e9, -1e9, -1e9]; for (const q of y.g) for (let i = 1; i < q.length; i += 2) { b[0] = Math.min(b[0], q[i]); b[1] = Math.min(b[1], q[i + 1]); b[2] = Math.max(b[2], q[i]); b[3] = Math.max(b[3], q[i + 1]); } return [b[0] - g, b[1] - g, b[2] + g, b[3] + g]; }
const schem = {
  cam: null, hl: null,
  get sh() { return SCH.sheets[S.sheet]; },
  bounds(sh = this.sh) {
    let b = [1e9, 1e9, -1e9, -1e9]; const add = (x, y) => { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y); };
    for (const y of sh.syms) if (y.pins.length) { for (const p of y.pins) add(p[0], p[1]); for (const g of y.g) for (let i = 1; i < g.length; i += 2) add(g[i], g[i + 1]); }
    for (const w of sh.wires) { add(w[0], w[1]); add(w[2], w[3]); } for (const u of sh.buses) for (let i = 0; i < u.length; i += 2) add(u[i], u[i + 1]);
    for (const l of sh.labels) { const n = namePlain(l[0]).length * 1.1 + 2, a = (l[3] % 180) * Math.PI / 180, k = l[7] === 'right' ? -1 : 1; add(l[1] + Math.cos(a) * n * k, l[2] - Math.sin(a) * n * k); }
    for (const r of sh.rects) { add(r[0], r[1]); add(r[2], r[3]); } for (const s of sh.sheets) { add(s.x, s.y - 3); add(s.x + s.w, s.y + s.h + 3); }
    return [b[0] - 3, b[1] - 3, b[2] + 3, b[3] + 3];
  },
  symBox(y) { if (y.box) return y.box; let b = [1e9, 1e9, -1e9, -1e9]; const add = (x, q) => { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], q); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], q); }; for (const g of y.g) for (let i = 1; i < g.length; i += 2) add(g[i], g[i + 1]); for (const p of y.pins) { add(p[0], p[1]); add(p[2], p[3]); } return y.box = [b[0] - 0.4, b[1] - 0.4, b[2] + 0.4, b[3] + 0.4]; },
  go(i, animate = true) {
    if (i === S.sheet) return; S.sheet = i; this.cam.bounds = this.bounds(); const t = this.cam.home = this.cam.target();
    if (animate && !REDUCED.matches && this.cam.w) { this.cam.x = t.x; this.cam.y = t.y; this.cam.s = t.s * 0.9; this.cam.fly(t, () => this.draw(), 260); } else this.cam.fit();
    if (this.hl) this.light(this.hl.name, null); refresh();
  },
  light(name, origin) {
    const sh = this.sh, segs = sh.wires.filter(w => w[4] === name), links = [];
    for (const y of sh.syms) for (const p of y.pins) if (p[6] === name) links.push([p[0], p[1], 0.05]);
    const o = origin || (segs[0] ? segs[0].slice(0, 2) : [0, 0]);
    this.hl = { name, segs, sp: spreadFrom(segs.map(s => s.slice(0, 4)), [], o), t0: performance.now() };
    const tick = () => { this.draw(); if (this.hl && this.front() < 1) requestAnimationFrame(tick); }; requestAnimationFrame(tick);
  },
  // The lit net changed shape: light it again without running the animation.
  relight() { if (!this.hl) return; const t0 = this.hl.t0; this.light(this.hl.name); this.hl.t0 = t0; },
  // Zoom so every place the net appears on this sheet is in view, and no closer than reads comfortably.
  frame(name) {
    let b = [1e9, 1e9, -1e9, -1e9]; const add = (x, y) => { b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y); };
    for (const w of this.sh.wires) if (w[4] === name) { add(w[0], w[1]); add(w[2], w[3]); } for (const y of this.sh.syms) for (const p of y.pins) if (p[6] === name) add(p[0], p[1]);
    if (b[0] > b[2] || !this.cam.w) return; let t = this.cam.target([b[0] - 6, b[1] - 6, b[2] + 6, b[3] + 6], 36); const f = this.cam.target();
    // Too spread out to read: go to where most of it is.
    if (t.s < 3.4) { const pts = this.sh.syms.flatMap(y => y.pins.filter(p => p[6] === name).map(p => [p[0], p[1]])), R = Math.min(this.cam.w, this.cam.h) / 3.4 / 2.4, near = c => pts.filter(p => Math.hypot(p[0] - c[0], p[1] - c[1]) < R), best = pts.map(near).sort((a, b) => b.length - a.length)[0]; if (best?.length) t = { x: best.reduce((q, p) => q + p[0], 0) / best.length, y: best.reduce((q, p) => q + p[1], 0) / best.length, s: 3.4 }; } this.cam.fly({ ...t, s: clamp(t.s, f.s, 7) }, () => this.draw());
  },
  front() { return REDUCED.matches ? 1 : clamp((performance.now() - this.hl.t0) / 620, 0, 1); },
  text(c, s, x, y, ang, size, align, base = 'middle', weight = 400) {
    c.save(); c.translate(x, y); c.rotate(-ang * Math.PI / 180); c.scale(size / 20, size / 20); c.font = `${weight} 26px ${FONT}`; c.textAlign = 'left'; c.textBaseline = base;
    s = s.replace(/[_^]\{([^}]*)\}/g, '$1').replace(/\{slash\}/g, '/'); const plain = namePlain(s), W = c.measureText(plain).width; let X = align === 'right' ? -W : align === 'center' ? -W / 2 : 0; const top = base === 'middle' ? -13 : base === 'bottom' ? -27 : 0;
    for (const part of s.split(/(~\{[^}]*\})/)) { if (!part) continue; const m = part.match(/^~\{(.*)\}$/), t = m ? m[1] : part, w = c.measureText(t).width; c.fillText(t, X, 1); if (m) { c.lineWidth = 1.8; c.beginPath(); c.moveTo(X, top); c.lineTo(X + w, top); c.stroke(); } X += w; }
    c.restore();
  },
  draw() {
    if (S.view === 'sch') zoomText(); const cam = this.cam, c = cam.ctx; if (!cam.w || S.view === 'board' || S.view === 'sim') return; const sh = this.sh, px = 1 / cam.s;
    c.setTransform(1, 0, 0, 1, 0, 0); c.fillStyle = css('--ground'); c.fillRect(0, 0, c.canvas.width, c.canvas.height); cam.apply();
    const v = n => css(n), wire = v('--wire'), bus = v('--bus'), sym = v('--sym'), line = v('--symline'), ink = v('--ink'), ink2 = v('--ink2'), gold = v('--gold');
    const H = this.hl, dim = H ? 1 - 0.45 * Math.min(1, this.front() * 3) : 1, small = cam.s > 3.2;
    c.lineCap = c.lineJoin = 'round'; c.globalAlpha = dim;
    this.sheet(c, sh, px);
    c.strokeStyle = v('--line'); c.lineWidth = 0.2; for (const r of sh.rects) c.strokeRect(r[0], r[1], r[2] - r[0], r[3] - r[1]);
    c.fillStyle = ink2; c.strokeStyle = ink2; for (const t of sh.texts) t[0].split('\n').forEach((s, i) => this.text(c, s, t[1], t[2] + i * t[3] * 1.6, 0, t[3], t[4], 'middle', 600));
    for (const s of sh.sheets) {
      c.fillStyle = sym; c.fillRect(s.x, s.y, s.w, s.h); c.strokeStyle = S.hover?.sheet === s.name ? gold : bus; c.lineWidth = 0.3; c.strokeRect(s.x, s.y, s.w, s.h);
      c.fillStyle = c.strokeStyle = ink; this.text(c, s.name, s.x, s.y - 1, 0, 2, 'left', 'bottom', 600); c.fillStyle = c.strokeStyle = ink2;
      for (const p of s.pins) this.text(c, p[0], p[2] + (p[4] === 180 ? 1 : -1), p[3], 0, 1.2, p[4] === 180 ? 'left' : 'right');
    }
    c.strokeStyle = bus; c.lineWidth = 0.5; c.beginPath(); for (const u of sh.buses) { c.moveTo(u[0], u[1]); for (let i = 2; i < u.length; i += 2) c.lineTo(u[i], u[i + 1]); } c.stroke();
    c.strokeStyle = wire; c.lineWidth = Math.max(0.17, 1.1 * px); c.beginPath(); for (const w of sh.wires) { c.moveTo(w[0], w[1]); c.lineTo(w[2], w[3]); } for (const e of sh.ent) { c.moveTo(e[0], e[1]); c.lineTo(e[0] + e[2], e[1] + e[3]); } c.stroke();
    c.fillStyle = wire; for (const j of sh.junc) { c.beginPath(); c.arc(j[0], j[1], 0.5, 0, 7); c.fill(); }
    c.strokeStyle = ink2; c.lineWidth = 0.17; c.beginPath(); for (const n of sh.nc) { c.moveTo(n[0] - 0.7, n[1] - 0.7); c.lineTo(n[0] + 0.7, n[1] + 0.7); c.moveTo(n[0] + 0.7, n[1] - 0.7); c.lineTo(n[0] - 0.7, n[1] + 0.7); } c.stroke();
    for (const y of sh.syms) this.symbol(c, y, { sym, line, ink, ink2, small, px });
    for (const l of sh.labels) this.label(c, l, H && l[6] === H.name ? gold : l[4] ? bus : wire);
    c.globalAlpha = 1;
    if (H) this.paintLight(c, px, gold);
    const picked = new Set(itemsOf(S.sel).map(x => x.ref)); if (picked.size) for (const y of sh.syms) if (!y.pw && picked.has(y.ref)) { const b = this.symBox(y); c.strokeStyle = gold; c.lineWidth = 2 * px; c.strokeRect(b[0] - 0.6, b[1] - 0.6, b[2] - b[0] + 1.2, b[3] - b[1] + 1.2); }
    if (S.hover?.part) for (const y of sh.syms) if (y.ref === S.hover.part) { const b = this.symBox(y); c.strokeStyle = ink2; c.lineWidth = 1.2 * px; c.strokeRect(b[0] - 0.6, b[1] - 0.6, b[2] - b[0] + 1.2, b[3] - b[1] + 1.2); }
    if (S.sel?.kind === 'issue' && S.sel.issue[4] && S.sel.issue[4] !== 1) for (const it of S.sel.issue[3]) { c.strokeStyle = v('--err'); c.lineWidth = 2.5 * px; c.beginPath(); c.arc(it[1], it[2], Math.max(2, 12 * px), 0, 7); c.stroke(); }
    paintPicked(c, px); paintGhost(c, { sym, line, ink, ink2, small, px }); if (S.box?.sch) paintBox(c, px); paintWire(c, px);
  },
  // Paper, zone border and title block.
  sheet(c, sh, px) {
    const [W, H] = sh.dims, m = 10, n = 12, i = SCH.sheets.indexOf(sh); c.fillStyle = css('--paper'); c.fillRect(0, 0, W, H); c.strokeStyle = css('--frame'); c.lineWidth = Math.max(0.15, 0.8 * px); c.strokeRect(0, 0, W, H); c.strokeRect(m, m, W - 2 * m, H - 2 * m); c.strokeRect(n, n, W - 2 * n, H - 2 * n);
    c.fillStyle = css('--ink3'); const nx = Math.round((W - 2 * m) / 50), ny = Math.round((H - 2 * m) / 50), dx = (W - 2 * m) / nx, dy = (H - 2 * m) / ny; c.beginPath();
    for (let a = 0; a < nx; a++) { const x = m + a * dx; if (a) { c.moveTo(x, m); c.lineTo(x, n); c.moveTo(x, H - m); c.lineTo(x, H - n); } for (const y of [m + 1, H - m - 1]) this.text(c, String(a + 1), x + dx / 2, y, 0, 1.2, 'center'); }
    for (let a = 0; a < ny; a++) { const y = m + a * dy; if (a) { c.moveTo(m, y); c.lineTo(n, y); c.moveTo(W - m, y); c.lineTo(W - n, y); } for (const x of [m + 1, W - m - 1]) this.text(c, 'ABCDEF'[a], x, y + dy / 2, 0, 1.2, 'center'); }
    const x = W - n - 104, y = H - n - 26; c.moveTo(x, H - n); c.lineTo(x, y); c.lineTo(W - n, y); for (const r of [8, 14, 20]) { c.moveTo(x, y + r); c.lineTo(W - n, y + r); } c.moveTo(x + 26, y + 20); c.lineTo(x + 26, H - n); c.moveTo(x + 78, y + 20); c.lineTo(x + 78, H - n); c.stroke();
    c.fillStyle = css('--ink2'); this.text(c, sh.name, x + 2, y + 4, 0, 2.6, 'left', 'middle', 600); this.text(c, 'RoyalBlue54L Feather', x + 2, y + 11, 0, 1.5, 'left'); this.text(c, sh.file, x + 2, y + 17, 0, 1.5, 'left'); this.text(c, 'Size A4', x + 2, y + 23, 0, 1.5, 'left'); this.text(c, 'KiCad 10 project', x + 28, y + 23, 0, 1.5, 'left'); this.text(c, `Sheet ${i + 1} of ${SCH.sheets.length}`, x + 80, y + 23, 0, 1.5, 'left');
  },
  symbol(c, y, k) {
    for (const g of y.g) { c.beginPath(); c.moveTo(g[1], g[2]); for (let i = 3; i < g.length; i += 2) c.lineTo(g[i], g[i + 1]); if (g[0]) { c.fillStyle = g[0] === 2 ? k.line : k.sym; c.fill(); } c.strokeStyle = k.line; c.lineWidth = Math.max(0.2, k.px); c.stroke(); }
    c.strokeStyle = k.line; c.lineWidth = Math.max(0.17, k.px); c.beginPath(); for (const p of y.pins) { c.moveTo(p[0], p[1]); c.lineTo(p[2], p[3]); } c.stroke();
    if (k.small) for (const p of y.pins) {
      const dx = Math.sign(+(p[2] - p[0]).toFixed(2)), dy = Math.sign(+(p[3] - p[1]).toFixed(2)), vert = dx === 0 && dy !== 0;
      if (p[4]) { c.fillStyle = c.strokeStyle = k.ink; this.text(c, p[4], p[7], p[8], vert ? 90 : 0, 1.15, vert ? (dy > 0 ? 'right' : 'left') : (dx < 0 ? 'right' : 'left')); }
      if (p[5]) { c.fillStyle = c.strokeStyle = k.ink2; this.text(c, p[5], (p[0] + p[2]) / 2 - (vert ? 0.25 : 0), (p[1] + p[3]) / 2 - (vert ? 0 : 0.25), vert ? 90 : 0, 0.95, 'center', 'bottom'); }
    }
    for (const t of y.txt) { c.fillStyle = c.strokeStyle = t[6] && !y.pw ? k.ink2 : k.ink; this.text(c, t[0], t[1], t[2], t[3], t[4], t[5], t[7], t[6] ? 400 : 600); }
  },
  label(c, l, col) {
    const [s, x, y, a, kind, , , just] = l; c.fillStyle = c.strokeStyle = col; const up = a === 90 || a === 270, right = just === 'right', d = right ? -1 : 1;
    if (kind) { const h = 0.75, L = up ? [0, -1] : [1, 0], P = (u, v) => up ? [x + v, y - u * d] : [x + u * d, y + v]; c.lineWidth = 0.17; c.beginPath(); [[0, 0], [h, -h], [2 * h + 0.4, -h], [2 * h + 0.4, h], [h, h]].forEach((q, i) => i ? c.lineTo(...P(...q)) : c.moveTo(...P(...q))); c.closePath(); c.stroke(); const [tx, ty] = P(2.5, 0); this.text(c, s, tx, ty, up ? 90 : 0, 1.27, right ? 'right' : 'left', 'middle', 500); }
    else this.text(c, s, x + (up ? -0.35 : 0), y - (up ? 0 : 0.35), up ? 90 : 0, 1.27, right ? 'right' : 'left', 'bottom', 500);
  },
  paintLight(c, px, gold) {
    const H = this.hl, front = this.front() * H.sp.max, p = new Path2D(); H.segs.forEach((s, i) => litSegment(p, s, H.sp.d[i], front)); c.lineCap = 'round';
    c.strokeStyle = gold; c.globalAlpha = 0.25; c.lineWidth = 0.35 + 7 * px; c.stroke(p); c.globalAlpha = 1; c.lineWidth = 0.25 + 1.2 * px; c.stroke(p);
    c.globalAlpha = this.front(); c.fillStyle = c.strokeStyle = gold; for (const y of this.sh.syms) { let hit = false; for (const q of y.pins) if (q[6] === H.name) { hit = true; c.lineWidth = 0.25 + 1.2 * px; c.beginPath(); c.moveTo(q[0], q[1]); c.lineTo(q[2], q[3]); c.stroke(); c.beginPath(); c.arc(q[0], q[1], 0.35 + px, 0, 7); c.fill(); } if (hit) this.symbol(c, y, { sym: css('--sym'), line: css('--symline'), ink: css('--ink'), ink2: css('--ink2'), small: this.cam.s > 3.2, px }); }
    c.strokeStyle = gold; c.lineWidth = 0.25 + 1.2 * px; c.beginPath(); for (const y of this.sh.syms) for (const q of y.pins) if (q[6] === H.name) { c.moveTo(q[0], q[1]); c.lineTo(q[2], q[3]); } c.stroke(); c.globalAlpha = 1;
  },
  hit(x, y) {
    const tol = 5 / this.cam.s, sh = this.sh, inb = b => x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3];
    for (const s of sh.syms) if (!s.pw && s.g.length && inb(bodyOf(s, 0.4))) return { part: s.ref };
    for (const s of sh.syms) for (const p of s.pins) if (p[6] && segDist(x, y, p[0], p[1], p[2], p[3]) < tol * 0.7) return { netName: p[6], pin: p, part: s.pw ? undefined : s.ref };
    let best = null, bd = tol; for (const w of sh.wires) { const d = segDist(x, y, w[0], w[1], w[2], w[3]); if (d < bd) { bd = d; best = w; } } if (best) return { netName: best[4], wire: best };
    for (const s of sh.syms) if (inb(this.symBox(s))) return s.pw ? { netName: s.pins[0]?.[6] || s.val, sym: s } : { part: s.ref };
    for (const l of sh.labels) if (Math.abs(x - l[1]) < 8 && Math.abs(y - l[2]) < 1.4 && (l[6] || !l[4])) return { netName: l[6], label: l };
    for (const s of sh.sheets) if (inb([s.x, s.y - 3, s.x + s.w, s.y + s.h])) return { sheet: s.name };
    return {};
  },
  sheetsOf(name) { return SCH.sheets.flatMap((s, i) => s.wires.some(w => w[4] === name) || s.syms.some(y => y.pins.some(p => p[6] === name)) ? [i] : []); },
  findPart(ref) { return SCH.sheets.findIndex(s => s.syms.some(y => y.ref === ref)); },
  findNet(name) { const has = s => s.wires.some(w => w[4] === name) || s.syms.some(y => y.pins.some(p => p[6] === name)); return has(this.sh) ? S.sheet : SCH.sheets.findIndex(has); },
};
