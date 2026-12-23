// Toolbar, lists, tables and properties. Reads state from S; app.js owns selection and input.
'use strict';
const plural = (n, one, many = one + 's') => `${n.toLocaleString()} ${n === 1 ? one : many}`;
const EYE = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><circle class="pupil" cx="8" cy="8" r="1.9"/><path class="slash" d="M3 13 13 3"/></svg>';
const mark = k => `<i class="mark ${k}" role="img" aria-label="${k === 'e' ? 'Error' : 'Warning'}"></i>`;
const swatch = l => `<i class="sw" style="--c:${lc(l)}"></i>`;

/* ---- facts worked out once from the board ---- */
const NET = B.nets.map((n, i) => ({ i, name: netName(i), rats: [] }));
function facts() {
  for (const n of NET) Object.assign(n, { len: 0, vias: 0, tracks: 0, pins: [], wmin: Infinity, wmax: 0, by: B.layers.map(() => [0, 0]) });
  for (const t of B.tracks) { const n = NET[t[6]], L = Math.hypot(t[2] - t[0], t[3] - t[1]); n.len += L; n.tracks++; n.wmin = Math.min(n.wmin, t[4]); n.wmax = Math.max(n.wmax, t[4]); n.by[t[5]][0] += L; n.by[t[5]][1]++; n.amps = Math.min(n.tracks > 1 ? n.amps : Infinity, ampacity(t[4], t[5])); }
  for (const v of B.vias) NET[v[4]].vias++;
  for (const p of B.parts) { const seen = new Set(); for (const q of p.pads) if (q.net && !seen.has(q.n)) { seen.add(q.n); NET[q.net].pins.push([p, q]); } }
}
// Call after any edit to copper: redraws it and works out again what is still to route.
function changed(nets) { board.build(); facts(); for (const n of new Set(nets)) if (n && !B.nets[n].startsWith('unconnected')) NET[n].rats = ratsOf(n); }
const unrouted = () => NET.reduce((t, n) => t + n.rats.length, 0);
const NET_LIST = NET.filter(n => n.i && !B.nets[n.i].startsWith('unconnected'));
const PART_LIST = B.parts.filter(p => p.pads.length && p.ref);
const byName = (a, b) => String(a).localeCompare(String(b), 'en', { numeric: true });
const SHEET_OF = new Map(SCH.sheets.flatMap((s, i) => s.syms.filter(y => !y.pw).map(y => [y.ref, i])));
const symOf = ref => SCH.sheets[SHEET_OF.get(ref)]?.syms.find(y => y.ref === ref);
const CU_T = B.stackup.find(s => s.type === 'copper').t;
// IPC-2221: current that warms a track by 10 °C. Outer layers cool better than inner ones.
const ampacity = (w, l) => (l === 0 || l === 7 ? 0.048 : 0.024) * 10 ** 0.44 * ((w / 0.0254) * (CU_T / 0.0254)) ** 0.725;
console.assert(Math.abs(ampacity(0.254, 0) - 0.885) < 0.01, 'ampacity'); // 10 mil, 35 µm, outer
const ohms = (len, w) => 1.72e-5 * len / (w * CU_T); // copper resistivity in ohm mm
facts();

/* ---- a sortable table with keyboard selection ---- */
const SORT = {};
function dataTable(el, id, cols, rows, key, selected, pick) {
  const so = SORT[id]; if (so) { const c = cols[so.c], v = c.v; rows = [...rows].sort((a, b) => so.d * (typeof v(a) === 'number' && typeof v(b) === 'number' ? v(a) - v(b) : byName(v(a) ?? '', v(b) ?? ''))); }
  const y = el.scrollTop, had = el.contains(document.activeElement) && document.activeElement.closest('tr[data-k]')?.dataset.k;
  el.innerHTML = rows.length ? `<table class="data"><colgroup>${cols.map(c => `<col style="width:${c.w || 'auto'}">`).join('')}</colgroup><thead><tr>${cols.map((c, i) => `<th class="${c.r ? 'r' : ''}" ${so?.c === i ? `aria-sort="${so.d > 0 ? 'ascending' : 'descending'}"` : ''}><button data-sort="${id}:${i}">${c.t}</button></th>`).join('')}</tr></thead><tbody>${rows.map(r => { const k = key(r), on = selected instanceof Set ? selected.has(k) : String(k) === String(selected); return `<tr data-k="${esc(k)}" tabindex="${on ? 0 : -1}" aria-selected="${on}">${cols.map(c => `<td class="${c.r ? 'r' : ''}">${c.h ? c.h(r) : esc(c.v(r) ?? '')}</td>`).join('')}</tr>`; }).join('')}</tbody></table>` : '<p class="none">No rows match the filter.</p>';
  el.scrollTop = y; const trs = [...el.querySelectorAll('tr[data-k]')], on = trs.find(t => t.getAttribute('aria-selected') === 'true'); if (!on && trs[0]) trs[0].tabIndex = 0; if (on && had === undefined | had === false) { const a = on.offsetTop, h = el.clientHeight; if (a < el.scrollTop + 20 || a > el.scrollTop + h - 20) el.scrollTop = a - h / 2; }
  if (had) trs.find(t => t.dataset.k === had)?.focus({ preventScroll: true });
  el.onclick = e => { const t = e.target.closest('tr[data-k]'); if (t && !e.target.closest('button')) { t.focus({ preventScroll: true }); pick(t.dataset.k, e.shiftKey || e.metaKey || e.ctrlKey); } };
  el.onkeydown = e => { const t = e.target.closest('tr[data-k]'), d = { ArrowDown: 'nextElementSibling', ArrowUp: 'previousElementSibling' }[e.key]; if (!t) return; if (d) { const n = t[d]; if (n) { n.focus(); pick(n.dataset.k); } e.preventDefault(); e.stopPropagation(); } else if (e.key === 'Enter') pick(t.dataset.k); };
}

/* ---- left column: what this view is made of, then one list ---- */
const LISTS = { nets: 'Nets', parts: 'Parts', sheets: 'Sheets' };
function leftPanel() {
  const sch = S.view === 'sch', el = $('#context'); let i = 0;
  if (sch) el.innerHTML = `<h2>Sheets</h2>${sheetRows()}`;
  else el.innerHTML = `<h2>Layers<button class="quiet" popovertarget="viewPop" title="What the board shows (${keyText('viewopts')})">View</button></h2><div class="stk">${B.stackup.filter(s => ['copper', 'core', 'prepreg'].includes(s.type)).map(s => {
    if (s.type !== 'copper') return `<div class="di ${s.type}" title="${s.type === 'core' ? 'Core' : 'Prepreg'}, ${s.mat}, ${fmtU(s.t)}, εr ${s.er}"><i class="xs"></i></div>`;
    const l = i++, n = B.layers[l]; return `<div class="cu ${l === S.layer ? 'on' : ''} ${S.vis[l] ? '' : 'off'}" style="--c:${lc(l)}"><i class="xs"></i><button class="pick" data-layer="${l}" ${l === S.layer ? 'aria-current="true"' : ''}>${n}<small>${LAYER_ROLE[l]}</small></button><button class="eye" data-eye="${l}" aria-pressed="${S.vis[l]}" aria-label="Show ${n}">${EYE}</button></div>`;
  }).join('')}</div>`;
  if (sch && S.list === 'sheets') S.list = 'nets'; $('#listTabs').innerHTML = Object.entries(LISTS).filter(([k]) => !(sch && k === 'sheets')).map(([k, t]) => `<button role="tab" data-list="${k}" aria-selected="${k === S.list}">${t}</button>`).join('') + (S.list === 'nets' ? `<small>${S.unit}</small>` : ''); const f = $('#listFilter'); f.hidden = S.list === 'sheets'; f.placeholder = `Filter ${S.list}`; f.setAttribute('aria-label', f.placeholder); sideList();
}
const sheetRows = () => SCH.sheets.map((s, i) => `<button class="row" data-sheet="${i}" ${i === S.sheet ? 'aria-current="true"' : ''} style="padding-left:${i ? 24 : 12}px"><span>${esc(s.name)}</span><small>${s.syms.filter(y => !y.pw && y.pins.length).length || ''}</small></button>`).join('');
let lastRow = null;
function sideList() {
  const q = $('#listFilter').value.toLowerCase(), el = $('#list'), litNet = S.view === 'sim' && (sim.mode === 'drop' || sim.mode === 'current') ? netIndex(RAILS[sim.rail].net) : board.hl?.net, picked = new Set(itemsOf(S.sel).map(x => x.ref)); let h;
  if (S.list === 'sheets') h = sheetRows();
  else if (S.list === 'nets') h = [...NET_LIST].sort((a, b) => byName(namePlain(a.name), namePlain(b.name))).filter(n => namePlain(n.name).toLowerCase().includes(q)).map(n => `<button class="row" data-net="${n.i}" ${n.i === litNet ? 'aria-current="true"' : ''}><span>${nameHtml(n.name)}</span><small>${n.rats.length ? `<i class="todo">${n.rats.length} to route</i>` : n.len ? fmt(n.len, 1) : ''}</small></button>`).join('');
  else h = [...PART_LIST].sort((a, b) => byName(a.ref, b.ref)).filter(p => (p.ref + ' ' + p.val).toLowerCase().includes(q)).map(p => `<button class="row" data-part="${esc(p.ref)}" ${picked.has(p.ref) ? 'aria-current="true"' : ''}><span>${esc(p.ref)}</span><small>${esc(p.val)}</small></button>`).join('');
  const y = el.scrollTop, foc = el.contains(document.activeElement) && document.activeElement.dataset; el.innerHTML = h || '<p class="none">No match.</p>'; el.scrollTop = y; const on = el.querySelector('[aria-current]'), key = on && S.list + (on.dataset.net || on.dataset.part);
  if (foc) el.querySelector(foc.net ? `[data-net="${foc.net}"]` : foc.part ? `[data-part="${foc.part}"]` : '#none')?.focus({ preventScroll: true }); else if (on && key !== lastRow && (on.offsetTop < y || on.offsetTop > y + el.clientHeight - 24)) el.scrollTop = on.offsetTop - el.clientHeight / 2; lastRow = key;
}

/* ---- violations ---- */
const ISSUE = {
  drill_out_of_range: ['Hole size', 'Every via in this file has a hole size of zero, below the 0.2 mm board minimum. The size was probably lost in a file conversion.', 'Set all via holes to 0.2 mm'],
  lib_footprint_mismatch: ['Footprint differs from library', 'The part was changed on the board, or its library was updated since it was placed.', 'Compare with library'],
  copper_edge_clearance: ['Copper to edge', 'The header pads run to the board edge on purpose: this board has half-holes for soldering flat. Allow it for J1 and J2 to clear the group.', 'Allow for J1 and J2'],
  clearance: ['Clearance', 'Two nets are closer than their net class allows.'], courtyards_overlap: ['Courtyard overlap', 'The keep-clear areas around these parts overlap. Check that they physically fit.'],
  net_conflict: ['Schematic mismatch', 'The pad is on a different net from the one the schematic gives it.', 'Update board from schematic'], annular_width: ['Annular ring', 'The copper ring around the hole is thinner than 0.05 mm.'],
  lib_footprint_issues: ['Footprint library missing', 'The library this footprint came from is not in the project’s list.', 'Choose a library'], holes_co_located: ['Co-located holes', 'Two pads share the same drill position.'],
  power_pin_not_driven: ['Power input not driven', 'Nothing on this net is marked as supplying power. Add a power flag if the supply is off the sheet.', 'Add power flag'], isolated_pin_label: ['Label on one pin', 'A net label that joins nothing else is usually a typo.'], endpoint_off_grid: ['Off grid', 'A pin or wire end off the grid may look connected without being connected.', 'Move to grid'],
  lib_symbol_issues: ['Symbol library missing', 'The library this symbol came from is not in the project’s list.', 'Choose a library'], net_not_bus_member: ['Not a bus member', 'The net is drawn into a bus that does not list it.'], lib_symbol_mismatch: ['Symbol differs from library', 'The library was updated since this symbol was placed.', 'Compare with library'], footprint_link_issues: ['Footprint not found', 'The symbol names a footprint that is not in any library.', 'Choose a footprint'],
};
const issueTitle = x => ISSUE[x[1]]?.[0] || x[1].replace(/_/g, ' ');
const itemText = s => namePlain(s).replace(/\[([^\]]*)\]/g, (_, n) => { return n.startsWith('unconnected') ? '' : netShort(n); }).replace(/, length [\d.]+ mm/, '').replace(/ on [FB]\.Cu( - B\.Cu)?| on In\d\.Cu/, '');
const RANK = Object.fromEntries(['clearance', 'net_conflict', 'courtyards_overlap', 'annular_width', 'holes_co_located', 'copper_edge_clearance', 'drill_out_of_range'].map((k, i) => [k, i]));
let ISSUES = [], NET_ISSUES = new Map(); function readIssues() {
  const row = (x, i, erc) => { const m = x[2].match(/([\d.e+-]+) mm; actual ([\d.e+-]+) mm/), l = x[3].map(q => q[0].match(/ on ((?:[FB]|In\d)\.\w+)/)?.[1]).find(Boolean); return { x, id: (erc ? 's' : 'b') + i, erc, need: m && +m[1], got: m && +m[2], l, a: itemText(x[3][0]?.[0] || ''), b: itemText(x[3][1]?.[0] || ''), px: x[3][0]?.[1], py: x[3][0]?.[2] }; };
  ISSUES = [...B.issues.map((x, i) => row(x, i, false)), ...SCH.erc.map((x, i) => row(x, i, true))].sort((a, b) => a.erc - b.erc || (RANK[a.x[1]] ?? 9) - (RANK[b.x[1]] ?? 9) || (a.got - a.need) - (b.got - b.need));
  NET_ISSUES = new Map(); for (const r of ISSUES) for (const n of new Set(r.x[3].map(q => q[0].match(/\[([^\]]+)\]/)?.[1]).filter(Boolean))) NET_ISSUES.set(n, (NET_ISSUES.get(n) || 0) + 1);
}
const num = (v, d = 3) => v === null || v === undefined ? '' : fmt(v, d);

/* ---- table dock ---- */
const DOCK = {
  drc: { t: 'Board checks', rows: () => ISSUES.filter(r => !r.erc), cols: () => issueCols(false) }, erc: { t: 'Schematic checks', rows: () => ISSUES.filter(r => r.erc), cols: () => issueCols(true) },
  nets: { t: 'Nets and rules', rows: () => NET_LIST, key: n => n.i, sel: () => board.hl?.net, pick: k => { selectNet(+k); if (S.dim === 2) frameNet(+k); }, cols: () => [{ t: 'Net', v: n => namePlain(n.name), h: n => nameHtml(n.name) }, { t: 'Class', v: n => classOf(n.i).name, w: '10%' }, { t: 'Pins', v: n => n.pins.length, r: 1, w: '7%' }, { t: 'Vias', v: n => n.vias, r: 1, w: '7%' }, { t: 'Layers', v: n => n.by.filter(b => b[0]).length, h: n => n.by.map((b, l) => b[0] ? swatch(l) : '').join(''), w: '10%' }, { t: 'Length', v: n => n.len, h: n => fmt(n.len, 2), r: 1, w: '9%' }, { t: 'Width', v: n => n.tracks ? n.wmin : 0, h: n => n.tracks ? widths(n) : '', r: 1, w: '12%' }, { t: 'Class width', v: n => classOf(n.i).width, h: n => fmt(classOf(n.i).width, 3), r: 1, w: '10%' }, { t: 'Carries', v: n => n.tracks ? n.amps : 0, h: n => n.tracks ? n.amps.toFixed(2) + ' A' : '', r: 1, w: '9%' }, { t: 'To route', v: n => n.rats.length, h: n => n.rats.length ? `<span class="bad">${n.rats.length}</span>` : '<span class="mut">0</span>', r: 1, w: '9%' }, { t: 'Checks', v: n => NET_ISSUES.get(B.nets[n.i]) || 0, h: n => `<span class="${NET_ISSUES.get(B.nets[n.i]) ? 'bad' : 'mut'}">${NET_ISSUES.get(B.nets[n.i]) || 0}</span>`, r: 1, w: '9%' }] },
  parts: { t: 'Parts', rows: () => S.bom ? bomRows() : PART_LIST, key: p => p.refs ? p.refs[0] : p.ref, sel: () => new Set(itemsOf(S.sel).map(x => x.ref)), pick: (k, add) => S.bom ? setItems(bomRows().find(g => g.refs[0] === k).refs.map(partItem)) : add ? toggleItem(partItem(k)) : selectPart(k), cols: () => S.bom ? [{ t: 'Qty', v: g => g.refs.length, r: 1, w: '7%' }, { t: 'Parts', v: g => g.refs.join(' '), w: '24%' }, { t: 'Value', v: g => g.val, w: '18%' }, { t: 'Footprint', v: g => g.fp, w: '22%' }, { t: 'Description', v: g => g.about }] : [{ t: 'Part', v: p => p.ref, w: '10%' }, { t: 'Value', v: p => p.val, w: '22%' }, { t: 'Footprint', v: p => p.fp.split(':')[1] || p.fp }, { t: 'Sheet', v: p => SCH.sheets[SHEET_OF.get(p.ref)]?.name || '', w: '14%' }, { t: 'Pads', v: p => new Set(p.pads.map(q => q.n).filter(Boolean)).size, r: 1, w: '9%' }] },
  tracks: { t: 'Tracks', rows: () => B.tracks.map((t, i) => ({ t, i, L: Math.hypot(t[2] - t[0], t[3] - t[1]) })), key: r => r.i, sel: () => S.sel?.kind === 'track' && S.sel.i, pick: k => { const t = B.tracks[k]; S.layer = t[5]; selectNet(t[6], [t[0], t[1]], 'board', { kind: 'track', i: +k }); lookAt((t[0] + t[2]) / 2, (t[1] + t[3]) / 2, 45); }, cols: () => [{ t: 'Net', v: r => namePlain(netName(r.t[6])), h: r => nameHtml(netName(r.t[6])) }, { t: 'Layer', v: r => r.t[5], h: r => swatch(r.t[5]) + B.layers[r.t[5]], w: '14%' }, { t: 'Width', v: r => r.t[4], h: r => fmt(r.t[4], 3), r: 1, w: '13%' }, { t: 'Length', v: r => r.L, h: r => fmt(r.L, 2), r: 1, w: '13%' }, { t: 'Resistance', v: r => ohms(r.L, r.t[4]), h: r => (ohms(r.L, r.t[4]) * 1000).toFixed(1) + ' mΩ', r: 1, w: '16%' }, { t: 'Max current', v: r => ampacity(r.t[4], r.t[5]), h: r => ampacity(r.t[4], r.t[5]).toFixed(2) + ' A', r: 1, w: '16%' }] },
  vias: { t: 'Vias', rows: () => B.vias.map((v, i) => ({ v, i })), key: r => r.i, sel: () => S.sel?.kind === 'via' && S.sel.i, pick: k => { const v = B.vias[k]; selectNet(v[4], [v[0], v[1]], 'board', { kind: 'via', i: +k }); lookAt(v[0], v[1], 60); }, cols: () => [{ t: 'Net', v: r => namePlain(netName(r.v[4])), h: r => nameHtml(netName(r.v[4])) }, { t: 'Diameter', v: r => r.v[2], h: r => fmt(r.v[2], 3), r: 1, w: '18%' }, { t: 'Hole', v: r => r.v[3], h: r => r.v[3] < 0.01 ? '<span class="bad">Not set</span>' : fmt(r.v[3], 3), r: 1, w: '18%' }, { t: 'Position', v: r => r.v[0], h: r => `${fmt(r.v[0], 2)}, ${fmt(r.v[1], 2)}`, r: 1, w: '24%' }] },
};
function issueCols(erc) {
  return [{ t: 'Rule', v: r => issueTitle(r.x), h: r => mark(r.x[0]) + issueTitle(r.x), w: '27%' }, { t: 'Between', v: r => [r.a, r.b].filter(Boolean).join(' and ') }, ...(erc ? [{ t: 'Sheet', v: r => r.x[4].split('/')[1] || 'Top level', w: '16%' }] : [{ t: 'Actual', v: r => r.got ?? 99, h: r => num(r.got), r: 1, w: '11%' }, { t: 'Needs', v: r => r.need ?? 99, h: r => num(r.need), r: 1, w: '11%' }])];
}
for (const k of ['drc', 'erc']) Object.assign(DOCK[k], { key: r => r.id, sel: () => S.sel?.kind === 'issue' && ISSUES.find(r => r.x === S.sel.issue)?.id, pick: id => openIssue(ISSUES.find(r => r.id === id).x) });
SORT.parts = { c: 0, d: 1 }; SORT.nets = { c: 0, d: 1 }; const dockFilter = {}; let dockKind = '', dockStamp = '';
function dockHead() {
  const D = DOCK[S.dock], isIssue = S.dock === 'drc' || S.dock === 'erc', kinds = isIssue ? [...new Set(D.rows().map(r => r.x[1]))] : [];
  $('#dockHead').innerHTML = `<div class="tabs" role="tablist" aria-label="Tables">${Object.entries(DOCK).map(([k, d]) => `<button role="tab" data-dock="${k}" aria-selected="${k === S.dock}">${d.t}</button>`).join('')}</div>${isIssue ? `<select id="dockKind" aria-label="Rule"><option value="">All rules (${D.rows().length})</option>${kinds.map(k => `<option value="${k}" ${k === dockKind ? 'selected' : ''}>${ISSUE[k]?.[0] || k} (${D.rows().filter(r => r.x[1] === k).length})</option>`).join('')}</select>` : ''}<input id="dockFilter" type="search" placeholder="Filter" aria-label="Filter table" autocomplete="off" value="${esc(dockFilter[S.dock] || '')}">${S.dock === 'parts' ? `<button class="quiet" data-bom aria-pressed="${S.bom}" title="One row for each value and footprint">Group</button>` : ''}<button class="quiet" data-csv title="Save this table as a CSV file">CSV</button><button class="ibtn" data-dock-close aria-label="Close tables" title="Close"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8"/></svg></button>`;
}
function dockTable() {
  const D = DOCK[S.dock], cols = D.cols(), q = (dockFilter[S.dock] || '').toLowerCase(); let rows = D.rows(); if (dockKind && rows[0]?.x) rows = rows.filter(r => r.x[1] === dockKind); if (q) rows = rows.filter(r => cols.some(c => String(c.v(r)).toLowerCase().includes(q)));
  dataTable($('#dockBody'), S.dock, cols, rows, D.key, D.sel(), D.pick);
}
function dock() {
  const stamp = [S.dock, dockKind, B.issues.length, S.bom].join(); if (stamp !== dockStamp) { dockStamp = stamp; readIssues(); if (S.dock && !DOCK[S.dock].rows().some(r => r.x?.[1] === dockKind)) dockKind = ''; if (S.dock) dockHead(); }
  $('#dock').hidden = !S.dock; if (S.dock) dockTable(); $$('.status [data-dock]').forEach(b => b.setAttribute('aria-pressed', b.dataset.dock === S.dock || (b.id === 'issuesBtn' && S.dock === 'erc')));
}

/* ---- properties ---- */
const widths = n => n.wmin === n.wmax ? fmt(n.wmin, 3) : `${fmt(n.wmin, 2)} to ${fmt(n.wmax, 2)}`;
const field = (id, l, v, extra = '') => `<label><span>${l}</span><input data-field="${id}" id="${id}" value="${v}" autocomplete="off" spellcheck="false" ${extra}></label>`;
const same = a => a.every(v => v === a[0]) ? a[0] : null; // the shared value, or null when they differ
function trackFields(items) { const T = items.map(x => B.tracks[x.i]), w = same(T.map(t => t[4])), l = same(T.map(t => t[5])); return `<div class="fields two">${field('tw', 'Width', w === null ? '' : fmt(w, 3), w === null ? 'placeholder="Mixed"' : '')}<label><span>Layer</span><select id="tl">${l === null ? '<option value="" selected>Mixed</option>' : ''}${B.layers.map((n, i) => `<option value="${i}" ${i === l ? 'selected' : ''}>${n}</option>`).join('')}</select></label></div>`; }
const ALIGN = [['left', 'Align left', 'M2.500 2v12M5 4.500h8v2.500H5zM5 9.500h5V12H5z'], ['centre', 'Align centres', 'M8 2v12M3.500 4.500h9V7h-9zM5 9.500h6V12H5z'], ['right', 'Align right', 'M13.500 2v12M3 4.500h8V7H3zM6 9.500h5V12H6z'], ['top', 'Align top', 'M2 2.500h12M4.500 5v8H7V5zM9.500 5v5H12V5z'], ['middle', 'Align middles', 'M2 8h12M4.500 3.500v9H7v-9zM9.500 5v6H12V5z'], ['bottom', 'Align bottom', 'M2 13.500h12M4.500 3v8H7V3zM9.500 6v5H12V6z'], ['across', 'Space evenly across', 'M2.500 2v12M13.500 2v12M6.500 5h3v6h-3z'], ['down', 'Space evenly down', 'M2 2.500h12M2 13.500h12M5 6.500h6v3H5z']];
function multiProps(items) {
  const by = k => items.filter(x => x.kind === k), ps = by('part').map(x => partByRef.get(x.ref)), tr = by('track'), vi = by('via'), groups = ps.length ? bomRows(ps) : [], nets = [...new Set([...tr.map(x => B.tracks[x.i][6]), ...vi.map(x => B.vias[x.i][4])])], L = tr.reduce((t, x) => { const q = B.tracks[x.i]; return t + Math.hypot(q[2] - q[0], q[3] - q[1]); }, 0);
  return head(`${items.length} selected`, [[ps, 'part'], [tr, 'track'], [vi, 'via']].filter(g => g[0].length).map(g => plural(g[0].length, g[1])).join(', '), [ps.length && ['Rotate', 'rotate', keyText('rotate')], ps.length && [ps.every(p => p.locked) ? 'Unlock' : 'Lock', 'lock'], (tr.length || vi.length) && ['Delete copper', 'delete', 'Delete']])
    + (ps.length > 1 ? sec('Arrange', `<div class="align">${ALIGN.map(([k, t, d]) => `<button class="ibtn" data-act="align:${k}" title="${t}${keyText(k) ? ` (${keyText(k)})` : ''}" aria-label="${t}">${P(d)}</button>`).join('')}</div>`) : '')
    + (tr.length ? sec('Tracks', trackFields(tr) + kv([['Length', fmtU(L, 2)]]), S.unit) : '')
    + (groups.length ? sec('Parts', `<div class="rows">${groups.map(g => `<button class="row" data-pick="${g.refs.join(' ')}" title="Select only these"><span>${esc(g.refs.join(', '))}</span><small>${esc(g.val)}</small></button>`).join('')}</div>`, String(ps.length)) : '')
    + (nets.length ? sec('On nets', `<div class="rows">${nets.map(n => `<button class="row" data-net="${n}"><span>${nameHtml(netName(n))}</span><small>${tr.filter(x => B.tracks[x.i][6] === n).length + vi.filter(x => B.vias[x.i][4] === n).length}</small></button>`).join('')}</div>`, String(nets.length)) : '');
}
// One row for each value and footprint.
function bomRows(list = PART_LIST) { const m = new Map(); for (const p of list) { const k = p.val + '|' + p.fp; if (!m.has(k)) m.set(k, { val: p.val, fp: p.fp.split(':')[1] || p.fp, about: symOf(p.like || p.ref)?.desc || '', refs: [] }); m.get(k).refs.push(p.ref); } for (const g of m.values()) g.refs.sort(byName); return [...m.values()].sort((a, b) => byName(a.refs[0], b.refs[0])); }
const routeLen = R => (R.segs || []).reduce((t, s) => t + Math.hypot(s[2] - s[0], s[3] - s[1]), 0);
// Surface tracks only: IPC-2141 microstrip over the next plane.
const zline = (w, l) => { if (l && l !== 7) return null; const d = B.stackup.filter(s => s.type === 'prepreg' || s.type === 'core').at(l ? -1 : 0), z = 87 / Math.sqrt(d.er + 1.41) * Math.log(5.98 * d.t / (0.8 * w + CU_T)); return z > 0 ? z : null; };
const routeLive = R => kv([['Layer', swatch(S.layer) + B.layers[S.layer]], ['Length', fmtU((R.len || 0) + routeLen(R), 2)], ['Net total', fmtU(NET[R.net].len + routeLen(R), 2)], ['Carries', ampacity(R.w, S.layer).toFixed(2) + ' A'], ['Impedance', zline(R.w, S.layer) ? `${zline(R.w, S.layer).toFixed(0)} Ω` : '<span class="mut">Inner layer</span>'], ['Clearance', R.worst ? `<span class="bad">${fmtU(R.worst.gap, 3)}, needs ${fmt(R.worst.need, 3)}</span>` : `<span class="ok">Over ${fmtU(classOf(R.net).clearance, 3)}</span>`]]);
function routeProps() {
  const R = S.route, c = classOf(R.net);
  return head(nameHtml(netName(R.net)), `Routing, ${c.name} class`) + sec('This track', `<div class="fields two">${field('rw', 'Width', fmt(R.w, 3))}<label><span>Obstacles</span><select id="routeMode">${['Highlight', 'Walk around', 'Push'].map(m => `<option>${m}</option>`).join('')}</select></label></div><div id="routeLive">${routeLive(R)}</div>`, S.unit)
    + sec('While routing', `<dl class="keys">${[['Space', 'Turn the corner the other way'], ['+ or −', 'Via, then the next layer'], ['2', 'Via, same layer'], ['3', 'Next width'], ['Tab', 'Type a width'], ['⌫', 'Take back the last corner'], ['Esc', 'Stop']].map(([k, t]) => `<div><dt>${k}</dt><dd>${t}</dd></div>`).join('')}</dl>`);
}
// Simulated results against their limits. The first figures were solved with the loads in sim.js.
const FIRST = [0.004328, 0.0107, 0.00565, 0.040114, 46.17]; // volts for each of RAILS, then °C
const worstDrop = i => { const c = sim.cache.get(i + JSON.stringify(RAILS[i])); return c ? Math.max(...c.drop.map(v => v ?? Infinity)) : FIRST[i]; };
const railRow = (i, attr) => { const r = RAILS[i], v = worstDrop(i), ok = v <= 0.03 * r.volts; return `<button class="row" ${attr}><span>${esc(r.label.split(',')[0])}</span><small>${v === undefined ? '' : (v * 1000).toFixed(1) + ' of ' + (30 * r.volts).toFixed(0) + ' mV'}</small><b class="${ok ? 'ok' : 'bad'}">${ok ? 'Pass' : 'Fail'}</b></button>`; };
function limits() { const g = signals.build(), c = sim.cache.get('heat' + JSON.stringify(HEAT)), hot = c ? Math.max(...c.temps) : FIRST[4]; return `<div class="rows">${RAILS.map((_, i) => railRow(i, `data-act="rail:${i}"`)).join('')}<button class="row" data-act="heat"><span>Hottest point</span><small>${hot.toFixed(1)} of 85 °C</small><b class="${hot <= 85 ? 'ok">Pass' : 'bad">Fail'}</b></button><button class="row" data-act="signals"><span>USB pair, 90 Ω</span><small>${Math.round(g.out * 100)}% outside</small><b class="${g.out > 0.1 ? 'bad' : 'ok'}">${g.out > 0.1 ? 'Fail' : 'Pass'}</b></button></div>`; }
const kv = (rows, two) => `<dl class="kv ${two ? 'two' : ''}">${rows.filter(Boolean).map(([a, b]) => `<dt>${a}</dt><dd>${b}</dd>`).join('')}</dl>`;
const sec = (h, body, note = '') => `<section class="sec ${S.shut.has(h) ? 'shut' : ''}"><h3><button data-shut="${h}" aria-expanded="${!S.shut.has(h)}">${h}</button>${note ? `<small>${note}</small>` : ''}</h3><div class="in">${body}</div></section>`;
const head = (t, sub, acts = []) => `<header><h2>${t}</h2>${sub ? `<p>${sub}</p>` : ''}${acts.filter(Boolean).length ? `<div class="btns">${acts.filter(Boolean).map(([l, a, h]) => `<button class="btn" data-act="${a}" ${h ? `title="${h}"` : ''}>${l}</button>`).join('')}</div>` : ''}</header>`;
const netLink = i => i ? `<button class="link" data-net="${i}">${nameHtml(netName(i))}</button>` : '';
const partLink = r => `<button class="link" data-part="${esc(r)}">${esc(r)}</button>`;
const lbars = by => { const m = Math.max(...by.map(v => v[0]), 0.001); return `<table><tbody>${by.map((v, l) => v[0] ? `<tr><td style="width:66px">${swatch(l)}${B.layers[l]}</td><td><i class="bar" style="--c:${lc(l)};width:${v[0] / m * 100}%"></i></td><td class="r" style="width:42px">${v[1]}</td><td class="r" style="width:66px">${fmt(v[0], 2)}</td></tr>` : '').join('')}</tbody></table>`; };
function properties() {
  const el = $('#right'), s = S.sel, y = el.scrollTop, was = el.dataset.for;
  el.innerHTML = S.view === 'sim' ? (sim.mode === 'signals' ? signalProps() : simProps()) : S.route ? routeProps() : s?.kind === 'multi' ? multiProps(s.items) : s?.kind === 'part' ? partProps(s.ref) : ['net', 'track', 'via'].includes(s?.kind) ? netProps(s) : s?.kind === 'schnet' ? head(nameHtml(netShort(s.name)), 'Net, schematic only') : s?.kind === 'issue' ? issueProps(s.issue) : S.view === 'sch' ? sheetProps() : boardProps();
  el.dataset.for = JSON.stringify([S.view, sim.mode, !!S.route, s?.kind, s?.ref ?? s?.net ?? s?.i, s?.kind === 'issue' && ISSUES.findIndex(r => r.x === s.issue)]); el.scrollTop = el.dataset.for === was ? y : 0; if (s?.kind === 'part' && $('#fpv')) preview(partByRef.get(s.ref));
}
// Checks, grouped, so the whole state of the design fits in a few lines.
function checks(erc) { const m = new Map(); for (const r of ISSUES) if (r.erc === erc) { const g = m.get(r.x[1]) || [r.x[0], issueTitle(r.x), 0]; g[2]++; m.set(r.x[1], g); } return `<div class="rows">${[...m].map(([k, g]) => `<button class="row" data-kind="${k}">${mark(g[0])}<span>${g[1]}</span><small>${g[2]}</small></button>`).join('')}</div>`; }
function boardProps() {
  const by = B.layers.map((_, l) => NET.reduce((t, n) => [t[0] + n.by[l][0], t[1] + n.by[l][1]], [0, 0])), sum = B.stackup.reduce((t, s) => t + s.t, 0);
  return head('Board', `${fmt(EDGE_BOX[2] - EDGE_BOX[0], 1)} × ${fmtU(EDGE_BOX[3] - EDGE_BOX[1], 1)}, ${B.layers.length} layers`) + sec('Routing', kv([['Nets', NET_LIST.length], ['To route', unrouted() ? `<span class="bad">${unrouted()}</span>` : '<span class="ok">None</span>'], ['Parts', PART_LIST.length], ['Vias', B.vias.length]], true)) + sec('Checks', checks(false), String(B.issues.length)) + sec('Simulation', limits(), 'example loads')
    + sec('Net classes', `<table><thead><tr><th>Class</th><th class="r">Width</th><th class="r">Clearance</th></tr></thead><tbody>${B.classes.map(c => `<tr><td>${c.name}</td><td class="r"><input data-cls="${c.name}:width" value="${fmt(c.width, 3)}" aria-label="${c.name} width" autocomplete="off"></td><td class="r"><input data-cls="${c.name}:clearance" value="${fmt(c.clearance, 3)}" aria-label="${c.name} clearance" autocomplete="off"></td></tr>`).join('')}</tbody></table>`, S.unit) + sec('Copper by layer', lbars(by), S.unit)
    + sec('Stackup', `<table><thead><tr><th>Layer</th><th>Material</th><th class="r">µm</th><th class="r">εr</th></tr></thead><tbody>${B.stackup.filter(s => s.t).map(s => { const l = B.layers.indexOf(s.name); return `<tr><td>${l >= 0 ? swatch(l) : ''}${l >= 0 || s.name.includes('Mask') ? s.name : s.type === 'core' ? 'Core' : 'Prepreg'}</td><td>${s.mat || (l >= 0 ? 'Copper' : 'Mask')}</td><td class="r">${Math.round(s.t * 1000)}</td><td class="r">${s.er || ''}</td></tr>`; }).join('')}</tbody></table>`, fmtU(sum, 2));
}
function sheetProps() {
  const s = schem.sh, parts = s.syms.filter(y => !y.pw && y.pins.length); return head(esc(s.name), `Sheet ${S.sheet + 1} of ${SCH.sheets.length}`)
    + sec('Parts', parts.length ? `<div class="rows">${parts.sort((a, b) => byName(a.ref, b.ref)).map(y => `<button class="row" data-part="${esc(y.ref)}"><span>${esc(y.ref)}</span><small>${esc(y.val)}</small></button>`).join('')}</div>` : '<p>Only sheets here.</p>', String(parts.length)) + sec('Checks', checks(true), String(SCH.erc.length));
}
function partProps(ref) {
  const p = partByRef.get(ref), y = symOf(p?.like || ref); if (!p) return head(esc(ref), esc(y?.val || '')); const pins = p.pads.filter((q, k, a) => q.n && a.findIndex(r => r.n === q.n) === k).sort((a, b) => byName(a.n, b.n)), many = pins.length > 18 && !S.allPins, f = (id, l, v) => `<label><span>${l}</span><input data-field="${id}" id="${id}" value="${v}" autocomplete="off" spellcheck="false"></label>`, issues = ISSUES.filter(r => new RegExp(`\\b${ref}\\b`).test(r.x[3].map(q => q[0]).join(' ')));
  return head(esc(p.ref), esc(p.val), [['Rotate', 'rotate', keyText('rotate')], [p.locked ? 'Unlock' : 'Lock', 'lock'], S.view === 'board' && ['In schematic', 'schematic'], S.view === 'sch' && ['On board', 'board'], HEAT.parts.some(h => h[0] === ref) && ['Heat', 'heat'], /^http/.test(y?.ds) && ['Datasheet', 'datasheet']]) + `<canvas class="fpv" id="fpv" aria-label="Footprint of ${esc(ref)}"></canvas>`
    + sec('Position', `<div class="fields">${f('px', 'X', fmt(p.x, 3))}${f('py', 'Y', fmt(p.y, 3))}${f('pr', 'Angle', p.r)}</div>${p.added ? '<p>Not in the schematic yet.</p>' : ''}`, `${p.s ? 'Bottom' : 'Top'}, ${S.unit}`)
    + sec('Pins', `<table><tbody>${pins.slice(0, many ? 18 : 999).map(q => `<tr><td style="width:36px" class="mut">${esc(q.n)}</td><td>${q.f && q.f !== q.n ? nameHtml(q.f) : ''}</td><td class="r">${B.nets[q.net]?.startsWith('unconnected') || !q.net ? '<span class="mut">Not connected</span>' : netLink(q.net)}</td></tr>`).join('')}</tbody></table>${many ? `<button class="link more" data-allpins>Show all ${pins.length}</button>` : ''}`, String(pins.length))
    + (issues.length ? sec('Checks', `<div class="rows">${issues.slice(0, 12).map(r => `<button class="row" data-issue="${r.id}">${mark(r.x[0])}<span>${issueTitle(r.x)}</span><small>${num(r.got)}</small></button>`).join('')}</div>`, String(issues.length)) : '')
    + sec('Library', kv([y?.desc && ['About', esc(y.desc)], ['Footprint', esc(p.fp.split(':')[1] || p.fp)], ['Symbol', esc(y?.lib || '')], ['Sheet', esc(SCH.sheets[SHEET_OF.get(ref)]?.name || '')]]));
}
function netProps(s) {
  const t = s.kind === 'track' ? B.tracks[s.i] : null, v = s.kind === 'via' ? B.vias[s.i] : null, net = t ? t[6] : v ? v[4] : s.net, n = NET[net], c = classOf(net), pours = [...new Set(B.zones.filter(z => z.n === net && !z.t).map(z => z.l))], rail = RAILS.findIndex(r => r.net === B.nets[net]); let top = '';
  if (t) { const L = Math.hypot(t[2] - t[0], t[3] - t[1]); top = sec('This track', trackFields([s]) + kv([['Length', fmt(L, 2)], ['Carries', `${ampacity(t[4], t[5]).toFixed(2)} A`]], true) + '<p class="mut">Current for a 10 °C rise, by IPC-2221.</p>', S.unit); }
  if (v) top = sec('This via', kv([['Diameter', fmt(v[2], 3)], ['Hole', v[3] < 0.01 ? '<span class="bad">Not set</span>' : fmt(v[3], 3)]], true), S.unit);
  return head(nameHtml(netName(net)), n.rats.length ? `<span class="bad">${plural(n.rats.length, 'connection')} to route</span>` : `Net, ${c.name} class`, [rail >= 0 && ['Voltage drop', 'rail:' + rail], c.name === 'USB_DIFF' && ['Impedance', 'signals'], ['Route', 'route', keyText('route')], S.dim === 2 && S.view !== 'sch' ? ['See in 3D', '3d', '3'] : null, S.view === 'sch' && ['On board', 'board'], S.view === 'board' && ['In schematic', 'schematic']]) + top
    + sec('Routing', kv([['Length', fmtU(n.len)], ['Vias', n.vias], n.tracks && ['Width', widths(n)], ['Areas', pours.map(l => B.layers[l]).join(', ') || 'None']].filter(Boolean), true) + (n.len ? lbars(n.by) : ''))
    + sec('Connects', `<table><tbody>${n.pins.slice(0, 60).map(([p, q]) => `<tr><td style="width:52px">${partLink(p.ref)}</td><td style="width:40px" class="mut">${esc(q.n)}</td><td>${q.f ? nameHtml(q.f) : esc(p.val)}</td></tr>`).join('')}</tbody></table>`, String(n.pins.length))
    + sec('Rules', `<label class="field"><span>Class</span><select data-class="${net}">${B.classes.map(k => `<option ${k === c ? 'selected' : ''}>${k.name}</option>`).join('')}</select></label>` + kv([['Clearance', fmt(c.clearance, 3)], ['Track', fmt(c.width, 3)], ['Via', fmt(c.via, 2)], ['Hole', fmt(c.drill, 2)]], true), c.name);
}
function issueProps(x) {
  const T = ISSUE[x[1]] || ['', ''], r = ISSUES.find(r => r.x === x) || {}, same = ISSUES.filter(q => q.x[1] === x[1] && q.erc === r.erc), i = same.indexOf(r);
  return head(mark(x[0]) + issueTitle(x), `${i + 1} of ${same.length}`, [['Previous', 'issue:-1'], ['Next', 'issue:1'], T[2] && [T[2], 'fix']]) + (r.need ? sec('Finding', kv([['Actual', `<b class="bad">${fmtU(r.got, 3)}</b>`], ['Needs', fmtU(r.need, 3)]], true)) : '')
    + sec('Between', x[3].map(q => `<p style="color:var(--ink)">${esc(itemText(q[0]))}</p>`).join('')) + sec('Why it matters', `<p>${T[1]}</p>`);
}
const loadInput = (i, v, name) => `<input data-load="${i}" id="load-${i}" value="${v}" aria-label="${name}" inputmode="decimal" autocomplete="off">`;
function simProps() {
  const R = sim.result, heat = sim.mode === 'heat', r = RAILS[sim.rail]; if (!R) return head('Solving…');
  const near = (() => { let b = null, d = 1e9; for (const p of PART_LIST) { const q = Math.hypot((p.box[0] + p.box[2]) / 2 - R.at[0], (p.box[1] + p.box[3]) / 2 - R.at[1]); if (q < d) { d = q; b = p; } } return b.ref; })(), solve = [['Cells', R.n.toLocaleString()], ['Time', R.ms < 1000 ? Math.round(R.ms) + ' ms' : (R.ms / 1000).toFixed(1) + ' s'], ['Converged', R.ok ? 'Yes' : '<span class="bad">No</span>']];
  if (heat) return head(`${R.hi.toFixed(1)} °C`, `Hottest point, near ${near}`, [['Go to', 'hot'], S.dim === 2 && ['See in 3D', '3d', '3']])
    + sec('Heat sources', `<table><thead><tr><th>Part</th><th class="r">Peak °C</th><th class="r">Watts</th></tr></thead><tbody>${HEAT.parts.map(([ref, w, n], i) => `<tr><td>${partLink(ref)} <span class="mut">${n}</span></td><td class="r">${R.temps[i].toFixed(1)}</td><td class="r">${loadInput(i, w, ref + ' power in watts')}</td></tr>`).join('')}</tbody></table>`, `${R.total.toFixed(2)} W`)
    + sec('Surroundings', kv([['Air, °C', `<input data-ambient id="ambient" value="${HEAT.ambient}" aria-label="Air temperature" inputmode="decimal">`], ['Cooling', 'Still air, both sides']])) + sec('Method', kv(solve) + '<p>Power figures are examples. Heat spreads through the real copper; parts have no height and airflow is even.</p>');
  const seen = R.drop.map((v, i) => [v, i]).filter(d => d[0] !== null).sort((a, b) => b[0] - a[0])[0], limit = 0.03 * r.volts;
  return head(sim.mode === 'drop' ? (seen ? sim.show(seen[0]) : 'No path') : `${R.hi.toFixed(0)} A/mm²`, sim.mode === 'drop' ? (seen ? `Lost on the way to ${r.loads[seen[1]][0]}. ${seen[0] <= limit ? '<span class="ok">Within</span>' : '<span class="bad">Over</span>'} the 3% limit` : '') : `Busiest point, on ${B.layers[R.at[2]]} near ${near}`, [['Go to', 'hot'], S.dim === 2 && ['See in 3D', '3d', '3']])
    + sec('Power nets', `<div class="rows">${RAILS.map((q, i) => railRow(i, `data-rail="${i}" ${i === sim.rail ? 'aria-current="true"' : ''}`)).join('')}</div>`) + sec(esc(r.label), `${kv([['Source', `${partLink(r.src[0])}, ${r.volts} V`], ['Current', R.total.toFixed(2) + ' A'], ['Lost as heat', (R.loss * 1000).toFixed(1) + ' mW']])}`)
    + sec('Loads', `<table><thead><tr><th>Part</th><th class="r">Drop, mV</th><th class="r">Amps</th></tr></thead><tbody>${r.loads.map(([ref, , a, n], i) => `<tr><td>${partLink(ref)} <span class="mut">${n}</span></td><td class="r">${R.drop[i] === null ? 'Open' : (R.drop[i] * 1000).toFixed(2)}</td><td class="r">${loadInput(i, a, ref + ' current in amps')}</td></tr>`).join('')}</tbody></table>`)
    + sec('Method', kv(solve) + `<p>Load currents are examples. Vias have no hole size in this file, so 0.2 mm is assumed. The ground return is not included.${sim.mode === 'current' ? ` Colours stop at ${R.top.toFixed(1)} A/mm² so small hot spots do not hide the rest.` : ''}</p>`);
}
function signalProps() { const c = B.classes[1]; return head('USB D+/D−', 'Differential pair, 90 Ω ± 10%') + sec('Rules', kv([['Width', fmt(c.dpw, 3)], ['Gap', fmt(c.dpg, 3)], ['Clearance', fmt(c.clearance, 3)]]), c.name) + sec('Reference', kv([['Layer', swatch(1) + B.layers[1]], ['Height', fmtU(0.1, 2)], ['εr', '4.5']])) + sec('Nets', `<div class="rows">${['/Debugger/D+', '/Debugger/D-'].map(n => NET[netIndex(n)]).map(n => `<button class="row" data-net="${n.i}"><span>${n.name}</span><small>${fmtU(n.len)}</small></button>`).join('')}</div>`); }
function preview(p, cv = $('#fpv')) {
  const w = cv.clientWidth, h = cv.clientHeight, d = Math.min(devicePixelRatio || 1, 2), c = cv.getContext('2d'); if (!p.box || !w) return; cv.width = w * d; cv.height = h * d; const b = p.box, s = Math.min((w - 20) / (b[2] - b[0]), (h - 16) / (b[3] - b[1])), X = (b[0] + b[2]) / 2, Y = (b[1] + b[3]) / 2, m = p.s ? -1 : 1; c.setTransform(d * s * m, 0, 0, d * s, d * (w / 2 - X * s * m), d * (h / 2 - Y * s)); const l = p.s ? 7 : 0;
  for (const q of p.pads) { if (q.l === -2) continue; const P = new Path2D(); addPad(P, q); c.fillStyle = q.l === -1 ? css('--gold') : lc(l); c.globalAlpha = board.hl && board.hl.net !== q.net ? 0.4 : 1; c.fill(P); if (q.d) { c.fillStyle = css('--ground'); c.beginPath(); c.arc(q.x, q.y, Math.min(...q.d) / 2, 0, 7); c.fill(); } } c.globalAlpha = 1; c.lineCap = 'round';
  for (const g of p.g) { if (g[1] === 't') continue; const k = g[0][1]; c.strokeStyle = k === 's' ? css('--silk') : css('--ink3'); c.lineWidth = k === 's' ? Math.max(0.1, 1 / s) : 0.8 / s; c.globalAlpha = k === 'c' ? 0.5 : 0.85; c.beginPath(); c.moveTo(g[3], g[4]); for (let i = 5; i < g.length; i += 2) c.lineTo(g[i], g[i + 1]); c.stroke(); } c.globalAlpha = 1;
  const fx = board.cam.fx; board.cam.fx = m; for (const q of p.pads) if (q.n && q.l !== -2 && !q.d) { const v = Math.abs(((q.a % 180) + 180) % 180 - 90) < 45, W = v ? q.h : q.w, H = v ? q.w : q.h, z = Math.min(Math.min(W, H) * 0.7, Math.max(W, H) / q.n.length * 1.3, 13 / s); if (z * s < 5) continue; c.fillStyle = S.theme === 'dark' ? '#0d0e10' : '#fff'; board.text(c, q.n, q.x, q.y, H > W * 1.15 ? 90 : 0, z, 'center', 700); } board.cam.fx = fx;
}

/* ---- one toolbar, contents follow the view ---- */
const P = d => `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="${d}"/></svg>`;
const SELECT = ['select', 'Select', P('M4 2.500v10l2.600-2.400 1.700 3.700 1.700-.8-1.700-3.600H12z')];
const TOOLS = [SELECT, ['route', 'Route', P('M3.500 12.500H7l4-4v-5M2 12.500a1.500 1.500 0 1 0 3 0 1.500 1.500 0 0 0-3 0M9.500 3.500a1.500 1.500 0 1 0 3 0 1.500 1.500 0 0 0-3 0')], ['pair', 'Route pair', P('M2 10h4l4-4V2M2 14h5.500L14 7.500V2')], ['tune', 'Tune length', P('M1.500 8h2V4h2.500v8h2.500V4H11v4h3.500')], ['via', 'Via', P('M8 2.500a5.500 5.500 0 1 0 0 11 5.500 5.500 0 0 0 0-11M8 5.800a2.200 2.200 0 1 0 0 4.400 2.200 2.200 0 0 0 0-4.400')], ['zone', 'Copper area', P('M2.500 5 8 2.500 13.500 6l-2 7.500H4zM5 7l5 5M7.500 5.500l4 4')], ['part', 'Place part', P('M5 3.500h6v9H5zM2.500 5.500H5M2.500 8H5M2.500 10.500H5M11 5.500h2.500M11 8h2.500M11 10.500h2.500')], ['measure', 'Measure', P('M2 10.500 10.500 2 14 5.500 5.500 14zM5 7.500l1.500 1.500M7.500 5 9 6.500')]];
const SCH_TOOLS = [SELECT, ['wire', 'Wire', P('M2 12.500h6v-9h6')], ['bus', 'Bus', P('M2 13h5V4h7M2 11h3V2h9')], ['label', 'Net label', P('M2.500 5h7l4 3-4 3h-7z')], ['symbol', 'Place part', P('M4.500 3.500h7v9h-7zM2 6h2.500M2 10h2.500M11.500 8H14')], ['power', 'Power', P('M8 13V5M4.500 6.500 8 3l3.500 3.500')], ['nc', 'No-connect', P('m4 4 8 8M12 4l-8 8')], ['sheet', 'Sheet', P('M2.500 3h11v10h-11zM2.500 6h11')]];
const toolSet = () => S.view === 'sch' ? SCH_TOOLS : TOOLS;
function toolStrip() {
  const el = $('#tools'); if (S.view === 'sim') { el.innerHTML = `<div class="modes" role="group" aria-label="Simulation">${[['drop', 'Voltage drop'], ['current', 'Current'], ['heat', 'Heat'], ['signals', 'Signals']].map(([k, t]) => `<button data-sim="${k}" aria-pressed="${sim.mode === k}">${t}</button>`).join('')}</div>`; return; }
  const on = Object.entries(S.filter).filter(f => f[1]).map(f => f[0]);
  el.innerHTML = toolSet().map(t => { const on = S.tool === t[0], k = keyText(t[0]); return `<button data-tool="${t[0]}" title="${t[1]}${k ? ` (${k})` : ''}" aria-label="${t[1]}" aria-pressed="${on}">${t[2]}${on ? `<span>${t[1]}</span>` : ''}</button>`; }).join('')
    + (S.view === 'sch' ? '' : `<button popovertarget="filterPop" class="filt ${on.length < 5 ? 'on' : ''}" title="What clicks and boxes can select (${keyText('filter')})" aria-label="Selection filter">${P('M2.500 3h11L9.500 8v5l-3-1.500V8z')}${on.length < 5 ? `<span>${on.length ? on.map(k => k[0].toUpperCase() + k.slice(1)).join(', ') : 'Nothing'}</span>` : ''}</button>`);
}
function routeBar() {
  const el = $('#ctx'), R = S.route; if (!R) { el.innerHTML = S.ghost ? `<b>${S.ghost.ref}</b><span>Click to place. Space rotates.</span>` : ''; return; }
  el.innerHTML = `<b>${nameHtml(netName(R.net))}</b>${R.worst ? `<span class="bad">Too close to ${esc(namePlain(netName(R.worst.net)))}</span>` : `<span>${fmtU((R.len || 0) + routeLen(R), 2)}</span>`}`; const live = $('#routeLive'); if (live) live.innerHTML = routeLive(R);
}
