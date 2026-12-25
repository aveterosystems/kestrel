"""NGSolve on two lines whose answers do not depend on it.

A coaxial line with a plug of a lossy material: the wave keeps its shape, so the S-parameters are known on paper.
A microstrip by electrostatics in 2D, for Kestrel's own 2D solver: 0.39 x 0.035 mm of copper, 0.2 mm over a plane, on
a dielectric constant of 4.2. It also shows what a wall too close to the track does. Lengths are in millimetres.
"""
import numpy as np
from netgen.geom2d import SplineGeometry
from netgen.occ import Cylinder, Glue, OCCGeometry, Pnt, gp_Dir
from ngsolve import CF, H1, VOL, BilinearForm, GridFunction, HCurl, Integrate, LinearForm, Mesh, curl, ds, dx, grad, x, y

from board import C0, EPS, field_of


def coaxial(freqs, order, inner=0.5, outer=1.15, line=4.0, plug=5.0, ends=2.1, middle=4.2 * (1 - 0.02j)):
    """What comes back and what gets through, each beside the exact answer."""
    parts = []
    for z, length, name in ((-line, line, "ends"), (0, plug, "plug"), (plug, line, "ends")):
        tube = lambda r: Cylinder(Pnt(0, 0, z), gp_Dir(0, 0, 1), r=r, h=length)
        part = tube(outer) - tube(inner)
        part.mat(name)
        parts.append(part)
    whole = Glue(parts)
    for face in whole.faces:
        low, high = face.bounding_box
        z = face.center.z
        face.name = "metal" if high.z - low.z > 1e-4 else {-line: "in", plug + line: "out"}.get(round(z, 6), "inside")
    mesh = Mesh(OCCGeometry(whole).GenerateMesh(maxh=0.8))
    mesh.Curve(order + 1)
    space = HCurl(mesh, order=order, complex=True, dirichlet="metal")
    u, v = space.TnT()
    wave, norm = CF((x, y, 0)) / (x * x + y * y), 2 * np.pi * np.log(outer / inner)
    for f in freqs:
        free = 2 * np.pi * f / C0 * 1e-3
        k = free * np.sqrt(ends)
        left = BilinearForm(space, symmetric=True, condense=True)
        left += curl(u) * curl(v) * dx - free**2 * mesh.MaterialCF({"ends": ends, "plug": middle}) * u * v * dx
        left += 1j * k * u.Trace() * v.Trace() * ds("in|out")
        right = LinearForm(space)
        right += 2j * k * wave * v.Trace() * ds("in")
        field, back = field_of(space, left, right), np.exp(2j * k * line)
        at = lambda name: Integrate(field * wave, mesh, definedon=mesh.Boundaries(name), order=10) / norm
        step = (np.sqrt(ends) - np.sqrt(middle)) / (np.sqrt(ends) + np.sqrt(middle))
        turn = np.exp(-1j * free * np.sqrt(middle) * plug)
        shared = 1 - (step * turn) ** 2
        yield f, (at("in") - 1) * back, step * (1 - turn**2) / shared, at("out") * back, turn * (1 - step**2) / shared


def microstrip(wall, width=0.39, thick=0.035, height=0.2, er=4.2, order=8, rounds=12):
    """Ohms and the dielectric constant that the wave sees, with nothing crossing the walls at this distance."""
    drawing, top = SplineGeometry(), wall + height
    points = [(0, 0), (wall, 0), (wall, height), (wall, top), (0, top), (0, height + thick),
              (width / 2, height + thick), (width / 2, height), (0, height)]
    p = [drawing.AppendPoint(*q) for q in points]
    for a, b, inside, beyond, name in ((0, 1, 1, 0, "plane"), (1, 2, 1, 0, "wall"), (2, 3, 2, 0, "wall"), (3, 4, 2, 0, "wall"),
                                       (4, 5, 2, 0, "middle"), (5, 6, 2, 0, "track"), (6, 7, 2, 0, "track"),
                                       (7, 8, 1, 0, "track"), (8, 0, 1, 0, "middle"), (7, 2, 2, 1, "surface")):
        drawing.Append(["line", p[a], p[b]], leftdomain=inside, rightdomain=beyond, bc=name)
    drawing.SetMaterial(1, "board")
    drawing.SetMaterial(2, "air")
    mesh = Mesh(drawing.GenerateMesh(maxh=wall / 6, grading=0.25))
    corners = np.array([points[6], points[7]])
    for _ in range(rounds):
        for part in mesh.Elements(VOL):
            ends = np.array([mesh[v].point for v in part.vertices])
            mesh.SetRefinementFlag(part, bool((abs(ends[:, None] - corners).sum(2) < 1e-9).any()))
        mesh.Refine()
    space = H1(mesh, order=order, dirichlet="track|plane")
    u, v = space.TnT()
    farads = []
    for board in (er, 1.0):
        eps = mesh.MaterialCF({"board": board, "air": 1.0})
        form = BilinearForm(eps * grad(u) * grad(v) * dx).Assemble()
        volts = GridFunction(space)
        volts.Set(1, definedon=mesh.Boundaries("track"))
        rest = -form.mat * volts.vec
        volts.vec.data += form.mat.Inverse(space.FreeDofs()) * rest
        farads.append(2 * EPS * Integrate(eps * grad(volts) * grad(volts), mesh))
    return 1 / (C0 * np.sqrt(farads[0] * farads[1])), farads[0] / farads[1]


if __name__ == "__main__":
    for order in (2, 3, 4):
        for f, back, exact_back, through, exact_through in coaxial([5e9, 20e9, 40e9], order):
            print(f"coaxial, order {order}, {f / 1e9:2.0f} GHz   off by {abs(back - exact_back):.0e} and {abs(through - exact_through):.0e}")
    for wall in (1.6, 2.5, 8.0, 30.0):
        print("microstrip, wall at {:4.1f} mm   {:.3f} ohm, {:.4f}".format(wall, *microstrip(wall)))
