// Signal view: the USB pair, unrolled. Lengths, widths and gaps are measured from the board.
// Impedance is a closed-form estimate (IPC-2141 style), not a field solution.
'use strict';
const signals = {
  data: null,
  zdiff(w, s, l) {
    const cu = B.stackup.filter(x => x.type === 'copper'), idx = B.stackup.indexOf(cu[l]), diel = B.stackup[l === 0 ? idx + 1 : idx - 1], h = diel.t, er = diel.er, t = 0.035;
    const z0 = 87 / Math.sqrt(er + 1.41) * Math.log(5.98 * h / (0.8 * w + t)); return 2 * z0 * (1 - 0.48 * Math.exp(-0.96 * s / h));
  },
  // Shortest path along one net between two pads, as ordered segments.
  path(net, from, to) {
    const T = B.tracks.filter(t => t[6] === net), V = B.vias.filter(v => v[4] === net), k = (x, y, l) => `${Math.round(x * 100)},${Math.round(y * 100)},${l}`, adj = new Map(), P = new Map();
    const node = (x, y, l) => { const q = k(x, y, l); if (!adj.has(q)) { adj.set(q, []); P.set(q, [x, y, l]); } return q; }, link = (a, b, w, s) => { adj.get(a).push([b, w, s]); adj.get(b).push([a, w, s]); };
    for (const t of T) link(node(t[0], t[1], t[5]), node(t[2], t[3], t[5]), Math.hypot(t[2] - t[0], t[3] - t[1]), t);
    // Tracks may end part-way along another track, or anywhere inside a pad or via.
    const all = [...P]; for (const t of T) for (const [q, p] of all) if (p[2] === t[5]) { const a = k(t[0], t[1], t[5]), b = k(t[2], t[3], t[5]); if (q !== a && q !== b && segDist(p[0], p[1], t[0], t[1], t[2], t[3]) < t[4] / 2) { link(q, a, Math.hypot(p[0] - t[0], p[1] - t[1]), [p[0], p[1], t[0], t[1], t[4], t[5], net]); link(q, b, Math.hypot(p[0] - t[2], p[1] - t[3]), [p[0], p[1], t[2], t[3], t[4], t[5], net]); } }
    const join = (hit, extra) => { const n = [...P].filter(([, p]) => hit(p)).map(e => e[0]); for (const q of n) for (const r of n) if (q < r) link(q, r, extra, null); return n; };
    for (const v of V) join(p => Math.hypot(p[0] - v[0], p[1] - v[1]) < v[2] / 2, 1.5);
    const pads = B.parts.flatMap(p => p.pads.filter(q => q.net === net).map(q => ({ p, q }))), ends = new Map(); for (const { p, q } of pads) { const n = join(a => onLayer(q, a[2]) && board.padHit(a[0], a[1], q, 0.02), 0.01), key = p.ref; ends.set(key, [...(ends.get(key) || []), ...n]); }
    const src = ends.get(from) || [], dst = new Set(ends.get(to) || []), dist = new Map(src.map(q => [q, 0])), prev = new Map(), open = new Set(src);
    while (open.size) { let u = null; for (const q of open) if (u === null || dist.get(q) < dist.get(u)) u = q; open.delete(u); if (dst.has(u)) { const segs = []; for (let q = u; prev.has(q); q = prev.get(q)[0]) { const [r, s] = prev.get(q); if (s) segs.unshift({ a: P.get(r), b: P.get(q), w: s[4], l: s[5] }); else if (P.get(r)[2] !== P.get(q)[2]) segs.unshift({ via: P.get(q) }); } return segs; } for (const [v, w, s] of adj.get(u)) { const d = dist.get(u) + w; if (d < (dist.get(v) ?? Infinity)) { dist.set(v, d); prev.set(v, [u, s]); open.add(v); } } }
    return [];
  },
  build() {
    if (this.data) return this.data; const P = netIndex('/Debugger/D+'), M = netIndex('/Debugger/D-'), a = this.path(P, 'J3', 'U5'), b = this.path(M, 'J3', 'U5'), len = p => p.reduce((t, s) => t + (s.via ? 0 : Math.hypot(s.b[0] - s.a[0], s.b[1] - s.a[1])), 0);
    const mt = B.tracks.filter(t => t[6] === M), pts = []; let d = 0, vias = 0;
    for (const s of a) { if (s.via) { vias++; continue; } const L = Math.hypot(s.b[0] - s.a[0], s.b[1] - s.a[1]), n = Math.max(1, Math.ceil(L / 0.1)); for (let i = 0; i <= n; i++) { const x = s.a[0] + (s.b[0] - s.a[0]) * i / n, y = s.a[1] + (s.b[1] - s.a[1]) * i / n; let gap = Infinity; for (const t of mt) if (t[5] === s.l) gap = Math.min(gap, segDist(x, y, t[0], t[1], t[2], t[3]) - t[4] / 2 - s.w / 2); pts.push({ d: d + L * i / n, x, y, l: s.l, w: s.w, gap, z: this.zdiff(s.w, Math.max(0.05, gap), s.l) }); } d += L; }
    const la = len(a), lb = len(b), er = B.stackup.find(s => s.type !== 'copper' && s.er).er, eff = (er + 1) / 2 + (er - 1) / 2 / Math.sqrt(1 + 12 * 0.1 / 0.125), ps = Math.sqrt(eff) / 0.299792458;
    return this.data = { P, M, a, b, la, lb, pts, vias, ps, out: pts.filter(p => p.z < 81 || p.z > 99).length / Math.max(1, pts.length) };
  },
  render() {
    const D = this.build(), el = $('#sigBody'), skew = Math.abs(D.la - D.lb), W = 960, H = 250, L = 48, R = 12, T = 14, Bm = 30, lo = 60, hi = 150, X = v => L + v / D.la * (W - L - R), Y = v => T + (hi - clamp(v, lo, hi)) / (hi - lo) * (H - T - Bm);
    const line = D.pts.map((p, i) => `${i ? 'L' : 'M'}${X(p.d).toFixed(1)} ${Y(p.z).toFixed(1)}`).join(''), ticks = []; for (let i = 0; i <= D.la; i += 2) ticks.push(i);
    const runs = []; D.pts.forEach(p => { const r = runs[runs.length - 1]; if (r && r.l === p.l && r.w === p.w) r.b = p.d; else runs.push({ l: p.l, w: p.w, a: p.d, b: p.d }); });
    el.innerHTML = `<div class="sig">
      <div><h2>USB data pair, connector to debugger</h2><p class="lede">D+ in gold and D− in white, from J3 to U5. Move along the plot to see where you are on the board.</p></div>
      <div class="facts"><div><span>D+ length</span><b>${fmtU(D.la)}</b></div><div><span>D− length</span><b>${fmtU(D.lb)}</b></div><div><span>Skew</span><b>${(skew * D.ps).toFixed(1)} ps</b></div><div><span>Delay</span><b>${(D.la * D.ps).toFixed(0)} ps</b></div><div><span>Layer changes</span><b>${D.vias}</b></div><div class="${D.out > 0.1 ? 'bad' : ''}"><span>Outside 90 Ω ± 10%</span><b>${Math.round(D.out * 100)}% of length</b></div></div>
      <div class="map"><canvas id="sigMap" aria-label="Board with the USB pair highlighted"></canvas></div>
      <figure><figcaption>Estimated differential impedance along D+</figcaption>
      <svg class="plot" id="sigPlot" viewBox="0 0 ${W} ${H + 34}" role="img" aria-label="Impedance along the pair. ${Math.round(D.out * 100)} percent of the length is outside 81 to 99 ohms.">
        <rect x="${L}" y="${Y(99)}" width="${W - L - R}" height="${Y(81) - Y(99)}" fill="var(--ok)" opacity=".16"/>
        ${[60, 90, 120, 150].map(v => `<line x1="${L}" x2="${W - R}" y1="${Y(v)}" y2="${Y(v)}" stroke="var(--line)"/><text x="${L - 8}" y="${Y(v) + 4}" text-anchor="end">${v} Ω</text>`).join('')}
        ${ticks.map(v => `<text x="${X(v)}" y="${H - 8}" text-anchor="middle">${v}${v === ticks[ticks.length - 1] ? ' mm' : ''}</text>`).join('')}
        <path d="${line}" fill="none" stroke="var(--gold-text)" stroke-width="2.2" stroke-linejoin="round"/>
        ${runs.map(r => `<rect x="${X(r.a)}" y="${H + 14 - r.w * 40}" width="${Math.max(1, X(r.b) - X(r.a))}" height="${r.w * 80}" fill="${lc(r.l)}"/>`).join('')}
        <g id="sigCur" hidden><line y1="${T}" y2="${H + 26}" stroke="var(--ink)"/><circle r="4.500" fill="var(--gold)" stroke="var(--ground)" stroke-width="2"/><text y="${T + 2}" fill="var(--ink)" style="font-weight:600"></text></g>
      </svg></figure>
      <p class="note">The lengths, widths and gaps are measured from this board. The impedance is a textbook formula applied point by point; it ignores vias, pads and breaks in the ground plane. The product would use a field solver here, then add eye diagrams from the parts' IBIS models.</p></div>`;
    const cv = $('#sigMap'), cam = this.cam = new Camera(cv, (() => { const xs = [...D.a, ...D.b].filter(s => !s.via).flatMap(s => [s.a, s.b]); return [Math.min(...xs.map(p => p[0])) - 1, Math.min(...xs.map(p => p[1])) - 1, Math.max(...xs.map(p => p[0])) + 1, Math.max(...xs.map(p => p[1])) + 1]; })(), 12); cam.resize(); this.map();
    const svg = $('#sigPlot'), cur = $('#sigCur'), move = e => { const r = svg.getBoundingClientRect(), d = clamp(((e.clientX - r.left) / r.width * W - L) / (W - L - R), 0, 1) * D.la, p = D.pts.reduce((m, q) => Math.abs(q.d - d) < Math.abs(m.d - d) ? q : m), x = X(p.d); cur.removeAttribute('hidden'); cur.children[0].setAttribute('x1', x); cur.children[0].setAttribute('x2', x); cur.children[1].setAttribute('cx', x); cur.children[1].setAttribute('cy', Y(p.z)); const t = cur.children[2], right = x > W * 0.6; t.setAttribute('x', x + (right ? -10 : 10)); t.setAttribute('text-anchor', right ? 'end' : 'start'); t.textContent = `${p.z.toFixed(0)} Ω, ${B.layers[p.l]}, ${fmtU(p.w)} wide, ${isFinite(p.gap) && p.gap < 3 ? fmtU(p.gap) + ' gap' : 'no neighbour'}`; this.map(p); };
    svg.addEventListener('pointermove', move); svg.addEventListener('pointerleave', () => { cur.setAttribute('hidden', ''); this.map(); });
  },
  map(at) {
    const cam = this.cam, c = cam.ctx, D = this.data; if (!cam.w) return; c.setTransform(1, 0, 0, 1, 0, 0); c.fillStyle = css('--ground'); c.fillRect(0, 0, c.canvas.width, c.canvas.height); cam.apply(); const out = outlinePath(); c.fillStyle = css('--board'); c.fill(out);
    board.paintLayer(c, 7, lc(7), 0, 0.12); board.paintLayer(c, 0, lc(0), 0, 0.28); c.globalAlpha = 1; for (const n of [D.P, D.M]) for (const l of [7, 0]) board.paintNetLayer(c, n, l, n === D.P ? css('--gold') : css('--ink'), 1);
    c.strokeStyle = css('--ink2'); c.lineWidth = 1 / cam.s; c.stroke(out); c.fillStyle = css('--ink'); board.cam.fx = 1; for (const r of ['J3', 'U3', 'U5']) { const p = partByRef.get(r); board.text(c, r, r === 'J3' ? 123.900 : p.x, r === 'U3' ? p.y - 1.5 : r === 'J3' ? p.y : p.box[3] - 1, 0, 0.8, 'center', 600); }
    if (at) { c.strokeStyle = css('--gold'); c.lineWidth = 2.5 / cam.s; c.beginPath(); c.arc(at.x, at.y, 9 / cam.s, 0, 7); c.stroke(); }
  },
};
