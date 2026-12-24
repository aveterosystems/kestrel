"""The same vias in full 3D with NGSolve (finite elements), which shares no code and no method with series.py.

    three_d.py ideal    coaxial lines through two planes, just what series.py solves
    three_d.py real     tracks, pads and a prepreg on both sides, which series.py knows nothing about
    three_d.py mesh     two of the real ones again on a finer mesh

Lengths are in millimetres. Needs ngsolve, numpy and scipy.
"""
import sys

import numpy as np
from netgen.occ import Axes, Cylinder, Glue, OCCGeometry, Pnt, WorkPlane, X, Y, gp_Dir
from ngsolve import CF, BilinearForm, GridFunction, HCurl, Integrate, LinearForm, Mesh, curl, ds, dx, x, y
from scipy.special import hankel2

import series

UP = gp_Dir(0, 0, 1)
BARREL, OPENING, GROUND, PAD = 0.15, 0.45, 0.15, 0.25
PREPREG, AIR, TRACK, LENGTH = 0.2, 2.0, 0.39, 4.0  # the track is a 50 ohm line


def tube(place, bottom, top, radius):
    return Cylinder(Pnt(*place, bottom), UP, r=radius, h=top - bottom)


def metal(solid):
    for face in solid.faces:
        face.name = "metal"
    return solid


def solve(space, left, right):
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


def outgoing(k, radius):
    """What a round wave that only leaves asks of the outer wall."""
    return k * complex(hankel2(1, k * radius) / hankel2(0, k * radius))


def ideal(freqs, er, h, signals, grounds, drive, radius=12.0, line=1.0, order=3):
    disc = tube((0, 0), 0, h, radius)
    for face in disc.faces:
        face.name = "open" if abs(face.center.z - h / 2) < 1e-6 else "metal"
    body = disc
    for i, place in enumerate(signals):
        for end, bottom in (("in", -line), ("out", h)):
            coax = metal(tube(place, bottom, bottom + line, OPENING))
            far = -line if end == "in" else h + line
            for face in coax.faces:
                if abs(face.center.z - far) < 1e-6:
                    face.name = f"{end}{i}"
            body = body + coax
    for place in signals:
        body = body - metal(tube(place, -line - 1, h + line + 1, BARREL))
    for place in grounds:
        body = body - metal(tube(place, 0, h, GROUND))
    mesh = Mesh(OCCGeometry(body).GenerateMesh(maxh=1.5, grading=0.35))
    mesh.Curve(3)
    space = HCurl(mesh, order=order, complex=True, dirichlet="metal")
    u, v = space.TnT()
    shapes = [CF(((x - a) / ((x - a) ** 2 + (y - b) ** 2), (y - b) / ((x - a) ** 2 + (y - b) ** 2), 0)) for a, b in signals]
    norm = 2 * np.pi * np.log(OPENING / BARREL)
    for f in freqs:
        k = 2 * np.pi * f * np.sqrt(er) / series.C0 * 1e-3
        left = BilinearForm(space, symmetric=True, condense=True)
        left += curl(u) * curl(v) * dx - k * k * u * v * dx
        left += 1j * k * u.Trace() * v.Trace() * ds("in.*|out.*")
        left += outgoing(k, radius) * u.Trace() * v.Trace() * ds("open")
        right = LinearForm(space)
        for i, volt in enumerate(drive):
            right += 2j * k * complex(volt) * shapes[i] * v.Trace() * ds(f"in{i}")
        field = solve(space, left, right)
        wave = lambda name, i: Integrate(field * shapes[i], mesh, definedon=mesh.Boundaries(f"{name}{i}"), order=8) / norm
        back = np.exp(2j * k * line)  # from the ends of the lines to the planes
        yield f, back * np.array([wave("in", i) - drive[i] for i in range(len(signals))]
                                 + [wave("out", i) for i in range(len(signals))])


def board(h, signals, grounds, shared, radius):
    """Core between two planes, prepreg and air outside, one track to each end of each barrel."""
    top, bottom = h + PREPREG, -PREPREG
    solids = []
    for name, low, high in (("core", 0, h), ("prepreg", h, top), ("prepreg", bottom, 0),
                            ("air", top, top + AIR), ("air", bottom - AIR, bottom)):
        solid = tube((0, 0), low, high, radius)
        solid.mat(name)
        solids.append((solid, low, high))
    for place, low, high, size in [(s, bottom, top, BARREL) for s in signals] + [(g, 0, h, GROUND) for g in grounds]:
        solids = [(s - metal(tube(place, low, high, size)) if low < b and high > a else s, a, b) for s, a, b in solids]
    sheets = []
    for z in (0, h):
        plane = WorkPlane().Circle(0, 0, radius).Face()
        for place in signals:
            plane = plane - WorkPlane().Circle(*place, OPENING).Face()
        if shared:
            plane = plane - WorkPlane().RectangleC(2 * OPENING, abs(signals[0][1] - signals[1][1])).Face()
        sheets.append(plane.Move((0, 0, z)))
    for i, (a, b) in enumerate(signals):
        for end, z, side, foot in (("in", top, -1, h), ("out", bottom, 1, bottom)):
            track = WorkPlane().MoveTo(a + side * LENGTH / 2, b).RectangleC(LENGTH, TRACK).Face()
            sheets.append((track + WorkPlane().Circle(a, b, PAD).Face()).Move((0, 0, z)))
            feed = WorkPlane(Axes((a + side * LENGTH, b - TRACK / 2, foot), n=X, h=Y)).Rectangle(TRACK, PREPREG).Face()
            feed.name = f"{end}{i}"
            sheets.append(feed)
    whole = Glue([s for s, _, _ in solids] + sheets)
    for face in whole.faces:  # gluing loses the names of sheets that lie on the skin of a layer, so go by place
        low, high = face.bounding_box
        if high.z - low.z > 1e-6:
            if face.name is None:
                face.name = "wall"
            continue
        z, wide = face.center.z, max(high.x, -low.x) > radius - 0.01
        if min(abs(z), abs(z - h)) < 1e-6:
            face.name = "metal" if wide else "gap"
        elif min(abs(z - top), abs(z - bottom)) < 1e-6:
            face.name = "gap" if wide else "metal"
        else:
            face.name = "sky"
    for edge in whole.edges:
        if any(np.hypot(edge.center.x - a, edge.center.y - b) < OPENING + 0.1 for a, b in signals):
            edge.maxh = 0.2
    return whole


def real(freqs, er, h, signals, grounds, drive, shared=False, radius=8.0, order=2, finer=1.0):
    shape = board(h, signals, grounds, shared, radius)
    if finer != 1.0:
        for edge in shape.edges:
            if any(np.hypot(edge.center.x - a, edge.center.y - b) < OPENING + 0.1 for a, b in signals):
                edge.maxh = 0.2 / finer
    mesh = Mesh(OCCGeometry(shape).GenerateMesh(maxh=1.6 / finer**0.5, grading=0.4))
    mesh.Curve(2)
    for name in [f"{end}{i}" for end in ("in", "out") for i in range(len(signals))]:
        assert abs(Integrate(1, mesh, definedon=mesh.Boundaries(name)) - TRACK * PREPREG) < 1e-6, name
    eps = mesh.MaterialCF({"core": er, "prepreg": er, "air": 1.0})
    space = HCurl(mesh, order=order, complex=True, dirichlet="metal")
    u, v = space.TnT()
    for f in freqs:
        w = 2 * np.pi * f
        free = w / series.C0 * 1e-3
        feed = 1j * w * series.MU * 1e-3 / (50 * TRACK / PREPREG)  # a sheet of 50 ohm from track to plane
        left = BilinearForm(space, symmetric=True, condense=True)
        left += curl(u) * curl(v) * dx - free**2 * eps * u * v * dx
        left += feed * u.Trace() * v.Trace() * ds("in.*|out.*")
        left += outgoing(free * np.sqrt(er), radius) * u.Trace() * v.Trace() * ds("wall")
        left += 1j * free * u.Trace() * v.Trace() * ds("sky")
        right = LinearForm(space)
        for i, volt in enumerate(drive):
            right += feed * 2 * volt / PREPREG * CF((0, 0, 1)) * v.Trace() * ds(f"in{i}")
        field = solve(space, left, right)
        wave = lambda name: Integrate(field[2], mesh, definedon=mesh.Boundaries(name)) / TRACK
        yield f, np.array([wave(f"in{i}") - volt for i, volt in enumerate(drive)]
                          + [wave(f"out{i}") for i in range(len(signals))])


def compare(name, solver, er, h, signals, grounds, drive, freqs, **size):
    metres = lambda places: [(a * 1e-3, b * 1e-3) for a, b in places]
    line = series.coaxial(er, BARREL, OPENING) if solver is ideal else 50.0
    into, power, half = np.append(drive, [0] * len(drive)), np.sum(np.abs(drive) ** 2), len(drive)
    for f, there in solver(freqs, er, h, signals, grounds, drive, **size):
        answer = series.admittance(f, er, h * 1e-3, metres(signals), BARREL * 1e-3, OPENING * 1e-3, metres(grounds), GROUND * 1e-3)
        here = series.scatter(answer, line) @ into
        sizes = [(np.linalg.norm(s[:half]) / power**0.5, 1 - np.sum(abs(s) ** 2) / power) for s in (there, here)]
        worst = f"   largest difference {max(abs(there - here)):.4f}" if solver is ideal else ""  # else the tracks turn the phase
        print(f"{name:32}{f / 1e9:3.0f} GHz   reflected {sizes[0][0]:.4f} {sizes[1][0]:.4f}   lost {sizes[0][1]:.4f} "
              f"{sizes[1][1]:.4f}{worst}", flush=True)


ONE, PAIR = [(0, 0)], [(0, -0.5), (0, 0.5)]
AROUND = [(1, 0), (-1, 0), (0, 1), (0, -1)]
BESIDE = [(0, 1.5), (0, -1.5)]


def main(what):
    print("each pair of figures: 3D, then the series")
    if what == "ideal":
        freqs = [1e9, 3e9, 10e9, 20e9]
        compare("one, no ground via", ideal, 4.2, 0.5, ONE, [], [1], freqs)
        for count in (1, 2, 4):
            compare(f"one, {count} at 1 mm", ideal, 4.2, 0.5, ONE, AROUND[:count], [1], freqs)
        compare("pair, no ground via", ideal, 4.2, 0.5, PAIR, [], [1, -1], freqs)
        compare("pair, one ground via", ideal, 4.2, 0.5, PAIR, BESIDE[:1], [1, -1], freqs)
        compare("one of two, 2 mm apart", ideal, 4.2, 0.5, [(-1, 0), (1, 0)], [], [1, 0], freqs)
        compare("the same, ground via between", ideal, 4.2, 0.5, [(-1, 0), (1, 0)], ONE, [1, 0], freqs)
    elif what == "real":
        freqs = [3e9, 10e9]
        for name, grounds in (("no ground via", []), ("1 at 1 mm", AROUND[2:3]), ("1 at 3 mm", [(0, 3)]), ("4 at 1 mm", AROUND)):
            compare("one, " + name, real, 4.2, 1.0, ONE, grounds, [1], freqs)
        for shared in (False, True):
            for count in (0, 1, 2):
                name = f"pair{', shared opening' if shared else ''}, {count}"
                compare(name, real, 4.2, 1.0, PAIR, BESIDE[:count], [1, -1], freqs, shared=shared)
    else:
        for finer in (1.0, 1.5, 2.0):
            compare(f"one, no ground via, mesh / {finer}", real, 4.2, 1.0, ONE, [], [1], [10e9], finer=finer)
            compare(f"pair, shared, mesh / {finer}", real, 4.2, 1.0, PAIR, [], [1, -1], [10e9], shared=True, finer=finer)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "ideal")
