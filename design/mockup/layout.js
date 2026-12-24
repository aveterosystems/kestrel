// Panels people can move, resize, fold and hide; saved layouts; colour schemes; and the small
// animations that show where things went.
'use strict';
const PANELS = { layers: 'Layers', browse: 'Nets and parts', props: 'Properties', health: 'Health', history: 'History', library: 'Parts library', tables: 'Tables' }, ZONES = { left: '#left', right: '#rightZone', bottom: '#bottom' };
const BASE = () => ({ zones: { left: ['layers', 'browse', 'health'], right: ['props', 'history', 'library'], bottom: ['tables'] }, tabs: { health: true }, front: [], hidden: ['health', 'history', 'library'], fold: [], grow: {}, size: { left: 236, right: 304, bottom: 246 }, off: {}, split: 0.5, stack: false, swap: false, hideTools: {}, compact: false, dock: null });
const LAYOUTS = {
  Standard: {}, Routing: { tabs: {}, zones: { left: ['layers', 'props'], right: ['health', 'browse', 'history'], bottom: ['tables'] }, hidden: ['health', 'browse', 'history'] },
  Review: { tabs: {}, zones: { left: ['health', 'layers', 'browse'], right: ['props', 'history'], bottom: ['tables'] }, hidden: ['browse'], dock: 'drc' }, Focus: { off: { left: true, right: true } },
};
let L = BASE(), MINE = {}; const store = (k, v) => { try { if (v === undefined) return JSON.parse(localStorage.getItem(k)); localStorage.setItem(k, JSON.stringify(v)); } catch { return null; } };
const PREFS = { mode: 'dark', scheme: 'Graphite', own: null, colors: MYCOLORS, views: {}, keys: {} };
const keep = () => { store('via-layout', { ...L, dock: S.dock, side: S.side }); store('via-prefs', PREFS); store('via-layouts', MINE); };
// Fills in anything missing or unknown, so an old saved layout still opens.
function tidy(o) { const b = BASE(), n = { ...b, ...o, size: { ...b.size, ...o?.size }, tabs: { ...(o?.tabs || b.tabs) }, zones: { left: [], right: [], bottom: [] } }, seenP = new Set(); for (const z in n.zones) for (const id of o?.zones?.[z] || b.zones[z]) if (PANELS[id] && !seenP.has(id)) { seenP.add(id); n.zones[z].push(id); } for (const id in PANELS) if (!seenP.has(id)) { n.zones.right.push(id); if (!n.hidden.includes(id)) n.hidden = [...n.hidden, id]; } return n; }
const zoneOf = id => Object.keys(L.zones).find(z => L.zones[z].includes(id)), panelOn = id => id === 'tables' ? !!S.dock : !L.hidden.includes(id), panelSeen = id => panelOn(id) && !L.fold.includes(id) && !L.off[zoneOf(id)] && fronts(zoneOf(id)).includes(id);
// Panels can share a spot as tabs: a panel marked in L.tabs joins the one before it. Only the front one shows.
function groups(z) { const all = []; for (const id of L.zones[z]) L.tabs[id] && all.length ? all.at(-1).push(id) : all.push([id]); return all.map(g => g.filter(panelOn)).filter(g => g.length); }
const groupOf = id => groups(zoneOf(id)).find(g => g.includes(id)) || [id], frontOf = g => g.find(id => L.front.includes(id)) || g[0], fronts = z => groups(z).map(frontOf);
function bringUp(id) { const g = groupOf(id); L.front = L.front.filter(p => !g.includes(p)).concat(id); }
// Take a panel out of its place. If it led a group, the next one leads.
function lift(id) { const a = L.zones[zoneOf(id)], next = a[a.indexOf(id) + 1]; if (!L.tabs[id] && L.tabs[next]) delete L.tabs[next]; delete L.tabs[id]; a.splice(a.indexOf(id), 1); }
function joinPanel(id, to) { relay(() => { const g = groupOf(to).filter(p => p !== id); lift(id); const z = zoneOf(to); L.zones[z].splice(L.zones[z].indexOf(g.at(-1)) + 1, 0, id); L.tabs[id] = true; L.grow = {}; bringUp(id); }); say(`${PANELS[id]} is now a tab beside ${PANELS[to]}`); }
const NARROW = matchMedia('(max-width: 900px)');

/* ---- put every panel where the layout says ---- */
const gaps = {}; let placed = '';
function arrange() {
  const work = $('#work'), root = document.documentElement;
  for (const z in ZONES) {
    const el = $(ZONES[z]), on = fronts(z), want = on.flatMap((id, i) => i ? [gaps[id] ||= Object.assign(document.createElement('div'), { className: 'gut' }), $('#p-' + id)] : [$('#p-' + id)]);
    on.forEach((id, i) => { const g = i && gaps[id]; if (g) { g.className = 'gut ' + (z === 'bottom' ? 'v' : 'h'); g.dataset.gut = 'panel:' + id; g.tabIndex = 0; g.setAttribute('role', 'separator'); g.setAttribute('aria-label', `Resize ${PANELS[on[i - 1]]} and ${PANELS[id]}`); } });
    want.forEach((n, i) => { if (el.children[i] !== n) el.moveBefore && n.isConnected ? el.moveBefore(n, el.children[i] || null) : el.insertBefore(n, el.children[i] || null); }); while (el.children.length > want.length) { const x = el.lastChild; x.classList?.contains('panel') ? $('#pool').append(x) : x.remove(); }
    for (const g of groups(z)) strip($('#p-' + frontOf(g)), g); for (const id of on) { const p = $('#p-' + id), fold = L.fold.includes(id), fit = z !== 'bottom' && ['layers', 'health'].includes(id) && !L.grow[id]; p.classList.toggle('fold', fold); p.classList.toggle('fit', fit); p.style.flexGrow = fold || fit ? '' : L.grow[id] || (id === 'tables' ? 3 : 1); p.querySelector('[data-fold]')?.setAttribute('aria-expanded', !fold); }
    (z === 'bottom' ? $('#stage') : work).classList.toggle('no' + z, !on.length || !!L.off[z]);
  }
  work.style.setProperty('--wl', L.size.left + 'px'); work.style.setProperty('--wr', L.size.right + 'px'); $('#bottom').style.setProperty('--hb', L.size.bottom + 'px'); $('#panes').className = 'panes' + (L.stack ? ' stack' : '') + (L.swap ? ' swap' : ''); shares(); root.dataset.density = L.compact ? 'compact' : ''; placed = placeKey(); keep();
}
// The row of tabs on top of panels that share a spot.
const DOTS = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 8h.01M8 8h.01M12 8h.01" stroke-width="2"/></svg>';
function strip(p, g) { let s = p.querySelector(':scope > .strip'); p.classList.toggle('tabbed', g.length > 1); if (g.length < 2) { s?.remove(); return; } if (!s) { s = document.createElement('div'); s.className = 'strip'; p.prepend(s); } const f = frontOf(g); s.innerHTML = `<div class="seg" role="tablist">${g.map(id => `<button role="tab" data-front="${id}" aria-selected="${id === f}" aria-pressed="${id === f}">${PANELS[id]}</button>`).join('')}</div><button class="ibtn sm" data-panelmenu="${f}" aria-label="${PANELS[f]} panel options" title="Panel options">${DOTS}</button>`; }
const placeKey = () => JSON.stringify([!!S.dock, L.tabs, L.front, L.zones, L.hidden, L.fold, L.off]);
const SHARE = { sch: [1, 0], split: [1, 1], twin: [1, 1], board: [0, 1], signals: [0, 0] };
function shares() { const [a, b] = SHARE[$('#work').dataset.view] || [1, 1], two = a && b; $('#schPane').style.flexGrow = $('#glPane').style.flexGrow = two ? L.split * 2 : a; $('#boardPane').style.flexGrow = two ? 2 - L.split * 2 : b; }
// Make a change to the layout and let everything slide to its new place.
let moves = 0;
function relay(fn = () => {}) {
  const go = () => { fn(); arrange(); sizeAll(); refresh(); }; if (!document.startViewTransition || REDUCED.matches || document.hidden) { go(); return; }
  const root = document.documentElement, n = ++moves; root.classList.add('moving'); const t = document.startViewTransition(go); t.ready.catch(() => {}); t.finished.finally(() => { if (n === moves) root.classList.remove('moving'); });
}
function togglePanel(id, on = !panelOn(id)) { if (id === 'library' && on && !PB.docked) { dockLibrary(true); return; } if (id === 'tables') { S.dock = on ? S.dock || 'nets' : null; } relay(() => { L.hidden = L.hidden.filter(p => p !== id); if (!on && id !== 'tables') L.hidden.push(id); if (on) { L.off[zoneOf(id)] = false; L.fold = L.fold.filter(p => p !== id); bringUp(id); } }); }
function toggleSide(z) { if (!L.zones[z].some(panelOn)) { flash('No panels there. Drag one over, or pick one from the Window menu.'); return; } relay(() => { L.off[z] = !L.off[z]; }); }
function movePanel(id, z, i = 99) { relay(() => { lift(id); L.zones[z].splice(i, 0, id); L.grow = {}; L.off[z] = false; }); say(`${PANELS[id]} moved to the ${z}`); }
function useLayout(o) { const keepT = L.hideTools, names = L.toolNames, d = tidy(structuredClone(o)); S.dock = d.dock || null; if (d.side) S.side = d.side; relay(() => { L = d; L.toolNames ??= names; if (!Object.keys(d.hideTools).length) L.hideTools = keepT; applySide(); }); }
function panelMenu(id, at) {
  const z = zoneOf(id), G = groups(z), list = fronts(z), i = G.findIndex(g => g.includes(id)), real = k => L.zones[z].indexOf(G[k]?.[0]), r = at.getBoundingClientRect();
  openMenu([...['left', 'right', 'bottom'].filter(k => k !== z).map(k => [`Move to the ${k}`, () => movePanel(id, k)]), i > 0 && [z === 'bottom' ? 'Move earlier' : 'Move up', () => movePanel(id, z, real(i - 1))], i < list.length - 1 && [z === 'bottom' ? 'Move later' : 'Move down', () => { const g = G[i + 1]; movePanel(id, z, L.zones[z].indexOf(g.at(-1)) + (G[i].length > 1 ? 1 : 0)); }], G[i].length > 1 && ['Take out of the tabs', () => movePanel(id, z, real(i) + (G[i][0] === id ? 0 : G[i].length - 1))], ...list.filter((p, k) => k !== i).map(p => [`Make it a tab with ${PANELS[p]}`, () => joinPanel(id, p)]), null, id === 'tables' && S.dock !== 'rules' && ['Save this table as CSV', saveTable], [L.fold.includes(id) ? 'Unfold' : 'Fold', () => foldPanel(id)], ['Hide', () => togglePanel(id, false)]], r.left, r.bottom + 4);
}
function foldPanel(id) { relay(() => { L.fold = L.fold.includes(id) ? L.fold.filter(p => p !== id) : [...L.fold, id]; }); }

/* ---- the gaps resize; double-click puts a size back ---- */
function resizer(g) {
  const [k, id] = g.dataset.gut.split(':'), box = $('#panes').getBoundingClientRect(), s0 = { ...L.size }, split = L.split;
  if (k === 'split') { const v = L.stack, n = v ? box.height : box.width; return (x, y) => { const d = (v ? y : x) / n; L.split = clamp(split + (L.swap ? -d : d), 0.15, 0.85); shares(); }; }
  if (k === 'panel') { const z = zoneOf(id), row = z === 'bottom', on = fronts(z).filter(p => !L.fold.includes(p)), all = fronts(z), i = on.indexOf(id), up = all.slice(0, all.indexOf(id)).reverse().find(p => on.includes(p)); if (i < 0 || !up) return () => {}; const size = p => row ? $('#p-' + p).offsetWidth : $('#p-' + p).offsetHeight, h = Object.fromEntries(on.map(p => [p, size(p)])); return (x, y) => { const d = clamp(row ? x : y, 130 - h[up], h[id] - 130); L.grow = { ...h, [up]: h[up] + d, [id]: h[id] - d }; arrange(); }; }
  const start = L.off[k] ? 0 : s0[k], min = { left: 190, right: 230, bottom: 110 }[k], max = { left: 460, right: 520, bottom: innerHeight * 0.65 }[k];
  // Pushed well past its smallest size, a side closes. Pull the gap back to open it.
  return (x, y) => { const v = start + (k === 'left' ? x : k === 'right' ? -x : -y); if (k !== 'bottom') L.off[k] = v < min * 0.55; if (!L.off[k]) L.size[k] = clamp(v, min, max); if (placed !== placeKey()) arrange(); $('#work').style.setProperty(k === 'left' ? '--wl' : '--wr', L.size[k === 'left' ? 'left' : 'right'] + 'px'); $('#bottom').style.setProperty('--hb', L.size.bottom + 'px'); };
}
document.addEventListener('pointerdown', e => {
  const g = e.target.closest?.('.gut'); if (!g || e.button) return; e.preventDefault(); g.setPointerCapture(e.pointerId); g.classList.add('on'); const move = resizer(g), x = e.clientX, y = e.clientY, on = m => { if (m.pointerId === e.pointerId) move(m.clientX - x, m.clientY - y); };
  g.addEventListener('pointermove', on); g.addEventListener('lostpointercapture', () => { g.removeEventListener('pointermove', on); g.classList.remove('on'); sizeAll(); keep(); }, { once: true });
});
document.addEventListener('dblclick', e => { const g = e.target.closest?.('.gut'); if (!g) return; const [k] = g.dataset.gut.split(':'); relay(() => { if (k === 'split') L.split = 0.5; else if (k === 'panel') L.grow = {}; else { L.size[k] = BASE().size[k]; L.off[k] = false; } }); });
document.addEventListener('keydown', e => { const g = e.target.closest?.('.gut'), d = { ArrowLeft: [-16, 0], ArrowRight: [16, 0], ArrowUp: [0, -16], ArrowDown: [0, 16] }[e.key]; if (!g || !d) return; e.preventDefault(); e.stopPropagation(); resizer(g)(...d); sizeAll(); keep(); }, true);

/* ---- drag a panel by its header, or a drawing by its name ---- */
let dragged = false;
document.addEventListener('click', e => { if (dragged) { dragged = false; e.stopPropagation(); e.preventDefault(); } }, true);
document.addEventListener('pointerdown', e => {
  if (e.button || NARROW.matches) return; const st = e.target.closest?.('.strip'), ph = st || e.target.closest?.('.ph'), chip = e.target.closest?.('.chip'); if ((!ph && !chip) || e.target.closest('input, select')) return; const id = e.target.closest('[data-front]')?.dataset.front || ph?.parentElement.dataset.panel, x0 = e.clientX, y0 = e.clientY, carry = $('#carry'), drop = $('#drop'); let to = null, live = false;
  const move = m => {
    if (m.pointerId !== e.pointerId) return; const x = m.clientX, y = m.clientY; if (!live) { if (Math.hypot(x - x0, y - y0) < 7) return; live = true; document.documentElement.classList.add('dragging'); (ph ? ph.parentElement : chip.parentElement).classList.add('carried'); carry.textContent = ph ? PANELS[id] : chip.querySelector('button').textContent; carry.hidden = false; }
    carry.style.transform = `translate(${x + 12}px, ${y + 10}px)`; to = ph ? spot(id, x, y) : swapSpot(chip.parentElement, x, y); drop.hidden = !to; drop.classList.toggle('join', !!to?.join); if (to) for (const k of ['left', 'top', 'width', 'height']) drop.style[k] = to.r[k] + 'px';
  };
  const end = m => { if (m.type === 'keydown' && m.key !== 'Escape') return; if (m.pointerId !== undefined && m.pointerId !== e.pointerId) return; for (const t of ['pointermove', 'pointerup', 'pointercancel']) document.removeEventListener(t, t === 'pointermove' ? move : end); document.removeEventListener('keydown', end, true); if (!live) return; if (m.type === 'pointerup') { dragged = true; setTimeout(() => { dragged = false; }, 0); } else m.stopPropagation?.(); carry.hidden = drop.hidden = true; document.documentElement.classList.remove('dragging'); $('.carried')?.classList.remove('carried'); if (m.type === 'pointerup' && to) to.go(); };
  document.addEventListener('pointermove', move); document.addEventListener('pointerup', end); document.addEventListener('pointercancel', end); document.addEventListener('keydown', end, true);
});
const swapSpot = (from, x, y) => { const other = [$('#schPane'), $('#glPane'), $('#boardPane')].find(p => p !== from && p.offsetWidth > 1), r = other?.getBoundingClientRect(); return r && x > r.left && x < r.right && y > r.top && y < r.bottom ? { r, go: () => relay(() => { L.swap = !L.swap; L.split = 1 - L.split; }) } : null; };
// Which side, and between which panels, a drop here would land.
function spot(id, x, y) {
  const st = $('#stage').getBoundingClientRect(), z = x < st.left + 50 ? 'left' : x > st.right - 50 ? 'right' : y > st.bottom - Math.max(110, $('#bottom').offsetHeight) ? 'bottom' : null; if (!z) return null; const on = fronts(z), mine = groupOf(id), shut = L.off[z] || !on.length || (on.length === 1 && mine.length === 1 && on[0] === id), row = z === 'bottom';
  if (shut) { const w = 220; return { r: z === 'left' ? { left: 6, top: st.top, width: w, height: st.height } : z === 'right' ? { left: innerWidth - w - 6, top: st.top, width: w, height: st.height } : { left: st.left, top: st.bottom - 180, width: st.width, height: 180 }, go: () => zoneOf(id) !== z && movePanel(id, z, 0) }; }
  const rects = on.map(p => [p, $('#p-' + p).getBoundingClientRect()]), head = rects.find(([p, r]) => !mine.includes(p) && x > r.left && x < r.right && y > r.top + 6 && y < r.top + 40); if (head) return { join: true, r: head[1], go: () => joinPanel(id, head[0]) };
  const k = rects.findIndex(([, r]) => row ? x < r.left + r.width / 2 : y < r.top + r.height / 2), last = rects.at(-1)[1], at = k < 0 ? null : rects[k][1], me = on.findIndex(p => mine.includes(p)), i = k < 0 ? on.length : k; if (me >= 0 && mine.length === 1 && (i === me || i === me + 1)) return null;
  const r = row ? { left: (at ? at.left : last.right) - 5, top: last.top, width: 5, height: last.height } : { left: last.left, top: (at ? at.top : last.bottom) - 5, width: last.width, height: 5 }; return { r, go: () => { const before = k < 0 ? null : groupOf(on[k]).find(p => p !== id), rest = L.zones[z].filter(p => p !== id); movePanel(id, z, before ? rest.indexOf(before) : rest.length); } };
}

/* ---- the highlight behind the chosen button slides to the next one ---- */
const RESIZED = new ResizeObserver(list => { for (const { target: el } of list) if (el.isConnected && el.clientWidth !== el.wide) el.again(); }), spots = new Map(), EASE = 'cubic-bezier(.3, 1.2, .4, 1)';
function glide(el, sel = '[aria-pressed="true"], [aria-current], [aria-selected="true"]', key = el.id) {
  if (!el.watched) { el.watched = true; RESIZED.observe(el); } el.again = () => { spots.delete(key); glide(el, sel, key); }; el.wide = el.clientWidth;
  let t = el.querySelector(':scope > .thumb'); const on = el.querySelector(sel); if (!on || !on.offsetWidth) { t?.remove(); spots.delete(key); return; }
  if (!t) { t = document.createElement('i'); t.className = 'thumb'; el.prepend(t); } let x = on.offsetLeft, y = on.offsetTop; for (let p = on.offsetParent; p && p !== el && el.contains(p); p = p.offsetParent) { x += p.offsetLeft; y += p.offsetTop; } const r = [x, y, on.offsetWidth, on.offsetHeight], was = spots.get(key);
  t.style.cssText = `left:${r[0]}px;top:${r[1]}px;width:${r[2]}px;height:${r[3]}px`; if (!was || REDUCED.matches || Math.abs(was.r[1] - r[1]) > 400) { spots.set(key, { r, t: 0 }); return; }
  const same = was.r.every((v, i) => Math.abs(v - r[i]) < 0.6), now = performance.now(), from = same ? was.from : was.r, t0 = same ? was.t : now; spots.set(key, { r, from, t: t0 }); if (!from || now - t0 > 280) return;
  const f = q => ({ translate: `${q[0] - r[0]}px ${q[1] - r[1]}px`, width: q[2] + 'px', height: q[3] + 'px' }); t.animate([f(from), f(r)], { duration: 280, easing: EASE }).currentTime = now - t0;
}

/* ---- colour schemes: one hue, how much of it, and an accent ---- */
const SCHEMES = { Graphite: { h: 262, c: 0.008, a: '#f0b93a' }, Midnight: { h: 262, c: 0.03, a: '#7db0ff' }, Forest: { h: 168, c: 0.018, a: '#79d3a2' }, Plum: { h: 325, c: 0.022, a: '#e0a3ea' }, Clay: { h: 45, c: 0.014, a: '#f08a5d' }, Plain: { h: 0, c: 0, a: '#c9ced4' } };
const schemeNow = () => PREFS.scheme === 'Own' && PREFS.own ? PREFS.own : SCHEMES[PREFS.scheme] || SCHEMES.Graphite;
function paintScheme() { const s = schemeNow(), st = document.documentElement.style; st.setProperty('--h', s.h); st.setProperty('--c', s.c); st.setProperty('--accent', s.a); S.theme = PREFS.mode; document.documentElement.dataset.theme = S.theme; }
function restyle(fn, smooth = true) { const go = () => { fn(); paintScheme(); keep(); if (view3d.ready) view3d.paint(); if (S.view === 'sim' && sim.mode === 'signals') signals.render(); refresh(); }; if (smooth && document.startViewTransition && !REDUCED.matches) document.startViewTransition(go).ready.catch(() => {}); else go(); }
function theme() { restyle(() => { PREFS.mode = PREFS.mode === 'dark' ? 'light' : 'dark'; }); }
const swap = (attr, now, list) => `<div class="seg wide" id="seg-${attr}" role="group">${list.map(([k, t]) => `<button data-${attr}="${k}" aria-pressed="${String(now) === String(k)}">${t}</button>`).join('')}</div>`;

/* ---- the Layout, Appearance and Tools windows ---- */
const thumbnail = o => { const l = tidy(o), on = z => !l.off[z] && l.zones[z].some(p => p === 'tables' ? l.dock : !l.hidden.includes(p)), a = on('left') ? 11 : 0, b = on('right') ? 13 : 0, d = on('bottom') ? 9 : 0, R = (x, y, w, h, c = '') => `<rect class="${c}" x="${x}" y="${y}" width="${w}" height="${h}" rx="1.5"/>`; return `<svg viewBox="0 0 48 32" aria-hidden="true">${a ? R(0, 0, a - 1.5, 32) : ''}${R(a, 0, 48 - a - b, 32 - d, 'c')}${d ? R(a, 32 - d + 1.5, 48 - a - b, d - 1.5) : ''}${b ? R(48 - b + 1.5, 0, b - 1.5, 32) : ''}</svg>`; };
Object.assign(POPS, {
  layoutPop: () => `<h2>Layout</h2><div class="lays">${Object.keys(LAYOUTS).map(k => `<button data-lay="${k}">${thumbnail(LAYOUTS[k])}${k}</button>`).join('')}</div>${Object.keys(MINE).map(k => `<div class="only"><button class="row" data-mine="${esc(k)}"><span>${esc(k)}</span></button><button class="quiet" data-forget="${esc(k)}" aria-label="Delete ${esc(k)}">Delete</button></div>`).join('')}<div class="save"><input id="layName" placeholder="Name this layout" aria-label="Name this layout" autocomplete="off"><button class="btn" data-savelay>Save</button></div>
    <h2>Panels</h2>${Object.entries(PANELS).map(([k, t]) => tick(`data-panelon="${k}"`, panelOn(k), t)).join('')}<h2>Two drawings</h2>${swap('stack', L.stack, [['false', 'Side by side'], ['true', 'Stacked']])}<h2>Rows</h2>${swap('compact', L.compact, [['false', 'Comfortable'], ['true', 'Compact']])}<p class="mut" style="margin-top:12px">Drag a panel by its header to move it, or drop it on another header to make tabs. Drag the gaps to resize. Double-click a gap to put it back.</p>`,
  themePop: () => { const s = schemeNow(); return `${'<h2>Appearance</h2>'}${swap('mode', PREFS.mode, [['dark', 'Dark'], ['light', 'Light']])}<h2>Scheme</h2><div class="dots">${Object.entries(SCHEMES).map(([k, v]) => `<button data-scheme="${k}" style="--c:oklch(.42 ${v.c * 2.6} ${v.h});background:linear-gradient(135deg, var(--c) 50%, ${v.a} 50%)" aria-label="${k}" title="${k}" aria-pressed="${PREFS.scheme === k}"></button>`).join('')}</div>
    <h2>Your own</h2><label class="slide"><span>Tint</span><input type="range" id="hue" min="0" max="360" value="${s.h}"></label><label class="slide"><span>Strength</span><input type="range" id="chroma" min="0" max="50" value="${s.c * 1000}"></label><label class="cols"><span>Accent</span><input type="color" id="accent" value="${s.a}"></label><h2>Layer colours<button class="quiet" data-resetcolors>Reset</button></h2><div class="colgrid">${B.layers.map((n, l) => `<label class="cols"><span>${n}</span><input type="color" data-lcolor="${l}" value="${lc(l)}"></label>`).join('')}</div>`; },
  toolsPop: () => `<h2>On the toolbar</h2>${toolSet().filter(t => t[0] !== 'select').map(t => tick(`data-toolon="${t[0]}"`, !L.hideTools[t[0]], t[1])).join('')}<h2>Look</h2>${tick('data-toolnames', !!L.toolNames, 'Show the names')}<p class="mut" style="margin-top:8px">Everything stays in the menus and search.</p>`,
});
for (const id of ['layoutPop', 'themePop', 'toolsPop']) {
  const el = $('#' + id), redo = () => { if (el.matches(':popover-open')) fillPop(el); };
  el.addEventListener('click', e => {
    const b = e.target.closest('button'), d = b?.dataset; if (!d) return; e.stopPropagation(); if (d.lay) useLayout({ ...LAYOUTS[d.lay], compact: L.compact }); else if (d.mine) useLayout(MINE[d.mine]); else if (d.forget) { delete MINE[d.forget]; keep(); } else if ('savelay' in d) { const n = $('#layName').value.trim(); if (!n) { $('#layName').focus(); return; } MINE[n] = structuredClone({ ...L, dock: S.dock, side: S.side }); keep(); flash(`Saved the layout ${n}.`); }
    else if (d.stack) relay(() => { L.stack = d.stack === 'true'; }); else if (d.compact) relay(() => { L.compact = d.compact === 'true'; }); else if (d.mode) restyle(() => { PREFS.mode = d.mode; }); else if (d.scheme) restyle(() => { PREFS.scheme = d.scheme; }); else if ('resetcolors' in d) restyle(() => { MYCOLORS[S.theme] = {}; }, false); setTimeout(redo, 60);
  });
  el.addEventListener('keydown', e => { if (e.key === 'Enter' && e.target.id === 'layName') el.querySelector('[data-savelay]').click(); });
  el.addEventListener('input', e => { const t = e.target, d = t.dataset; if (d.panelon) { togglePanel(d.panelon, t.checked); return; } if (d.toolnames !== undefined) { L.toolNames = t.checked; keep(); toolStrip(); return; } if (d.toolon) { L.hideTools[d.toolon] = !t.checked; keep(); toolStrip(); return; } if (['hue', 'chroma', 'accent'].includes(t.id)) restyle(() => { PREFS.own = { h: +$('#hue').value, c: $('#chroma').value / 1000, a: $('#accent').value }; PREFS.scheme = 'Own'; }, false); if (d.lcolor) restyle(() => { MYCOLORS[S.theme][d.lcolor] = t.value; }, false); });
}
$('#tools').addEventListener('contextmenu', e => { e.preventDefault(); openPop('toolsPop', $('#tools')); });

/* ---- what sits beside the board: its schematic, or the same board in 3D ---- */
function applySide() { $('#work').dataset.view = boardViews(S.view); view3d.dock(); }
function setSide(k) { if (S.view !== 'split') { S.side = k; setView('split'); return; } relay(() => { S.side = k; applySide(); }); }
{ Object.assign(PREFS, store('via-prefs') || {}); for (const t of ['dark', 'light']) MYCOLORS[t] = PREFS.colors?.[t] || {}; PREFS.colors = MYCOLORS; MINE = store('via-layouts') || {}; const l = store('via-layout'); if (l) { L = tidy(l); S.dock = l.dock || null; S.side = l.side === '3d' ? '3d' : 'sch'; } }
