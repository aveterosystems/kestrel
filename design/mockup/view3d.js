// 3D board: the same view as 2D, tilted. Copper layers are separate sheets, so they can be pulled apart.
'use strict';
// Mask colour: the mask itself, mask over copper, and a swatch.
const MASKS = { blue: ['#12386f', '#1d56a5', '#1d56a5'], green: ['#0f4a2c', '#17703f', '#17703f'], black: ['#15171a', '#24282d', '#15171a'], red: ['#741a1a', '#a62a26', '#a62a26'], purple: ['#3b1a5e', '#5a2b8c', '#5a2b8c'], white: ['#dfe3e2', '#f4f6f5', '#eef1f0'] };
const FACES = { top: [0.001, 0], bottom: [Math.PI - 0.001, Math.PI], front: [Math.PI / 2, 0], back: [Math.PI / 2, Math.PI], left: [Math.PI / 2, -Math.PI / 2], right: [Math.PI / 2, Math.PI / 2], iso: [0.85, -0.42] };
const view3d = {
  on: () => S.dim === 3 || (S.view === 'split' && S.side === '3d'),
  // The same 3D view sits over the board, or in its own half beside it.
  dock() { const home = $(S.view === 'split' && S.side === '3d' ? '#glPane' : '#boardPane'), box = $('#glbox'); if (box.parentElement !== home) { const c = home.querySelector(':scope > canvas'); c ? c.after(box) : home.prepend(box); } if (home.id === 'glPane') { if (S.dim === 3) S.dim = 2; if (!this.init()) { flash('3D needs WebGL and a connection to load its library.'); S.side = 'sch'; return; } box.classList.add('on'); this.resize(); this.paint(); if (!this.placed) { this.placed = true; this.place(...FACES.iso, this.fitDist(), 0, 0); } this.render(); } else { this.placed = false; box.classList.toggle('on', S.dim === 3); } },
  ready: false, spread: 0, W: EDGE_BOX[2] - EDGE_BOX[0], H: EDGE_BOX[3] - EDGE_BOX[1], cx: (EDGE_BOX[0] + EDGE_BOX[2]) / 2, cy: (EDGE_BOX[1] + EDGE_BOX[3]) / 2, T: 1.6,
  init() {
    if (this.ready) return true; if (!window.THREE?.OrbitControls) return false;
    const host = $('#gl'); try { this.r = new THREE.WebGLRenderer({ antialias: true, alpha: true }); } catch { return false; }
    this.r.setPixelRatio(Math.min(devicePixelRatio, 2)); this.r.outputEncoding = THREE.sRGBEncoding; this.r.localClippingEnabled = false; this.knife = new THREE.Plane(new THREE.Vector3(1, 0, 0), 0); host.append(this.r.domElement); this.r.domElement.setAttribute('aria-label', '3D board. Drag to turn, right-drag to move, scroll to zoom.');
    this.scene = new THREE.Scene(); this.cam = new THREE.PerspectiveCamera(28, 1, 1, 2000);
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x5a6b6c, 0.75)); const key = new THREE.DirectionalLight(0xffffff, 0.75); key.position.set(-40, 90, 50); this.scene.add(key); const rim = new THREE.DirectionalLight(0xcfe6ff, 0.3); rim.position.set(60, 30, -60); this.scene.add(rim); const under = new THREE.DirectionalLight(0xffffff, 0.75); under.position.set(40, -90, -50); this.scene.add(under);
    this.ctl = new THREE.OrbitControls(this.cam, this.r.domElement); this.ctl.enableDamping = false; this.ctl.screenSpacePanning = true; this.ctl.minDistance = 8; this.ctl.maxDistance = 500; this.ctl.addEventListener('change', () => { this.depth(); this.render(); });
    this.buildBoard(); this.loadParts(); this.pick(); this.ready = true; return true;
  },
  shape(holes) {
    const f = ([x, y]) => new THREE.Vector2(x - this.cx, this.cy - y), s = new THREE.Shape((holes ? this.notched() : OUTLINE.slice(0, -1)).map(f));
    if (holes) for (const p of B.parts) for (const q of p.pads) if (q.d && q.d[0] >= 0.5 && !(q.y - q.d[0] / 2 < EDGE_BOX[1] + 0.05 || q.y + q.d[0] / 2 > EDGE_BOX[3] - 0.05)) { if (s.holes.some(h => h.userData && Math.hypot(h.userData[0] - q.x, h.userData[1] - q.y) < 0.5)) continue; const h = new THREE.Path(); h.absarc(q.x - this.cx, this.cy - q.y, q.d[0] / 2, 0, Math.PI * 2, true); h.userData = [q.x, q.y]; s.holes.push(h); }
    return s;
  },
  // Half-holes on the edge are drilled on the board line, so they bite into the outline instead of making a hole.
  notched() {
    const cuts = new Map(); for (const p of B.parts) for (const q of p.pads) if (q.d && q.d[0] >= 0.5) cuts.set(q.x.toFixed(2) + ',' + q.y.toFixed(2), [q.x, q.y, q.d[0] / 2]);
    const out = []; for (let i = 0; i < OUTLINE.length - 1; i++) {
      const a = OUTLINE[i], b = OUTLINE[i + 1]; out.push(a); if (Math.abs(a[1] - b[1]) > 0.001 || Math.abs(a[0] - b[0]) < 1) continue; const dir = Math.sign(b[0] - a[0]), inward = a[1] < this.cy ? 1 : -1;
      const on = [...cuts.values()].map(([x, y, r]) => [x, y, r, Math.sqrt(Math.max(0, r * r - (y - a[1]) ** 2))]).filter(([x, , , h]) => h > 0.05 && (x - h - a[0]) * dir > 0 && (b[0] - x - h) * dir > 0).sort((m, n) => (m[0] - n[0]) * dir);
      for (const [x, y, r, h] of on) { const t = Math.atan2((a[1] - y) * inward, h), n = 12; for (let k = 0; k <= n; k++) { const g = t + (Math.PI - 2 * t) * k / n; out.push([x - dir * r * Math.cos(g), y + inward * r * Math.sin(g)]); } }
    }
    return out;
  },
  sheet(geo) { const g = geo.clone(), p = g.attributes.position, uv = new Float32Array(p.count * 2); for (let i = 0; i < p.count; i++) { uv[i * 2] = p.getX(i) / this.W + 0.5; uv[i * 2 + 1] = p.getY(i) / this.H + 0.5; } g.setAttribute('uv', new THREE.BufferAttribute(uv, 2)); g.rotateX(-Math.PI / 2); return g; },
  canvas(px) { const c = document.createElement('canvas'); c.width = px; c.height = Math.round(px * this.H / this.W); return c; },
  tex(px) { const t = new THREE.CanvasTexture(this.canvas(px)); t.encoding = THREE.sRGBEncoding; t.anisotropy = 8; return t; },
  buildBoard() {
    const s = this.shape(true), geo = this.sheet(new THREE.ShapeGeometry(s, 10)), body = new THREE.ExtrudeGeometry(s, { depth: this.T, bevelEnabled: false, curveSegments: 14 }); body.rotateX(-Math.PI / 2);
    this.body = new THREE.Mesh(body, new THREE.MeshStandardMaterial({ color: 0xa8975c, roughness: 0.9, side: THREE.DoubleSide })); this.scene.add(this.body);
    const face = (y, side) => { const m = new THREE.Mesh(geo, new THREE.MeshStandardMaterial({ map: this.tex(3072), roughness: 0.42, metalness: 0.08, side, transparent: true })); m.position.y = y; this.scene.add(m); return m; };
    this.topFace = face(this.T + 0.012, THREE.FrontSide); this.botFace = face(-0.012, THREE.BackSide);
    this.sheets = B.layers.map((_, l) => { const m = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ map: this.tex(2048), side: THREE.DoubleSide, transparent: true, depthWrite: false })); m.renderOrder = 10 - l; m.visible = false; m.userData.l = l; this.scene.add(m); return m; });
    const cyl = new THREE.CylinderGeometry(1, 1, 1, 10, 1, true); this.vias = new THREE.InstancedMesh(cyl, new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.4, metalness: 0.3, transparent: true, side: THREE.DoubleSide }), B.vias.length + 500); this.vias.visible = false; this.scene.add(this.vias);
    this.paint();
  },
  paintFace(mesh, side) {
    const c = mesh.material.map.image, x = c.getContext('2d'), k = c.width / this.W, net = board.hl?.net, l = side ? 7 : 0; x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, c.width, c.height); x.setTransform(k, 0, 0, k, -EDGE_BOX[0] * k, -EDGE_BOX[1] * k);
    const R = S.view === 'sim' ? sim.result : null, D = S.d3, [mask, under] = D.mask ? MASKS[D.color] : ['rgba(0,0,0,0)', '#c98f3c'], out = outlinePath(); x.fillStyle = D.mask ? mask : '#a8975c'; if (D.mask || D.body) x.fill(out); if (S.vis[l]) board.paintLayer(x, l, under, 1, 1);
    if (R?.heat) { x.globalAlpha = 0.86; x.drawImage(R.images[0], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); x.globalAlpha = 0.55; x.strokeStyle = '#fff'; x.lineWidth = 0.05; x.stroke(R.contours); x.globalAlpha = 1; }
    else if (R?.images[l]) { x.fillStyle = 'rgba(8,18,32,.55)'; x.fill(out); x.drawImage(R.images[l], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); }
    x.fillStyle = '#d8ab4a'; if (!R) { x.fill(board.paths[l].pads); } x.fill(board.through);
    if (net && !R) { x.globalAlpha = 0.6; x.fillStyle = '#06131f'; x.fill(out); x.globalAlpha = 1; for (let i = 0; i < 8; i++) { const q = side ? i : 7 - i; if (q !== l && S.vis[q]) board.paintNetLayer(x, net, q, lc(q), 0.1); } board.paintNetLayer(x, net, l, '#ffd977', 0.55); }
    // An inner layer you are working on shows through the board, as if the mask were clear.
    else if (!R && S.others === 'dim' && S.layer % 7) { x.globalAlpha = 0.72; x.fillStyle = '#06131f'; x.fill(out); x.globalAlpha = 1; board.paintLayer(x, S.layer, lc(S.layer), 0.34, 1); }
    x.fillStyle = '#07141a'; x.fill(board.viaHoles); x.fillStyle = x.strokeStyle = D.mask && D.color === 'white' ? '#1a1d1f' : '#eef3f1'; x.lineWidth = 0.13; x.lineCap = 'round'; x.globalAlpha = R ? 0.55 : 1; if (S.show.silk) { x.stroke(board.silk[side]); x.fill(board.silkFill[side]); }
    const fx = board.cam.fx; board.cam.fx = side ? -1 : 1; if (S.show.silk) for (const t of B.texts) if (t[5] === (side ? 'B.SilkS' : 'F.SilkS')) board.text(x, namePlain(t[0]), t[1], t[2], t[3], t[4], t[6], 600); board.cam.fx = fx; x.globalAlpha = 1; mesh.material.map.needsUpdate = true;
  },
  paintSheet(m) {
    const l = m.userData.l, c = m.material.map.image, x = c.getContext('2d'), k = c.width / this.W, net = board.hl?.net, R = S.view === 'sim' ? sim.result : null, light = S.theme === 'light'; x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, c.width, c.height); x.setTransform(k, 0, 0, k, -EDGE_BOX[0] * k, -EDGE_BOX[1] * k);
    const out = outlinePath(); x.globalAlpha = light ? 0.5 : 0.42; x.fillStyle = light ? '#ffffff' : '#203c40'; x.fill(out); x.globalAlpha = 1;
    if (R?.heat) { x.globalAlpha = 0.5; x.drawImage(R.images[0], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); x.globalAlpha = 1; board.paintLayer(x, l, light ? '#13211f' : '#ffffff', 0.05, 0.14); }
    else if (R) { board.paintLayer(x, l, lc(l), 0.04, 0.16); if (R.images[l]) x.drawImage(R.images[l], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); }
    else { const d = net ? 0.16 : S.others === 'dim' && l !== S.layer ? 0.4 : 1; board.paintLayer(x, l, lc(l), 0.3 * d, 0.95 * d); if (net) board.paintNetLayer(x, net, l, light ? lc(l) : '#ffd977', 0.6); }
    x.strokeStyle = lc(l); x.lineWidth = 0.16; x.stroke(out); m.material.map.needsUpdate = true;
  },
  xray() { return this.spread >= 0.02 || S.others === 'hide'; },
  repaint() { clearTimeout(this.soon); this.soon = setTimeout(() => this.on() && this.paint(), 30); },
  paint() { if (!this.scene || !this.on()) return; if (this.xray()) this.sheets.forEach(m => this.paintSheet(m)); this.paintFace(this.topFace, 0); this.paintFace(this.botFace, 1); this.layout(); this.render(); },
  layout() {
    const s = this.spread, gap = 5.5 * s, mid = this.T / 2; const x = this.xray(), D = S.d3; this.body.visible = !x && D.body; this.topFace.visible = this.botFace.visible = !x; this.sheets.forEach((m, l) => { m.visible = x && seen(l); m.position.y = mid + (3.5 - l) * (this.T / 8 + gap); });
    const top = mid + 3.5 * (this.T / 8 + gap), bot = mid - 3.5 * (this.T / 8 + gap); if (this.parts) { this.parts.position.y = s < 0.02 ? 0 : top - this.T + gap * 0.9; this.parts.visible = D.parts && !(S.others === 'hide' && S.layer !== 0); for (const [ref, n] of this.nodes) for (const q of n) q.visible = !S.hide3.has(ref); } this.vias.visible = x || !D.body; if (this.at !== undefined) this.face(); const near = this.vias.visible && B.vias.length <= 5000; if (near) this.vias.count = Math.min(B.vias.length, this.vias.instanceMatrix.count); this.mark();
    if (this.vias.visible) { const M = new THREE.Matrix4(), net = board.hl?.net, col = new THREE.Color(); B.vias.slice(0, this.vias.count).forEach((v, i) => { const on = net && v[4] === net, r = net && !on ? 0 : v[2] / (on ? 3.2 : 6); M.makeScale(r, top - bot, r); M.setPosition(v[0] - this.cx, (top + bot) / 2, v[1] - this.cy); this.vias.setMatrixAt(i, M); this.vias.setColorAt(i, col.set(on ? '#f2bd4a' : '#8fa5a3')); }); this.vias.instanceMatrix.needsUpdate = true; this.vias.instanceColor.needsUpdate = true; this.vias.material.opacity = (net ? 0.6 : 0.35) * S.op.vias; }
  },
  loadParts() {
    if (!window.PARTS_GLB || !THREE.GLTFLoader) return; const b = atob(PARTS_GLB), u = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) u[i] = b.charCodeAt(i);
    new THREE.GLTFLoader().parse(u.buffer, '', g => {
      const o = g.scene, done = new Set(); o.scale.setScalar(1000); o.traverse(m => { if (m.isMesh) { plain(m.geometry, done); m.material = m.material.clone(); m.material.metalness = Math.min(m.material.metalness ?? 0, 0.25); m.material.roughness = 0.55; m.userData.glow = 0; } });
      const refs = new Set(PART_LIST.map(p => p.ref)); this.nodes = new Map(); for (const n of o.children[0].children) { const ref = n.name.replace(/_\d+$/, ''); if (!refs.has(ref)) continue; n.traverse(q => { q.userData.ref = ref; }); n.userData.home = n.matrix.clone(); n.matrixAutoUpdate = false; n.updateMatrix(); n.userData.home.copy(n.matrix); this.nodes.has(ref) ? this.nodes.get(ref).push(n) : this.nodes.set(ref, [n]); } this.parts = new THREE.Group(); o.position.set(-this.cx, 0, -this.cy); this.parts.add(o); this.scene.add(this.parts); this.moved(); this.layout(); this.render(); refresh();
    }, () => {});
  },
  nodes: new Map(), home: new Map(B.parts.filter(p => p.ref).map(p => [p.ref, [p.x, p.y, p.r, p.s]])),
  // Parts follow the 2D board, so a part dragged there moves here too.
  moved() { if (!this.parts) return; for (const [ref, list] of this.nodes) { const p = partByRef.get(ref), h = this.home.get(ref); if (!p || !h) continue; const over = p.s !== h[3], M = new THREE.Matrix4().makeTranslation(p.x / 1000, 0, p.y / 1000).multiply(over ? new THREE.Matrix4().makeTranslation(0, this.T / 1000, 0).multiply(new THREE.Matrix4().makeRotationZ(Math.PI)) : new THREE.Matrix4()).multiply(new THREE.Matrix4().makeRotationY(((over ? -p.r : p.r) - h[2]) * Math.PI / 180)).multiply(new THREE.Matrix4().makeTranslation(-h[0] / 1000, 0, -h[1] / 1000)); for (const n of list) { n.matrix.multiplyMatrices(M, n.userData.home); n.matrixWorldNeedsUpdate = true; } } this.repaint(); this.render(); },
  mark() { if (!this.parts) return; const on = new Set(itemsOf(S.sel).map(x => x.ref)); const ghost = S.view !== 'sim' && !!board.hl?.net; for (const [ref, list] of this.nodes) for (const n of list) n.traverse(m => { if (m.isMesh) { m.material.transparent = ghost; m.material.opacity = ghost ? 0.28 : 1; m.material.depthWrite = !ghost; m.material.emissive?.set(on.has(ref) ? 0xf0b93a : 0); m.material.emissiveIntensity = on.has(ref) ? 0.55 : 0; } }); },
  // Height above the board, from the part's own 3D model.
  height(ref) { const n = this.nodes.get(ref); if (!n) return null; const b = new THREE.Box3(); this.scene.updateMatrixWorld(true); for (const q of n) b.expandByObject(q); return partByRef.get(ref)?.s ? this.parts.position.y - b.min.y : b.max.y - this.parts.position.y - this.T; },
  // Near and far stay close to the board, which keeps thin layers from flickering at long range.
  depth() { const d = this.cam.position.distanceTo(this.ctl.target); this.cam.near = Math.max(0.5, d - 90); this.cam.far = d + 90; this.cam.updateProjectionMatrix(); },
  polar() { const o = new THREE.Spherical().setFromVector3(this.cam.position.clone().sub(this.ctl.target)); return [o.phi, o.theta, o.radius, this.ctl.target.x, this.ctl.target.z]; },
  look(k) { if (!this.ready) return; const a = this.polar(), f = FACES[k]; let az = f[1]; while (az - a[1] > Math.PI) az -= 2 * Math.PI; while (az - a[1] < -Math.PI) az += 2 * Math.PI; this.tween(a, [f[0], az, this.fitDist(), 0, 0], null, 460); },
  // No perspective is a very long lens from very far away; the board stays the same size while it changes.
  setFlat(on) { S.d3.flat = on; if (!this.ready) return; const a = this.cam.fov, b = on ? 1.5 : 28, [p, z, d, x, y] = this.polar(), k = d * Math.tan(a * Math.PI / 360), t0 = performance.now(), step = t => { const e = REDUCED.matches ? 1 : clamp((t - t0) / 320, 0, 1); this.cam.fov = a * (b / a) ** e; this.ctl.maxDistance = 1e5; this.place(p, z, k / Math.tan(this.cam.fov * Math.PI / 360), x, y); if (e < 1) requestAnimationFrame(step); }; requestAnimationFrame(step); refresh(); },
  // The board rolls over sideways, the same way it flips in 2D.
  turnOver() {
    const a = this.polar(), up = a[0] < Math.PI / 2, tilt = up ? a[0] : Math.PI - a[0]; if (tilt > 0.05 || REDUCED.matches) { this.tween(a, [Math.PI - a[0], a[1] + (up ? Math.PI : -Math.PI), a[2], a[3], a[4]], () => S.d3.cut && this.setCut(S.d3.cut), 620); return; }
    cancelAnimationFrame(this.raf); const t0 = performance.now(), T = this.ctl.target.clone(), step = t => { const k = clamp((t - t0) / 520, 0, 1), e = k < 0.5 ? 2 * k * k : 1 - 2 * (1 - k) ** 2, g = Math.PI * (up ? e : 1 - e); if (k === 1) { this.place(up ? Math.PI - 0.001 : 0.001, up ? Math.PI : 0, a[2], a[3], a[4]); return; } this.cam.up.set(0, 0, -1); this.cam.position.set(T.x - Math.sin(g) * a[2], T.y + Math.cos(g) * a[2], T.z); this.cam.lookAt(T); this.cam.up.set(0, 1, 0); this.cam.updateMatrixWorld(); this.render(); this.raf = requestAnimationFrame(step); }; this.raf = requestAnimationFrame(step);
  },
  // Slice the board. Across the length or the width, keeping the far part so the cut faces you.
  setCut(v, way = S.d3.way || 'x') {
    S.d3.cut = v; S.d3.way = way; if (!this.r) return; this.r.clippingPlanes = v ? [this.knife] : [];
    // Takes away the side nearer the camera, so the cut always faces you.
    const X = way === 'x', c = this.cam.position, low = X ? c.x < 0 : c.z < 0, n = low ? 1 : -1, at = this.at = low ? EDGE_BOX[X ? 0 : 1] + v * (X ? this.W : this.H) : EDGE_BOX[X ? 2 : 3] - v * (X ? this.W : this.H); this.knife.normal.set(X ? n : 0, 0, X ? 0 : n); this.knife.constant = -n * (at - (X ? this.cx : this.cy)) + 0.01; this.face(); this.render();
  },
  // The cut face: copper, insulation, holes and barrels exactly where the slice meets them.
  face() {
    const on = S.d3.cut > 0 && this.body.visible, way = S.d3.way, span = way === 'x' ? this.H : this.W; if (this.cap) { this.scene.remove(this.cap); this.cap.geometry.dispose(); this.cap.material.map.dispose(); this.cap.material.dispose(); this.cap = null; } if (!on) return;
    const c = document.createElement('canvas'); c.width = Math.min(4096, Math.round(span * 90)); c.height = 288; sliceFace(c, way, this.at); const t = new THREE.CanvasTexture(c); t.encoding = THREE.sRGBEncoding; t.anisotropy = 8;
    const m = this.cap = new THREE.Mesh(new THREE.PlaneGeometry(span, this.T), new THREE.MeshBasicMaterial({ map: t, transparent: true, side: THREE.DoubleSide })); if (way === 'x') { m.rotation.y = -Math.PI / 2; m.position.set(this.at - this.cx, this.T / 2, 0); } else m.position.set(0, this.T / 2, this.at - this.cy); this.scene.add(m);
  },
  picture() { if (!this.ready) return; this.r.render(this.scene, this.cam); this.r.domElement.toBlob(b => { const a = document.createElement('a'); a.href = URL.createObjectURL(b); a.download = 'RoyalBlue54L-Feather-3d.png'; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000); flash('Saved the picture.'); }); },
  turnCube() { const e = this.cam.matrixWorldInverse.elements, f = v => v.toFixed(4); $('#cube').style.transform = `matrix3d(${[f(e[0]), f(-e[1]), f(e[2]), 0, f(-e[4]), f(e[5]), f(-e[6]), 0, f(e[8]), f(-e[9]), f(e[10]), 0, 0, 0, 0, 1].join()})`; },
  render() {
    if (!this.r || !this.on()) return; this.r.render(this.scene, this.cam); this.turnCube(); const tags = $('#gltags'); if (this.spread < 0.12) { tags.replaceChildren(); return; }
    const w = this.r.domElement.clientWidth, h = this.r.domElement.clientHeight; if (tags.children.length !== 8) tags.replaceChildren(...B.layers.map(n => Object.assign(document.createElement('span'), { textContent: n })));
    const v = new THREE.Vector3(); [...tags.children].forEach((t, l) => { let best = null; for (const [a, b] of [[-1, -1], [-1, 1], [1, -1], [1, 1]]) { v.set(a * this.W / 2, this.sheets[l].position.y, b * this.H / 2).project(this.cam); if (!best || v.x < best[0]) best = [v.x, v.y]; } t.style.setProperty('--c', lc(l)); t.hidden = !S.vis[l]; t.style.transform = `translate(${clamp((best[0] + 1) / 2 * w - t.offsetWidth - 8, 4, w - 60)}px, ${(1 - best[1]) / 2 * h - 10}px)`; });
  },
  resize() { if (!this.r) return; const h = $('#gl'), w = h.clientWidth, k = h.clientHeight; if (!w || !k) return; this.r.setSize(w, k, true); this.cam.aspect = w / k; this.cam.updateProjectionMatrix(); this.render(); },
  place(polar, az, dist, tx, tz) { this.ctl.target.set(tx, this.T / 2, tz); this.cam.position.setFromSphericalCoords(dist, clamp(polar, 0.001, Math.PI - 0.001), az).add(this.ctl.target); this.cam.lookAt(this.ctl.target); this.ctl.update(); this.depth(); },
  fitDist() { const v = Math.tan(this.cam.fov * Math.PI / 360), extra = this.spread * 22; return Math.max((this.W * 0.56 + 3) / (v * this.cam.aspect), (this.H * 0.8 + 6 + extra) / v) * 1.04; },
  tween(a, b, done, ms = 620) { cancelAnimationFrame(this.raf); if (REDUCED.matches) { this.place(...b); done?.(); return; } const t0 = performance.now(), step = t => { const k = clamp((t - t0) / ms, 0, 1), e = k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2; this.place(...a.map((v, i) => v + (b[i] - v) * e)); if (k < 1) this.raf = requestAnimationFrame(step); else done?.(); }; this.raf = requestAnimationFrame(step); },
  // The 3D camera starts exactly over the 2D view, then tilts. Going back does the reverse.
  flat() { const c = board.cam; return [c.fx < 0 ? Math.PI : 0, c.fx < 0 ? Math.PI : 0, c.h / c.s / 2 / Math.tan(this.cam.fov * Math.PI / 360), c.x - this.cx, c.y - this.cy]; },
  enter() { if (!this.init()) return false; this.dock(); this.resize(); this.paint(); $('#glbox').classList.add('on'); const f = this.flat(); this.place(...f); this.render(); this.tween(f, [board.cam.fx < 0 ? Math.PI - 0.85 : 0.85, board.cam.fx < 0 ? Math.PI - 0.42 : -0.42, this.fitDist(), 0, 0]); return true; },
  leave(done) { const o = this.cam.position.clone().sub(this.ctl.target), s = new THREE.Spherical().setFromVector3(o), end = this.flat(); while (s.theta - end[1] > Math.PI) s.theta -= 2 * Math.PI; while (s.theta - end[1] < -Math.PI) s.theta += 2 * Math.PI; this.tween([s.phi, s.theta, s.radius, this.ctl.target.x, this.ctl.target.z], end, () => { $('#glbox').classList.remove('on'); $('#gltags').replaceChildren(); done(); }, 420); },
  setSpread(v) { const was = this.spread; this.spread = v; if (was < 0.02 && v >= 0.02) { this.sheets.forEach(m => this.paintSheet(m)); } this.layout(); this.render(); },
  pick() {
    let d = null; const el = this.r.domElement; el.addEventListener('pointerdown', e => d = [e.clientX, e.clientY]); el.addEventListener('pointerup', e => {
      if (!d || Math.hypot(e.clientX - d[0], e.clientY - d[1]) > 4) return; const r = el.getBoundingClientRect(), ray = new THREE.Raycaster(); ray.setFromCamera(new THREE.Vector2((e.clientX - r.left) / r.width * 2 - 1, 1 - (e.clientY - r.top) / r.height * 2), this.cam); const kept = h => !S.d3.cut || this.knife.distanceToPoint(h.point) > 0, flatHit = ray.intersectObjects(this.xray() ? this.sheets.filter(m => m.visible) : [this.topFace, this.botFace]).filter(kept), solid = this.parts?.visible ? ray.intersectObject(this.parts, true).filter(h => h.object.userData.ref && !S.hide3.has(h.object.userData.ref) && kept(h))[0] : null, ref = solid && (!flatHit[0] || solid.distance < flatHit[0].distance) ? solid.object.userData.ref : null;
      if (e.button === 2) { if (S.view !== 'sim') openMenu(ref ? menuFor({ part: ref }) : ['see-top', 'see-bottom', 'see-iso', null, 'bodies', 'ortho', 'image'].map(k => k && cmdItem(k)).concat(S.hide3.size ? [null, ['Show all parts in 3D', () => { S.hide3.clear(); this.layout(); this.render(); }]] : []), e.clientX, e.clientY); return; }
      if (ref) { selectPart(ref, 'board'); return; }
      for (const h of flatHit) {
        const x = h.point.x + this.cx, y = h.point.z + this.cy, l = this.xray() ? h.object.userData.l : h.object === this.topFace ? 0 : 7, net = this.netAt(x, y, l); if (net) { selectNet(net, [x, y], 'board'); return; }
        if (!this.xray()) { const p = B.parts.find(p => p.box && p.pads.length && (p.s ? 7 : 0) === l && x > p.box[0] && x < p.box[2] && y > p.box[1] && y < p.box[3]); if (p) { selectPart(p.ref, 'board'); return; } }
      } clearSel();
    });
  },
  netAt(x, y, l) { for (const p of B.parts) for (const q of p.pads) if (q.net && onLayer(q, l) && board.padHit(x, y, q)) return q.net; for (const t of B.tracks) if (t[5] === l && segDist(x, y, t[0], t[1], t[2], t[3]) < t[4] / 2 + 0.12) return t[6]; if (this.xray()) for (const z of B.zones) if (z.l === l && inPoly(x, y, z.p)) return z.n; return 0; },
};

// Where a line across the board (x or y held at v) meets a closed outline: pairs of in and out.
function crossings(p, way, v) { const o = [], a = way === 'x' ? 0 : 1, b = 1 - a; for (let i = 0, j = p.length - 2; i < p.length; j = i, i += 2) if ((p[i + a] > v) !== (p[j + a] > v)) o.push(p[i + b] + (v - p[i + a]) / (p[j + a] - p[i + a]) * (p[j + b] - p[i + b])); o.sort((m, n) => m - n); const out = []; for (let i = 0; i + 1 < o.length; i += 2) out.push([o[i], o[i + 1]]); return out; }
// The same for a round-ended bar: tracks, vias and pads.
function barCut(s, r, way, v) { const a = way === 'x' ? 0 : 1, b = 1 - a; let lo = Infinity, hi = -Infinity; const n = 24; for (let i = 0; i <= n; i++) { const k = i / n, d = s[a] + (s[a + 2] - s[a]) * k - v; if (Math.abs(d) >= r) continue; const h = Math.sqrt(r * r - d * d), m = s[b] + (s[b + 2] - s[b]) * k; lo = Math.min(lo, m - h); hi = Math.max(hi, m + h); } return hi > lo ? [lo, hi] : null; }
function sliceFace(cv, way, v) {
  const c = cv.getContext('2d'), start = way === 'x' ? EDGE_BOX[1] : EDGE_BOX[0], span = way === 'x' ? view3d.H : view3d.W, k = cv.width / span, stack = B.stackup.filter(s => s.t), sum = stack.reduce((t, s) => t + s.t, 0), U = u => (u - start) * k, put = ([a, b], y, h, col) => { c.fillStyle = col; c.fillRect(U(a), y, Math.max(1.5, (b - a) * k), h); }, net = board.hl?.net;
  const edge = crossings(OUTLINE.flat(), way, v); let y = 0, l = 0; const H = cv.height / sum, rows = stack.map(s => { const r = { s, y, h: s.t * H, l: s.type === 'copper' ? l++ : -1 }; y += r.h; return r; }), mask = MASKS[S.d3.color][0];
  for (const r of rows) for (const e of edge) put(e, r.y, r.h + 0.5, r.l >= 0 ? '#8d7c48' : r.s.name.includes('Mask') ? mask : r.s.type === 'core' ? '#a8965a' : '#b9a86c');
  for (const r of rows) if (r.l >= 0) {
    const h = Math.max(r.h, 9), top = clamp(r.y + r.h / 2 - h / 2, 0, cv.height - h), show = (i, n) => i && put(i, top, h, net ? (n === net ? '#ffd977' : '#6d5a35') : lc(r.l));
    for (const z of B.zones) if (z.l === r.l) for (const i of crossings(z.p, way, v)) show(i, z.n); for (const t of B.tracks) if (t[5] === r.l) show(barCut(t, t[4] / 2, way, v), t[6]); for (const p of B.parts) for (const q of p.pads) if (onLayer(q, r.l)) show(barCut(padAxis(q), Math.min(q.w, q.h) / 2, way, v), q.net);
  }
  // Drilled holes run from top to bottom, with a copper wall.
  const drill = (x, z, d, n) => { const i = barCut([x, z, x, z], d / 2, way, v); if (!i) return; const w = 0.025 + 1.5 / k; put([i[0] - w, i[1] + w], 0, cv.height, net && n !== net ? '#6d5a35' : '#d8ab4a'); c.clearRect(U(i[0]), 0, Math.max(1, (i[1] - i[0]) * k), cv.height); };
  for (const q of B.vias) drill(q[0], q[1], q[3] > 0.01 ? q[3] : 0.2, q[4]); for (const p of B.parts) for (const q of p.pads) if (q.d) drill(q.x, q.y, Math.min(...[].concat(q.d)), q.net);
}
console.assert(JSON.stringify(crossings([0, 0, 4, 0, 4, 2, 0, 2], 'x', 1)) === '[[0,2]]' && Math.abs(barCut([0, 0, 2, 0], 0.5, 'x', 1)[1] - 0.5) < 1e-9 && barCut([0, 0, 2, 0], 0.5, 'x', 3) === null, 'slice');

// The models store positions as scaled integers. The GPU undoes the scaling but this three.js's ray test does not, so clicks would miss.
function plain(geo, done) {
  const a = geo.attributes.position; if (!a.normalized || done.has(geo)) return; done.add(geo); const max = a.array instanceof Int8Array ? 127 : a.array instanceof Uint8Array ? 255 : a.array instanceof Int16Array ? 32767 : 65535, out = new Float32Array(a.count * 3);
  for (let i = 0; i < a.count; i++) { out[i * 3] = a.getX(i) / max; out[i * 3 + 1] = a.getY(i) / max; out[i * 3 + 2] = a.getZ(i) / max; } geo.setAttribute('position', new THREE.BufferAttribute(out, 3)); geo.computeBoundingSphere(); geo.boundingBox = null;
}

/* ---- controls that float over the 3D view ---- */
function hud() {
  const el = $('#hud'); if (!view3d.on() || el.contains(document.activeElement) && el.children.length && document.activeElement.type === 'range' && document.activeElement.matches(':active')) return; const r = (id, t, v) => `<label><span>${t}</span><input type="range" id="${id}" min="0" max="100" value="${v}" style="--v:${v}%"></label>`;
  el.innerHTML = r('spread', 'Separate', Math.round(view3d.spread * 100)) + r('cut', 'Cut', Math.round(S.d3.cut * 100)) + (S.d3.cut ? `<button class="quiet" id="cutWay" title="Cut across the board, or along it">${S.d3.way === 'y' ? 'Along' : 'Across'}</button>` : '') + `<button class="quiet" data-cmd="ortho" aria-pressed="${S.d3.flat}" title="Turn perspective off, for a true-scale view">Flat</button><button class="quiet" data-cmd="bodies" aria-pressed="${S.d3.parts}" title="Show parts (${keyText('bodies')})">Parts</button><button class="quiet" id="hudView" title="Mask colour, silkscreen, saved views">View</button>`;
}
$('#hud').addEventListener('input', e => { const v = e.target.value / 100; e.target.style.setProperty('--v', e.target.value + '%'); e.target.id === 'spread' ? view3d.setSpread(v) : view3d.setCut(v); });
$('#hud').addEventListener('change', () => hud());
$('#hud').addEventListener('click', e => { if (e.target.id === 'cutWay') { view3d.setCut(S.d3.cut, S.d3.way === 'y' ? 'x' : 'y'); hud(); return; } if (e.target.id === 'hudView') { e.stopPropagation(); openPop('viewPop', e.target); } });
$('#cube').addEventListener('click', e => { const f = e.target.dataset.face; if (f) { e.stopPropagation(); view3d.look(f); } });
