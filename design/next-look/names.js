// Which parts show their name on the board: by sheet, by block, by kind or one by one.
'use strict';
const KINDS = [[/^U/, 'ICs'], [/^JP/, 'Solder jumpers'], [/^J/, 'Connectors'], [/^C/, 'Capacitors'], [/^R/, 'Resistors'], [/^[LY]/, 'Inductors and crystals'], [/^(D|SW)/, 'Diodes and switches'], [/^TP/, 'Test points'], [/^H/, 'Mounting holes']];
const byName = (a, b) => a.ref.localeCompare(b.ref, 'en', { numeric: true });
const NAMED = B.parts.filter(p => p.s === 0 && !/^LOGO/.test(p.ref)).sort(byName);
/** What each part belongs to in the three ways of grouping them. */
const BELONGS = new Map(NAMED.map(p => {
  const sheet = SCH.sheets.find(s => s.syms.some(y => y.ref === p.ref)), y = sheet?.syms.find(y => y.ref === p.ref), inside = (r, x, y) => x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3];
  const frame = y && sheet.rects.find(r => inside(r, y.x, y.y)), title = frame && sheet.texts.find(t => inside(frame, t[1], t[2]));
  const name = sheet?.name || 'Not in the schematic'; return [p.ref, { sheet: name, block: title ? title[0] : sheet?.rects.length ? `Rest of ${name}` : name, kind: KINDS.find(([k]) => k.test(p.ref))?.[1] || 'Other' }];
}));
// Test points and holes start without a name, as they are many and small.
const names = { by: 'sheet', open: null, part: null, hidden: new Set(NAMED.filter(p => /^(TP|H)/.test(p.ref)).map(p => p.ref)) };

const nameShows = p => BELONGS.has(p.ref) && !names.hidden.has(p.ref);
const setNames = (parts, on) => parts.forEach(p => on ? names.hidden.delete(p.ref) : names.hidden.add(p.ref));
function nameGroups() { const groups = new Map(); for (const p of NAMED) { const k = BELONGS.get(p.ref)[names.by]; groups.has(k) ? groups.get(k).push(p) : groups.set(k, [p]); } return [...groups].sort((a, b) => a[0].localeCompare(b[0])); }
/** The part under a place on the board, the smallest first. */
function partAt(x, y) { const size = p => { const b = partBox(p); return (b[2] - b[0]) * (b[3] - b[1]); }; return NAMED.filter(p => { const b = partBox(p); return x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]; }).sort((a, b) => size(a) - size(b))[0] || null; }

const nameSwitch = (id, act, v, on, says) => `<button class="switch" role="${on === 'mixed' ? 'checkbox' : 'switch'}" id="${id}" data-act="${act}" data-v="${v}" aria-checked="${on}" aria-label="${esc(says)}"><i></i></button>`;
function namesPanel() {
  const way = [['sheet', 'Sheet'], ['block', 'Block'], ['kind', 'Kind']], p = names.part;
  const rows = nameGroups().map(([name, parts], i) => {
    const shown = parts.filter(nameShows).length, open = names.open === name, on = shown === 0 ? false : shown === parts.length ? true : 'mixed';
    return `<div><button class="opens" id="names-open-${i}" data-act="namesOpen" data-v="${i}" aria-expanded="${open}">${esc(name)}<small>${shown} of ${parts.length} shown</small></button>${nameSwitch(`names-group-${i}`, 'namesGroup', i, on, `Names in ${name}`)}</div>${open ? `<p class="chips parts">${parts.map(q => `<button id="name-${q.ref}" data-act="nameOf" data-v="${q.ref}" aria-pressed="${nameShows(q)}">${q.ref}</button>`).join('')}</p>` : ''}`;
  }).join('');
  return `${p ? `<h3>${p.ref}, ${esc(p.val)}</h3><div class="swrow"><span>Show its name</span>${nameSwitch('name-picked', 'nameOf', p.ref, nameShows(p), `Show the name of ${p.ref}`)}</div>` : '<p class="say">Click a part to show or hide its name.</p>'}
    <h3>Part names by</h3><div class="seg" role="group" aria-label="Part names by">${way.map(([k, n]) => `<button id="names-by-${k}" data-act="namesBy" data-v="${k}" aria-pressed="${names.by === k}">${n}</button>`).join('')}</div>
    <div class="groupsl">${rows}</div><p class="say">On screen only. The silkscreen doesn't change.</p>`;
}
/** A line round the part that was clicked. */
function paintPicked(c) { if (!names.part) return; const [x0, y0, x1, y1] = partBox(names.part), [a, b] = cam.screen(x0, y0), [d, e] = cam.screen(x1, y1); c.lineWidth = 2; c.strokeStyle = lookOf('next').ink; c.strokeRect(Math.min(a, d) - 5, Math.min(b, e) - 5, Math.abs(d - a) + 10, Math.abs(e - b) + 10); }
