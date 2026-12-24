#!/usr/bin/env python3
"""Resistance and inductance of a microstrip or stripline against frequency, by filaments.

The copper is cut into small bars that carry an even current each, and all of them pull on each
other through the magnetic field (the method of Weeks, Wu, McAllister and Singh, IBM J. Res. Dev.,
1979). Current is free to move anywhere inside the copper, so nothing is assumed about its skin. It
shares no code and no method with the crate, whose tests quote what this prints. Needs numpy.
"""
import numpy as np

MU, RHO = 1.25663706212e-6, 1.7241e-8


def axis(half, fine, grow, coarse):
    """Cuts from the middle to an edge, finest at the edge."""
    cuts, step = [half], fine
    while cuts[-1] > 0:
        cuts.append(max(0.0, cuts[-1] - step))
        step = min(step * grow, coarse)
    if len(cuts) > 2 and cuts[-2] < 0.3 * (cuts[-3] - cuts[-2]):
        cuts.pop(-2)
    return np.array(cuts[::-1])


def whole(half_cuts):
    return np.concatenate([-half_cuts[:0:-1], half_cuts])


def bars(xs, ys):
    x0, y0 = np.meshgrid(xs[:-1], ys[:-1], indexing="ij")
    x1, y1 = np.meshgrid(xs[1:], ys[1:], indexing="ij")
    return np.stack([x0.ravel(), x1.ravel(), y0.ravel(), y1.ravel()], 1)


def log_over_bar(px, py, b):
    """The integral of ln(distance) over a bar, exactly."""

    def f(x, y):
        r = x * x + y * y
        with np.errstate(divide="ignore", invalid="ignore"):
            ln = np.where(r > 0, np.log(r), 0.0)
            a = np.where(x != 0, x * x * np.arctan(y / np.where(x != 0, x, 1)), 0.0)
            c = np.where(y != 0, y * y * np.arctan(x / np.where(y != 0, y, 1)), 0.0)
        return 0.5 * (x * y * ln - 3 * x * y + a + c)

    x0, x1, y0, y1 = (b[None, :, 0] - px[:, None], b[None, :, 1] - px[:, None],
                      b[None, :, 2] - py[:, None], b[None, :, 3] - py[:, None])
    return f(x1, y1) - f(x0, y1) - f(x1, y0) + f(x0, y0)


def solve(width, thick, planes, plane_thick, reach, hertz, fine):
    """`planes` are the heights of plane faces: below zero under the track, above `thick` over it."""
    depth = np.sqrt(RHO / (np.pi * hertz * MU))
    first = min(fine * depth, thick / 6)
    xs = axis(width / 2, first, 1.5, width / 12)
    ys = whole(axis(thick / 2, first, 1.5, thick / 6)) + thick / 2
    parts = [bars(xs, ys)]
    gap = min(abs(p) if p < 0 else p - thick for p in planes)
    px = [0.0]
    while px[-1] < reach:
        near = abs(px[-1] - width / 2)
        px.append(px[-1] + max(gap / 5, 0.12 * near))
    dy = whole(axis(plane_thick / 2, min(first, plane_thick / 6), 1.5, plane_thick / 6)) + plane_thick / 2
    for p in planes:
        parts.append(bars(np.array(px), (p - dy[::-1]) if p < 0 else p + dy))
    b = np.concatenate(parts)
    track = np.arange(len(b)) < len(parts[0])
    cx, cy = (b[:, 0] + b[:, 1]) / 2, (b[:, 2] + b[:, 3]) / 2
    area = (b[:, 1] - b[:, 0]) * (b[:, 3] - b[:, 2])
    pull = log_over_bar(cx, cy, b) + log_over_bar(-cx, cy, b)
    m = np.diag(np.full(len(b), RHO)).astype(complex) - 2j * np.pi * hertz * MU / (2 * np.pi) * pull
    drives = np.linalg.solve(m, np.stack([track, ~track], 1).astype(complex))
    current = lambda j, part: 2 * (j[part] * area[part]).sum()
    a, c = drives[:, 0], drives[:, 1]
    # The plane's own drive is whatever brings all the current back.
    back = -(area @ a) / (area @ c)
    j = a + back * c
    ohms = (1 - back) / current(j, track)
    share = lambda part: RHO * 2 * (abs(j[part]) ** 2 * area[part]).sum() / abs(current(j, track)) ** 2
    return ohms.real, share(track), share(~track), ohms.imag / (2 * np.pi * hertz) * 1e9


CASES = [
    ("microstrip 150/35, 100 up", 150e-6, 35e-6, [-100e-6]),
    ("microstrip 75/18, 60 up", 75e-6, 18e-6, [-60e-6]),
    ("microstrip 300/35, 200 up", 300e-6, 35e-6, [-200e-6]),
    ("stripline 120/18, 150 each way", 120e-6, 18e-6, [-150e-6, 168e-6]),
]
if __name__ == "__main__":
    print("Ohms per metre (on the track + on the planes) and nH/m, on three grids and carried on to none")
    for name, w, t, planes in CASES:
        for hertz in [1e6, 1e7, 3e7, 1e8, 3e8, 1e9, 3e9]:
            out = []
            for fine in (0.5, 0.25, 0.125):
                out.append(solve(w, t, planes, 35e-6, 3e-3, hertz, fine))
            # The error halves with the bars, so the next step is known.
            last = [2 * b - a for a, b in zip(out[1], out[2])]
            text = "   ".join("%8.3f (%8.3f + %7.3f) %6.1f" % tuple(o) for o in [*out, last])
            print(f"{name:32} {hertz / 1e6:6.0f} MHz  {text}", flush=True)
