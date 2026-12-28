// What every other file shares: the state, the colours, the camera and the geometry.
'use strict';
const B = window.BOARD, SCH = window.SCH;
const $ = (s, of = document) => of.querySelector(s), $$ = (s, of = document) => [...of.querySelectorAll(s)];
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const STILL = matchMedia('(prefers-reduced-motion: reduce)');
const FONT = '"IBM Plex Sans Condensed", "Arial Narrow", sans-serif';

/* ---- every difference between the app today and the proposal, by scene ---- */
const DIFFS = {
  route: { name: 'Routing', items: [
    ['shade', 'Clearance shading', 'Today a thin line runs round the new track only.', 'The room every other object needs is shaded while you route.'],
    ['holds', 'What holds the track', 'Today the object in the way turns red, with no figure.', 'The nearest object, its gap and the rule that asks for it.'],
    ['hatch', 'Laid and not yet laid', 'Today both look the same.', 'Hatched until you click. Solid once it is laid.'],
    ['ahead', 'Look-ahead', 'Today the last piece looks like the rest.', 'The piece after your next click is hollow.'],
    ['hud', 'Heads-up display', 'Today: layer, width and length in a note at the pointer.', 'Position, layer, width, rule and length in one place.'],
    ['gauge', 'Length gauge', 'Today the length is a number.', 'A bar with the shortest, the target and the longest.'],
  ] },
  checks: { name: 'Checks', items: [
    ['stripes', 'Marks on the copper', 'Today a dot between the two objects.', 'The objects at fault are striped, over their whole shape.'],
    ['gapdim', 'Gap drawn as a dimension', 'Today the actual gap, on the chosen one only.', 'Actual against required, drawn where it is.'],
    ['group', 'Grouped when zoomed out', 'Today every dot is drawn, one on top of another.', 'Dots that touch join up and show a count.'],
    ['why', 'The rule beside the error', 'Today a line of text in a table.', 'A picture of the rule, who set it, and a way to change it.'],
  ] },
  nets: { name: 'Nets', items: [
    ['trace', 'Whole net on hover', 'Today only the piece under the pointer is outlined.', 'The whole net is outlined, on every layer.'],
    ['mask', 'Mask or dim the rest', 'Today the rest always fades by the same amount.', 'Grey it out or fade it, as strongly as you like.'],
    ['single', 'Grey and mono layers', 'Today: All, Dim or Only.', 'Other layers can also go grey or a single tone.'],
    ['netinfo', 'Net at a glance', 'Today: name and layer.', 'Length, vias, layers, class and errors.'],
  ] },
  look: { name: 'Board', items: [
    ['flat', 'Flat copper on charcoal', 'Today: a near-black ground in dark.', 'A lighter ground, with plain layer colours on it.'],
    ['areas', 'Solid copper areas', 'Today: a thin tint of the layer.', 'Solid copper, with a clear gap round everything in it.'],
    ['square', 'Squared-off pads and corners', 'Today: pads as in their footprints, mostly rounded by 25%.', 'Square pads and corners. It changes the copper, so it is a setting of the board.'],
    ['padnames', 'Pin and net on one line', 'Today: the pin number above the net name.', 'Such as "7 : VBUS", as large as the pad allows.'],
    ['vias', 'Vias show their layers', 'Today: a grey ring with no text.', 'In copper, with the layers it joins and its net.'],
    ['netcol', 'Net colours your way', 'Today: the net colour replaces the layer colour.', 'You choose: solid, checks, stripes, an outline or a centre line, and what happens when zoomed out.'],
    ['silk', 'Quieter silkscreen', 'Today: bright yellow, over everything.', 'Thin and off-white, so it stops competing with copper.'],
    ['far', 'Lower layers sink back', 'Today: other layers keep their full hue.', 'They lose colour, and the front layer stands clear.'],
    ['refs', 'Names of the parts you choose', 'Today: all part names, or none.', 'Turn them on and off by sheet, by block, by kind or one by one.'],
    ['through', 'Current layer you can see through', 'Today: lower layers show only through the tint of an area.', 'Turn on See through, and set how clear the current layer is. Or show one layer alone.'],
  ] },
  solid: { name: '3D', items: [
    ['room3', 'Paler backdrop', 'Today: the dark ground of the window.', 'A soft grey, so dark parts and edges stand out.'],
    ['mask3', 'Copper shows through the mask', 'Today: tracks are only slightly lighter than the mask.', 'Tracks and copper areas read clearly under the mask.'],
    ['gold3', 'Bright gold pads', 'Today: a flat ochre.', 'A clear gold finish that catches the light.'],
    ['silk3', 'References on the board', 'Today: only what is on the silkscreen layer.', 'White references beside the parts, as they will be printed.'],
  ] },
  sheet: { name: 'Schematic', items: [
    ['squiggle', 'Errors on the drawing', 'Today: a dot by the pin.', 'A wavy underline. Point at it to read what is wrong.'],
    ['bridge', 'Wires that cross', 'Today: a plain cross, told apart by the missing dot.', 'One wire hops over the other.'],
    ['netsch', 'Net on hover, across sheets', 'Today only the piece of wire under the pointer.', 'The whole net, and which other sheets it is on.'],
    ['fade', 'The rest fades', 'Today a lit net glows over the full drawing.', 'Everything else fades back, so the net needs no glow.'],
    ['xref', 'Where a label goes', 'Today: the name of the net.', 'The sheet and square it carries on in.'],
    ['rulesch', 'Rules on the wire', 'Today net classes are only in Board setup.', 'A flag on the wire shows its class and figures.'],
    ['power', 'Power stands out', 'Today power is drawn like every other wire.', 'Supply and ground have their own colours. Turn it off and they look like any wire.'],
  ] },
  rules: { name: 'Rules', items: [
    ['beside', 'Rules beside the board', 'Today a window covers the board.', 'A panel. The board lights up what each rule covers.'],
    ['matrix', 'Clearance grid you can type in', 'Today: read only, and custom rules are left out.', 'Every pair of classes, or of objects, in one grid.'],
    ['chain', 'What applies here', 'Today you work it out from four pages.', 'Click two objects to see every rule and which one wins.'],
  ] },
  settings: { name: 'Settings', items: [
    ['pics', 'A picture of what you change', 'Today: words and figures only.', 'A live drawing beside every group of settings.'],
    ['tiles', 'Choices you can see', 'Today: a row of words.', 'Each choice is drawn.'],
    ['ondraw', 'Figures on the drawing', 'Today: a list of boxes.', 'Type a figure where the dimension is.'],
    ['onewin', 'One window', 'Today: Settings and Board setup are apart.', 'One list, split into this computer and this board.'],
  ] },
};
const S = { scene: 'route', mode: 'next', wipe: 0.5, theme: 'dark', on: new Set(Object.values(DIFFS).flatMap(d => d.items.map(i => i[0]))), layer: 0, sheet: 2 };
/** Whether a difference is drawn on this side of the picture. */
const has = (side, id) => side === 'next' && S.on.has(id);

/* ---- colours: the first list is the app's own, the second is the proposal ---- */
const COLOURS = {
  today: {
    dark: { ground: '#121418', board: '#060709', ink: '#edeef0', faint: '#90949a', ring: '#b4b9bf', via: '#7d838a', hole: '#060709', gold: '#f0b93a', err: '#ff7f6b', warn: '#f0a552', silk: '#ffe34d', copper: ['#f5211d', '#18c964', '#9d5cff', '#12c4e8', '#f03fb4', '#b5cc18', '#f58a1f', '#2f62ff'] },
    light: { ground: '#fbfcfe', board: '#ffffff', ink: '#16181c', faint: '#6a7078', ring: '#7b828a', via: '#a2a9b1', hole: '#ffffff', gold: '#d99a00', err: '#c8321c', warn: '#9a4b00', silk: '#8a6d00', copper: ['#d3261c', '#0a8140', '#7a35d0', '#007f9e', '#ba2a80', '#667800', '#b85200', '#1450d2'] },
  },
  next: {
    dark: { ground: '#4b4c4f', board: '#2e2f32', hole: '#1d1e20', copper: ['#ea3427', '#2fae62', '#9a74ee', '#2fb0cd', '#dd57a8', '#a9b832', '#e58a35', '#3a68f0'], silk: '#d6d5cb', label: '#f3e27a' },
    light: { ground: '#dfe2e6', board: '#ffffff', hole: '#ffffff', copper: ['#d92e22', '#1f8a4c', '#7c4fd2', '#1587a3', '#bb3c88', '#717f14', '#bd6416', '#2350d6'], silk: '#7c8088', label: '#5a4500' },
  },
};
const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
const hex = c => '#' + c.map(v => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0')).join('');
const mix = (a, b, k) => { const p = rgb(a), q = rgb(b); return hex(p.map((v, i) => v + (q[i] - v) * k)); };
const grey = h => { const [r, g, b] = rgb(h), l = 0.3 * r + 0.59 * g + 0.11 * b; return hex([l, l, l]); };
const alpha = (h, a) => { const [r, g, b] = rgb(h); return `rgb(${r} ${g} ${b} / ${a})`; };
const css = n => getComputedStyle(document.documentElement).getPropertyValue(n).trim();

/* ---- names ---- */
const plainName = s => String(s).replace(/\{slash\}/g, '/').replace(/[~_^]\{([^}]*)\}/g, '$1');
const netName = i => { const n = B.nets[i]; return n ? plainName(n.replace(/^\/[^/]*\//, '').replace(/^\//, '')).replace(/^unconnected-\((\w+)-(?:.*-)?Pad(\w+)\)$/, '$1 pin $2') : 'No net'; };
const className = net => B.assign[B.nets[net]] || 'Default';
const classOf = net => B.classes.find(c => c.name === className(net));
/** The gap two nets keep: the larger of their classes' clearances, as the app's own rules ask. */
const clearance = (a, b) => Math.max(classOf(a).clearance, classOf(b).clearance);
const mm = (v, d = 2) => v.toFixed(d) + ' mm';

/* ---- a view that pans and zooms, in millimetres ---- */
class Camera {
  constructor() { this.x = this.y = 0; this.s = 10; this.w = this.h = 100; this.dpr = 1; }
  look([x0, y0, x1, y1], pad = 24) { this.x = (x0 + x1) / 2; this.y = (y0 + y1) / 2; this.s = clamp(Math.min((this.w - pad * 2) / (x1 - x0), (this.h - pad * 2) / (y1 - y0)), 1.5, 400); }
  world(px, py) { return [(px - this.w / 2) / this.s + this.x, (py - this.h / 2) / this.s + this.y]; }
  screen(x, y) { return [(x - this.x) * this.s + this.w / 2, (y - this.y) * this.s + this.h / 2]; }
  zoomAt(px, py, k) { const [x, y] = this.world(px, py); this.s = clamp(this.s * k, 2, 400); this.x = x - (px - this.w / 2) / this.s; this.y = y - (py - this.h / 2) / this.s; }
  apply(c) { const d = this.dpr * this.s; c.setTransform(d, 0, 0, d, this.dpr * (this.w / 2 - this.x * this.s), this.dpr * (this.h / 2 - this.y * this.s)); }
  get key() { return [this.x, this.y, this.s, this.w, this.h, this.dpr].map(v => v.toFixed(3)).join(); }
  sees(x, y, r = 0) { const [a, b] = this.screen(x, y), k = r * this.s; return a > -k && b > -k && a < this.w + k && b < this.h + k; }
}

/* ---- geometry: a shape is a point, a line or a polygon, grown by a radius ---- */
function onLine(px, py, x1, y1, x2, y2) { const dx = x2 - x1, dy = y2 - y1, l = dx * dx + dy * dy, t = l ? clamp(((px - x1) * dx + (py - y1) * dy) / l, 0, 1) : 0; return [x1 + t * dx, y1 + t * dy]; }
const lineDist = (px, py, ...l) => { const [x, y] = onLine(px, py, ...l); return Math.hypot(px - x, py - y); };
function edgesOf(s) { const p = s.pts, n = p.length; return n === 1 ? [[...p[0], ...p[0]]] : n === 2 ? [[...p[0], ...p[1]]] : p.map((q, i) => [...q, ...p[(i + 1) % n]]); }
function inside(x, y, pts) { let on = false; for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) { const [a, b] = pts[i], [c, d] = pts[j]; if (b > y !== d > y && x < (c - a) * (y - b) / (d - b) + a) on = !on; } return on; }
const shapeDist = (x, y, s) => s.pts.length > 2 && inside(x, y, s.pts) ? -s.r : Math.min(...edgesOf(s).map(e => lineDist(x, y, ...e))) - s.r;
/** The smallest gap between two shapes, and the two points it lies between. */
function gapBetween(a, b) {
  let best = [1e9];
  for (const e of edgesOf(a)) for (const f of edgesOf(b)) for (const [p, q] of [[e.slice(0, 2), onLine(e[0], e[1], ...f)], [e.slice(2), onLine(e[2], e[3], ...f)], [onLine(f[0], f[1], ...e), f.slice(0, 2)], [onLine(f[2], f[3], ...e), f.slice(2)]]) { const d = Math.hypot(p[0] - q[0], p[1] - q[1]); if (d < best[0] - 1e-6) best = [d, p, q]; }
  const [d, p, q] = best, u = d ? [(q[0] - p[0]) / d, (q[1] - p[1]) / d] : [0, 0];
  return { gap: d - a.r - b.r, from: [p[0] + u[0] * a.r, p[1] + u[1] * a.r], to: [q[0] - u[0] * b.r, q[1] - u[1] * b.r] };
}
function padShape(q, square) {
  const turn = (x, y) => { const a = -q.a * Math.PI / 180, c = Math.cos(a), s = Math.sin(a); return [q.x + x * c - y * s, q.y + x * s + y * c]; };
  if (q.poly) { const p = q.poly.reduce((a, b) => a.length > b.length ? a : b), pts = []; for (let i = 0; i < p.length; i += 2) pts.push(turn(p[i], p[i + 1])); return { pts, r: 0 }; }
  if (q.sh === 'circle') return { pts: [[q.x, q.y]], r: q.w / 2 };
  const least = Math.min(q.w, q.h);
  if (q.sh === 'oval') { const l = (Math.max(q.w, q.h) - least) / 2, [x, y] = q.w > q.h ? [l, 0] : [0, l]; return { pts: [turn(-x, -y), turn(x, y)], r: least / 2 }; }
  const r = q.sh === 'roundrect' && !square ? least * (q.rr || 0.25) : 0, w = q.w / 2 - r, h = q.h / 2 - r;
  return { pts: [[-w, -h], [w, -h], [w, h], [-w, h]].map(p => turn(...p)), r };
}
