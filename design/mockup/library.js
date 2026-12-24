// The part browser: every library in one list, with the symbol, the footprint and the 3D model of a part side
// by side. It opens as a window, or stays beside the board as a panel.
'use strict';

/* ---- what the browser can show ---- */
const withBox = p => { const keep = B.parts; B.parts = [p]; board.boxes(); B.parts = keep; return p; };
const fpShort = n => n.replace(/^.*:/, '').replace(/_\d{4}Metric/, '').replace(/_(P[\d.]+mm|EP[\d.x]+mm|[\d.]+x[\d.]+mm|1EP|ThermalVias|Vertical|Horizontal|ClockwisePinNumbering|LayoutBorder3x4y|TopMnt)/g, '').replace(/-1EP/, '').replace(/_/g, ' ');
const padNames = p => new Set(p.pads.map(q => q.n).filter(Boolean));
const FPS = new Map(Object.entries(LIB.fps).map(([n, f]) => [n, { name: n, desc: f.desc, model: f.m ? f.k : null, p: withBox({ pads: f.pads, g: f.g, x: 0, y: 0, r: 0, s: 0 }) }]));
const ZIPPED = 'Regulator_Switching:TPS54302'; // held back to show what an import does
const libEntry = q => ({ id: q.id, name: q.id.split(':')[1], from: q.id.split(':')[0], src: 'kicad', cat: q.cat, desc: q.desc, keys: q.keys, ds: q.ds, pre: q.pre, np: q.np, units: q.units, sym: { g: q.g, pins: q.pins, txt: [], pw: 0 }, hid: q.hid, fps: q.fp.map(n => FPS.get(n)) });
const LIBRARY = LIB.parts.filter(q => q.id !== ZIPPED).map(libEntry);
const fromProject = () => bomRows().map(g => {
  const p = g.refs.map(r => partByRef.get(r)).find(q => !q.s) || partByRef.get(g.refs[0]), y = symOf(p.like || p.ref); if (!y || !p.pads.length) return null;
  return { id: 'project:' + g.refs[0], name: g.val, from: 'This project', src: 'project', cat: '', desc: g.about || '', keys: g.refs.join(' '), ds: /^http/.test(y.ds) ? y.ds : '', pre: p.ref.match(/^\D+/)[0], np: y.pins.length, units: 1, sym: { ...y, txt: [], box: null }, refs: g.refs, like: p.ref, fps: [{ name: p.fp, desc: '', model: p.s ? null : 'ref:' + p.ref, p }] };
}).filter(Boolean);
let MINE_PARTS = [], RECENT = [], STARS = new Set(store('via-stars') || []);
const everything = () => [...MINE_PARTS, ...LIBRARY];
const PLACES = { all: 'All parts', project: 'In this project', recent: 'Placed lately', stars: 'Starred', mine: 'My parts' };
const inPlace = k => k === 'project' ? fromProject() : k === 'recent' ? RECENT : k === 'stars' ? [...everything(), ...fromProject()].filter(e => STARS.has(e.id)) : k === 'mine' ? MINE_PARTS : k in PLACES ? everything() : everything().filter(e => e.cat === k);
const CATS = [...new Set(LIB.parts.map(q => q.cat))].sort();

/* ---- search: every word has to be somewhere, and a hit in the name counts most ---- */
const hayOf = e => e.hay ||= [e.name, e.desc, e.keys, e.from, e.cat, ...e.fps.map(f => f.name)].join(' ').toLowerCase();
const words = () => $('#pbFind').value.toLowerCase().split(/\s+/).filter(Boolean);
const rank = (e, ws) => { const n = e.name.toLowerCase(); return ws.reduce((s, w) => s + (n === w ? 0 : n.startsWith(w) ? 1 : n.includes(w) ? 2 : 4), 0); };
function found(list, ws = words()) { const hits = list.filter(e => ws.every(w => hayOf(e).includes(w))); return ws.length ? hits.map(e => [rank(e, ws), e]).sort((a, b) => a[0] - b[0]).map(q => q[1]) : hits; }

/* ---- state ---- */
const PB = { place: 'all', at: null, fp: new Map(), pin: null, got: null, docked: false };
const entry = () => PB.got || PB.list?.find(e => e.id === PB.at);
const chosen = e => e.fps[Math.min(PB.fp.get(e.id) || 0, e.fps.length - 1)];
// Supply pins are often drawn on top of each other, with one shown. Pointing at that one means all of them.
function stacked(e, n) {
  const hid = e.hid || [], at = e.sym.pins.find(q => q[10] === n) || hid.find(h => h[2] === n), same = q => at && q[0] === at[0] && q[1] === at[1];
  return new Set([n, ...e.sym.pins.filter(same).map(q => q[10]), ...hid.filter(same).map(h => h[2])]);
}
const pinName = (e, n) => { const q = e.sym.pins.find(q => q[10] === n)?.[9] ?? e.hid?.find(h => h[2] === n)?.[3]; return q === undefined ? null : namePlain(q === '~' ? '' : q); };

/* ---- checks: pins against pads, and the model's legs against the pads ---- */
function partChecks(e, f) {
  const pins = new Set([...e.sym.pins.map(q => q[10]), ...(e.hid || []).map(h => h[2])]), pads = padNames(f.p), noPad = [...pins].filter(n => !pads.has(n)), noPin = [...pads].filter(n => !pins.has(n) && !/^(MP|SH|S\d*)$/.test(n)), out = [], list = a => a.slice(0, 4).join(', ') + (a.length > 4 ? ` and ${a.length - 4} more` : '');
  if (noPad.length) out.push({ bad: true, t: `${noPad.length === 1 ? 'Pin' : 'Pins'} ${list(noPad)} ${noPad.length === 1 ? 'has' : 'have'} no pad on this footprint.` });
  else if (noPin.length && e.src !== 'project') out.push({ note: true, t: `${noPin.length === 1 ? 'Pad' : 'Pads'} ${list(noPin)} ${noPin.length === 1 ? 'has' : 'have'} no pin on the symbol, so nothing will connect there.` });
  else out.push({ t: `${pins.size === 2 ? "Both" : `All ${pins.size}`} pins have a pad.` });
  const m = f.model && stage.legs(f); if (!f.model) out.push({ note: true, t: 'There is no 3D model for this footprint.' });
  else if (m) {
    const more = m.on < m.of && [90, 180, 270].some(t => (stage.legs(f, (f.turn || 0) + t)?.on || 0) > m.on);
    out.push(m.on === m.of ? { t: 'The 3D model’s legs sit on the pads.' } : more ? { bad: true, fix: true, t: `The 3D model is turned. ${m.of - m.on} of ${m.of} pads have no leg on them.` } : { note: true, t: m.on ? `The 3D model reaches ${m.on} of ${m.of} pads.` : 'The 3D model does not reach its pads.' });
  }
  return out;
}

/* ---- the list ---- */
function thumbs() { for (const cv of $$('#pbList canvas')) { if (cv.done) continue; const e = PB.list.find(e => e.id === cv.dataset.of); if (e) { drawFp(cv, chosen(e).p, null, true); cv.done = true; } } }
const lit = (t, ws) => ws.reduce((h, w) => { const i = h.toLowerCase().indexOf(w); return i < 0 || h.includes('<') || /[&]/.test(h) ? h : `${h.slice(0, i)}<mark>${h.slice(i, i + w.length)}</mark>${h.slice(i + w.length)}`; }, esc(t));
function pbList() {
  const ws = words(); PB.list = found(inPlace(PB.place), ws); if (!PB.list.some(e => e.id === PB.at)) PB.at = PB.list[0]?.id ?? null;
  const say0 = { recent: 'Parts you place are listed here.', stars: 'Star a part to keep it here.', mine: 'Parts you import or draw are kept here. Drop a zip from a part site anywhere on this window.' }[PB.place];
  $('#pbList').innerHTML = PB.list.map(e => `<button class="pt" role="option" data-pb="at" data-id="${esc(e.id)}" aria-selected="${e.id === PB.at && !PB.got}"><canvas data-of="${esc(e.id)}" width="68" height="68"></canvas><span><b>${lit(e.name, ws)}</b><small>${esc(e.refs ? e.refs.join(', ') : e.desc)}</small></span><i>${esc(fpShort(chosen(e).name))}</i></button>`).join('') || `<p class="none">${ws.length ? `Nothing here matches “${esc($('#pbFind').value)}”.${PB.place !== 'all' ? ' <button class="link" data-pb="place" data-id="all">Search all parts</button>' : ''}` : say0 || 'Nothing here.'}</p>`;
  const nav = (k, t) => { const n = found(inPlace(k), ws).length; return `<button class="row" data-pb="place" data-id="${esc(k)}" ${k === PB.place ? 'aria-current="true"' : ''} ${n ? '' : 'data-empty'}><span>${esc(t)}</span><small>${n || ''}</small></button>`; };
  $('#pbNav').innerHTML = Object.entries(PLACES).map(q => nav(...q)).join('') + '<h3>Kind</h3>' + CATS.map(c => nav(c, c)).join('');
  $('#pbKind').innerHTML = [...Object.entries(PLACES), ...CATS.map(c => [c, c])].map(([k, t]) => `<option value="${esc(k)}" ${k === PB.place ? 'selected' : ''}>${esc(t)}</option>`).join('');
  thumbs(); pbShow();
}

/* ---- one part ---- */
function pbShow() {
  const e = entry(), el = $('#pbShow'); PB.pin = null; el.classList.toggle('empty', !e); if (!e) return; const f = chosen(e), got = !!PB.got, b = f.p.box;
  $('#pbName').innerHTML = `<h2>${esc(e.name)}</h2><p>${esc(e.desc || 'No description')}</p>`; const st = $('#pbStar'); st.hidden = got; st.setAttribute('aria-pressed', STARS.has(e.id));
  $('#pbZip').hidden = !got; if (got) $('#pbZip').innerHTML = `<b>TPS54302.zip</b> holds a symbol, a footprint and a 3D model. Look them over, then add the part.`;
  const box = $('#pbFps'); box.innerHTML = e.fps.map((q, i) => `<option value="${i}" ${q === f ? 'selected' : ''}>${esc(q.name.replace(/^.*:/, ''))}</option>`).join(''); box.disabled = e.fps.length < 2;
  $('#pbSize').textContent = `${fmt(b[2] - b[0], 2)} × ${fmtU(b[3] - b[1], 2)}`; $('#pbFrom').textContent = got ? 'My parts' : e.from.replace(/_/g, ' ');
  $('#pbGo').innerHTML = `${e.ds ? `<a class="btn" href="${esc(e.ds)}" target="_blank" rel="noopener noreferrer">Datasheet</a>` : ''}${got ? '<button class="btn" data-pb="drop">Cancel</button><button class="btn main" data-pb="keep">Add to my parts</button>' : `<button class="btn main" data-pb="go">${schActive() ? 'Place in the schematic' : 'Place on the board'}</button>`}`;
  pbPaint(); stage.show(f); pbChecks();
}
function pbChecks() { const e = entry(); if (!e) return; $('#pbChecks').innerHTML = partChecks(e, chosen(e)).map(c => `<li class="${c.bad ? 'bad' : c.note ? 'note' : ''}"><span>${c.t}</span>${c.fix ? '<button class="btn" data-pb="fix">Turn it to fit</button>' : ''}</li>`).join(''); }

/* ---- drawing the symbol and the footprint, with one pin lit in both ---- */
function sharp(cv) { const d = Math.min(devicePixelRatio || 1, 2), w = cv.clientWidth, h = cv.clientHeight; cv.width = w * d; cv.height = h * d; return [cv.getContext('2d'), w, h, d]; }
function drawFp(cv, p, pin, small) {
  const [c, w, h, d] = sharp(cv), b = p.box, pad = small ? 4 : 26, s = Math.min((w - pad) / (b[2] - b[0]), (h - pad) / (b[3] - b[1])), at = c => c.setTransform(d * s, 0, 0, d * s, d * (w / 2 - (b[0] + b[2]) / 2 * s), d * (h / 2 - (b[1] + b[3]) / 2 * s)); if (!w) return;
  if (!small) { const fx = board.hl; board.hl = null; const gx = (b[2] - b[0]) * 0.06, gy = (b[3] - b[1]) * 0.17; preview({ ...p, box: [b[0] - gx, b[1] - gy, b[2] + gx, b[3] + gy] }, cv); board.hl = fx; if (pin !== null) { c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = 0.62; c.fillStyle = css('--ground'); c.fillRect(0, 0, cv.width, cv.height); c.restore(); c.globalAlpha = 1; c.fillStyle = css('--gold'); for (const q of p.pads) if (pin.has(q.n) && q.l !== -2) { const P = new Path2D(); addPad(P, q); c.fill(P); if (q.d) { c.fillStyle = css('--ground'); c.beginPath(); c.arc(q.x, q.y, Math.min(...q.d) / 2, 0, 7); c.fill(); c.fillStyle = css('--gold'); } } } return; }
  at(c); for (const q of p.pads) { if (q.l === -2) continue; const P = new Path2D(); addPad(P, q); c.fillStyle = q.l === -1 ? css('--gold') : lc(0); c.fill(P); } c.strokeStyle = css('--ink3'); c.lineWidth = 1 / s; for (const g of p.g) if (g[0][1] === 'f' && g[1] === 'l') { c.beginPath(); c.moveTo(g[3], g[4]); for (let i = 5; i < g.length; i += 2) c.lineTo(g[i], g[i + 1]); c.stroke(); }
}
function drawSym(cv, y, pin) {
  const [c, w, h, d] = sharp(cv), q = schem.symBox(y), s = Math.min((w - 44) / (q[2] - q[0]), (h - 44) / (q[3] - q[1]), 16); if (!w) return; c.setTransform(d * s, 0, 0, d * s, d * (w / 2 - (q[0] + q[2]) / 2 * s), d * (h / 2 - (q[1] + q[3]) / 2 * s)); c.lineCap = c.lineJoin = 'round';
  const k = { sym: css('--sym'), line: css('--symline'), ink: css('--ink'), ink2: css('--ink2'), small: s > 2.6, px: 1 / s }; if (pin !== null) c.globalAlpha = 0.45; schem.symbol(c, y, k); c.globalAlpha = 1;
  if (pin !== null) { const gold = css('--gold'), on = y.pins.filter(p => pin.has(p[10])); schem.symbol(c, { g: [], pins: on, txt: [] }, { ...k, line: gold, ink: css('--ink'), ink2: gold, px: 2.4 / s }); c.fillStyle = gold; for (const p of on) { c.beginPath(); c.arc(p[0], p[1], 3.4 / s, 0, 7); c.fill(); } }
}
function pbPaint() { const e = entry(); if (!e) return; const on = PB.pin === null ? null : stacked(e, PB.pin); drawSym($('#pbSym'), e.sym, on); drawFp($('#pbFp'), chosen(e).p, on); $('#pbPin').textContent = PB.pin === null ? '' : `${chosen(e).p.pads.some(q => q.n === PB.pin) ? '' : 'No pad for '}${pinName(e, PB.pin) === null ? `Pad ${PB.pin}, not on the symbol` : `${on.size > 1 ? 'Pins' : 'Pin'} ${[...on].sort(byName).join(', ')}${pinName(e, PB.pin) ? ': ' + pinName(e, PB.pin) : ''}`}`; stage.light(on); }
function lightPin(n) { if (n === PB.pin) return; PB.pin = n; pbPaint(); }
const pointIn = (cv, ev) => { const r = cv.getBoundingClientRect(), d = cv.width / r.width, q = cv.getContext('2d').getTransform().inverse().transformPoint({ x: (ev.clientX - r.left) * d, y: (ev.clientY - r.top) * d }); return [q.x, q.y]; };
function padAt(p, x, y) { let hit = null, area = 1e9; for (const q of p.pads) { if (!q.n || q.l === -2) continue; const a = q.a * Math.PI / 180, dx = x - q.x, dy = y - q.y, u = dx * Math.cos(a) - dy * Math.sin(a), v = dx * Math.sin(a) + dy * Math.cos(a); if (Math.abs(u) <= q.w / 2 && Math.abs(v) <= q.h / 2 && q.w * q.h < area) { hit = q.n; area = q.w * q.h; } } return hit; }
function pinAt(y, x, v) { let hit = null, best = 1.27; for (const p of y.pins) { const m = segDist(x, v, p[0], p[1], p[2], p[3]); if (m < best) { best = m; hit = p[10]; } } return hit; }

/* ---- placing ---- */
const TEMPLATE = new Map(); // parts that are not in the project yet, by the name that stands in for a reference
function placeEntry(e) {
  if (!e || PB.got) return; const f = chosen(e); RECENT = [e, ...RECENT.filter(q => q.id !== e.id)].slice(0, 20); if (!PB.docked) $('#library').close();
  if (e.like) { schActive() ? schPart(e.like) : placePart(e.like); return; }
  const key = e.id + '|' + f.name, wordy = /^(R|C|L|D|Fuse|Conn_|LED|SW_|C_|R_|Q_|FerriteBead|Crystal|Thermistor)/.test(e.name) && e.from.startsWith('Device'), val = wordy ? '?' : e.name, q = schem.symBox(e.sym);
  TEMPLATE.set(key, { p: { ...structuredClone({ ...f.p, box: [...f.p.box] }), ref: e.pre + '0', val, fp: f.name, desc: e.desc }, y: { ref: e.pre + '0', like: key, val, x: 0, y: 0, g: e.sym.g, pins: e.sym.pins, pw: 0, lib: e.id, fpn: f.name, ds: e.ds, desc: e.desc, txt: [[e.pre + '0', (q[0] + q[2]) / 2, q[1] - 1.2, 0, 1.27, 'center', 0, 'bottom'], [val, (q[0] + q[2]) / 2, q[3] + 1.2, 0, 1.27, 'center', 1, 'top']] } });
  schActive() ? schGhost({ syms: [TEMPLATE.get(key).y], wires: [], labels: [] }) : placePart(key);
}

/* ---- window or panel ---- */
function openLibrary() { if (PB.docked) { if (!panelOn('library')) togglePanel('library', true); } else if (!$('#library').open) $('#library').showModal(); stage.load(); pbList(); const i = $('#pbFind'); i.focus(); i.select(); }
function dockLibrary(on) {
  PB.docked = on; const box = $('#pb'); if (on) { $('#library').close(); $('#p-library .pb').append(box); L.grow.library ||= 2.6; togglePanel('library', true); } else { if (panelOn('library')) togglePanel('library', false); $('#library').append(box); $('#library').showModal(); }
  $('#pbDock').setAttribute('aria-pressed', on); $('#pbDock').title = on ? 'Open as a window' : 'Keep beside the board'; $('#pbDock').setAttribute('aria-label', $('#pbDock').title); setTimeout(() => { stage.resize(); pbList(); }, 320);
}
function importZip() { const q = libEntry(LIB.parts.find(q => q.id === ZIPPED)); q.from = 'My parts'; q.src = 'mine'; q.id = 'mine:TPS54302'; q.fps = q.fps.slice(0, 1).map(f => ({ ...f, turn: 90 })); PB.got = q; for (const r of $$('#pbList .pt')) r.setAttribute('aria-selected', false); pbShow(); }

$('#pb').addEventListener('input', e => { if (e.target.id === 'pbFind') pbList(); });
$('#pb').addEventListener('change', e => { if (e.target.id === 'pbKind') { PB.place = e.target.value; pbList(); } if (e.target.id === 'pbFps') { const q = entry(); PB.fp.set(q.id, +e.target.value); for (const cv of $$('#pbList canvas')) if (cv.dataset.of === q.id) cv.done = false; thumbs(); const tag = $('#pbList [aria-selected="true"] i'); if (tag) tag.textContent = fpShort(chosen(q).name); pbShow(); } });
$('#pb').addEventListener('click', e => {
  const b = e.target.closest('[data-pb]'); if (!b) return; const k = b.dataset.pb, id = b.dataset.id;
  if (k === 'at') { PB.got = null; PB.at = id; for (const r of $$('#pbList .pt')) r.setAttribute('aria-selected', r.dataset.id === id); pbShow(); }
  else if (k === 'place') { PB.got = null; PB.place = id; pbList(); $('#pbList').scrollTop = 0; }
  else if (k === 'star') { STARS.has(PB.at) ? STARS.delete(PB.at) : STARS.add(PB.at); store('via-stars', [...STARS]); $('#pbStar').setAttribute('aria-pressed', STARS.has(PB.at)); pbNavOnly(); }
  else if (k === 'go') placeEntry(entry()); else if (k === 'import') importZip(); else if (k === 'dock') dockLibrary(!PB.docked);
  else if (k === 'close') PB.docked ? togglePanel('library', false) : $('#library').close();
  else if (k === 'drop') { PB.got = null; pbList(); } else if (k === 'fix') stage.straighten(chosen(entry()));
  else if (k === 'keep') { const q = PB.got; PB.got = null; if (!MINE_PARTS.some(m => m.id === q.id)) MINE_PARTS.push(q); $('#pbFind').value = ''; PB.place = 'mine'; PB.at = q.id; pbList(); flash(`Added ${q.name} to my parts.`); }
});
function pbNavOnly() { const at = PB.at; if (PB.place === 'stars') pbList(); else { const n = $('#pbNav [data-id="stars"] small'); if (n) n.textContent = STARS.size || ''; } PB.at = at; }
$('#pbList').addEventListener('dblclick', e => { if (e.target.closest('.pt')) placeEntry(entry()); });
$('#pb').addEventListener('keydown', e => {
  if (e.key === 'Enter' && e.target.id === 'pbFind') { e.preventDefault(); placeEntry(entry()); return; } const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (!d || e.target.tagName === 'SELECT') return; e.preventDefault(); const i = PB.list.findIndex(q => q.id === PB.at), n = PB.list[clamp(i + d, 0, PB.list.length - 1)]; if (!n) return;
  PB.at = n.id; for (const r of $$('#pbList .pt')) { const on = r.dataset.id === n.id; r.setAttribute('aria-selected', on); if (on) { r.scrollIntoView({ block: 'nearest' }); if (e.target.closest('.pt')) r.focus(); } } pbShow();
});
$('#pbSym').addEventListener('pointermove', e => lightPin(pinAt(entry().sym, ...pointIn(e.target, e)))); $('#pbFp').addEventListener('pointermove', e => lightPin(padAt(chosen(entry()).p, ...pointIn(e.target, e))));
for (const id of ['#pbSym', '#pbFp']) $(id).addEventListener('pointerleave', () => lightPin(null));
for (const k of ['dragover', 'drop']) $('#pb').addEventListener(k, e => { e.preventDefault(); if (k === 'drop' && e.dataTransfer.files.length) { importZip(); flash('This mockup always opens its example zip.'); } });
new ResizeObserver(() => { if ($('#pb').clientWidth) { stage.resize(); pbPaint(); } }).observe($('#pb'));
