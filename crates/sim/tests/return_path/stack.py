"""Coaxial lines through any number of thin planes, in full 3D with NGSolve: just the shape that the program solves.

A ground via may be joined to some planes and pass through others. Every edge of a thin plane is sharpened, as in
board.py. Lengths are in millimetres. Prints what comes out, for the tests of crates/sim/src/signals/planes.

    stack.py [name]          the waves that leave the vias
    stack.py field [name]    the voltage between the planes, at a few places
"""
import sys
from collections import namedtuple

import numpy as np
from netgen.occ import Cylinder, Glue, OCCGeometry, Pnt, WorkPlane, gp_Dir
from ngsolve import CF, BilinearForm, HCurl, Integrate, LinearForm, Mesh, curl, ds, dx, x, y
from scipy.special import hankel2

import board

Stack = namedtuple("Stack", "heights ers barrel opening ground", defaults=[0.15, 0.45, 0.15])
"""From the top. `ground` is the radius of the barrel of a ground via, and its openings are as wide as the others."""


def tube(place, bottom, top, radius):
    return Cylinder(Pnt(*place, bottom), gp_Dir(0, 0, 1), r=radius, h=top - bottom)


def shape(stack, signals, grounds, radius, line):
    """`grounds` holds (x, y, joined), with one mark for each plane."""
    planes = np.append(0, -np.cumsum(stack.heights))
    top, bottom = line, planes[-1] - line
    solids = [tube((0, 0), low, high, radius).mat(f"gap{i}") for i, (high, low) in enumerate(zip(planes, planes[1:]))]
    solids += [tube(s, 0, top, stack.opening).mat("gap0") for s in signals]
    solids += [tube(s, bottom, planes[-1], stack.opening).mat(f"gap{len(stack.heights) - 1}") for s in signals]
    for s in signals:
        solids = [solid - tube(s, bottom - 1, top + 1, stack.barrel) for solid in solids]
    for g in grounds:
        solids = [solid - tube(g[:2], planes[-1], 0, stack.ground) if i < len(stack.heights) else solid
                  for i, solid in enumerate(solids)]
    sheets = []
    for i, z in list(enumerate(planes))[1:-1]:
        plane = WorkPlane().Circle(0, 0, radius).Face()
        for place in signals + [g[:2] for g in grounds if not g[2][i]]:
            plane = plane - WorkPlane().Circle(*place, stack.opening).Face()
        sheets.append(plane.Move((0, 0, z)))
    glued = Glue(solids + sheets)
    name_faces(glued, stack, planes, signals, grounds, radius, line)
    return glued


def name_faces(glued, stack, planes, signals, grounds, radius, line):
    for face in glued.faces:
        low, high = face.bounding_box
        z, flat, wide = face.center.z, high.z - low.z < 1e-4, high.x - low.x
        ends = [i for i, s in enumerate(signals) if abs(face.center.x - s[0]) + abs(face.center.y - s[1]) < 1e-3]
        if flat and z > line - 1e-6:
            face.name = f"in{ends[0]}"
        elif flat and z < planes[-1] - line + 1e-6:
            face.name = f"out{ends[0]}"
        elif flat:
            face.name = "metal" if wide > 2 * stack.opening + 0.1 else "gap"
        else:
            face.name = f"open{np.sum(planes > z) - 1}" if wide > 2 * radius - 0.1 else "metal"
    key = lambda e: tuple(round(v, 5) for v in (e.center.x, e.center.y, e.center.z)) + (round(e.bounding_box[1].x - e.bounding_box[0].x, 4),)
    edges = {name: {key(e) for f in glued.faces if f.name == name for e in f.edges} for name in ("metal", "gap")}
    for edge in glued.edges:
        wide = edge.bounding_box[1].x - edge.bounding_box[0].x
        if key(edge) in edges["metal"] & edges["gap"] and abs(wide - 2 * stack.opening) < 1e-2:
            edge.hpref = 1
            edge.maxh = 0.3


def drawn_area(stack, signals, grounds, radius, line):
    around, disc = lambda r: 2 * np.pi * r, lambda r: np.pi * r * r
    deep, count = sum(stack.heights), len(stack.heights) + 1
    area = count * disc(radius) - len(signals) * count * disc(stack.opening)
    area += len(signals) * (around(stack.barrel) * (deep + 2 * line) + 2 * around(stack.opening) * line)
    for *_, joined in grounds:
        area += around(stack.ground) * deep - sum(disc(stack.ground if j else stack.opening) for j in joined)
    return area


def solve(freqs, stack, signals, grounds, drive, radius=12.0, line=1.0, order=3, levels=2, keep=None):
    mesh = Mesh(OCCGeometry(shape(stack, signals, grounds, radius, line)).GenerateMesh(maxh=1.5, grading=0.4))
    mesh.Curve(3)
    mesh.RefineHP(levels, 0.15)
    metal, drawn = Integrate(1, mesh, definedon=mesh.Boundaries("metal")), drawn_area(stack, signals, grounds, radius, line)
    if abs(metal / drawn - 1) > 1e-4:
        raise SystemExit(f"the mesh has {metal:.4f} mm2 of metal, and the drawing {drawn:.4f}")
    space = HCurl(mesh, order=order, complex=True, dirichlet="metal")
    u, v = space.TnT()
    shapes = [CF(((x - a) / ((x - a) ** 2 + (y - b) ** 2), (y - b) / ((x - a) ** 2 + (y - b) ** 2), 0)) for a, b in signals]
    norm = 2 * np.pi * np.log(stack.opening / stack.barrel)
    for f in freqs:
        ks = [2 * np.pi * f * np.sqrt(er) / board.C0 * 1e-3 for er in stack.ers]
        left = BilinearForm(space, symmetric=True, condense=True)
        left += curl(u) * curl(v) * dx
        for i, k in enumerate(ks):
            left += -k * k * u * v * dx(f"gap{i}")
        left += 1j * ks[0] * u.Trace() * v.Trace() * ds("in.*") + 1j * ks[-1] * u.Trace() * v.Trace() * ds("out.*")
        for i, k in enumerate(ks):
            left += k * complex(hankel2(1, k * radius) / hankel2(0, k * radius)) * u.Trace() * v.Trace() * ds(f"open{i}")
        right = LinearForm(space)
        for i, volt in enumerate(drive):
            right += 2j * ks[0] * complex(volt) * shapes[i] * v.Trace() * ds(f"in{i}")
        field = board.field_of(space, left, right)
        if keep is not None:
            keep[f] = (mesh, field)
        wave = lambda name: Integrate(field * shapes[int(name[-1])], mesh, definedon=mesh.Boundaries(name), order=8) / norm
        there = np.exp(1j * ks[0] * line) * (ks[-1] / ks[0]) ** 0.5 * np.exp(1j * ks[-1] * line)
        yield f, np.array([np.exp(2j * ks[0] * line) * (wave(f"in{i}") - drive[i]) for i in range(len(signals))]
                          + [there * wave(f"out{i}") for i in range(len(signals))])


def volts(mesh, field, stack, f, at, line=1.0):
    """How far the upper plane is above the lower one, for each space, when a wave of one volt reaches the top plane."""
    points, weights = np.polynomial.legendre.leggauss(8)
    one = np.log(stack.opening / stack.barrel) * np.exp(-2j * np.pi * f * np.sqrt(stack.ers[0]) / board.C0 * 1e-3 * line)
    floors = -np.cumsum(stack.heights)
    up = lambda low, h: sum(w * field(mesh(*at, low + h * (1 + p) / 2))[2] for p, w in zip(points, weights)) * h / 2
    return [-up(low, h) / one for low, h in zip(floors, stack.heights)]


ONE, PAIR = [(0, 0)], [(0, -0.5), (0, 0.5)]
ALL, OUTER = (1, 1, 1), (1, 0, 0, 1)
CASES = {
    "two spaces, no ground via": (Stack((0.5, 0.3), (4.2, 3.6)), ONE, [], [1]),
    "two spaces, ground via": (Stack((0.5, 0.3), (4.2, 3.6)), ONE, [(1, 0, ALL)], [1]),
    "past one power plane": (Stack((0.4, 0.4), (4.2, 4.2)), ONE, [(1, 0, (1, 0, 1))], [1]),
    "past two power planes": (Stack((0.2, 0.6, 0.2), (4.2, 4.2, 4.2)), ONE, [(1, 0, OUTER), (0, -1.5, OUTER)], [1]),
    "pair past a power plane": (Stack((0.4, 0.4), (4.2, 4.2)), PAIR, [(0, 1.5, (1, 0, 1))], [1, -1]),
    "small holes": (Stack((0.2, 0.2), (4.2, 4.2), 0.12, 0.3, 0.12), ONE, [(0.8, 0, (1, 0, 1))], [1]),
}

FIELDS = {
    "one space, no ground via": (Stack((0.5,), (4.2,)), ONE, [], [1]),
    "one space, two ground vias": (Stack((0.2,), (4.2,)), ONE, [(1, 0, (1, 1)), (-0.7, 1.2, (1, 1))], [1]),
    "pair, one ground via": (Stack((0.5,), (4.2,)), PAIR, [(0, 1.5, (1, 1))], [1, -1]),
    **{name: CASES[name] for name in ("two spaces, ground via", "past two power planes")},
}
PLACES = [(0.6, 0.1), (0.5, -0.9), (1.6, 0.2), (-2, 2.5), (5, 3)]
"""Beside the signal, off to a side, behind a ground via, and further out."""


def fields(wanted, **size):
    for name, (stack, signals, grounds, drive) in FIELDS.items():
        if wanted not in name:
            continue
        keep, freqs = {}, [1e9, 5e9, 20e9, 40e9]
        for f, _ in solve(freqs, stack, signals, grounds, drive, keep=keep, **size):
            for at in PLACES:
                there = "  ".join(f"{v.real:+.5f}{v.imag:+.5f}j" for v in volts(*keep[f], stack, f, at))
                print(f"{name:28}{f / 1e9:3.0f} GHz  {at[0]:4} {at[1]:4}   {there}", flush=True)


if __name__ == "__main__" and sys.argv[1:2] == ["field"]:
    fields(sys.argv[2] if len(sys.argv) > 2 else "")
elif __name__ == "__main__":
    for name, (stack, signals, grounds, drive) in CASES.items():
        if len(sys.argv) > 1 and sys.argv[1] not in name:
            continue
        for f, out in solve([3e9, 10e9, 20e9], stack, signals, grounds, drive):
            waves = "  ".join(f"{w.real:+.4f}{w.imag:+.4f}j" for w in out)
            print(f"{name:28}{f / 1e9:3.0f} GHz   lost {1 - np.sum(abs(out) ** 2) / np.sum(np.square(drive)):.4f}   {waves}", flush=True)
