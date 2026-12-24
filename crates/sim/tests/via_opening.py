#!/usr/bin/env python3
"""What a round opening in the plane does to a track over it, from Maxwell's equations in three dimensions.

Yee's method (IEEE Trans. Antennas Propag. 14, 1966): the electric and magnetic field on a grid, one step in time after
the other. A pulse is sent along the track, once over a whole plane and once over the opening. The difference is what
comes back. For something this short it grows evenly with frequency, as j w D / 2, where D is the inductance it adds
over the impedance of the line, less the capacitance it adds times that. It shares no code and no method with the
crate, whose tests quote what this prints. Needs numpy.

The track is 0.15 mm wide and 0.0375 mm thick, 0.1 mm over the plane, in air and on a dielectric constant of 4.5. The
opening is 0.81 mm across, the via's pad 0.4 mm, and the next plane 0.325 mm further down has no opening. The barrel of
the via and solder mask are left out.

    via_opening.py [cells in 0.1 mm, 8 if not given]     about 6 minutes for each of the three runs
"""
import sys

import numpy as np

C0, EPS, MU, ER = 299792458.0, 8.8541878128e-12, 1.25663706212e-6, 4.5
FINE = int(sys.argv[1]) if len(sys.argv) > 1 else 8
CELL = 0.1 / FINE  # mm


def cells(mm):
    return round(mm / CELL)


NX, NY, NZ = cells(2.0), cells(8.0), cells(1.1)
PLANE = cells(0.325)
TRACK = PLANE + FINE
THICK = max(1, cells(0.0375))
ACROSS, HOLE = NX // 2, cells(4.5)
SOURCE, PROBE = cells(0.4), cells(2.0)
STEP = 0.98 * CELL * 1e-3 / (C0 * 3**0.5)
STEPS = round(122e-12 / STEP)
PULSE = 7e-12


def run(opening, pad):
    """The voltage and the current at the probe over time."""
    kind = np.float32
    ex, ey, ez = (np.zeros(s, kind) for s in ((NX, NY + 1, NZ + 1), (NX + 1, NY, NZ + 1), (NX + 1, NY + 1, NZ)))
    hx, hy, hz = (np.zeros(s, kind) for s in ((NX + 1, NY, NZ), (NX, NY + 1, NZ), (NX, NY, NZ + 1)))
    inside = np.where(np.arange(NZ) < TRACK, ER, 1.0)
    between = np.concatenate([[ER], (inside[1:] + inside[:-1]) / 2, [1.0]])
    size = CELL * 1e-3
    up, flat = ((STEP / (EPS * e * size)).astype(kind) for e in (inside, between))
    turn = kind(STEP / (MU * size))

    def away(half_x, half_y):
        x = (np.arange(NX + (not half_x)) + half_x / 2 - ACROSS) * CELL
        y = (np.arange(NY + (not half_y)) + half_y / 2 - HOLE) * CELL
        return np.meshgrid(x, y, indexing="ij")

    def track(*half):
        x, y = away(*half)
        return (np.abs(x) > 0.075 + 1e-6) & (np.hypot(x, y) > pad / 2)

    def plane(*half):
        return np.hypot(*away(*half)) < opening / 2

    off_track = [track(1, 0), track(0, 1), track(0, 0)[:, :, None]]
    off_plane = [plane(1, 0), plane(0, 1)]
    speed = C0 / ((ER + 1) / 2 + 0.4) ** 0.5
    leave = kind((speed * STEP - size) / (speed * STEP + size))
    out = []
    for n in range(STEPS):
        hx += turn * ((ey[:, :, 1:] - ey[:, :, :-1]) - (ez[:, 1:] - ez[:, :-1]))
        hy += turn * ((ez[1:] - ez[:-1]) - (ex[:, :, 1:] - ex[:, :, :-1]))
        hz += turn * ((ex[:, 1:] - ex[:, :-1]) - (ey[1:] - ey[:-1]))
        before = [[e[:, i].copy() for i in (0, 1, -1, -2)] for e in (ex, ez)]
        ex[:, 1:-1, 1:-1] += flat[1:-1] * (
            (hz[:, 1:, 1:-1] - hz[:, :-1, 1:-1]) - (hy[:, 1:-1, 1:] - hy[:, 1:-1, :-1])
        )
        ey[1:-1, :, 1:-1] += flat[1:-1] * (
            (hx[1:-1, :, 1:] - hx[1:-1, :, :-1]) - (hz[1:, :, 1:-1] - hz[:-1, :, 1:-1])
        )
        ez[1:-1, 1:-1] += up * ((hy[1:, 1:-1] - hy[:-1, 1:-1]) - (hx[1:-1, 1:] - hx[1:-1, :-1]))
        # Waves leave at both ends of the track (Mur, IEEE Trans. EMC 23, 1981). What little stays is the same in all
        # runs and drops out.
        for e, (first, second, last, inner) in zip((ex, ez), before):
            e[:, 0] = second + leave * (e[:, 1] - first)
            e[:, -1] = inner + leave * (e[:, -2] - last)
        half = cells(0.075)
        pulse = np.exp(-(((n * STEP - 3.5 * PULSE) / PULSE) ** 2))
        ez[ACROSS - half : ACROSS + half + 1, SOURCE, PLANE:TRACK] += kind(0.05 * pulse)
        for k in range(TRACK, TRACK + THICK + 1):
            ex[:, :, k] *= off_track[0]
            ey[:, :, k] *= off_track[1]
        ez[:, :, TRACK : TRACK + THICK] *= off_track[2]
        ex[:, :, PLANE] *= off_plane[0]
        ey[:, :, PLANE] *= off_plane[1]
        out.append((-ez[ACROSS, PROBE, PLANE:TRACK].sum(), around(hx, hz)))
    return np.array(out) * size


def around(hx, hz):
    """The current in the track, from the field on a loop around it."""
    reach, low, high = cells(0.15), TRACK - FINE // 2, TRACK + THICK + FINE // 2
    left, right = ACROSS - reach, ACROSS + reach
    at = slice(PROBE - 1, PROBE + 1)
    along = hx[left + 1 : right + 1, at]
    return (
        along[:, :, low].sum() - along[:, :, high].sum() + hz[right, at, low + 1 : high + 1].sum()
        - hz[left, at, low + 1 : high + 1].sum()
    ) / 2


def main():
    whole = run(0.0, 0.0)
    points = 1 << 16
    w = 2 * np.pi * np.fft.rfftfreq(points, STEP)
    used = (w > 2 * np.pi * 4e9) & (w < 2 * np.pi * 20e9)
    sent, current = np.fft.rfft(whole.T, points)[:, used]
    impedance = np.abs(sent / current).mean()
    print(f"{CELL * 1e3:g} um cells: the track alone has {impedance:.1f} ohms")
    # There and back, at the speed that the wave has.
    way = 2 * (HOLE - PROBE) * CELL * 1e-3 * ((ER + 1) / 2 + 0.4) ** 0.5 / C0
    for name, pad in (("opening alone", 0.0), ("opening with the via's pad", 0.4)):
        back = np.fft.rfft(run(0.81, pad)[:, 0] - whole[:, 0], points)[used] / sent
        added = (back * np.exp(1j * w[used] * way) / (0.5j * w[used])).real.mean() * 1e12
        print(f"{name}: D = {added:.2f} ps, {added / 6:.2f} % of an edge of 300 ps comes back")


if __name__ == "__main__":
    main()
