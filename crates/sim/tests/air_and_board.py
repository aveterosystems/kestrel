#!/usr/bin/env python3
"""A board lying flat in still air, with the air and the board solved together.

The air is steady, laminar and pushed up by its own warmth (Boussinesq), as stream function, vorticity and temperature
on a grid that is finest at the board, with every equation solved at once by Newton's method. The board has two faces
that conduct along themselves and through the laminate. What is heated is a long track or a round spot in the middle.
It shares no code and no method with the crate, whose tests quote what this prints. Needs numpy and scipy.

First it checks itself: a disc in air that does not move gives off 8/pi times k D dT from both faces together
divided by its two areas, and the plume over a small hot disc follows its similarity solution.
"""
import math

import numpy as np
import scipy.sparse as sp
import scipy.sparse.linalg as la
from scipy.integrate import solve_ivp
from scipy.optimize import brentq

# Prandtl's number, Stefan and Boltzmann's constant, the air of the room in degrees C, and the unit of length in m.
PR, SIGMA, ROOM, UNIT = 0.71, 5.670374e-8, 20.0, 0.1


def air(celsius):
    """Conductivity in W/mK and viscosity in m2/s, as in the crate."""
    return 0.0241 + 7.4e-5 * celsius, (13.3 + 0.092 * celsius) * 1e-6


def steps(length, first, ratio, both=False):
    """Points from 0 to `length` whose steps grow by `ratio`, from both ends if asked."""
    if both:
        left = steps(length / 2, first, ratio)
        return np.concatenate([left, (length - left[::-1])[1:]])
    points, step = [0.0], first
    while points[-1] < length:
        points.append(points[-1] + step)
        step *= ratio
    return np.array(points) * length / points[-1]


def slopes(p):
    """First and second derivatives inside the points `p`."""
    n, h = len(p), np.diff(p)
    one, two = sp.lil_matrix((n, n)), sp.lil_matrix((n, n))
    for i in range(1, n - 1):
        a, b = h[i - 1], h[i]
        one[i, i - 1 : i + 2] = [-b / (a * (a + b)), (b - a) / (a * b), a / (b * (a + b))]
        two[i, i - 1 : i + 2] = [2 / (a * (a + b)), -2 / (a * b), 2 / (b * (a + b))]
    return one.tocsr(), two.tocsr()


class Board:
    """Half of a board, or a round one: `half`, `spot` and `thick` in m, conductivities in W/mK, `watts` for each metre
    of half a track or for a whole round spot."""

    def __init__(self, half, spot, watts, along, through, thick=1.6e-3, disc=False, emissivity=0.9, fine=1.0):
        self.disc, self.thick, self.watts = disc, thick, watts
        ratio, first = 1 + 0.12 * fine, min(4e-4 * fine, spot / 5 * fine)
        inner = steps(spot, first, ratio, True)
        outer = spot + steps(half - spot, first, ratio, True)[1:]
        room = half + steps(0.25 - half, first, ratio)[1:]
        self.x = np.concatenate([inner, outer, room]) / UNIT
        self.rim = len(inner) + len(outer) - 1
        below, above = steps(0.1, 5e-4 * fine, ratio), steps(0.3, 5e-4 * fine, ratio)
        self.z = np.concatenate([-below[::-1], thick + above]) / UNIT
        self.low = len(below) - 1
        n = self.n = self.rim + 1
        x, middle = self.x[:n], (self.x[1:n] + self.x[: n - 1]) / 2
        ends = np.concatenate([[0], middle, [x[-1]]])
        lay = (lambda r: r**2 / 2) if disc else (lambda r: r)
        self.area = np.diff(lay(ends))
        self.hot = np.diff(lay(np.minimum(ends, spot / UNIT)))
        self.across = (middle if disc else np.ones(n - 1)) / np.diff(x)
        self.along, self.through, self.emissivity = along, through, emissivity

    def power(self):
        """W for each radian or metre of depth, in the unit of length."""
        return self.watts / (2 * math.pi * UNIT) if self.disc else self.watts

    def conduct(self, rises):
        """W/K between the nodes of the faces, top first, and from each to the room by radiation at these rises."""
        n = self.n
        net = np.zeros((2 * n, 2 * n))

        def join(a, b, g):
            net[a, a] += g
            net[b, b] += g
            net[a, b] -= g
            net[b, a] -= g

        for i in range(n - 1):
            for face in (0, n):
                join(face + i, face + i + 1, self.along * self.thick / 2 / UNIT * self.across[i])
        for i in range(n):
            join(i, n + i, self.through / self.thick * self.area[i] * UNIT)
        warm, cold = ROOM + 273.15 + rises, ROOM + 273.15
        shine = self.emissivity * SIGMA * (warm**2 + cold**2) * (warm + cold)
        net[np.diag_indices(2 * n)] += shine * np.tile(self.area, 2) * UNIT
        return net

    def spot(self, rises):
        return float(np.sum(self.hot * rises[: self.n]) / np.sum(self.hot))


def solve(board, guess, lift=1.0):
    """Solves for the rise at every node, starting from a guess for the spot. `lift` scales how strongly air rises."""
    rises = np.full(2 * board.n, float(guess))
    for _ in range(12):
        found = attempt(board, guess, lift, rises)
        if abs(found["spot"] / guess - 1) < 2e-3:
            break
        guess, rises = found["spot"], found["rises"]
    return found


def attempt(b, guess, lift, rises):
    x, z, n, low, top = b.x, b.z, b.n, b.low, b.low + 1
    nx, nz = len(x), len(z)
    size, at = nx * nz, lambda i, j: i * nz + j
    # Air is taken at the mean rise of the warm part, about 0.6 of the hottest.
    warm = guess * 0.6
    k, nu = air(ROOM + warm / 2)
    alpha = nu / PR
    rayleigh = 9.81 / (ROOM + warm / 2 + 273.15) * guess * UNIT**3 / (nu * alpha) * lift
    (dx, dxx), (dz, dzz) = slopes(x), slopes(z)
    eye = sp.identity
    dx, dz = sp.kron(dx, eye(nz)).tocsr(), sp.kron(eye(nx), dz).tocsr()
    lap = (sp.kron(dxx, eye(nz)) + sp.kron(eye(nx), dzz)).tocsr()
    r = np.repeat(x, nz)
    if b.disc:
        over = np.divide(1, r, out=np.zeros(size), where=r > 0)
        lap_t = lap + sp.diags(over) @ dx
        lap_p, lap_w, curl = lap - sp.diags(over) @ dx, lap_t - sp.diags(over**2), over
    else:
        over = np.zeros(size)
        lap_t = lap_p = lap_w = lap
        r = curl = np.ones(size)

    inside = np.zeros((nx, nz))
    inside[1:-1, 1:-1] = 1
    inside[:n, low : top + 1] = 0
    inside = inside.ravel()
    keep = sp.diags(inside)
    # What holds at the edges, for the stream function P, the vorticity W with its pull V on P, and the temperature T.
    edge_p, edge_w, edge_v, edge_t = (sp.lil_matrix((size, size)) for _ in range(4))
    given = np.zeros(size)
    for q in np.nonzero(inside == 0)[0]:
        i, j = divmod(q, nz)
        edge_p[q, q] = edge_w[q, q] = 1
        if i < n and j in (low, top):
            out, step = (q + 1, z[top + 1] - z[top]) if j == top else (q - 1, z[low] - z[low - 1])
            if i > 0:
                edge_v[q, out] = 2 / step**2 * curl[q]  # Thom's formula for a wall
            continue
        edge_t[q, q] = 1
        if i == 0:  # the axis
            edge_t[q, at(1, j)] = -1
        elif j == 0:  # a floor as cool as the room
            edge_v[q, q + 1] = 2 / (z[1] - z[0]) ** 2 * curl[q]
        elif i == nx - 1:  # air drawn in level
            edge_p[q, q - nz] = -1
        else:  # air leaving straight up
            edge_p[q, q - 1] = edge_w[q, q - 1] = edge_t[q, q - 1] = -1

    net, nodes = b.conduct(rises) / k, [at(i, top) for i in range(n)] + [at(i, low) for i in range(n)]
    power, touch = b.power(), []
    for a, q in enumerate(nodes):
        i = a % n
        out, step = (q + 1, z[top + 1] - z[top]) if a < n else (q - 1, z[low] - z[low - 1])
        for c in np.nonzero(net[a])[0]:
            edge_t[q, nodes[c]] += net[a, c] / b.area[i]
        paths = [(out, 1 / step)]
        if i == b.rim:  # half of the rim goes with each face
            width = (x[i] if b.disc else 1) * (step + b.thick / UNIT) / 2
            paths.append((q + nz, width / (x[i + 1] - x[i]) / b.area[i]))
        for to, g in paths:
            edge_t[q, q] += g
            edge_t[q, to] -= g
            touch.append((a, q, to, g * b.area[i]))
        if a < n:
            given[q] = power * b.hot[i] / b.hot.sum() / b.area[i] / (k * guess)
    edge_p, edge_w, edge_v, edge_t = (m.tocsr() for m in (edge_p, edge_w, edge_v, edge_t))

    def newton(ra, v):
        v = v.copy()
        for step in range(14):
            p, w, t = np.split(v, 3)
            along, up = curl * (dz @ p), -curl * (dx @ p)
            carry = sp.diags(along) @ dx + sp.diags(up) @ dz
            spin = carry - sp.diags(along * over) - PR * lap_w
            left = np.concatenate([
                keep @ (lap_p @ p + r * w) + edge_p @ p,
                keep @ (spin @ w - ra * PR * (dx @ t)) + edge_w @ w + edge_v @ p,
                keep @ (carry @ t - lap_t @ t) + edge_t @ t - given,
            ])
            turn = lambda f: sp.diags((dx @ f) * curl) @ dz - sp.diags((dz @ f) * curl) @ dx
            jacobian = sp.bmat([
                [keep @ lap_p + edge_p, keep @ sp.diags(r), None],
                [keep @ (turn(w) - sp.diags(w * over * curl) @ dz) + edge_v, keep @ spin + edge_w, -ra * PR * keep @ dx],
                [keep @ turn(t), None, keep @ (carry - lap_t) + edge_t],
            ], format="csc")
            move = la.splu(jacobian).solve(-left)
            change = np.abs(move[2 * size :]).max() / max(np.abs(v[2 * size :]).max(), 1e-12)
            v += move * (min(1.0, 0.5 / change) if step > 2 else 1.0)
            if change < 1e-7:
                return v
            if not np.isfinite(change) or (change > 1e3 and step > 1):
                break
        return None

    # The air is made to rise a little more at a time.
    share, ratio = 1e-5, 10.0
    v = newton(rayleigh * share, np.zeros(3 * size))
    while share < 1:
        more = min(share * ratio, 1.0)
        found = newton(rayleigh * more, v)
        if found is None:
            ratio **= 0.5
            assert ratio > 1.03, "no steady answer"
        else:
            v, share, ratio = found, more, ratio * 1.3
    p, _, t = np.split(v, 3)
    t = t * guess
    rises = t[nodes]
    by_air = np.zeros(2 * n)
    for a, q, to, g in touch:
        by_air[a] += (t[q] - t[to]) * g * k
    films = [by_air[f : f + n].sum() / np.sum(b.area * rises[f : f + n]) / UNIT for f in (0, n)]
    return {"spot": b.spot(rises), "rises": rises, "films": films, "k": k, "p": p.reshape(nx, nz) * alpha,
            "t": t.reshape(nx, nz)}


def check_disc():
    """A disc of one temperature in air that does not move."""
    disc = Board(0.01, 0.009, 1.0, 1e6, 1e5, thick=1e-4, disc=True, emissivity=0.0, fine=0.4)
    found = attempt(disc, 100.0, 1e-9, np.full(2 * disc.n, 100.0))
    number = sum(found["films"]) / 2 * 0.02 / found["k"]
    print(f"disc in unmoving air: {number:.3f}, exact {8 / math.pi:.3f}")


def check_plume():
    """The axis of the plume over a small hot disc, against the similarity solution of the boundary-layer equations."""

    def rays(speed):
        def f(e, y):
            flow, w, bend, warm = y
            return [e * w, bend / e, -flow * bend / e - e * warm, -PR * flow * warm / e]

        return solve_ivp(f, (1e-4, 14), [speed * 5e-9, speed, -5e-9, 1.0], rtol=1e-9, atol=1e-11)

    speed = brentq(lambda s: rays(s).y[1, -1], 1.25, 1.45)
    s = rays(speed)
    heat = np.trapezoid(s.t * s.y[1] * s.y[3], s.t)
    disc = Board(0.005, 0.0045, 0.1, 1e5, 1e5, thick=5e-4, disc=True, emissivity=0.0, fine=0.5)
    found = solve(disc, 45.0)
    z, t, p = (disc.z - disc.z[disc.low + 1]) * UNIT, found["t"][0], found["p"]
    a, b = np.argmin(abs(z - 0.1)), np.argmin(abs(z - 0.15))
    source = (t[b] * z[b] - t[a] * z[a]) / (t[b] - t[a])
    warmth = t[b] * (z[b] - source)
    exact = disc.watts / (2 * math.pi * found["k"] * PR * heat)
    rate = -2 * p[1, b] / disc.x[1] ** 2 / UNIT
    law = speed * math.sqrt(9.81 / (ROOM + 273.15) * exact)
    print(f"plume 150 mm up: warmth times height {warmth:.3f} K m, exact {exact:.3f}; speed {rate:.3f} m/s, exact {law:.3f}")


if __name__ == "__main__":
    check_disc()
    check_plume()
    # The boards conduct well from face to face, as two nodes cannot follow heat into the depth of a laminate.
    print("board, watts, kelvin at the spot, films of the top and the bottom in W/m2K")
    round_board = 0.0527
    for name, watts, guess, make in [
        ("track of 2.54 mm across 142 mm, no copper", 10.0, 30, lambda w: Board(0.0711, 1.27e-3, w / 2, 0.6, 20.0)),
        ("spot of 16 mm on 105 mm, no copper", 0.5, 40, lambda w: Board(round_board, 8e-3, w, 0.49, 20.0, disc=True)),
        ("spot of 16 mm on 105 mm, 9 W/mK", 2.0, 40, lambda w: Board(round_board, 8e-3, w, 9.0, 20.0, disc=True)),
        ("spot of 16 mm on 105 mm, 50 W/mK", 3.0, 40, lambda w: Board(round_board, 8e-3, w, 50.0, 20.0, disc=True)),
        ("spot of 8 mm on 40 mm, 18 W/mK", 1.0, 40, lambda w: Board(0.02, 4e-3, w, 18.0, 20.0, disc=True)),
    ]:
        r = solve(make(watts), guess)
        print(f"{name}: {watts} W, {r['spot']:.1f} K, {r['films'][0]:.2f} and {r['films'][1]:.2f}", flush=True)
