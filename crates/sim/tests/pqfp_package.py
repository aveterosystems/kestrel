"""The PQFPs of Eveloy's thesis solved apart in three dimensions, for the figures the crate is given.

Sizes from her figures 3.22 to 3.24, 3.53, A.1 and A.3, conductivities from her tables 4.1 and 4.2 with the leadframe
as an even sheet, as she has it. Small boxes, a quarter of the package. It shares no code with the crate.

    python3 crates/sim/tests/pqfp_package.py
"""

import numpy as np
import scipy.sparse as sp
import scipy.sparse.linalg as linalg

COLD = 1e7  # W/m²K: as good as a cold plate
AIR = 0.0285  # W/mK at 60 °C


def silicon(celsius):
    """W/mK, table 4.1."""
    return 117.5 - 0.42 * (celsius - 100)


def square(half):
    return lambda x, y: np.maximum(x, y) < half


def circle(radius):
    return lambda x, y: np.hypot(x, y) < radius


def ring(inner):
    return lambda x, y: np.maximum(x, y) > inner


def star(reach, tip, root):
    """The slug of design I and of the 208: a square with an arm to each side that widens outwards."""
    return lambda x, y: (np.maximum(x, y) < root) | (
        (np.maximum(x, y) < reach) & (np.minimum(x, y) < root - (root - tip) * (np.maximum(x, y) - root) / (reach - root))
    )


# For each: how high the body is, its layers from below as (from, to, shape, W/mK), the chip's half and the height of its
# active face, the leadframe's height, and the leads as (count, wide, thick, W/mK).
DIE = silicon(60)
PARTS = {
    "I": dict(
        high=3.41,
        layers=[
            (1.3, 1.96, square(3.78), DIE),
            (1.96, 1.985, square(3.78), 1.9),
            (1.985, 2.135, square(6.72), 302),
            (1.985, 2.135, ring(7.6), 151),
            (2.152, 2.39, square(5.5), 398),
            (2.39, 2.94, star(11.55, 5.5, 8.0), 398),
            (2.94, 3.41, square(7.9), 398),
        ],
        chip=(3.78, 1.3),
        frame=(1.985, 2.135),
        leads=(160, 0.31, 0.15, 302),
        off=0.375,
    ),
    "II": dict(
        high=3.43,
        layers=[
            (1.035, 1.705, square(3.8), DIE),
            (1.705, 1.73, square(3.8), 1.9),
            (1.515, 1.665, ring(6.1), 151),
            (1.665, 1.73, ring(6.1), 0.2),
            (1.73, 2.38, square(9.0), 398),
            (2.38, 2.86, square(9.44), 398),
            (2.86, 3.43, square(9.0), 398),
        ],
        chip=(3.8, 1.035),
        frame=(1.515, 1.665),
        leads=(160, 0.31, 0.15, 302),
        off=0.375,
    ),
    "III": dict(
        high=3.43,
        layers=[
            (1.055, 1.705, square(3.77), DIE),
            (1.705, 1.73, square(3.77), 1.9),
            (1.515, 1.665, ring(6.1), 151),
            (1.665, 1.73, ring(6.1), 0.2),
            (1.73, 2.41, square(12.7), 398),
            (2.41, 3.43, circle(9.97), 398),
        ],
        chip=(3.77, 1.055),
        frame=(1.515, 1.665),
        leads=(160, 0.31, 0.15, 302),
        off=0.375,
    ),
    # The slug is below here. Where the leadframe starts is not given: 2 mm from the paddle, as in the others.
    "208": dict(
        high=3.40,
        layers=[
            (0.0, 0.58, square(6.5), 260),
            (0.58, 1.24, star(10.5, 4.5, 7.4), 260),
            (1.24, 1.49, square(7.4), 260),
            (1.49, 1.645, square(5.32), 260),
            (1.49, 1.645, ring(7.4), 130),
            (1.645, 1.667, square(5.0), 1.9),
            (1.667, 2.287, square(5.0), DIE),
        ],
        chip=(5.0, 2.287),
        frame=(1.49, 1.645),
        leads=(208, 0.22, 0.152, 260),
        off=0.35,
    ),
}
LEAD = 2.6  # mm from the body to the middle of the foot
HALF = 14.0


def solve(part, step=0.25, base=None, top=0.0, leads=True, warm_board=0.0):
    """Kelvin of the chip for one watt with the board at 0, the shares of heat, and the mean of the top and the underside.

    `base` is the film under the body in W/m²K, that of the gap when not given, and `top` the one above it.
    """
    p = PARTS[part]
    base = AIR / (p["off"] + 0.06) * 1e3 + 6.9 if base is None else base
    marks = sorted({0.0, p["high"], *(v for l in p["layers"] for v in l[:2])})
    z = [0.0]
    for a, b in zip(marks, marks[1:]):
        n = int(np.ceil((b - a) / 0.2 - 1e-9))
        z += list(a + (b - a) * np.arange(1, n + 1) / n)
    z, across = np.array(z), np.arange(0, HALF + step / 2, step)
    middle, thick = (z[1:] + z[:-1]) / 2, np.diff(z)
    plan = (across[1:] + across[:-1]) / 2
    x, y, h = np.meshgrid(plan, plan, middle, indexing="ij")
    k = np.full(x.shape, 0.63)
    for low, high, shape, conduct in p["layers"]:
        k[(h > low) & (h < high) & shape(x, y)] = conduct
    size = [np.full_like(x, step), np.full_like(x, step), np.broadcast_to(thick, x.shape)]
    volume = size[0] * size[1] * size[2]
    index = np.arange(k.size).reshape(k.shape)
    diagonal, rows, columns, values = np.zeros(k.size), [], [], []
    for axis in range(3):
        a, b = [tuple(s if i == axis else slice(None) for i in range(3)) for s in (slice(None, -1), slice(1, None))]
        far = size[axis][a] / 2 / k[a] + size[axis][b] / 2 / k[b]
        g = ((volume / size[axis])[a] * 1e-3 / far).ravel()
        i, j = index[a].ravel(), index[b].ravel()
        rows += [i, j]
        columns += [j, i]
        values += [-g, -g]
        np.add.at(diagonal, i, g)
        np.add.at(diagonal, j, g)
    ways = {}
    area = step**2 * 1e-6
    for name, layer, film in (("base", 0, base), ("top", -1, top)):
        if film:
            ways[name] = (index[..., layer].ravel(), (area / (1 / film + thick[layer] * 1e-3 / 2 / k[..., layer])).ravel())
    if leads:
        count, wide, deep, conduct = p["leads"]
        frame = (middle > p["frame"][0]) & (middle < p["frame"][1])
        # Along a side the leads take 25.4 mm.
        ends = np.concatenate([index[-1, plan < 12.75][:, frame].ravel(), index[plan < 12.75, -1][:, frame].ravel()])
        each = count / 4 * conduct * wide * deep / LEAD * 1e-3 / len(ends)
        ways["leads"] = (ends, np.full(len(ends), each))
    for i, g in ways.values():
        np.add.at(diagonal, i, g)
    half, face = p["chip"]
    here = np.arange(k.size)
    matrix = sp.csc_matrix(
        (np.concatenate(values + [diagonal]), (np.concatenate(rows + [here]), np.concatenate(columns + [here])))
    )
    layer = np.argmin(abs(middle - (face + (0.03 if part != "208" else -0.03))))
    made = index[..., layer][np.maximum(x[..., 0], y[..., 0]) < half]
    heat = np.zeros(k.size)
    heat[made] = 0.25 / len(made)
    easy = linalg.LinearOperator(matrix.shape, lambda v: v / diagonal)
    warm, failed = linalg.cg(matrix, heat, rtol=1e-9, atol=0, M=easy, maxiter=40000)
    assert not failed
    share = {name: round(4 * float((g * warm[i]).sum()), 3) for name, (i, g) in ways.items()}
    assert abs(sum(share.values()) - 1) < 0.01, share
    return warm[made].mean(), share, warm[index[..., -1]].mean(), warm[index[..., 0]].mean()


def main():
    print("K/W from the chip to a board of one temperature, the shares, the mean of the top and of the underside")
    for part in PARTS:
        for step in (0.5, 0.25, 0.125) if part == "II" else (0.25,):
            chip, share, over, under = solve(part, step)
            print(f"  {part:4} {chip:5.2f}  {share}  top {over / chip:.2f}, underside {under / chip:.2f}   ({step} mm)")
        print(f"       by the leads alone {solve(part, base=0.0)[0]:.2f}, to a cold top {solve(part, base=0.0, top=COLD, leads=False)[0]:.2f}")


if __name__ == "__main__":
    main()
