"""Resistance of real nets by another road: KiCad's own geometry, a plain grid of resistors, ngspice.

Run with KiCad's Python, on a copy of the board so that nothing touches the original:

    python3 ngspice.py board.kicad_pcb NET PART PART [pixel in µm]

The numbers it gives are written into tests/boards.rs.
"""
import math, re, subprocess, sys, tempfile
import numpy as np
import pcbnew

RHO, PLATING, JOINT = 1.7241e-8, 20e-6, 1.3e-11
MAX_ERROR = 1000


def main(path, net, a, b, pixel_um="50"):
    board = pcbnew.LoadBoard(path)
    pixel = float(pixel_um) * 1000
    layers = list(board.GetEnabledLayers().CuStack())
    items = [i for i in list(board.GetTracks()) + list(board.GetPads()) if i.GetNetname() == net]
    zones = [z for z in board.Zones() if z.GetNetname() == net and not z.GetIsRuleArea()]
    # KiCad's Python does not hand out the stackup, so it comes from the file.
    stackup = re.search(r'\(stackup(.*?)\(copper_finish', open(path).read(), re.S).group(1)
    thickness, depth, z = {}, {}, 0.0
    for name, kind, t in re.findall(r'\(layer "([^"]+)"\s*\(type "([^"]+)"\).*?\(thickness ([\d.]+)', stackup, re.S):
        t = float(t) * 1e-3
        if kind == "copper":
            thickness[board.GetLayerID(name)], depth[board.GetLayerID(name)] = t, z + t / 2
        if "Mask" not in name:
            z += t

    def filled(shape):
        """Pixels whose middle is inside, as (row, column) of a shared grid."""
        edges = []
        for o in range(shape.OutlineCount()):
            rings = [shape.Outline(o)] + [shape.Hole(o, h) for h in range(shape.HoleCount(o))]
            for r in rings:
                p = np.array([(r.CPoint(i).x, r.CPoint(i).y) for i in range(r.PointCount())], float)
                edges.append(np.hstack([p, np.roll(p, -1, 0)]))
        if not edges:
            return np.zeros((0, 2), int)
        e = np.vstack(edges)
        low, high = np.minimum(e[:, 1], e[:, 3]), np.maximum(e[:, 1], e[:, 3])
        out = []
        for row in range(int(low.min() // pixel), int(high.max() // pixel) + 1):
            y = (row + 0.5) * pixel
            c = e[(low <= y) & (y < high)]
            x = np.sort(c[:, 0] + (y - c[:, 1]) * (c[:, 2] - c[:, 0]) / (c[:, 3] - c[:, 1]))
            for x0, x1 in zip(x[::2], x[1::2]):
                cols = np.arange(math.ceil(x0 / pixel - 0.5), math.ceil(x1 / pixel - 0.5))
                out.append(np.column_stack([np.full(len(cols), row), cols]))
        return np.vstack(out) if out else np.zeros((0, 2), int)

    def polygon(item, layer):
        s = pcbnew.SHAPE_POLY_SET()
        item.TransformShapeToPolygon(s, layer, 0, MAX_ERROR, pcbnew.ERROR_INSIDE)
        s.Simplify()
        return s

    nodes, deck = {}, ["resistance of a net"]
    resistor = lambda p, q, ohms: deck.append(f"R{len(deck)} {p} {q} {ohms:.9g}")
    for layer in layers:
        copper = pcbnew.SHAPE_POLY_SET()
        for i in items:
            if i.IsOnLayer(layer):
                i.TransformShapeToPolygon(copper, layer, 0, MAX_ERROR, pcbnew.ERROR_INSIDE)
        for zone in zones:
            if zone.IsOnLayer(layer) and zone.HasFilledPolysForLayer(layer):
                copper.BooleanAdd(zone.GetFilledPolysList(layer))
        copper.Simplify()
        for row, col in filled(copper).tolist():
            nodes[layer, row, col] = 0

    # Holes: the pixels inside go, and those around it join the plating.
    holes = [i for i in items if isinstance(i, pcbnew.PCB_VIA)]
    holes += [i for i in items if isinstance(i, pcbnew.PAD) and i.GetAttribute() == pcbnew.PAD_ATTRIB_PTH]
    rims = {}
    for n, h in enumerate(holes):
        drill = h.GetDrillValue() if isinstance(h, pcbnew.PCB_VIA) else h.GetDrillSize().x
        cx, cy, r = h.GetPosition().x, h.GetPosition().y, drill / 2
        met = []
        for layer in layers:
            if not h.IsOnLayer(layer):
                continue
            reach = int(r / pixel) + 3
            for row in range(int(cy / pixel) - reach, int(cy / pixel) + reach):
                for col in range(int(cx / pixel) - reach, int(cx / pixel) + reach):
                    d = math.hypot((col + 0.5) * pixel - cx, (row + 0.5) * pixel - cy)
                    if (layer, row, col) not in nodes:
                        continue
                    if d < r:
                        del nodes[layer, row, col]
                    elif d < r + pixel:
                        rims[layer, row, col] = f"h{n}_{layer}"
                        if layer not in met:
                            met.append(layer)
        section = math.pi * PLATING * (drill * 1e-9 + PLATING)
        for up, down in zip(met, met[1:]):
            resistor(f"h{n}_{up}", f"h{n}_{down}", RHO * (depth[down] - depth[up]) / section)

    nodes = {k: rims.get(k) or f"n{i}" for i, k in enumerate(nodes)}
    for (layer, row, col), name in nodes.items():
        for near in ((layer, row, col + 1), (layer, row + 1, col)):
            other = nodes.get(near)
            if other and other != name:
                resistor(name, other, RHO / thickness[layer])

    for part, pin in ((a, "a"), (b, "0")):
        for p in board.FindFootprintByReference(part).Pads():
            if p.GetNetname() != net:
                continue
            layer = next(l for l in layers if p.IsOnLayer(l))
            assert p.GetAttribute() == pcbnew.PAD_ATTRIB_SMD, "only surface pads"
            for row, col in filled(polygon(p, layer)).tolist():
                if (layer, row, col) in nodes:
                    resistor(nodes[layer, row, col], pin, JOINT / (pixel * 1e-9) ** 2)

    deck += ["I1 0 a 1", ".options klu", ".control", "op", "print v(a)", "quit", ".endc", ".end"]
    with tempfile.NamedTemporaryFile("w", suffix=".cir") as f:
        f.write("\n".join(deck))
        f.flush()
        out = subprocess.run(["ngspice", "-b", f.name], capture_output=True, text=True, stdin=subprocess.DEVNULL)
    line = [l for l in out.stdout.splitlines() if l.startswith("v(a)")]
    print(net, a, b, f"{pixel_um} µm, {len(nodes)} nodes:", line or (out.stdout + out.stderr)[-2000:])


main(*sys.argv[1:])
