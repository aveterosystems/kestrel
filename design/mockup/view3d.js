// 3D board: the same view as 2D, tilted. Copper layers are separate sheets, so they can be pulled apart.
'use strict';
const view3d = {
  ready: false, spread: 0, W: EDGE_BOX[2] - EDGE_BOX[0], H: EDGE_BOX[3] - EDGE_BOX[1], cx: (EDGE_BOX[0] + EDGE_BOX[2]) / 2, cy: (EDGE_BOX[1] + EDGE_BOX[3]) / 2, T: 1.6,
  init() {
    if (this.ready) return true; if (!window.THREE?.OrbitControls) return false;
    const host = $('#gl'); try { this.r = new THREE.WebGLRenderer({ antialias: true, alpha: true }); } catch { return false; }
    this.r.setPixelRatio(Math.min(devicePixelRatio, 2)); this.r.outputEncoding = THREE.sRGBEncoding; host.append(this.r.domElement); this.r.domElement.setAttribute('aria-label', '3D board. Drag to turn, scroll to zoom.');
    this.scene = new THREE.Scene(); this.cam = new THREE.PerspectiveCamera(28, 1, 1, 2000);
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x5a6b6c, 0.75)); const key = new THREE.DirectionalLight(0xffffff, 0.75); key.position.set(-40, 90, 50); this.scene.add(key); const rim = new THREE.DirectionalLight(0xcfe6ff, 0.3); rim.position.set(60, 30, -60); this.scene.add(rim);
    this.ctl = new THREE.OrbitControls(this.cam, this.r.domElement); this.ctl.enableDamping = false; this.ctl.screenSpacePanning = true; this.ctl.minDistance = 8; this.ctl.maxDistance = 500; this.ctl.addEventListener('change', () => this.render());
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
    const cyl = new THREE.CylinderGeometry(1, 1, 1, 10, 1, true); this.vias = new THREE.InstancedMesh(cyl, new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.4, metalness: 0.3, transparent: true, side: THREE.DoubleSide }), B.vias.length); this.vias.visible = false; this.scene.add(this.vias);
    this.paint();
  },
  paintFace(mesh, side) {
    const c = mesh.material.map.image, x = c.getContext('2d'), k = c.width / this.W, net = board.hl?.net, l = side ? 7 : 0; x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, c.width, c.height); x.setTransform(k, 0, 0, k, -EDGE_BOX[0] * k, -EDGE_BOX[1] * k);
    const R = S.view === 'sim' ? sim.result : null, mask = '#12386f', under = '#1d56a5', out = outlinePath(); x.fillStyle = mask; x.fill(out); board.paintLayer(x, l, under, 1, 1);
    if (R?.heat) { x.globalAlpha = 0.86; x.drawImage(R.images[0], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); x.globalAlpha = 0.55; x.strokeStyle = '#fff'; x.lineWidth = 0.05; x.stroke(R.contours); x.globalAlpha = 1; }
    else if (R?.images[l]) { x.fillStyle = 'rgba(8,18,32,.55)'; x.fill(out); x.drawImage(R.images[l], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); }
    x.fillStyle = '#d8ab4a'; if (!R) { x.fill(board.paths[l].pads); } x.fill(board.through);
    if (net && !R) { x.globalAlpha = 0.6; x.fillStyle = '#06131f'; x.fill(out); x.globalAlpha = 1; board.paintNetLayer(x, net, l, '#ffd977', 0.55); }
    x.fillStyle = '#07141a'; x.fill(board.viaHoles); x.fillStyle = x.strokeStyle = '#eef3f1'; x.lineWidth = 0.13; x.lineCap = 'round'; x.globalAlpha = R ? 0.55 : 1; x.stroke(board.silk[side]); x.fill(board.silkFill[side]);
    const fx = board.cam.fx; board.cam.fx = side ? -1 : 1; for (const t of B.texts) if (t[5] === (side ? 'B.SilkS' : 'F.SilkS')) board.text(x, namePlain(t[0]), t[1], t[2], t[3], t[4], t[6], 600); board.cam.fx = fx; x.globalAlpha = 1; mesh.material.map.needsUpdate = true;
  },
  paintSheet(m) {
    const l = m.userData.l, c = m.material.map.image, x = c.getContext('2d'), k = c.width / this.W, net = board.hl?.net, R = S.view === 'sim' ? sim.result : null, light = S.theme === 'light'; x.setTransform(1, 0, 0, 1, 0, 0); x.clearRect(0, 0, c.width, c.height); x.setTransform(k, 0, 0, k, -EDGE_BOX[0] * k, -EDGE_BOX[1] * k);
    const out = outlinePath(); x.globalAlpha = light ? 0.5 : 0.42; x.fillStyle = light ? '#ffffff' : '#203c40'; x.fill(out); x.globalAlpha = 1;
    if (R?.heat) { x.globalAlpha = 0.5; x.drawImage(R.images[0], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); x.globalAlpha = 1; board.paintLayer(x, l, light ? '#13211f' : '#ffffff', 0.05, 0.14); }
    else if (R) { board.paintLayer(x, l, lc(l), 0.04, 0.16); if (R.images[l]) x.drawImage(R.images[l], EDGE_BOX[0], EDGE_BOX[1], this.W, this.H); }
    else { const d = net ? 0.16 : 1; board.paintLayer(x, l, lc(l), 0.3 * d, 0.95 * d); if (net) board.paintNetLayer(x, net, l, light ? lc(l) : '#ffd977', 0.6); }
    x.strokeStyle = lc(l); x.lineWidth = 0.16; x.stroke(out); m.material.map.needsUpdate = true;
  },
  paint() { if (!this.scene) return; if (this.spread > 0) this.sheets.forEach(m => this.paintSheet(m)); this.paintFace(this.topFace, 0); this.paintFace(this.botFace, 1); this.layout(); this.render(); },
  layout() {
    const s = this.spread, gap = 5.5 * s, mid = this.T / 2; this.body.visible = this.topFace.visible = this.botFace.visible = s < 0.02; this.sheets.forEach((m, l) => { m.visible = s >= 0.02 && S.vis[l]; m.position.y = mid + (3.5 - l) * (this.T / 8 + gap); });
    const top = mid + 3.5 * (this.T / 8 + gap), bot = mid - 3.5 * (this.T / 8 + gap); if (this.parts) this.parts.position.y = s < 0.02 ? 0 : top - this.T + gap * 0.9; this.vias.visible = s >= 0.02;
    if (this.vias.visible) { const M = new THREE.Matrix4(), net = board.hl?.net, col = new THREE.Color(); B.vias.forEach((v, i) => { const on = net && v[4] === net, r = net && !on ? 0 : v[2] / (on ? 3.2 : 6); M.makeScale(r, top - bot, r); M.setPosition(v[0] - this.cx, (top + bot) / 2, v[1] - this.cy); this.vias.setMatrixAt(i, M); this.vias.setColorAt(i, col.set(on ? '#f2bd4a' : '#8fa5a3')); }); this.vias.instanceMatrix.needsUpdate = true; this.vias.instanceColor.needsUpdate = true; this.vias.material.opacity = net ? 0.6 : 0.35; }
  },
  loadParts() {
    if (!window.PARTS_GLB || !THREE.GLTFLoader) return; const b = atob(PARTS_GLB), u = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) u[i] = b.charCodeAt(i);
    new THREE.GLTFLoader().parse(u.buffer, '', g => {
      const o = g.scene; o.scale.setScalar(1000); o.traverse(m => { if (m.isMesh) { m.material.metalness = Math.min(m.material.metalness ?? 0, 0.25); m.material.roughness = 0.55; } }); this.parts = new THREE.Group(); o.position.set(-this.cx, 0, -this.cy); this.parts.add(o); this.scene.add(this.parts); this.layout(); this.render();
    }, () => {});
  },
  render() {
    if (!this.r || S.dim !== 3) return; this.r.render(this.scene, this.cam); const tags = $('#gltags'); if (this.spread < 0.12) { tags.replaceChildren(); return; }
    const w = this.r.domElement.clientWidth, h = this.r.domElement.clientHeight; if (tags.children.length !== 8) tags.replaceChildren(...B.layers.map(n => Object.assign(document.createElement('span'), { textContent: n })));
    const v = new THREE.Vector3(); [...tags.children].forEach((t, l) => { let best = null; for (const [a, b] of [[-1, -1], [-1, 1], [1, -1], [1, 1]]) { v.set(a * this.W / 2, this.sheets[l].position.y, b * this.H / 2).project(this.cam); if (!best || v.x < best[0]) best = [v.x, v.y]; } t.style.setProperty('--c', lc(l)); t.hidden = !S.vis[l]; t.style.transform = `translate(${clamp((best[0] + 1) / 2 * w - t.offsetWidth - 8, 4, w - 60)}px, ${(1 - best[1]) / 2 * h - 10}px)`; });
  },
  resize() { if (!this.r) return; const h = $('#gl'), w = h.clientWidth, k = h.clientHeight; if (!w || !k) return; this.r.setSize(w, k, true); this.cam.aspect = w / k; this.cam.updateProjectionMatrix(); this.render(); },
  place(polar, az, dist, tx, tz) { this.ctl.target.set(tx, this.T / 2, tz); this.cam.position.setFromSphericalCoords(dist, clamp(polar, 0.001, Math.PI - 0.001), az).add(this.ctl.target); this.cam.lookAt(this.ctl.target); this.ctl.update(); },
  fitDist() { const v = Math.tan(this.cam.fov * Math.PI / 360), extra = this.spread * 22; return Math.max((this.W * 0.56 + 3) / (v * this.cam.aspect), (this.H * 0.8 + 6 + extra) / v) * 1.04; },
  tween(a, b, done, ms = 620) { cancelAnimationFrame(this.raf); if (REDUCED.matches) { this.place(...b); done?.(); return; } const t0 = performance.now(), step = t => { const k = clamp((t - t0) / ms, 0, 1), e = k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2; this.place(...a.map((v, i) => v + (b[i] - v) * e)); if (k < 1) this.raf = requestAnimationFrame(step); else done?.(); }; this.raf = requestAnimationFrame(step); },
  // The 3D camera starts exactly over the 2D view, then tilts. Going back does the reverse.
  flat() { const c = board.cam; return [c.fx < 0 ? Math.PI : 0, 0, c.h / c.s / 2 / Math.tan(this.cam.fov * Math.PI / 360), c.x - this.cx, c.y - this.cy]; },
  enter() { if (!this.init()) return false; this.resize(); this.paint(); $('#gl').classList.add('on'); const f = this.flat(); this.place(...f); this.render(); this.tween(f, [board.cam.fx < 0 ? Math.PI - 0.85 : 0.85, -0.42, this.fitDist(), 0, 0]); return true; },
  leave(done) { const o = this.cam.position.clone().sub(this.ctl.target), s = new THREE.Spherical().setFromVector3(o); this.tween([s.phi, s.theta, s.radius, this.ctl.target.x, this.ctl.target.z], this.flat(), () => { $('#gl').classList.remove('on'); $('#gltags').replaceChildren(); done(); }, 420); },
  setSpread(v) { const was = this.spread; this.spread = v; if (was === 0 && v > 0) { this.sheets.forEach(m => this.paintSheet(m)); } this.layout(); this.render(); },
  pick() {
    let d = null; const el = this.r.domElement; el.addEventListener('pointerdown', e => d = [e.clientX, e.clientY]); el.addEventListener('pointerup', e => {
      if (!d || Math.hypot(e.clientX - d[0], e.clientY - d[1]) > 4) return; const r = el.getBoundingClientRect(), ray = new THREE.Raycaster(); ray.setFromCamera(new THREE.Vector2((e.clientX - r.left) / r.width * 2 - 1, 1 - (e.clientY - r.top) / r.height * 2), this.cam);
      for (const h of ray.intersectObjects(this.spread >= 0.02 ? this.sheets.filter(m => m.visible) : [this.topFace, this.botFace])) {
        const x = h.point.x + this.cx, y = h.point.z + this.cy, l = this.spread >= 0.02 ? h.object.userData.l : h.object === this.topFace ? 0 : 7, net = this.netAt(x, y, l); if (net) { selectNet(net, [x, y], 'board'); return; }
        if (this.spread < 0.02) { const p = B.parts.find(p => p.box && p.pads.length && (p.s ? 7 : 0) === l && x > p.box[0] && x < p.box[2] && y > p.box[1] && y < p.box[3]); if (p) { selectPart(p.ref, 'board'); return; } }
      } clearSel();
    });
  },
  netAt(x, y, l) { for (const p of B.parts) for (const q of p.pads) if (q.net && onLayer(q, l) && board.padHit(x, y, q)) return q.net; for (const t of B.tracks) if (t[5] === l && segDist(x, y, t[0], t[1], t[2], t[3]) < t[4] / 2 + 0.12) return t[6]; if (this.spread >= 0.02) for (const z of B.zones) if (z.l === l && inPoly(x, y, z.p)) return z.n; return 0; },
};
