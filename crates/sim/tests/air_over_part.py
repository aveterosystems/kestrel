"""The board with the PQFP of 208 leads solved together with the wind over it, to check the crate's air by another way.

The air is solved in three dimensions around the part as a block: laminar, on a staggered grid, third order upwind along
the board and across it, with a pressure solve at each step. The board is a sheet under it with the conduction of its
fanned tracks, the body has one temperature, and the chip hangs on both by the figures of `pqfp_package.py`. Only the air
under the board is taken from the law of a flat plate. Half the span is solved.

    python3 crates/sim/tests/air_over_part.py [cell in mm, 1 by default]

It takes a minute with cells of 1 mm and a quarter of an hour with 0.5 mm. The sizes are from Eveloy's thesis, pages 88 to
90 and figure 4.12. It shares no code with the crate.
"""

import sys

import numpy as np
import scipy.fft as fft
import scipy.sparse as sparse
import scipy.sparse.linalg as linalg

VISCOSITY, PRANDTL, AIR = 1.62e-5, 0.71, 0.0262  # of air at 40 °C and less
SPEED, WATTS, RADIATED = 2.0, 2.0, 5.4  # the last in W/m²K, for a dull surface at 25 to 30 °C
BOARD, FRONT, LONG, HIGH = 0.1016, 0.0368, 0.028, 0.00375  # m along the wind, and the part
HALF_BOARD = 0.05715
TO_BOARD, TO_TOP, BY_LEADS = 5.65, 4.62, 0.83  # K/W, and the share of the first that goes by the leads
COPPER, LAMINATE, TRACK = 385 * 70e-6, 0.81 * 1.6e-3, 0.27  # W/K along a sheet of each, and mm
SETTLED = 0.35  # s, seven times what the wind takes to pass
F = np.float32
np.seterr(all="ignore")  # NumPy on a Mac warns of overflows in products of matrices that have none


def layers():
    """Heights of the cells, thin at the board and at the top of the block."""
    first = 0.3 * cell
    half = [first]
    while sum(half) < HIGH / 2:
        half.append(half[-1] * 1.12)
    half = np.array(half) * HIGH / 2 / sum(half)
    above = [first]
    while sum(above) < 0.05 - HIGH:
        above.append(above[-1] * 1.1)
    return np.concatenate([half, half[::-1], above]).astype(F), 2 * len(half)


cell = (float(sys.argv[1]) if len(sys.argv) > 1 else 1.0) * 1e-3
dx, dy = cell, 1.5 * cell
nx, ny = round(BOARD / dx), round(0.066 / dy)
dz, roof = layers()
nz = len(dz)
between = np.empty(nz + 1, F)  # from the middle of one layer to the next
between[1:-1], between[0], between[-1] = (dz[1:] + dz[:-1]) / 2, dz[0] / 2, dz[-1] / 2
x, y = (np.arange(nx) + 0.5) * dx, (np.arange(ny) + 0.5) * dy
X, Y = np.meshgrid(x, y, indexing="ij")
covered = (X > FRONT) & (X < FRONT + LONG) & (Y < LONG / 2)
on_board = Y < HALF_BOARD
block = covered[:, :, None] & (np.arange(nz) < roof)


def walls(axis):
    """Faces across an axis that touch the block."""
    shape = [nx, ny, nz]
    shape[axis] += 1
    out = np.zeros(shape, bool)
    at = lambda s: tuple(s if a == axis else slice(None) for a in range(3))
    out[at(slice(1, None))] |= block
    out[at(slice(None, -1))] |= block
    return out


blocked = [walls(axis) for axis in range(3)]


class Pressure:
    """Solves for the pressure by cosines along the board and across it, and by elimination upwards."""

    def __init__(self):
        waves = lambda n, d: (2 - 2 * np.cos(np.pi * np.arange(n) / n)) / d**2
        low, high = np.zeros(nz), np.zeros(nz)
        low[1:], high[:-1] = 1 / (dz[1:] * between[1:-1]), 1 / (dz[:-1] * between[1:-1])
        diagonal = -(low + high) - (waves(nx, dx)[:, None] + waves(ny, dy)[None, :])[:, :, None]
        diagonal[0, 0, 0] -= 1  # the pressure has no zero of its own
        self.up, self.scale = np.empty((nx, ny, nz)), np.empty((nx, ny, nz))
        self.low = low.astype(F)
        for k in range(nz):
            self.scale[..., k] = 1 / (diagonal[..., k] - (low[k] * self.up[..., k - 1] if k else 0))
            self.up[..., k] = high[k] * self.scale[..., k]
        self.up, self.scale = self.up.astype(F), self.scale.astype(F)

    def solve(self, right):
        h = fft.dctn(right, type=2, axes=(0, 1), workers=2)
        h[..., 0] *= self.scale[..., 0]
        for k in range(1, nz):
            h[..., k] = (h[..., k] - self.low[k] * h[..., k - 1]) * self.scale[..., k]
        for k in range(nz - 2, -1, -1):
            h[..., k] -= self.up[..., k] * h[..., k + 1]
        return fft.idctn(h, type=2, axes=(0, 1), workers=2)


def pad(q, axis, low, high):
    """Two cells more at both ends. `even` and `odd` mirror, `face` mirrors about a face at rest, `out` goes on, and a
    number is the value at the end."""

    def side(kind, first):
        take = lambda i: np.take(q, [i if first else -1 - i], axis=axis)
        near, next_one = take(0), take(1)
        pair = {
            "even": lambda: [near, next_one],
            "odd": lambda: [-near, -next_one],
            "face": lambda: [-next_one, -next_one],
            "out": lambda: [near, near],
        }.get(kind, lambda: [2 * kind - near] * 2)()
        return pair[::-1] if first else pair

    return np.concatenate(side(low, True) + [q] + side(high, False), axis=axis)


def carried(padded, speed, axis):
    """What the air carries through each face, third order upwind."""
    at = lambda i: np.moveaxis(np.moveaxis(padded, axis, 0)[i : padded.shape[axis] - 3 + i], 0, axis)
    a, b, c, d = at(0), at(1), at(2), at(3)
    return speed * np.where(speed > 0, (2 * c + 5 * b - a) / 6, (2 * b + 5 * c - d) / 6)


def change(q, axis, step):
    return np.diff(q, axis=axis) / step


def rubbed(q):
    """Second derivative upwards of a speed that is zero at the board."""
    slope = np.zeros(q.shape[:2] + (nz + 1,), F)
    slope[..., 1:-1], slope[..., 0] = change(q, 2, between[1:-1]), q[..., 0] / between[0]
    return change(slope, 2, dz)


def bend(padded, axis, step):
    at = lambda i: np.moveaxis(np.moveaxis(padded, axis, 0)[1 + i : padded.shape[axis] - 3 + i], 0, axis)
    return (at(2) - 2 * at(1) + at(0)) / step**2


def pushed(u, v, w):
    """How the speeds change by what is carried and by friction."""
    mean = lambda q, axis: 0.5 * (np.take(q, range(1, q.shape[axis]), axis) + np.take(q, range(q.shape[axis] - 1), axis))
    inner, ends = u[1:-1], pad(u, 0, SPEED, "out")
    beside = pad(inner, 1, "even", "even")
    a = -change(carried(ends[1:-1], mean(u, 0), 0), 0, dx) - change(carried(beside, mean(v, 0), 1), 1, dy)
    a -= change(carried(pad(inner, 2, "odd", "even"), mean(w, 0), 2), 2, dz)
    a += VISCOSITY * ((u[2:] - 2 * inner + u[:-2]) / dx**2 + bend(beside, 1, dy) + rubbed(inner))

    inner = v[:, 1:-1]
    ends, beside = pad(inner, 0, 0.0, "out"), pad(v, 1, "face", "face")
    b = -change(carried(ends, mean(u, 1), 0), 0, dx) - change(carried(beside[:, 1:-1], mean(v, 1), 1), 1, dy)
    b -= change(carried(pad(inner, 2, "odd", "even"), mean(w, 1), 2), 2, dz)
    b += VISCOSITY * (bend(ends, 0, dx) + (v[:, 2:] - 2 * inner + v[:, :-2]) / dy**2 + rubbed(inner))

    inner, share = w[..., 1:-1], dz[:-1] / (dz[1:] + dz[:-1])
    across = lambda q: q[..., :-1] * (1 - share) + q[..., 1:] * share
    ends, beside = pad(inner, 0, 0.0, "out"), pad(inner, 1, "even", "even")
    c = -change(carried(ends, across(u), 0), 0, dx) - change(carried(beside, across(v), 1), 1, dy)
    c -= change(mean(w, 2) ** 2, 2, between[1:-1])
    c += VISCOSITY * (bend(ends, 0, dx) + bend(beside, 1, dy) + change(change(w, 2, dz), 2, between[1:-1]))
    return a, b, c


def warmed(warm, u, v, w, board, body):
    """How the kelvin of the air change. The board and the block are half a cell from the middle of the next one."""
    t = np.where(block, body, warm)
    out = -change(carried(pad(t, 0, 0.0, "out"), u, 0), 0, dx) - change(carried(pad(t, 1, "even", "even"), v, 1), 1, dy)
    out -= change(carried(pad(t, 2, "even", "even"), w, 2), 2, dz)
    slope = [np.zeros_like(q) for q in (u, v, w)]
    slope[0][1:-1], slope[1][:, 1:-1] = change(t, 0, dx), change(t, 1, dy)
    slope[2][..., 1:-1] = change(t, 2, between[1:-1])
    slope[0][1:-1][block[1:] != block[:-1]] *= 2
    slope[1][:, 1:-1][block[:, 1:] != block[:, :-1]] *= 2
    slope[0][0] = t[0] / (dx / 2)
    slope[2][..., 0] = np.where(on_board, (t[..., 0] - board) / between[0], 0)
    slope[2][..., roof] = np.where(covered, (t[..., roof] - body) / (dz[roof] / 2), slope[2][..., roof])
    spread = change(slope[0], 0, dx) + change(slope[1], 1, dy) + change(slope[2], 2, dz)
    out += VISCOSITY / PRANDTL * spread
    out[block] = 0
    return out


def plate():
    """W/m²K a flat plate gives off at each place for a kelvin at each other one, smooth air: Incropera 7.23 and 7.41."""
    i = np.arange(nx + 1.0)
    since, here = np.meshgrid(i[:-1], i, indexing="ij")
    ratio = np.minimum(since / np.maximum(here, 1), 1)
    given = np.where(here > since, np.sqrt(here) * (1 - ratio**0.75) ** (2 / 3), 0)
    scale = 0.664 * np.sqrt(SPEED * dx / VISCOSITY) * AIR / dx * PRANDTL ** (1 / 3)
    return scale * np.diff(given, axis=1).T @ (np.eye(nx) - np.eye(nx, k=-1))


def conduction(px, py):
    """W/K along the sheet at places in mm from the middle of the part: along x, along y, and between the two."""
    swap = np.abs(py) > np.abs(px)
    along, side = np.where(swap, py, px), np.where(swap, px, py)
    out = np.abs(along)
    pitch = np.interp(out, [15.3, 36.0], [0.5, 1.27])
    fans = (out > 15.3) & (out < 36)
    slope = np.where(fans, side / pitch * (1.27 - 0.5) / (36 - 15.3), 0.0)
    cosine = 1 / np.sqrt(1 + slope**2)
    a, b = cosine * np.sign(along), slope * cosine
    there = (out > 13) & (out < 40) & (np.abs(side) < 26 * pitch)
    sheet = np.where(there, COPPER * TRACK / (pitch * cosine), 0.0)
    aa, bb, ab = sheet * a * a, sheet * b * b, sheet * a * b
    return np.where(swap, bb, aa) + LAMINATE, np.where(swap, aa, bb) + LAMINATE, ab


class Board:
    """The sheet with the chip and the body, for half of the watts. It is in balance with the air at every call."""

    GUESS = 60.0  # W/m²K under the board. The answer does not hang on it.

    def __init__(self):
        n, wide = nx * ny, int(on_board[0].sum())
        index = np.arange(n).reshape(nx, ny)
        corners = [index[:-1, : wide - 1], index[1:, : wide - 1], index[:-1, 1:wide], index[1:, 1:wide]]
        corners = np.stack(corners, -1).reshape(-1, 4)
        x0, y0 = np.repeat(x[:-1], wide - 1), np.tile(y[: wide - 1], nx - 1)
        each = np.zeros((len(x0), 4, 4))
        for s in (0.2113, 0.7887):
            for r in (0.2113, 0.7887):
                a = np.array([r - 1, 1 - r, -r, r]) / dx
                b = np.array([s - 1, -s, 1 - s, s]) / dy
                kx, ky, kxy = conduction((x0 + s * dx - FRONT - LONG / 2) * 1e3, (y0 + r * dy) * 1e3)
                form = lambda k, m: k[:, None, None] * m
                each += dx * dy / 4 * (form(kx, np.outer(a, a)) + form(ky, np.outer(b, b)))
                each += dx * dy / 4 * form(kxy, np.outer(a, b) + np.outer(b, a))
        rows, columns = np.repeat(corners, 4, axis=1).ravel(), np.tile(corners, (1, 4)).ravel()
        matrix = sparse.coo_matrix((each.ravel(), (rows, columns)), shape=(n + 2, n + 2)).tolil()

        open_top = on_board & ~covered
        self.film = np.where(open_top, AIR / between[0], 0.0)
        self.guess = np.where(on_board, self.GUESS, 0.0)
        shed = self.film + self.guess + RADIATED * open_top + RADIATED * on_board
        far = np.abs([(X - FRONT - LONG / 2) * 1e3, Y * 1e3])
        leads = (far.max(0) > 13) & (far.max(0) < 15.3) & (far.min(0) < 13)
        slug = far.max(0) < 9.4
        ties = 0.5 / TO_BOARD * (BY_LEADS * leads / leads.sum() + (1 - BY_LEADS) * slug / slug.sum()).ravel()
        self.body_film, _ = self.beside(np.zeros((nx, ny, nz)))
        shines = RADIATED * (covered.sum() * dx * dy + 0.5 * 2 * LONG * HIGH)
        diagonal = (shed * dx * dy + ~on_board).ravel() + ties
        ends = [0.5 / TO_BOARD + 0.5 / TO_TOP, 0.5 / TO_TOP + self.body_film + shines]
        matrix = (matrix + sparse.diags(np.concatenate([diagonal, ends]))).tolil()
        at, chip, body = np.nonzero(ties)[0], n, n + 1
        matrix[at, chip], matrix[chip, at] = -ties[at][:, None], -ties[at][None, :]
        matrix[chip, body] = matrix[body, chip] = -0.5 / TO_TOP
        self.solve, self.plate = linalg.splu(matrix.tocsc()).solve, plate()
        self.warm, self.chip, self.body = np.zeros((nx, ny)), 0.0, 0.0

    @staticmethod
    def beside(warm):
        """W/K from the body to the air next to it, and that times the kelvin of this air."""
        film, brought = 0.0, 0.0
        x_side, y_side = dy * dz * AIR / (dx / 2), dx * dz * AIR / (dy / 2)
        for touching, by, air in (
            (covered[:, :], dx * dy * AIR / (dz[roof] / 2), warm[..., roof]),
            (block[1:] & ~block[:-1], x_side, warm[:-1]),
            (block[:-1] & ~block[1:], x_side, warm[1:]),
            (block[:, :-1] & ~block[:, 1:], y_side, warm[:, 1:]),
        ):
            film += (touching * by).sum()
            brought += (touching * by * air).sum()
        return film, brought

    def settle(self, air):
        under = self.plate @ self.warm * on_board
        right = np.zeros(nx * ny + 2)
        right[:-2] = ((self.film * air[..., 0] + self.guess * self.warm - under) * dx * dy).ravel()
        right[-2:] = WATTS / 2, self.beside(air)[1]
        out = self.solve(right)
        self.warm, self.chip, self.body = out[:-2].reshape(nx, ny), out[-2], F(out[-1])


def main():
    u, v, w = np.full((nx + 1, ny, nz), SPEED, F), np.zeros((nx, ny + 1, nz), F), np.zeros((nx, ny, nz + 1), F)
    air, board, pressure = np.zeros((nx, ny, nz), F), Board(), Pressure()
    u[blocked[0]] = 0
    step = min(0.32 * dx / (1.35 * SPEED), 0.3 * float(dz.min()) / (0.7 * SPEED))
    steps, before, chips = int(SETTLED / step), None, []
    for n in range(steps):
        now = pushed(u, v, w)
        a, b, c = now if before is None else (1.5 * p - 0.5 * q for p, q in zip(now, before[0]))
        u[1:-1] += step * a
        v[:, 1:-1] += step * b
        w[..., 1:-1] += step * c
        u[-1] = u[-2]
        for speed, wall in zip((u, v, w), blocked):
            speed[wall] = 0
        u[-1] *= SPEED * dz.sum() * ny / (u[-1] * dz).sum()
        p = pressure.solve((change(u, 0, dx) + change(v, 1, dy) + change(w, 2, dz)) / step)
        u[1:-1] -= step * change(p, 0, dx)
        v[:, 1:-1] -= step * change(p, 1, dy)
        w[..., 1:-1] -= step * change(p, 2, between[1:-1])
        for speed, wall in zip((u, v, w), blocked):
            speed[wall] = 0
        if n % 40 == 0 and n * step > 0.03:
            board.settle(air)
            chips.append(board.chip)
        heat = warmed(air, u, v, w, board.warm.astype(F), F(board.body))
        air += step * (heat if before is None else 1.5 * heat - 0.5 * before[1])
        before = now, heat
        if n % (steps // 8) == 0:
            print(f"  {n * step:.3f} s: chip {board.chip:.2f} K, body {board.body:.2f} K", flush=True)
    assert np.isfinite(air).all()
    late = chips[-len(chips) // 6 :]
    print(f"cells of {cell * 1e3} mm: chip {np.mean(late):.1f} K, within {np.ptp(late):.1f} K at the end")


if __name__ == "__main__":
    main()
