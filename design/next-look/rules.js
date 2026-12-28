// The rules beside the board: which there are, a grid of clearances, and which one holds between two objects.
'use strict';
const rules = { tab: 'list', pick: 'usb', objects: false, pair: null, next: 0 };
const AREA = [172.4, 98.6, 177.4, 111.4];
const LIST = [
  { id: 'keepout', name: 'Antenna keepout', kind: 'Rule area', says: 'No tracks, vias or copper areas', mark: 'area', on: () => false },
  { id: 'usbplug', name: 'USB at the connector', kind: 'Custom rule', says: 'Clearance 0.15 mm on J3 and U3', mark: 'gap', value: 0.15, custom: true, on: it => ['J3', 'U3'].includes(it.part?.ref) && ['/Debugger/D+', '/Debugger/D-'].includes(B.nets[it.net]) },
  { id: 'usb', name: 'USB_DIFF', kind: 'Net class', says: 'Clearance 0.203 mm, track 0.125 mm', mark: 'pair', value: 0.2032, on: it => className(it.net) === 'USB_DIFF' && it.net > 0 },
  { id: 'default', name: 'Default', kind: 'Net class', says: 'Clearance 0.15 mm, track 0.25 mm', mark: 'gap', value: 0.15, on: it => it.net > 0 && className(it.net) === 'Default' },
  { id: 'limit', name: 'Least clearance', kind: 'Board limit', says: 'Clearance 0.1 mm, never less', mark: 'edge', value: 0.1, on: it => it.kind !== 'hole' },
];
const OBJ = ['Track', 'Pad', 'Via', 'Hole', 'Area', 'Edge'], objGaps = {}; OBJ.forEach((a, i) => OBJ.forEach((b, j) => { if (j <= i) objGaps[a + b] = b === 'Hole' || a === 'Hole' ? 0.2 : a === 'Edge' || b === 'Edge' ? 0.127 : a === 'Area' || b === 'Area' ? 0.2 : 0.15; }));
/** Every rule in order for two objects, whether it speaks of them, and the one that holds. */
function chainOf(a, b) {
  const list = LIST.filter(r => r.value).map(r => ({ r, speaks: r.id === 'usbplug' || r.id === 'usb' ? r.on(a) || r.on(b) : r.id === 'default' ? true : r.on(a) || r.on(b) })); let won = null; for (const q of list) if (q.speaks && !won && q.r.id !== 'limit') won = q; if (won && won.r.value < V.limits.clearance) won = list.at(-1); return { list, won: won || list.at(-1), gap: gapBetween(a.shape, b.shape) };
}
function rulesPanel() {
  const T = rules.tab, tabs = segHtml('rulesTab', 'Rules', [['list', 'All rules'], ...(S.on.has('matrix') ? [['grid', 'Clearances']] : []), ...(S.on.has('chain') ? [['chain', 'What applies']] : [])], T); let body = '';
  if (T === 'list') body = `<p class="say">The first rule that fits holds. The arrows change the order.</p><ol class="rulelist">${LIST.map((r, i) => `<li class="${r.id === rules.pick ? 'on' : ''}"><button id="rule-${r.id}" data-act="rule" data-v="${r.id}">${markOf(r.mark)}<span><strong>${esc(r.name)}</strong><small>${esc(r.says)}</small></span><em>${r.kind}</em></button><span class="ud"><button id="up-${r.id}" data-act="ruleup" data-v="${i}" aria-label="Move ${esc(r.name)} up" ${i === 0 || i === LIST.length - 1 ? 'disabled' : ''}>${icon('up')}</button><button id="down-${r.id}" data-act="ruledown" data-v="${i}" aria-label="Move ${esc(r.name)} down" ${i >= LIST.length - 2 ? 'disabled' : ''}>${icon('down')}</button></span></li>`).join('')}</ol>` + ruleCard(LIST.find(r => r.id === rules.pick));
  if (T === 'grid') { const p = pairNow(); body = `${segHtml('rulesObjects', 'Grid of', [[false, 'By class'], [true, 'By object']], rules.objects)}${rules.objects ? '' : `<figure class="draw">${picOf({ pic: PIC.between }, false).svg}</figure>`}` + (rules.objects ? `<div class="scroll"><table class="grid"><thead><tr><th></th>${OBJ.slice(0, -1).map(o => `<th scope="col">${o}</th>`).join('')}</tr></thead><tbody>${OBJ.map((a, i) => `<tr><th scope="row">${a}</th>${OBJ.slice(0, -1).map((b, j) => j > i ? '<td></td>' : `<td><input id="obj-${i}-${j}" data-obj="${a + b}" inputmode="decimal" aria-label="${a} to ${b}, mm" value="${num(objGaps[a + b])}"></td>`).join('')}</tr>`).join('')}</tbody></table></div><p class="say">For nets in Default. A net class can ask for more.</p>` : matrixHtml() + pairSource()); }
  if (T === 'chain') { const [a, b] = rules.pair, C = chainOf(a, b), need = C.won.r.value, bad = C.gap.gap < need - 0.0006; body = `<p class="say">Click two objects on the board.</p><div class="pairof"><span>${esc(a.name)}<small>${esc(netName(a.net))}</small></span><span>${esc(b.name)}<small>${esc(netName(b.net))}</small></span></div><p class="bigfig ${bad ? 'bad' : 'good'}">${mm(Math.max(0, C.gap.gap), 3)} <small>${bad ? 'needs' : 'needs only'} ${num(need)} mm</small></p><ol class="chain">${C.list.map(q => `<li class="${q === C.won ? 'won' : q.speaks ? '' : 'no'}"><span>${esc(q.r.name)}<small>${q.r.kind}</small></span><b>${q.speaks ? num(q.r.value) + ' mm' : "Doesn't fit"}</b>${q === C.won ? '<em>Holds</em>' : ''}</li>`).join('')}</ol>`; }
  return `<div class="ptabs">${tabs}</div>${body}`;
}
function ruleCard(r) {
  if (r.id === 'keepout') { const v = { ...V, ra: { tracks: false, vias: false, pads: true, areas: false, parts: true } }; HOT = null; return `<h3>${r.name}</h3><figure class="draw">${PIC.area2(v)}</figure>`; }
  const i = { usb: 1, default: 0 }[r.id]; HOT = null; TYPED = false; const c = V.classes[i ?? 0], v = { ...V, classes: [{ ...c, clearance: r.value }], pick: 0 }; const n = ITEMS.filter(it => r.on(it)).length, bad = FAULTS.filter(f => f.kind === 'clearance' && r.id === 'usb').length;
  return `<h3>${esc(r.name)}</h3><figure class="draw">${r.id === 'usb' || r.id === 'default' ? PIC.klass(v) : PIC.between({ pairNow: ['Any net', 'Any other net', r.value] })}</figure><dl class="facts"><div><dt>Covers</dt><dd>${n} objects</dd></div>${bad ? `<div><dt>Broken in</dt><dd class="bad">${bad} places <button class="link" id="rule-to-checks" data-act="scene" data-v="checks">Show</button></dd></div>` : ''}${r.custom ? '<div><dt>Kept in</dt><dd>The .kicad_dru file</dd></div>' : ''}</dl>`;
}
function paintRules(c, room) {
  const L = lookOf('next'), px = 1 / cam.s, r = LIST.find(r => r.id === rules.pick); cam.apply(c);
  if (rules.tab === 'chain' && rules.pair) { const [a, b] = rules.pair, C = chainOf(a, b), bad = C.gap.gap < C.won.r.value - 0.0006; for (const it of [a, b]) { c.strokeStyle = L.ink; c.lineWidth = 2.2 * px; c.stroke(grownPath(it.shape, 1.5 * px)); } gapMark(c, C.gap, [mm(Math.max(0, C.gap.gap), 3), `${C.won.r.name}: ${num(C.won.r.value)} mm`], bad ? L.err : L.gold, { room }); return; }
  if (rules.tab !== 'list') { const names = pairNow().slice(0, 2), sample = names.map(n => n); light(c, it => it.net > 0 && sample.includes(className(it.net)) && it.l === S.layer, L); return; }
  if (r.id === 'keepout') { veil(c, L, 0.6); c.fillStyle = stripes(alpha(L.err, 0.75), 9, 1.8); const [x, y, u, v] = AREA; c.fillRect(x, y, u - x, v - y); c.strokeStyle = L.err; c.lineWidth = 2 * px; c.strokeRect(x, y, u - x, v - y); return; } light(c, r.on, L);
}
function veil(c, L, a) { c.save(); c.setTransform(1, 0, 0, 1, 0, 0); c.globalAlpha = a; c.fillStyle = L.board; c.fillRect(0, 0, c.canvas.width, c.canvas.height); c.restore(); cam.apply(c); }
function light(c, test, L) { veil(c, L, 0.74); for (const it of ITEMS) if (test(it) && onLayer(it, S.layer)) { c.fillStyle = it.l < 0 && it.kind !== 'via' ? L.ring : L.copper[S.layer]; fillGrown(c, formOf('next', it), 0); } }
