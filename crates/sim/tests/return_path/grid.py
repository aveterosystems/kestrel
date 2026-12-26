"""The square via of board.py in its closed box, by Yee's method (IEEE Trans. Antennas Propag. 14, 1966): fields on a
grid, one step in time after the other. It shares no code and no method with the finite elements. Every edge of the
drawing falls on the grid, so a finer grid is the same shape. Lengths are in millimetres. Needs numpy and numba.
"""
import numpy as np
from numba import njit, prange

C0, MU = 299792458.0, 4e-7 * np.pi
EPS = 1 / MU / C0**2


@njit(parallel=True, fastmath=True)
def step_magnetic(ex, ey, ez, hx, hy, hz, c):
    nx, ny, nz = ez.shape[0] - 1, ez.shape[1] - 1, ez.shape[2]
    for i in prange(nx + 1):
        for j in range(ny + 1):
            for k in range(nz):
                if j < ny:
                    hx[i, j, k] -= c * ((ez[i, j + 1, k] - ez[i, j, k]) - (ey[i, j, k + 1] - ey[i, j, k]))
                if i < nx:
                    hy[i, j, k] -= c * ((ex[i, j, k + 1] - ex[i, j, k]) - (ez[i + 1, j, k] - ez[i, j, k]))
            if i < nx and j < ny:
                for k in range(nz + 1):
                    hz[i, j, k] -= c * ((ey[i + 1, j, k] - ey[i, j, k]) - (ex[i, j + 1, k] - ex[i, j, k]))


@njit(parallel=True, fastmath=True)
def step_electric(ex, ey, ez, hx, hy, hz, ax, bx, ay, by, az, bz):
    nx, ny, nz = ez.shape[0] - 1, ez.shape[1] - 1, ez.shape[2]
    for i in prange(nx + 1):
        for j in range(ny + 1):
            for k in range(nz + 1):
                if i < nx and 0 < j < ny and 0 < k < nz:
                    turn = (hz[i, j, k] - hz[i, j - 1, k]) - (hy[i, j, k] - hy[i, j, k - 1])
                    ex[i, j, k] = ax[i, j, k] * ex[i, j, k] + bx[i, j, k] * turn
                if j < ny and 0 < i < nx and 0 < k < nz:
                    turn = (hx[i, j, k] - hx[i, j, k - 1]) - (hz[i, j, k] - hz[i - 1, j, k])
                    ey[i, j, k] = ay[i, j, k] * ey[i, j, k] + by[i, j, k] * turn
                if k < nz and 0 < i < nx and 0 < j < ny:
                    turn = (hy[i, j, k] - hy[i - 1, j, k]) - (hx[i, j, k] - hx[i, j - 1, k])
                    ez[i, j, k] = az[i, j, k] * ez[i, j, k] + bz[i, j, k] * turn


def metal(via, signals, grounds, x, y, level, top):
    """Which points of the grid lie in solid metal, and which in the thin sheets of each level."""
    slack = 1e-6
    away = lambda p: np.maximum(abs(x - p[0]), abs(y - p[1]))
    solid = np.zeros(x.shape + (top + 1,), bool)
    for s in signals:
        solid[:, :, level(-via.prepreg):level(via.core + via.prepreg) + 1] |= (away(s) <= via.barrel + slack)[:, :, None]
    for g in grounds:
        solid[:, :, level(0):level(via.core) + 1] |= (away(g) <= via.ground + slack)[:, :, None]
    plane = np.all([away(s) >= via.opening - slack for s in signals], axis=0)
    sheets = {level(0): plane, level(via.core): plane}
    for z, side in ((via.core + via.prepreg, -1), (-via.prepreg, 1)):
        sheet = np.zeros(x.shape, bool)
        for a, b in signals:
            along = side * (x - a)
            sheet |= away((a, b)) <= via.pad + slack
            sheet |= (abs(y - b) <= via.track / 2 + slack) & (along >= -slack) & (along <= via.run + slack)
        sheets[level(z)] = sheet
    return solid, sheets


def solve(freqs, via, signals, grounds, drive, cell, seconds=2.4e-9):
    """As in board.py: what comes back at the ends of the tracks, then what gets through."""
    count = lambda length: int(round(length / cell))
    height = via.core + 2 * via.prepreg + 2 * via.air
    level = lambda z: count(z + via.prepreg + via.air)
    nx, ny, nz = count(2 * via.box[0]), count(2 * via.box[1]), count(height)
    x, y = np.meshgrid(np.arange(nx + 1) * cell - via.box[0], np.arange(ny + 1) * cell - via.box[1], indexing="ij")
    middle = (np.arange(nz) + 0.5) * cell - via.prepreg - via.air
    board = (middle > -via.prepreg) & (middle < via.core + via.prepreg)
    er, siemens = np.where(board, via.er, 1.0), np.where(board, via.siemens, 0.0)
    between = lambda v: np.concatenate([[v[0]], (v[1:] + v[:-1]) / 2, [v[-1]]])
    step, size = 0.99 * cell * 1e-3 / C0 / 3**0.5, cell * 1e-3

    def factors(er, siemens, shape):
        er, siemens = np.broadcast_to(er * EPS, shape), np.broadcast_to(siemens, shape)
        half = siemens * step / 2 / er
        return ((1 - half) / (1 + half)).astype(np.float32), (step / er / size / (1 + half)).astype(np.float32)

    sheet = 50 * via.track / via.prepreg  # ohm for a square of the feeding sheets
    feeding, feeds = np.zeros((nx + 1, ny + 1, nz)), []
    for i, (a, b) in enumerate(signals):
        for end, side, low in (("in", -1, via.core), ("out", 1, -via.prepreg)):
            row = slice(count(b - via.track / 2 + via.box[1]), count(b + via.track / 2 + via.box[1]) + 1)
            weight = np.ones(row.stop - row.start)
            weight[[0, -1]] = 0.5
            place = (count(a + side * via.run + via.box[0]), row, slice(level(low), level(low + via.prepreg)))
            feeding[place] += weight[:, None] / sheet / size
            feeds.append((end, i, place, weight))
    ax, bx = factors(between(er), between(siemens), (nx, ny + 1, nz + 1))
    ay, by = factors(between(er), between(siemens), (nx + 1, ny, nz + 1))
    az, bz = factors(er, siemens + feeding, (nx + 1, ny + 1, nz))
    solid, sheets = metal(via, signals, grounds, x, y, level, nz)
    for a, b, both in ((ax, bx, solid[:-1] & solid[1:]), (ay, by, solid[:, :-1] & solid[:, 1:]), (az, bz, solid[:, :, :-1] & solid[:, :, 1:])):
        a[both] = b[both] = 0
    for k, flat in sheets.items():
        for a, b, both in ((ax, bx, flat[:-1] & flat[1:]), (ay, by, flat[:, :-1] & flat[:, 1:])):
            a[:, :, k][both] = b[:, :, k][both] = 0
    ex, ey, ez = (np.zeros(a.shape, np.float32) for a in (ax, ay, az))
    hx, hy, hz = (np.zeros(s, np.float32) for s in ((nx + 1, ny, nz), (nx, ny + 1, nz), (nx, ny, nz + 1)))
    width, steps = 11e-12, int(seconds / step)
    pulse = lambda t: np.exp(-(((t - 5 * width) / width) ** 2))
    volts, speed = np.zeros((steps, len(feeds))), np.float32(step / MU / size)
    for n in range(steps):
        step_magnetic(ex, ey, ez, hx, hy, hz, speed)
        step_electric(ex, ey, ez, hx, hy, hz, ax, bx, ay, by, az, bz)
        for m, (end, i, place, weight) in enumerate(feeds):
            if end == "in":
                push = 2 * drive[i] * pulse((n + 0.5) * step) / (via.prepreg * 1e-3) / sheet
                ez[place] += np.float32(push) * weight[:, None].astype(np.float32) * bz[place]
            volts[n, m] = (ez[place] * weight[:, None]).sum() / weight.sum() / ez[place].shape[1] * via.prepreg * 1e-3
    time = (np.arange(steps) + 1) * step
    for f in freqs:
        turn = np.exp(-2j * np.pi * f * time)
        wave = turn @ volts / (turn @ pulse(time))
        yield f, np.array([wave[m] - drive[i] for m, (end, i, *_) in enumerate(feeds) if end == "in"]
                          + [wave[m] for m, (end, *_) in enumerate(feeds) if end == "out"])
