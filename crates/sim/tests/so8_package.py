"""An SO-8 solved apart in three dimensions, to check how the crate takes a part's body.

The package is the P-DSO-8-1 of Lohan and others, THERMINIC 1999: sizes from their figure 2, conductivities from their
table 2. Small boxes, a quarter of the package, conjugate gradients. It shares no code with the crate.

    python3 crates/sim/tests/so8_package.py
"""

import numpy as np
import scipy.sparse as sp
import scipy.sparse.linalg as linalg

COLD = 1e7  # W/m²K, or W/K for the leads: as good as a cold plate
PASTE = 3.0  # W/mK, the paste of their cold plate
AIR = 0.0285  # W/mK at 60 °C


def edges(marks, step):
    """Steps no longer than `step` that meet every mark."""
    out = [marks[0]]
    for a, b in zip(marks, marks[1:]):
        n = max(1, int(np.ceil((b - a) / step - 1e-9)))
        out += list(a + (b - a) * np.arange(1, n + 1) / n)
    return np.array(out)


def solve(attach=5e-3, step=0.05, base=0, top=0, side=0, leads=0):
    """Kelvin for one watt: of the chip, the share of heat by each way, and the mean of the top and the underside.

    `attach` is the glue under the chip in mm. `base`, `top` and `side` are films in W/m²K, `leads` is the W/K from
    the feet of the leads, all to 0 K. x runs along the body, y up and z towards the leads, in mm.
    """
    frame, paddle = 2.0 - 0.685, 2.23 / 2
    grid = [
        edges([0, 0.315, 2.15, 2.5], step),
        edges([0, 0.3, 0.5, 0.5 + attach, 0.55, 0.75, 0.9 + attach, 1.45], step),
        edges([0, 0.315, paddle, frame, 2.0, 2.2, 3.0], step),
    ]
    x, y, z = np.meshgrid(*[(e[1:] + e[:-1]) / 2 for e in grid], indexing="ij")
    size = np.meshgrid(*[np.diff(e) for e in grid], indexing="ij")
    volume = size[0] * size[1] * size[2]

    body, chip = z < 2.0, (x < 0.315) & (z < 0.315)
    k = np.zeros_like(x)
    k[body] = 0.62
    k[body & (x < 2.15) & (z < paddle) & (y > 0.3) & (y < 0.5)] = 260
    k[chip & (y > 0.5) & (y < 0.5 + attach)] = 1.25
    k[chip & (y > 0.5 + attach) & (y < 0.9 + attach)] = 117.5
    k[body & (z > frame) & (y > 0.55) & (y < 0.75)] = 208
    # The leads go down beside the body and end in a foot.
    k[(z > 2.0) & (z < 2.2) & (y < 0.75)] = 96
    k[(z > 2.2) & (y < 0.2)] = 96

    n = k.size
    index = np.arange(n).reshape(k.shape)
    diagonal, rows, columns, values = np.zeros(n), [], [], []
    for axis in range(3):
        a, b = [tuple(s if i == axis else slice(None) for i in range(3)) for s in (slice(None, -1), slice(1, None))]
        with np.errstate(divide="ignore", invalid="ignore"):
            far = size[axis][a] / 2 / k[a] + size[axis][b] / 2 / k[b]
            g = np.where((k[a] > 0) & (k[b] > 0), (volume / size[axis])[a] * 1e-3 / far, 0).ravel()
        i, j = index[a].ravel(), index[b].ravel()
        rows += [i, j]
        columns += [j, i]
        values += [-g, -g]
        np.add.at(diagonal, i, g)
        np.add.at(diagonal, j, g)

    ways = {}
    ix, iy, iz = np.indices(k.shape)
    last = np.searchsorted(grid[2], 2.0 - 1e-9) - 1
    under, over = (iy == 0) & body, (iy == k.shape[1] - 1) & body
    sides = [(ix == k.shape[0] - 1) & body, (iz == last) & (y > 0.75)]
    for name, where, axis, film in [
        ("base", under, 1, base),
        ("top", over, 1, top),
        ("side x", sides[0], 0, side),
        ("side z", sides[1], 2, side),
    ]:
        if film:
            area = (volume / size[axis])[where] * 1e-6
            ways[name] = (index[where], area / (1 / film + size[axis][where] * 1e-3 / 2 / k[where]))
    if leads:
        feet = (iy == 0) & ~body
        area = (volume / size[1])[feet]
        ways["leads"] = (index[feet], leads / 4 * area / area.sum())
    for i, g in ways.values():
        diagonal[i] += g
    diagonal[k.ravel() == 0] = 1

    here = np.arange(n)
    matrix = sp.csr_matrix(
        (np.concatenate(values + [diagonal]), (np.concatenate(rows + [here]), np.concatenate(columns + [here])))
    )
    heat, made = np.zeros(n), chip & (y > 0.84 + attach) & (y < 0.9 + attach)
    heat[index[made]] = volume[made] / volume[made].sum() / 4
    easy = linalg.LinearOperator(matrix.shape, lambda v: v / matrix.diagonal())
    warm, failed = linalg.cg(matrix, heat, rtol=1e-8, atol=0, M=easy, maxiter=40000)
    assert not failed
    mean = lambda where, by: float((warm[index[where]] * by[where]).sum() / by[where].sum())
    share = {name: round(4 * float((g * warm[i]).sum()), 3) for name, (i, g) in ways.items()}
    assert abs(sum(share.values()) - 1) < 0.01
    return mean(made, volume), share, mean(over, volume / size[1]), mean(under, volume / size[1])


def main():
    print("K/W                                          here, 5 and 10 µm of glue    the paper")
    two = lambda **how: ", ".join(f"{solve(attach=a, **how)[0]:.1f}" for a in (5e-3, 10e-3))
    print(f"right way up on a cold plate, base in paste  {two(base=PASTE / 1e-4, leads=COLD):28} 48.0, 57.0; measured 51.4")
    print(f"upside down on a cold plate                  {two(top=COLD):28} 75.0, 82.0; measured 82.3")
    print(f"through the leads alone                      {two(leads=COLD)}")
    for step in (0.1, 0.05, 0.035):
        print(f"  the same in steps of {step} mm: {solve(step=step, leads=COLD)[0]:.1f}")
    print("where the heat goes on the cold plate:", solve(base=PASTE / 1e-4, leads=COLD)[1])
    print("\nto a board of one temperature, across a gap of 0.245 mm of air:")
    chip, share, over, under = solve(base=AIR / 0.245e-3 + 5.5, leads=COLD)
    print(f"  {chip:.1f} K/W, {share}, top at {over / chip:.2f} and underside at {under / chip:.2f} of the chip")


if __name__ == "__main__":
    main()
