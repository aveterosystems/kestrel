"""Signal vias and ground vias between two planes, from Maxwell's equations as a series. docs/RETURN_PATHS.md derives it.

Lengths are in metres. A barrel leaves the space between the planes through a round opening in each of them, into a
coaxial line. Needs numpy and scipy.
"""
from functools import lru_cache

import numpy as np
from scipy.optimize import brentq
from scipy.special import iv, ive, ivp, jv, jvp, kv, kve, kvp, yv, yvp

C0 = 299792458.0
MU = 4e-7 * np.pi
EPS = 1 / MU / C0**2
POINTS, WEIGHTS = np.polynomial.legendre.leggauss(24)


@lru_cache(None)
def patterns(a, b, te, tm, count):
    """The field patterns of a coaxial line that an opening may carry: (kind, m, cutoff, shape, E_r at b, norm).

    The first is the ordinary one (TEM). TE patterns go up to m = te and TM up to m = tm, `count` of each."""
    r = (a + b) / 2 + (b - a) / 2 * POINTS
    weights = (b - a) / 2 * WEIGHTS * r
    found = [("tem", 0, 0.0, None, 1 / b, 2 * np.pi * np.log(b / a))]

    def cutoffs(condition):
        x = np.linspace(1e-3 / b, (count + 3) * np.pi / (b - a), 4000)
        y = condition(x)
        return [brentq(condition, x[i], x[i + 1]) for i in np.nonzero(y[1:] * y[:-1] < 0)[0]][:count]

    for m in range(1, te + 1):
        for g in cutoffs(lambda x: jvp(m, x * b) * yvp(m, x * a) - jvp(m, x * a) * yvp(m, x * b)):
            shape = lambda s: jv(m, g * s) * yvp(m, g * a) - jvp(m, g * a) * yv(m, g * s)
            norm = 2 * np.pi * g * g * np.sum(weights * shape(r) ** 2)
            found += [("te", s, g, shape(r), -1j * s / b * shape(b), norm) for s in (m, -m)]
    for m in range(0, tm + 1):
        for g in cutoffs(lambda x: jv(m, x * b) * yv(m, x * a) - jv(m, x * a) * yv(m, x * b)):
            shape = lambda s: jv(m, g * s) * yv(m, g * a) - jv(m, g * a) * yv(m, g * s)
            slope = g * (jvp(m, g * b) * yv(m, g * a) - jv(m, g * a) * yvp(m, g * b))
            norm = 2 * np.pi * g * g * np.sum(weights * shape(r) ** 2)
            found += [("tm", s, g, shape(r), slope, norm) for s in ((m, -m) if m else (0,))]
    return r, weights, found


def sources(b, weights, found, magnetic):
    """What each pattern drives: rings of source at the points across the opening, and one at its edge."""
    out = []
    for kind, _, g, shape, edge, _ in found:
        ring = np.zeros(len(weights) + 1, complex)
        if kind == ("te" if magnetic else "tm"):
            ring[:-1] = g * g * shape * weights
        if not magnetic:
            ring[-1] = edge * b
        out.append(ring)
    return out


def alone(q, a, points, found, rings, magnetic):
    """What each pattern does to each other one on the same barrel, as if it were the only barrel."""
    low, high = np.minimum.outer(points, points), np.maximum.outer(points, points)

    def green(m):
        if magnetic:
            top, bottom = (ive(m - 1, q * a) + ive(m + 1, q * a)) / 2, -(kve(m - 1, q * a) + kve(m + 1, q * a)) / 2
        else:
            top, bottom = ive(m, q * a), kve(m, q * a)
        straight = ive(m, q * low) * kve(m, q * high) * np.exp(abs(q.real) * low - q * high)
        back = kve(m, q * low) * kve(m, q * high) * np.exp((abs(q.real) + q) * a - q * (low + high))
        return straight - top / bottom * back

    by_order = {m: green(m) for m in {abs(p[1]) for p in found}}
    out = np.zeros((len(found), len(found)), complex)
    for i, p in enumerate(found):
        for j, other in enumerate(found):
            if p[1] == other[1]:
                out[i, j] = -2 * np.pi * np.conj(rings[i]) @ by_order[abs(p[1])] @ rings[j]
    return out


class Barrels:
    """Every barrel, signals first, and the waves that run between them."""

    def __init__(self, signals, a, grounds, ground_radius, order):
        self.places = np.array(list(signals) + list(grounds), float).reshape(-1, 2)
        self.radii = [a] * len(signals) + [ground_radius] * len(grounds)
        self.signals, self.orders = len(signals), np.arange(-order, order + 1)
        gaps = [np.hypot(*(p - q)) for i, p in enumerate(self.places) for q in self.places[:i]]
        self.nearest = min(gaps or [np.inf])

    def bounce(self, q, magnetic):
        """What each barrel sends back of each wave that reaches it."""
        top, bottom = (ivp, kvp) if magnetic else (iv, kv)
        return np.array([-top(m, q * r) / bottom(m, q * r) for r in self.radii for m in self.orders])

    def travel(self, q):
        """The waves that leave one barrel, as waves arriving at another (Graf's addition theorem)."""
        size, count = len(self.orders), len(self.places)
        out = np.zeros((count * size, count * size), complex)
        to, of = np.meshgrid(self.orders, self.orders, indexing="ij")
        for j in range(count):
            for i in range(count):
                if i != j:
                    x, y = self.places[j] - self.places[i]
                    wave = kv(of - to, q * np.hypot(x, y)) * np.exp(1j * (of - to) * np.arctan2(y, x)) * (-1.0) ** to
                    out[j * size:(j + 1) * size, i * size:(i + 1) * size] = wave
        return out

    def answer(self, q, a, points, found, rings, magnetic):
        """What each pattern in each opening does to each other one, over all the barrels."""
        own = np.kron(np.eye(self.signals), alone(q, a, points, found, rings, magnetic))
        if len(self.places) == 1 or abs(q) * self.nearest > 60:
            return own  # below 1e-26 of the whole
        size, each = len(self.orders), len(found)
        leave = np.zeros((len(self.places) * size, self.signals * each), complex)
        arrive = np.zeros((self.signals * each, len(self.places) * size), complex)
        top, bottom = (ivp, kvp) if magnetic else (iv, kv)
        for x, (_, m, *_) in enumerate(found):
            wave = iv(m, q * points) - top(m, q * a) / bottom(m, q * a) * kv(m, q * points)
            for i in range(self.signals):
                at = i * size + m + size // 2
                leave[at, i * each + x] = -rings[x] @ wave
                arrive[i * each + x, at] = 2 * np.pi * np.conj(rings[x]) @ wave
        travel = self.travel(q)
        waves = np.linalg.solve(np.eye(len(travel)) - self.bounce(q, magnetic)[:, None] * travel, leave)
        return own + arrive @ (travel @ waves)


def admittance(f, er, h, signals, a, b, grounds, ground_radius, te=2, tm=1, count=2, order=3, heights=300):
    """Currents into the openings for one volt across each: the lower openings first, then the upper ones."""
    w = 2 * np.pi * f
    k2 = w * w * er * MU * EPS + 0j
    r, weights, found = patterns(a, b, te, tm, count)
    points, each = np.append(r, b), len(signals)
    barrels = Barrels(signals, a, grounds, ground_radius, max(order, te, tm))
    norm = np.diag(np.tile([p[5] for p in found], each)).astype(complex)
    electric, magnetic = (sources(b, weights, found, kind) for kind in (False, True))
    own, other = np.zeros_like(norm), np.zeros_like(norm)
    for n in range(heights):
        rise = n * np.pi / h
        q = np.sqrt(rise**2 - k2)
        q = q if q.real > 1e-9 * abs(q) or q.imag > 0 else -q  # waves go outwards or die away
        part = 1j * w * EPS * er / q**2 * (barrels.answer(q, a, points, found, electric, False) + norm)
        if n and te:
            part += 1j * rise**2 / (w * MU * q**2) * barrels.answer(q, a, points, found, magnetic, True)
        share = (1 if n == 0 else 2) / h
        own += share * part
        other -= share * (-1) ** n * part
    own += 2 / h * 1j * w * EPS * er * norm * (h / np.pi) ** 2 / (heights - 0.5)  # the heights left out
    whole = np.block([[own, other], [other, own]])

    def line(kind, g, norm):
        fade = np.sqrt(g**2 - k2)
        return {"tem": 0, "te": fade / (1j * w * MU), "tm": 1j * w * EPS * er / fade}[kind] * norm

    whole += np.diag([line(p[0], p[2], p[5]) for p in found] * each * 2)
    main = np.array([p[0] == "tem" for p in found] * each * 2)
    answer = whole[np.ix_(main, main)]
    if not main.all():
        rest = np.linalg.solve(whole[np.ix_(~main, ~main)], whole[np.ix_(~main, main)])
        answer = answer - whole[np.ix_(main, ~main)] @ rest
    return answer / np.log(b / a) ** 2


def coaxial(er, a, b):
    """The impedance of the line that an opening leads into."""
    return MU * C0 / 2 / np.pi / np.sqrt(er) * np.log(b / a)


def scatter(admittances, impedance):
    one = np.eye(len(admittances))
    return (one - impedance * admittances) @ np.linalg.inv(one + impedance * admittances)
