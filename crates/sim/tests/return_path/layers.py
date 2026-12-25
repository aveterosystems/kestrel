"""Real vias through stacks like those of real boards, in full 3D with NGSolve: any number of planes, ground vias that
pass through some of them, and tracks that end on an inner layer. The rest is as in board.py.

    layers.py [word]... the cases whose name begins with one of the words

Each line gives the power lost, and what the program's own method says of it is in crates/sim/src/signals.
Lengths are in millimetres.
"""
import sys
from collections import namedtuple

import numpy as np
from netgen.occ import Axes, Box, Cylinder, Glue, OCCGeometry, Pnt, WorkPlane, X, Y, gp_Dir
from ngsolve import CF, BilinearForm, HCurl, Integrate, LinearForm, Mesh, curl, ds, dx
from scipy.special import hankel2

import board

Layout = namedtuple("Layout", "gaps prepreg barrel pad opening width inner height stub ohms er air run box end",
                    defaults=[None, None, False, 50.0, 4.2, 2.0, 4.0, 8.0, None])
"""`gaps` between the planes, from the top. The track arrives on the top layer. It leaves on the bottom layer, or on an
inner one if `height` is given: that far above the lowest plane, and `inner` wide. With `stub` the barrel goes on to the
bottom all the same. `ohms` ends the tracks. With `end` the board and its planes stop at that y, beside the tracks."""


def disc(place, size):
    return WorkPlane().MoveTo(*place).Circle(size).Face()


def barrel(place, low, high, size):
    solid = Cylinder(Pnt(*place, low), gp_Dir(0, 0, 1), r=size, h=high - low)
    for face in solid.faces:
        face.name = "metal"
    return solid


def levels(lay):
    """Heights of the planes from the top, of the upper track, of the lower one, and of the lowest end of the barrel."""
    planes = sum(lay.gaps) - np.append(0, np.cumsum(lay.gaps))
    planes[-1] = 0
    lower = -lay.prepreg if lay.height is None else lay.height
    return planes, planes[0] + lay.prepreg, lower, -lay.prepreg if lay.stub else lower


def shape(lay, signals, grounds):
    planes, top, lower, end = levels(lay)
    cuts = [top + lay.air, top, *planes]
    if lay.height is not None:
        cuts.insert(-1, lower)
    if end < 0:
        cuts += [-lay.prepreg, -lay.prepreg - lay.air]
    solids = []
    for high, low in zip(cuts, cuts[1:]):
        solid = Cylinder(Pnt(0, 0, low), gp_Dir(0, 0, 1), r=lay.box, h=high - low)
        for s in signals:
            if low < top - 1e-9 and high > end + 1e-9:
                solid = solid - barrel(s, end, top, lay.barrel)
        for g in grounds:
            if low < planes[0] - 1e-9 and high > 1e-9:
                solid = solid - barrel(g[:2], 0, planes[0], lay.barrel)
        air = low >= top - 1e-9 or high <= -lay.prepreg + 1e-9
        if lay.end is None or air:
            solids.append(solid.mat("air" if air else "board"))
        else:
            board_here = Box(Pnt(-20, -20, low), Pnt(20, lay.end, high))
            solids += [(solid * board_here).mat("board"), (solid - board_here).mat("air")]
    sheets = []
    for i, z in enumerate(planes):
        plane = WorkPlane().Circle(0, 0, lay.box).Face()
        if lay.end is not None:
            plane = plane * WorkPlane().MoveTo(0, lay.end - 20).RectangleC(40, 40).Face()
        open_here = signals if z > 0 or end < 0 else []
        for place in open_here + [g[:2] for g in grounds if not g[2][i]]:
            plane = plane - disc(place, lay.opening)
        sheets.append(plane.Move((0, 0, float(z))))
    for i, (a, b) in enumerate(signals):
        inner = lay.width if lay.height is None else lay.inner
        for side, z, width in ((-1, top, lay.width), (1, lower, inner)):
            track = WorkPlane().MoveTo(a + side * lay.run / 2, b).RectangleC(lay.run, width).Face()
            sheets.append((track + disc((a, b), lay.pad)).Move((0, 0, z)))
        if lay.stub:
            sheets.append(disc((a, b), lay.pad).Move((0, 0, end)))
        for name, side, foot, high, width in feeds(lay):
            at = Axes((a + side * lay.run, b - width / 2, foot), n=X, h=Y)
            feed = WorkPlane(at).Rectangle(width, high).Face()
            feed.name = f"{name}{i}"
            sheets.append(feed)
    glued = Glue(solids + sheets)
    name_faces(lay, glued)
    board.sharpen(board.ROUND, glued, [], [])
    return glued


def feeds(lay):
    """The sheets that end the tracks: name, side, foot, height and width. An inner track has one above and one below."""
    planes, *_ = levels(lay)
    if lay.height is None:
        lower = [("out", 1, -lay.prepreg, lay.prepreg, lay.width)]
    else:
        lower = [("out", 1, 0, lay.height, lay.inner), ("up", 1, lay.height, lay.gaps[-1] - lay.height, lay.inner)]
    return [("in", -1, planes[0], lay.prepreg, lay.width)] + lower


def name_faces(lay, glued):
    planes, top, lower, end = levels(lay)
    for face in glued.faces:
        low, high = face.bounding_box
        z, wide = face.center.z, high.x - low.x > 2 * lay.box - 0.01
        past = -np.inf if lay.end is None else face.center.y - lay.end
        if abs(past) < 1e-6 or past > 0 and high.z - low.z < 1e-4 and -1e-6 < z + lay.prepreg and z < top + 1e-6:
            face.name = "gap"  # where the board ends, and the layers drawn on in the air past it
        elif high.z - low.z > 1e-4:
            if face.name is None:
                face.name = "wall"
        elif np.min(abs(planes - z)) < 1e-6:
            face.name = "metal" if wide else "gap"
        elif min(abs(z - top), abs(z - lower), abs(z - end)) < 1e-6:
            face.name = "gap" if wide else "metal"
        else:
            face.name = "sky"


def drawn_area(lay, signals, grounds):
    planes, top, lower, end = levels(lay)
    area = lambda r: np.pi * r * r

    def track(width):
        turn = np.arcsin(width / 2 / lay.pad)
        return width * lay.run + area(lay.pad) - (lay.pad**2 * turn + width / 2 * lay.pad * np.cos(turn))

    each = track(lay.width) + track(lay.width if lay.height is None else lay.inner) + 2 * np.pi * lay.barrel * (top - end)
    each -= area(lay.opening) * (len(planes) - (end >= 0))
    if lay.stub:
        each += area(lay.pad) - area(lay.barrel)
    past = 0 if lay.end is None else lay.box**2 * np.arccos(lay.end / lay.box) - lay.end * np.sqrt(lay.box**2 - lay.end**2)
    whole = len(planes) * (area(lay.box) - past) + len(signals) * each
    apart = abs(signals[0][1] - signals[-1][1])
    if 0 < apart < 2 * lay.opening:  # the two openings of a pair run into each other
        shared = 2 * lay.opening**2 * np.arccos(apart / 2 / lay.opening) - apart / 2 * np.sqrt(4 * lay.opening**2 - apart**2)
        whole += shared * (len(planes) - (end >= 0))
    for *_, joined in grounds:
        whole += 2 * np.pi * lay.barrel * planes[0] - sum(area(lay.barrel if j else lay.opening) for j in joined)
    return whole


def solve(freqs, lay, signals, grounds, drive, order=2, hp=2):
    """The share of the power reflected, and the share lost."""
    mesh = Mesh(OCCGeometry(shape(lay, signals, grounds)).GenerateMesh(maxh=1.4, grading=0.45))
    mesh.Curve(3)
    mesh.RefineHP(hp, 0.15)
    metal, drawn = Integrate(1, mesh, definedon=mesh.Boundaries("metal")), drawn_area(lay, signals, grounds)
    if abs(metal / drawn - 1) > 1e-4:
        raise SystemExit(f"the mesh has {metal:.4f} mm2 of metal, and the drawing {drawn:.4f}")
    space = HCurl(mesh, order=order, complex=True, dirichlet="metal")
    u, v = space.TnT()
    sheets = feeds(lay)
    # All of the ohms, shared by the sheets above and below as the field of the track is
    square = {name: lay.ohms * width * sum(1 / s[3] for s in sheets if s[1] == side) for name, side, _, high, width in sheets}
    for f in freqs:
        w = 2 * np.pi * f
        free = w / board.C0 * 1e-3
        k = free * np.sqrt(lay.er)
        left = BilinearForm(space, symmetric=True, condense=True)
        left += curl(u) * curl(v) * dx - free**2 * mesh.MaterialCF({"board": lay.er, "air": 1.0}) * u * v * dx
        for name, ohms in square.items():
            left += 1j * w * board.MU * 1e-3 / ohms * u.Trace() * v.Trace() * ds(f"{name}.*")
        left += k * complex(hankel2(1, k * lay.box) / hankel2(0, k * lay.box)) * u.Trace() * v.Trace() * ds("wall")
        left += 1j * free * u.Trace() * v.Trace() * ds("sky")
        right = LinearForm(space)
        for i, volt in enumerate(drive):
            right += 1j * w * board.MU * 1e-3 / square["in"] * 2 * volt / lay.prepreg * CF((0, 0, 1)) * v.Trace() * ds(f"in{i}")
        field = board.field_of(space, left, right)
        volts = lambda name, i, width: Integrate(field[2], mesh, definedon=mesh.Boundaries(f"{name}{i}")) / width
        into = np.sum(np.square(drive))
        back = sum(abs(volts("in", i, lay.width) - volt) ** 2 for i, volt in enumerate(drive))
        through = sum(abs(volts(name, i, width)) ** 2 * lay.ohms * width / high / square[name]
                      for name, side, _, high, width in sheets if side == 1 for i in range(len(drive)))
        yield f, back / into, 1 - (back + through) / into


ONE, PAIR, SIDE = [(0, 0)], [(0, -0.5), (0, 0.5)], [(0, 1.5)]
# As on Tiny Tapeout; as on boards of six and more layers; and a thick and a thin core with a power plane between.
THICK = Layout((1.13,), 0.136, 0.17, 0.325, 0.58, 0.26)
THIN = Layout((0.2,), 0.1, 0.12, 0.22, 0.3, 0.19)
POWER = Layout((0.4, 0.4), 0.1, 0.12, 0.22, 0.35, 0.19)
MANY = Layout((0.2, 0.6, 0.2), 0.1, 0.12, 0.22, 0.35, 0.19)
MIDDLE = Layout((0.5, 0.4), 0.1, 0.12, 0.22, 0.35, 0.19, 0.17, 0.2)
NEAR = MIDDLE._replace(height=0.1, inner=0.12)
FAR = MIDDLE._replace(height=0.3, inner=0.12)
FIRST = MIDDLE._replace(gaps=(0.4,))

BOARD = Layout((0.5,), 0.1, 0.12, 0.22, 0.35, 0.19)
EDGED = BOARD._replace(end=3.0, box=12.0)  # in one of 8 mm a tenth less is lost, as its round wall is no longer around the waves

# Tracks of about 100 ohm.
NARROW = Layout((0.5,), 0.2, 0.12, 0.22, 0.35, 0.1, ohms=98.0)


def at(way, *joined):
    return [(0, way, joined)]


CASES = {
    "thick, none": (THICK, ONE, []),
    "thick, 1.6": (THICK, ONE, at(1.6, 1, 1)),
    "thick, pair": (THICK, PAIR, []),
    "thick, pair, 1.5": (THICK, PAIR, at(1.5, 1, 1)),
    "thin, none": (THIN, ONE, []),
    "thin, 0.8": (THIN, ONE, at(0.8, 1, 1)),
    "thin, 3": (THIN, ONE, at(3, 1, 1)),
    "thin, pair": (THIN, PAIR, []),
    "past power, none": (POWER, ONE, []),
    "past power, 0.8": (POWER, ONE, at(0.8, 1, 0, 1)),
    "past power, 2": (POWER, ONE, at(2, 1, 0, 1)),
    "past power, pair, 1.5": (POWER, PAIR, at(1.5, 1, 0, 1)),
    "three spaces, 0.8": (MANY, ONE, at(0.8, 1, 1, 1, 1)),
    "past two powers, 0.8": (MANY, ONE, at(0.8, 1, 0, 0, 1)),
    "inner middle, none": (MIDDLE, ONE, []),
    "inner middle, 0.8": (MIDDLE, ONE, at(0.8, 1, 1, 1)),
    "inner middle, 2": (MIDDLE, ONE, at(2, 1, 1, 1)),
    "inner middle, stub, 0.8": (MIDDLE._replace(stub=True), ONE, at(0.8, 1, 1, 1)),
    "inner middle, stub, none": (MIDDLE._replace(stub=True), ONE, []),
    "inner middle, pair, 1.5": (MIDDLE, PAIR, at(1.5, 1, 1, 1)),
    "inner near, 0.8": (NEAR, ONE, at(0.8, 1, 1, 1)),
    "inner far, 0.8": (FAR, ONE, at(0.8, 1, 1, 1)),
    "inner first, none": (FIRST, ONE, []),
    "inner first, 0.8": (FIRST, ONE, at(0.8, 1, 1)),
    "beside the edge, none": (EDGED, ONE, []),
    "beside the edge, 1.5": (EDGED, ONE, [(0, -1.5, (1, 1))]),
    "no edge, none": (BOARD, ONE, []),
    "no edge, 1.5": (BOARD, ONE, [(0, -1.5, (1, 1))]),
    "narrow, none": (NARROW, ONE, []),
    "narrow, 0.8": (NARROW, ONE, at(0.8, 1, 1)),
}

if __name__ == "__main__":
    for name, (lay, signals, grounds) in CASES.items():
        if len(sys.argv) > 1 and not name.startswith(tuple(sys.argv[1:])):
            continue
        for f, back, lost in solve([1e9, 3e9, 10e9], lay, signals, grounds, [1, -1][:len(signals)]):
            print(f"{name:28}{f / 1e9:3.0f} GHz   reflected {back**0.5:.4f}   lost {lost:.4f}", flush=True)
