"""The same vias in full 3D with NGSolve (finite elements), which shares no code and no method with series.py.

    three_d.py ideal    coaxial lines through two planes, just what series.py solves
    three_d.py real     tracks, pads and a prepreg on both sides (board.py), which series.py knows nothing about
    three_d.py mesh     two of the real ones with more and smaller elements
    three_d.py grid     a square via in a closed box, against the quite different method of grid.py

Lengths are in millimetres. Needs ngsolve, numpy and scipy, and numba for the last.
"""
import sys

import numpy as np
from netgen.occ import Cylinder, OCCGeometry, Pnt, gp_Dir
from ngsolve import CF, BilinearForm, HCurl, Integrate, LinearForm, Mesh, curl, ds, dx, x, y
from scipy.special import hankel2

import board
import series

UP = gp_Dir(0, 0, 1)
BARREL, OPENING, GROUND = 0.15, 0.45, 0.15


def tube(place, bottom, top, radius):
    return Cylinder(Pnt(*place, bottom), UP, r=radius, h=top - bottom)


def metal(solid):
    for face in solid.faces:
        face.name = "metal"
    return solid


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
        field = board.field_of(space, left, right)
        wave = lambda name, i: Integrate(field * shapes[i], mesh, definedon=mesh.Boundaries(f"{name}{i}"), order=8) / norm
        back = np.exp(2j * k * line)  # from the ends of the lines to the planes
        yield f, back * np.array([wave("in", i) - drive[i] for i in range(len(signals))]
                                 + [wave("out", i) for i in range(len(signals))])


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


def real(freqs, er, h, signals, grounds, drive, **size):
    assert (er, h) == (board.ROUND.er, board.ROUND.core)
    return board.solve(freqs, board.ROUND, signals, grounds, drive, **size)


def against_grid(name, signals, grounds, drive, freqs):
    """Three grids tell how fast the error of the grid shrinks, and with that where it is heading."""
    import grid

    exact = dict(board.solve(freqs, board.SQUARE, signals, grounds, drive))
    coarse, middle, fine = (dict(grid.solve(freqs, board.SQUARE, signals, grounds, drive, cell)) for cell in (0.1, 0.05, 0.025))
    half = len(drive)
    for f in freqs:
        shrink = np.linalg.norm(middle[f] - coarse[f]) / np.linalg.norm(fine[f] - middle[f])
        limit = fine[f] + (fine[f] - middle[f]) / (shrink - 1)
        back = [np.linalg.norm(s[:half]) / half**0.5 for s in (exact[f], coarse[f], middle[f], fine[f], limit)]
        through = max(abs(20 * np.log10(abs(limit[half:]) / abs(exact[f][half:]))))
        print(f"{name:22}{f / 1e9:3.0f} GHz   reflected {back[0]:.4f}, grid {back[1]:.4f} {back[2]:.4f} {back[3]:.4f} limit {back[4]:.4f}: "
              f"{20 * np.log10(back[4] / back[0]):+.2f} dB   through {through:.3f} dB   largest difference {max(abs(limit - exact[f])):.4f}"
              f"   shrinks by {shrink:.2f}", flush=True)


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
    elif what == "grid":
        against_grid("one, no ground via", ONE, [], [1], [2e9, 5e9, 10e9, 20e9])
        against_grid("pair, one ground via", PAIR, BESIDE[:1], [1, -1], [2e9, 5e9, 10e9, 20e9])
    else:
        for order, levels in ((2, 1), (2, 2), (2, 3), (3, 1)):
            size = dict(order=order, levels=levels)
            compare(f"one, no ground via, {order} {levels}", real, 4.2, 1.0, ONE, [], [1], [3e9, 10e9], **size)
            compare(f"pair, shared, {order} {levels}", real, 4.2, 1.0, PAIR, [], [1, -1], [3e9, 10e9], shared=True, **size)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "ideal")
