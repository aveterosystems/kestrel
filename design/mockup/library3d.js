// The 3D model of a part on a small piece of board, and whether the model's legs meet the pads.
'use strict';
const stage = {
  models: new Map(), measured: new Map(), ready: false, spin: 0.7, tilt: 0.95,
  // The models are a file of their own, fetched the first time the browser opens.
  load() {
    if (this.asked) return; this.asked = true; if (!window.THREE?.GLTFLoader) { $('#pb3d').dataset.say = '3D needs a connection to load its library.'; return; }
    const s = document.createElement('script'); s.src = 'libmodels.js'; s.onload = async () => {
      const zip = Uint8Array.from(atob(LIB_GLB), c => c.charCodeAt(0)), raw = await new Response(new Blob([zip]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer(), done = new Set();
      const take = (g, name) => { g.scene.scale.setScalar(1000); g.scene.updateMatrixWorld(true); for (const n of g.scene.children[0].children) { const k = name(n.name.replace(/_\d+$/, '')); if (k) (this.models.get(k) || this.models.set(k, []).get(k)).push(n); } };
      const ripe = buf => new Promise(ok => new THREE.GLTFLoader().parse(buf, '', g => { g.scene.traverse(m => { if (m.isMesh) { plain(m.geometry, done); m.material.metalness = Math.min(m.material.metalness ?? 0, 0.25); m.material.roughness = 0.55; } }); ok(g); }, () => ok(null)));
      const lib = await ripe(raw), own = await ripe(Uint8Array.from(atob(PARTS_GLB), c => c.charCodeAt(0)).buffer); if (lib) take(lib, k => k); if (own) take(own, k => partByRef.has(k) ? 'ref:' + k : null);
      for (const q of FPS.values()) if (q.model && !this.models.has(q.model)) q.model = null; this.ready = true; const e = entry(); if (e) { this.show(chosen(e)); pbChecks(); }
    }; document.head.append(s);
  },
  // Where a model stood on the board it was exported from: its place there is where its footprint's middle is.
  origin(f) { if (f.model.startsWith('ref:')) { const p = partByRef.get(f.model.slice(4)), h = view3d.home.get(p.ref); return [h[0], h[1], h[2]]; } const i = +f.model.slice(1); return [50 * (i % 10 + 1), 50 * (Math.floor(i / 10) + 1), 0]; },
  model(f) {
    const nodes = f.model && this.models.get(f.model); if (!nodes) return null; const [x, z, r] = this.origin(f), g = new THREE.Group(), turned = new THREE.Group();
    for (const n of nodes) { const c = n.clone(true); c.applyMatrix4(new THREE.Matrix4()); n.updateWorldMatrix(true, false); c.matrixAutoUpdate = false; c.matrix.copy(n.matrixWorld); g.add(c); }
    g.position.set(-x, -1.6, -z); turned.add(g); turned.rotation.y = -r * Math.PI / 180; const top = new THREE.Group(); top.add(turned); top.rotation.y = (f.turn || 0) * Math.PI / 180; return top;
  },
  // A leg meets a pad when some of the model near the board, or through it, lies over that pad.
  legs(f, turn = f.turn || 0) {
    turn %= 360; const key = f.model + '|' + turn; if (this.measured.has(key)) return this.measured.get(key); if (!this.ready) return null; const m = this.model({ ...f, turn }); if (!m) return null; m.updateMatrixWorld(true);
    const low = [], flat = [], v = new THREE.Vector3(); // corners near the board, and faces that lie on it
    m.traverse(o => { if (!o.isMesh) return; const a = o.geometry.attributes.position, idx = o.geometry.index, n = idx ? idx.count : a.count; for (let i = 0; i < n; i += 3) { const t = []; for (let k = 0; k < 3; k++) { v.fromBufferAttribute(a, idx ? idx.getX(i + k) : i + k).applyMatrix4(o.matrixWorld); if (v.y < 0.12) { low.push(v.x, v.z); if (v.y < 0.05) t.push(v.x, v.z); } } if (t.length === 6) flat.push(t); } });
    const covers = (t, x, y) => { const s = [0, 2, 4].map(i => { const j = (i + 2) % 6; return (t[j] - t[i]) * (y - t[i + 1]) - (t[j + 1] - t[i + 1]) * (x - t[i]); }); return s.every(q => q >= 0) || s.every(q => q <= 0); };
    const p = f.p, a0 = (p.r || 0) * Math.PI / 180, pads = p.pads.filter(q => q.n && q.l !== -2 && !/^(MP|SH)$/.test(q.n)), byName = new Map();
    for (const q of pads) { const dx = q.x - p.x, dy = q.y - p.y, px = dx * Math.cos(a0) - dy * Math.sin(a0), py = dx * Math.sin(a0) + dy * Math.cos(a0), a = (q.a - (p.r || 0)) * Math.PI / 180; let on = byName.get(q.n) || false; const [hw, hh] = q.poly ? [0, 1].map(i => Math.max(...q.poly.flat().filter((_, k) => k % 2 === i).map(Math.abs))) : [q.w / 2, q.h / 2]; for (let i = 0; i < low.length && !on; i += 2) { const u = low[i] - px, w = low[i + 1] - py; on = Math.abs(u * Math.cos(a) - w * Math.sin(a)) <= hw + 0.05 && Math.abs(u * Math.sin(a) + w * Math.cos(a)) <= hh + 0.05; } for (const dx of [0, -0.7, 0.7]) for (const dy of [0, -0.7, 0.7]) { if (on) break; const u = dx * hw, w = dy * hh, x = px + u * Math.cos(a) + w * Math.sin(a), y = py - u * Math.sin(a) + w * Math.cos(a); on = flat.some(t => covers(t, x, y)); } byName.set(q.n, on); }
    const out = { on: [...byName.values()].filter(Boolean).length, of: byName.size }; this.measured.set(key, out); return out;
  },
  // Of the four ways round, take the one with the most legs on pads.
  straighten(f) { const best = [0, 90, 180, 270].map(t => [this.legs(f, t)?.on ?? 0, t]).sort((a, b) => b[0] - a[0])[0][1], from = f.turn; f.turn = best; let d = ((best - from + 540) % 360) - 180; const g = this.part; pbChecks(); if (!g) return; this.play(450, k => { g.rotation.y = (from + d * k) * Math.PI / 180; }); },
  init() {
    if (this.r) return true; const host = $('#pb3d'); try { this.r = new THREE.WebGLRenderer({ antialias: true, alpha: true }); } catch { return false; }
    this.r.setPixelRatio(Math.min(devicePixelRatio, 2)); this.r.outputEncoding = THREE.sRGBEncoding; host.append(this.r.domElement); this.r.domElement.setAttribute('aria-label', '3D model. Drag to turn, scroll to zoom.');
    this.scene = new THREE.Scene(); this.cam = new THREE.PerspectiveCamera(26, 1, 0.1, 1000); this.scene.add(new THREE.HemisphereLight(0xffffff, 0x5a6b6c, 0.8)); for (const [c, i, ...at] of [[0xffffff, 0.75, -40, 90, 50], [0xcfe6ff, 0.35, 60, 30, -60]]) { const l = new THREE.DirectionalLight(c, i); l.position.set(...at); this.scene.add(l); }
    this.ctl = new THREE.OrbitControls(this.cam, this.r.domElement); this.ctl.enableDamping = false; this.ctl.enablePan = false; this.ctl.maxPolarAngle = 1.5; this.ctl.addEventListener('change', () => this.draw()); this.resize(); return true;
  },
  resize() { const h = $('#pb3d'); if (!this.r || !h.clientWidth) return; this.r.setSize(h.clientWidth, h.clientHeight); this.cam.aspect = h.clientWidth / h.clientHeight; this.cam.updateProjectionMatrix(); this.draw(); },
  draw() { if (this.r && $('#pb3d').clientWidth) this.r.render(this.scene, this.cam); },
  play(ms, f, end) { cancelAnimationFrame(this.raf); if (REDUCED.matches) { f(1); this.draw(); end?.(); return; } const t0 = performance.now(), go = t => { const k = clamp((t - t0) / ms, 0, 1); f(1 - (1 - k) ** 3); this.draw(); k < 1 ? this.raf = requestAnimationFrame(go) : end?.(); }; this.raf = requestAnimationFrame(go); },
  show(f) {
    const host = $('#pb3d'); if (!this.ready || !this.init()) return; const fresh = this.f?.p !== f.p; this.f = f; host.dataset.say = f.model ? '' : 'No 3D model'; if (this.group) { this.scene.remove(this.group); this.face.map.dispose(); }
    const p = f.p, b = p.box, m = 0.9, W = b[2] - b[0] + 2 * m, H = b[3] - b[1] + 2 * m, cx = (b[0] + b[2]) / 2 - p.x, cy = (b[1] + b[3]) / 2 - p.y, T = Math.min(1.6, Math.max(W, H) * 0.12); this.size = { W, H, x0: b[0] - m, y0: b[1] - m };
    const s = new THREE.Shape(), r = Math.min(0.8, W / 6), x = W / 2, y = H / 2; s.moveTo(-x + r, -y); s.lineTo(x - r, -y); s.absarc(x - r, -y + r, r, -Math.PI / 2, 0); s.lineTo(x, y - r); s.absarc(x - r, y - r, r, 0, Math.PI / 2); s.lineTo(-x + r, y); s.absarc(-x + r, y - r, r, Math.PI / 2, Math.PI); s.lineTo(-x, -y + r); s.absarc(-x + r, -y + r, r, Math.PI, Math.PI * 1.5);
    const body = new THREE.Mesh(new THREE.ExtrudeGeometry(s, { depth: T, bevelEnabled: false, curveSegments: 10 }).rotateX(-Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0xa8975c, roughness: 0.9 })), flat = new THREE.ShapeGeometry(s, 10), at = flat.attributes.position, uv = flat.attributes.uv; for (let i = 0; i < at.count; i++) uv.setXY(i, at.getX(i) / W + 0.5, at.getY(i) / H + 0.5);
    const cv = document.createElement('canvas'), px = 1024 / Math.max(W, H); cv.width = W * px; cv.height = H * px; const map = new THREE.CanvasTexture(cv); map.encoding = THREE.sRGBEncoding; map.anisotropy = 8; this.face = new THREE.MeshStandardMaterial({ map, roughness: 0.6 }); const face = new THREE.Mesh(flat.rotateX(-Math.PI / 2), this.face); face.position.y = 0.004; body.position.y = -T;
    this.group = new THREE.Group(); this.group.add(body, face); this.part = this.model(f); const inner = new THREE.Group(); inner.position.set(-cx, 0, -cy); if (this.part) { const a = new THREE.Group(); a.rotation.y = (p.r || 0) * Math.PI / 180; a.add(this.part); inner.add(a); } this.group.add(inner); this.scene.add(this.group); this.light(null, true);
    const far = Math.max(W, H, 2.5) * 2.75, look = k => { const th = this.spin - 0.5 * (1 - k), ph = this.tilt; this.cam.position.set(far * Math.sin(ph) * Math.sin(th), far * Math.cos(ph), far * Math.sin(ph) * Math.cos(th)); this.ctl.target.set(0, -T, 0); this.cam.lookAt(this.ctl.target); }; this.ctl.minDistance = far * 0.35; this.ctl.maxDistance = far * 2;
    if (fresh) this.play(420, k => { look(k); inner.position.y = (1 - k) * Math.min(3, far * 0.08); }); else this.draw();
  },
  // The pads and the silkscreen are painted on the piece of board, so any shape of pad works.
  light(pin, quiet) {
    if (!this.face || !this.size) return; const { W, x0, y0 } = this.size, cv = this.face.map.image, c = cv.getContext('2d'), k = cv.width / W, p = this.f.p; c.setTransform(1, 0, 0, 1, 0, 0); c.fillStyle = MASKS[S.d3.color][0]; c.fillRect(0, 0, cv.width, cv.height); c.setTransform(k, 0, 0, k, -x0 * k, -y0 * k); c.lineCap = 'round';
    for (const g of p.g) if (g[0][1] === 's' && g[1] !== 't') { c.strokeStyle = c.fillStyle = '#eef0ee'; c.lineWidth = Math.max(0.1, g[2]); c.beginPath(); c.moveTo(g[3], g[4]); for (let i = 5; i < g.length; i += 2) c.lineTo(g[i], g[i + 1]); g[1] === 'f' ? c.fill() : c.stroke(); }
    for (const q of p.pads) { if (q.l === -2) continue; const P = new Path2D(); addPad(P, q); c.fillStyle = pin === null ? '#c9a15a' : pin.has(q.n) ? '#ffcb45' : '#6d5f41'; c.fill(P); if (q.d) { c.fillStyle = '#0c0d0f'; c.beginPath(); c.ellipse(q.x, q.y, q.d[0] / 2, q.d[1] / 2, -q.a * Math.PI / 180, 0, 7); c.fill(); } }
    this.face.map.needsUpdate = true; if (!quiet) this.draw();
  },
};
