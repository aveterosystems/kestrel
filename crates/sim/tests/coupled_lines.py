#!/usr/bin/env python3
"""Capacitance and inductance matrices of coupled lines between two planes, by finite elements in NGSolve.

It shares no code and no method with the crate, whose tests in `crates/sim/src/impedance/tests/coupled.rs` quote what
this prints. The space between the planes is meshed in triangles of the fourth order, and each line is set to one volt
in turn: the energy gives the capacitance matrix, and the same in air gives the inductance, L = mu0 eps0 C0^-1.
Copper of no net is a region of dielectric constant 1e7, which holds its voltage even and its charge at nought
without anything known of conductors that float. Every figure is solved twice, the second time with the mesh halved,
and both are printed.

    uv venv /tmp/ngs && VIRTUAL_ENV=/tmp/ngs uv pip install ngsolve
    /tmp/ngs/bin/python coupled_lines.py        about a minute
"""
import numpy as np
from netgen.occ import OCCGeometry, Glue, WorkPlane
from ngsolve import H1, BilinearForm, GridFunction, Mesh, grad, dx, Integrate

EPS0, MU0 = 8.8541878128e-12, 1.25663706212e-6
FLOATING = 1e7
WIDE = 12.0  # mm to each side, where the field is gone


def solve(sheets, strips, coarse):
    """`sheets`: (thickness, dielectric constant) from the lower plane up, in mm. `strips`: (left, right, bottom,
    thickness, kind) with kind "line", "ground" or "floating". Returns C and L of the lines, per metre."""
    faces, height = [], 0.0
    for i, (thick, _) in enumerate(sheets):
        face = WorkPlane().MoveTo(-WIDE, height).Rectangle(2 * WIDE, thick).Face()
        face.name = f"sheet{i}"
        faces.append(face)
        height += thick
    lines = [s for s in strips if s[4] == "line"]
    for left, right, bottom, thick, kind in strips:
        box = WorkPlane().MoveTo(left, bottom).Rectangle(right - left, thick).Face()
        faces = [f - box for f in faces] + ([box] if kind == "floating" else [])
    shape = Glue(faces)
    for face in shape.faces:
        x, y = face.center.x, face.center.y
        inside = [s for s in strips if s[0] < x < s[1] and s[2] < y < s[2] + s[3]]
        face.name = "floating" if inside else face.name
        if not inside:
            face.name = next(f"sheet{i}" for i, top in enumerate(np.cumsum([t for t, _ in sheets])) if y < top)

    def on(edge, strip):
        left, right, bottom, thick, _ = strip
        x, y, near = edge.center.x, edge.center.y, 1e-7
        level = (abs(y - bottom) < near or abs(y - bottom - thick) < near) and left - near <= x <= right + near
        upright = (abs(x - left) < near or abs(x - right) < near) and bottom - near <= y <= bottom + thick + near
        return level or upright

    for edge in shape.edges:
        if abs(edge.center.y) < 1e-9 or abs(edge.center.y - height) < 1e-9:
            edge.name = "plane"
        for strip in strips:
            if strip[4] != "floating" and on(edge, strip):
                edge.name = f"line{lines.index(strip)}" if strip[4] == "line" else "plane"
                edge.maxh = coarse * min(strip[1] - strip[0], max(strip[3], 0.01))
    geometry = OCCGeometry(shape, dim=2)
    mesh = Mesh(geometry.GenerateMesh(maxh=coarse * height))
    count = len(lines)

    def matrix(permittivity):
        space = H1(mesh, order=4, dirichlet="plane|" + "|".join(f"line{i}" for i in range(count)))
        u, v = space.TnT()
        form = BilinearForm(permittivity * grad(u) * grad(v) * dx).Assemble()
        solved = []
        for i in range(count):
            field = GridFunction(space)
            field.Set(1, definedon=mesh.Boundaries(f"line{i}"))
            rest = field.vec.CreateVector()
            rest.data = -form.mat * field.vec
            field.vec.data += form.mat.Inverse(space.FreeDofs(), inverse="sparsecholesky") * rest
            solved.append(field)
        out = np.zeros((count, count))
        for i in range(count):
            for j in range(count):
                energy = permittivity * grad(solved[i]) * grad(solved[j])
                out[i, j] = Integrate(energy, mesh) * EPS0
        return out

    values = {f"sheet{i}": eps for i, (_, eps) in enumerate(sheets)}
    values["floating"] = FLOATING
    medium = mesh.MaterialCF(values)
    capacitance = matrix(medium)
    air = matrix(mesh.MaterialCF({**{f"sheet{i}": 1.0 for i in range(len(sheets))}, "floating": FLOATING}))
    return capacitance, MU0 * EPS0 * np.linalg.inv(air)


def show(name, sheets, strips):
    for coarse in (0.1, 0.05):
        c, l = solve(sheets, strips, coarse)
        cells = ", ".join(f"{v:.6e}" for v in c.flatten())
        henries = ", ".join(f"{v:.6e}" for v in l.flatten())
        print(f'("{name}", {coarse}, [{cells}], [{henries}]),')


# Broadside-coupled striplines of nearly no thickness, for Cohn (1960): planes 1 mm apart, strips 0.2 mm apart.
T = 0.0002
for width in (0.1, 0.3, 1.0):
    sheets = [(0.4 - T, 4.0), (T, 4.0), (0.2, 4.0), (T, 4.0), (0.4 - T, 4.0)]
    strips = [(-width / 2, width / 2, 0.4 - T, T, "line"), (-width / 2, width / 2, 0.6, T, "line")]
    show(f"broadside {width}", sheets, strips)

# Offset broadside in two dielectrics with copper of 35 um: 0.15 mm tracks, 0.2 mm apart across.
sheets = [(0.2, 4.6), (0.035, 4.0), (0.15, 4.0), (0.035, 4.0), (0.2, 4.6)]
show("offset", sheets, [(0.0, 0.15, 0.2, 0.035, "line"), (0.35, 0.5, 0.385, 0.035, "line")])

# Three tracks in a row in a stripline of two dielectrics, the middle one a line, grounded or floating.
sheets = [(0.2, 4.6), (0.035, 4.0), (0.2, 4.0)]
row = [(0.0, 0.15, 0.2, 0.035), (0.3, 0.45, 0.2, 0.035), (0.6, 0.75, 0.2, 0.035)]
show("row", sheets, [(*s, "line") for s in row])
show("guarded", sheets, [(*row[0], "line"), (*row[1], "ground"), (*row[2], "line")])
show("floating", sheets, [(*row[0], "line"), (*row[1], "floating"), (*row[2], "line")])
