"""Laws that the true answer obeys, held against series.py. No other solver is needed. About a minute."""
import numpy as np
from scipy.special import iv, kv

from series import C0, EPS, MU, Barrels, admittance, coaxial, scatter

ER, H, A, B, GROUND = 4.2, 0.5e-3, 0.15e-3, 0.45e-3, 0.15e-3


def mm(places):
    return [(x * 1e-3, y * 1e-3) for x, y in places]


PAIR = mm([(-0.5, 0), (0.5, 0)])
LAYOUTS = {
    "one, no ground via": (mm([(0, 0)]), [], [1]),
    "one, ground via at 1 mm": (mm([(0, 0)]), mm([(1, 0)]), [1]),
    "pair, opposed": (PAIR, [], [1, -1]),
    "two, three ground vias": (mm([(0, 0), (1.3, 0.4)]), mm([(-0.8, 0.9), (0.6, -1.1), (2.4, 1)]), [1, 0.3 - 0.6j]),
}


def solve(f, layout, ground_radius=GROUND, **size):
    signals, grounds, _ = layout
    return admittance(f, ER, H, signals, A, B, grounds, ground_radius, **size)


def carried_away(f, layout):
    """The power of the flat wave through a far circle, from the waves that leave each barrel."""
    signals, grounds, volts = layout
    k = 2 * np.pi * f * np.sqrt(ER) / C0
    q, barrels = 1j * k, Barrels(signals, A, grounds, GROUND, 4)
    size, leave = len(barrels.orders), np.zeros(len(barrels.places) * len(barrels.orders), complex)
    for i, volt in enumerate(volts):
        leave[i * size + size // 2] = -volt / np.log(B / A) * (iv(0, q * B) - iv(0, q * A) / kv(0, q * A) * kv(0, q * B))
    waves = np.linalg.solve(np.eye(len(leave)) - barrels.bounce(q, False)[:, None] * barrels.travel(q), leave)
    angle = np.linspace(0, 2 * np.pi, 720, endpoint=False)
    toward = np.array([np.cos(angle), np.sin(angle)])
    field = sum(
        waves[j * size + x] * np.exp(1j * m * angle) * np.sqrt(np.pi / 2 / q) * np.exp(1j * k * (place @ toward))
        for j, place in enumerate(barrels.places)
        for x, m in enumerate(barrels.orders)
    )
    return np.pi * np.mean(abs(field) ** 2) * np.sqrt(ER * EPS / MU) / H


def main():
    line = coaxial(ER, A, B)
    print("layout                      GHz   energy balance   reciprocity   power gained")
    for name, layout in LAYOUTS.items():
        for f in (1e9, 20e9):
            volts = np.append(layout[2], [0] * len(layout[2])).astype(complex)
            simple = solve(f, layout, te=0, tm=-1, order=4)
            taken = 0.5 * np.real(volts.conj() @ simple @ volts)
            full = solve(f, layout)
            gained = np.linalg.svd(scatter(full, line), compute_uv=False)[0] - 1
            print(f"{name:27}{f / 1e9:4.0f}{abs(taken / carried_away(f, layout) - 1):17.0e}"
                  f"{abs(full - full.T).max() / abs(full).max():14.0e}{gained:+15.0e}")
    ring = [(np.cos(x), np.sin(x)) for x in np.linspace(0, 2 * np.pi, 24, endpoint=False)]
    for name, grounds in (("no ground via", []), ("a closed ring of 24", ring)):
        out = scatter(solve(10e9, (mm([(0, 0)]), mm(grounds), [1]), 0.1e-3), line)[:, 0]
        print(f"lost at 10 GHz, {name:20} {1 - np.sum(abs(out) ** 2):.1e}")
    print("largest change of any S-parameter at 10 GHz, against the finest")
    for name, layout in list(LAYOUTS.items())[1:]:
        finest = scatter(solve(10e9, layout, te=4, tm=3, count=4, order=5, heights=1200), line)
        for size in (dict(te=0, tm=-1), dict(te=1, tm=0, count=1), {}, dict(te=3, tm=2, count=3)):
            change = abs(scatter(solve(10e9, layout, **size), line) - finest).max()
            print(f"  {name:27}{str(size or 'as used'):36}{change:.0e}")


if __name__ == "__main__":
    main()
