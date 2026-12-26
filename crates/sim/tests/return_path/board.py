"""A real via in full 3D with NGSolve: tracks, pads, prepreg on both sides of a core between two planes, and air.

The metal is thin, so its edges are where the field is strongest. Elements shrink towards every one of them. Without
that, small reflections were up to 2 dB off and still looked settled. The area of the metal in the mesh is held against
the drawing, as a sheet that has lost its name is otherwise not noticed. Lengths are in millimetres.
"""
from collections import namedtuple

import numpy as np
from netgen.occ import Axes, Box, Cylinder, Glue, OCCGeometry, Pnt, WorkPlane, X, Y, gp_Dir
from ngsolve import CF, BilinearForm, GridFunction, HCurl, Integrate, LinearForm, Mesh, curl, ds, dx
from scipy.special import hankel2

C0, MU = 299792458.0, 4e-7 * np.pi
EPS = 1 / MU / C0**2

Via = namedtuple("Via", "barrel opening pad ground track run core prepreg air er siemens square box")
"""Half widths of barrel, opening, pad and ground via; width and length of a track; heights; what the board is made of;
square instead of round; and half the sides of a closed metal box, or a radius beyond which waves only leave."""
ROUND = Via(0.15, 0.45, 0.25, 0.15, 0.39, 4.0, 1.0, 0.2, 2.0, 4.2, 0.0, False, 8.0)
SQUARE = Via(0.1, 0.4, 0.2, 0.1, 0.4, 2.5, 1.0, 0.2, 1.0, 4.2, 0.1, True, (4.0, 3.0))


def flat(via, place, size):
    at = WorkPlane().MoveTo(*place)
    return at.RectangleC(2 * size, 2 * size).Face() if via.square else at.Circle(size).Face()


def upright(via, place, size, low, high):
    if via.square:
        (a, b), s = place, size
        return Box(Pnt(a - s, b - s, low), Pnt(a + s, b + s, high))
    return Cylinder(Pnt(*place, low), gp_Dir(0, 0, 1), r=size, h=high - low)


def outline(via):
    """The whole board seen from above."""
    if isinstance(via.box, tuple):
        return WorkPlane().RectangleC(2 * via.box[0], 2 * via.box[1]).Face()
    return WorkPlane().Circle(0, 0, via.box).Face()


def shape(via, signals, grounds, shared):
    top, bottom, whole = via.core + via.prepreg, -via.prepreg, outline(via)
    layers = [(0, via.core, "core"), (via.core, top, "prepreg"), (bottom, 0, "prepreg"),
              (top, top + via.air, "air"), (bottom - via.air, bottom, "air")]
    solids = []
    for low, high, name in layers:
        solid = tall(via, low, high)
        for place, a, b, size in [(s, bottom, top, via.barrel) for s in signals] + [(g, 0, via.core, via.ground) for g in grounds]:
            if a < high and b > low:
                hole = upright(via, place, size, a, b)
                for face in hole.faces:
                    face.name = "metal"
                solid = solid - hole
        solid.mat(name)
        solids.append(solid)
    sheets = []
    for z in (0, via.core):
        plane = whole
        for place in signals:
            plane = plane - flat(via, place, via.opening)
        if shared:
            plane = plane - WorkPlane().RectangleC(2 * via.opening, abs(signals[0][1] - signals[1][1])).Face()
        sheets.append(plane.Move((0, 0, z)))
    for i, (a, b) in enumerate(signals):
        for end, z, side, foot in (("in", top, -1, via.core), ("out", bottom, 1, bottom)):
            track = WorkPlane().MoveTo(a + side * via.run / 2, b).RectangleC(via.run, via.track).Face()
            sheets.append((track + flat(via, (a, b), via.pad)).Move((0, 0, z)))
            feed = WorkPlane(Axes((a + side * via.run, b - via.track / 2, foot), n=X, h=Y)).Rectangle(via.track, via.prepreg).Face()
            feed.name = f"{end}{i}"
            sheets.append(feed)
    glued = Glue(solids + sheets)
    name_faces(via, glued)
    sharpen(via, glued, signals, grounds)
    return glued


def tall(via, low, high):
    if isinstance(via.box, tuple):
        return Box(Pnt(-via.box[0], -via.box[1], low), Pnt(via.box[0], via.box[1], high))
    return Cylinder(Pnt(0, 0, low), gp_Dir(0, 0, 1), r=via.box, h=high - low)


def name_faces(via, glued):
    """Gluing loses the names of sheets that lie on the skin of a layer, so these go by place."""
    closed = isinstance(via.box, tuple)
    reach = via.box[0] if closed else via.box
    for face in glued.faces:
        low, high = face.bounding_box
        z, wide = face.center.z, high.x - low.x > 2 * reach - 0.01
        if high.z - low.z > 1e-4:
            if face.name is None:
                face.name = "metal" if closed else "wall"
        elif min(abs(z), abs(z - via.core)) < 1e-6:
            face.name = "metal" if wide else "gap"
        elif min(abs(z + via.prepreg), abs(z - via.core - via.prepreg)) < 1e-6:
            face.name = "gap" if wide else "metal"
        else:
            face.name = "metal" if closed else "sky"


def sharpen(via, glued, signals, grounds):
    """Marks every edge where a sheet of metal ends, and the corners of square barrels."""
    key = lambda e: tuple(round(v, 5) for v in (e.center.x, e.center.y, e.center.z))
    level = lambda f: f.bounding_box[1].z - f.bounding_box[0].z < 1e-4
    edges = {name: {key(e) for f in glued.faces if f.name == name and level(f) for e in f.edges} for name in ("metal", "gap")}
    barrels = [(s, via.barrel) for s in signals] + [(g, via.ground) for g in grounds]
    for edge in glued.edges:
        c = edge.center
        ends = key(edge) in edges["metal"] & edges["gap"]
        corner = via.square and any(abs(abs(c.x - p[0]) - r) < 1e-4 and abs(abs(c.y - p[1]) - r) < 1e-4 for p, r in barrels)
        if ends or corner:
            edge.hpref = 1
            edge.maxh = 0.2


def drawn_area(via, signals, grounds, shared):
    """The metal in the drawing, worked out without the mesh. Round shapes only for single openings."""
    n, g = len(signals), len(grounds)
    disc = (lambda r: 4 * r * r) if via.square else (lambda r: np.pi * r * r)
    around = (lambda r: 8 * r) if via.square else (lambda r: 2 * np.pi * r)
    if via.square:
        track = via.track * (via.run - via.pad) + disc(via.pad)
    else:
        turn = np.arcsin(via.track / 2 / via.pad)
        track = via.track * via.run + disc(via.pad) - (via.pad**2 * turn + via.track / 2 * via.pad * np.cos(turn))
    area = 2 * n * track + n * around(via.barrel) * (via.core + 2 * via.prepreg) + g * around(via.ground) * via.core
    holes = n * disc(via.opening)
    if shared:
        gap = abs(signals[0][1] - signals[1][1])
        holes = disc(via.opening) + 2 * via.opening * gap
    if isinstance(via.box, tuple):
        (a, b), height = via.box, via.core + 2 * via.prepreg + 2 * via.air
        area += 8 * a * b + 4 * (a + b) * height + 2 * (4 * a * b - holes)
    else:
        area += 2 * (np.pi * via.box**2 - holes)
    return area - 2 * g * disc(via.ground)


def solve(freqs, via, signals, grounds, drive, shared=False, order=2, levels=2, keep=None):
    """S-parameters at the ends of the tracks, 50 ohm each: what comes back, then what gets through."""
    mesh = Mesh(OCCGeometry(shape(via, signals, grounds, shared)).GenerateMesh(maxh=1.4, grading=0.45))
    if not via.square:
        mesh.Curve(3)
    if levels:
        mesh.RefineHP(levels, 0.15)
    metal, drawn = Integrate(1, mesh, definedon=mesh.Boundaries("metal")), drawn_area(via, signals, grounds, shared)
    if abs(metal / drawn - 1) > 1e-4:
        raise SystemExit(f"the mesh has {metal:.4f} mm2 of metal, and the drawing {drawn:.4f}")
    space = HCurl(mesh, order=order, complex=True, dirichlet="metal")
    u, v = space.TnT()
    for f in freqs:
        w = 2 * np.pi * f
        free, er = w / C0 * 1e-3, via.er - 1j * via.siemens / w / EPS
        eps = mesh.MaterialCF({"core": er, "prepreg": er, "air": 1.0})
        feed = 1j * w * MU * 1e-3 / (50 * via.track / via.prepreg)  # a sheet of 50 ohm from track to plane
        left = BilinearForm(space, symmetric=True, condense=True)
        left += curl(u) * curl(v) * dx - free**2 * eps * u * v * dx + feed * u.Trace() * v.Trace() * ds("in.*|out.*")
        if not isinstance(via.box, tuple):
            k = free * np.sqrt(er)
            leaves = k * complex(hankel2(1, k * via.box) / hankel2(0, k * via.box))
            left += leaves * u.Trace() * v.Trace() * ds("wall") + 1j * free * u.Trace() * v.Trace() * ds("sky")
        right = LinearForm(space)
        for i, volt in enumerate(drive):
            right += feed * 2 * volt / via.prepreg * CF((0, 0, 1)) * v.Trace() * ds(f"in{i}")
        field = field_of(space, left, right)
        if keep is not None:
            keep[f] = (mesh, field, space.ndof)
        wave = lambda name: Integrate(field[2], mesh, definedon=mesh.Boundaries(name)) / via.track
        yield f, np.array([wave(f"in{i}") - volt for i, volt in enumerate(drive)] + [wave(f"out{i}") for i in range(len(drive))])


def field_of(space, left, right):
    """The field, with the unknowns inside each element taken out first."""
    left.Assemble()
    right.Assemble()
    field = GridFunction(space)
    inverse = left.mat.Inverse(space.FreeDofs(True), inverse="sparsecholesky")
    rest = right.vec
    rest.data += left.harmonic_extension_trans * rest
    field.vec.data = inverse * rest
    field.vec.data += left.harmonic_extension * field.vec
    field.vec.data += left.inner_solve * rest
    return field
