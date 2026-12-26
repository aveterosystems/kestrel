#!/usr/bin/env python3
"""A level track across a board that stands upright in still air, with the air and the board solved together.

As `air_and_board.py`, which holds the grid and the figures for air, but cut through the height of the board. The track
is taken to warm both faces alike, so the air on one side is enough and half of the board's heat goes to it. First it
checks itself against the formula of Churchill and Chu (1975) for a plate of one temperature. Needs numpy and scipy.
"""
import numpy as np
import scipy.sparse as sp
import scipy.sparse.linalg as la

from air_and_board import PR, ROOM, SIGMA, air, slopes, steps

THICK = 1.6e-3


def solve(high, wide, along, watts, guess, emissivity=0.9, fine=1.0):
    """`high` board, `wide` track in its middle, in m; `watts` for each metre of track. Gives the mean rise of the track
    and the film over the whole board in W/m2K."""
    ratio, first = 1 + 0.12 * fine, min(6e-4 * fine, wide / 6 * fine)
    rest = (high - wide) / 2
    board = np.concatenate([
        steps(rest, first, ratio, True),
        rest + steps(wide, first, ratio, True)[1:],
        rest + wide + steps(rest, first, ratio, True)[1:],
    ])
    below, above = steps(0.1, first, ratio), high + steps(0.15, first, ratio)
    y = np.concatenate([-below[::-1][:-1], board, above[1:]]) / high
    x = steps(0.12, 6e-4 * fine, ratio) / high
    low, n = len(below) - 1, len(board)
    gaps = np.diff(board)
    middle = (board[1:] + board[:-1]) / 2
    lit = gaps * (abs(middle - high / 2) < wide / 2) / 2
    share = lambda v: np.append(v, 0) + np.insert(v, 0, 0)
    hot, height = share(lit), share(gaps / 2)

    nx, ny = len(x), len(y)
    size, at = nx * ny, lambda i, j: i * ny + j
    (dx, dxx), (dy, dyy) = slopes(x), slopes(y)
    eye = sp.identity
    dx, dy = sp.kron(dx, eye(ny)).tocsr(), sp.kron(eye(nx), dy).tocsr()
    lap = (sp.kron(dxx, eye(ny)) + sp.kron(eye(nx), dyy)).tocsr()
    inside = np.zeros((nx, ny))
    inside[1:-1, 1:-1] = 1
    inside = inside.ravel()
    keep = sp.diags(inside)

    rises = np.full(n, float(guess))
    for _ in range(12):
        warm = np.sum(height * rises**2) / np.sum(height * rises)
        k, nu = air(ROOM + warm / 2)
        rayleigh = 9.81 / (ROOM + warm / 2 + 273.15) * guess * high**3 * PR / nu**2
        hotter, cold = ROOM + 273.15 + rises, ROOM + 273.15
        shine = emissivity * SIGMA * (hotter**2 + cold**2) * (hotter + cold)
        edge_p, edge_w, edge_v, edge_t = (sp.lil_matrix((size, size)) for _ in range(4))
        given = np.zeros(size)
        for q in np.nonzero(inside == 0)[0]:
            i, j = divmod(q, ny)
            edge_p[q, q] = edge_w[q, q] = 1
            s = j - low
            if i == 0 and 0 <= s < n:
                edge_v[q, q + ny] = 2 / x[1] ** 2
                for other, gap in ((s - 1, s - 1), (s + 1, s)):
                    if 0 <= other < n:
                        g = along * THICK / 2 / gaps[gap]
                        edge_t[q, q] += g
                        edge_t[q, q + other - s] -= g
                to_air = k / (x[1] * high) * height[s]
                edge_t[q, q] += to_air + shine[s] * height[s]
                edge_t[q, q + ny] -= to_air
                given[q] = watts / 2 * hot[s] / hot.sum() / guess
                continue
            edge_t[q, q] = 1
            if j == 0:  # a floor as cool as the room
                edge_v[q, q + 1] = 2 / (y[1] - y[0]) ** 2
            elif j == ny - 1:  # air leaving straight up
                edge_t[q, q - 1] = -1
                if i > 0:
                    edge_p[q, q - 1] = edge_w[q, q - 1] = -1
            elif i == 0:  # the plane of the board, where there is no board
                edge_t[q, q + ny] = -1
            else:  # air drawn in level
                edge_p[q, q - ny] = -1
        edge_p, edge_w, edge_v, edge_t = (m.tocsr() for m in (edge_p, edge_w, edge_v, edge_t))

        def newton(ra, v):
            v = v.copy()
            for step in range(14):
                p, w, t = np.split(v, 3)
                carry = sp.diags(dy @ p) @ dx - sp.diags(dx @ p) @ dy
                left = np.concatenate([
                    keep @ (lap @ p + w) + edge_p @ p,
                    keep @ (carry @ w - PR * (lap @ w) - ra * PR * (dx @ t)) + edge_w @ w + edge_v @ p,
                    keep @ (carry @ t - lap @ t) + edge_t @ t - given,
                ])
                turn = lambda f: sp.diags(dx @ f) @ dy - sp.diags(dy @ f) @ dx
                jacobian = sp.bmat([
                    [keep @ lap + edge_p, keep, None],
                    [keep @ turn(w) + edge_v, keep @ (carry - PR * lap) + edge_w, -ra * PR * keep @ dx],
                    [keep @ turn(t), None, keep @ (carry - lap) + edge_t],
                ], format="csc")
                move = la.splu(jacobian).solve(-left)
                change = np.abs(move[2 * size :]).max() / max(np.abs(v[2 * size :]).max(), 1e-12)
                v += move * (min(1.0, 0.5 / change) if step > 2 else 1.0)
                if change < 1e-7:
                    return v
                if not np.isfinite(change) or (change > 1e3 and step > 1):
                    break
            return None

        part, grow = 1e-5, 10.0
        v = newton(rayleigh * part, np.zeros(3 * size))
        while part < 1:
            more = min(part * grow, 1.0)
            found = newton(rayleigh * more, v)
            if found is None:
                grow **= 0.5
                assert grow > 1.03, "no steady answer"
            else:
                v, part, grow = found, more, grow * 1.3
        t = v[2 * size :].reshape(nx, ny) * guess
        rises, before = t[0, low : low + n], guess
        guess = np.sum(hot * rises) / hot.sum()
        if abs(guess / before - 1) < 2e-3:
            break
    given_off = np.sum((t[0] - t[1])[low : low + n] * height) * k / (x[1] * high)
    return guess, given_off / np.sum(height * rises), k, rayleigh


if __name__ == "__main__":
    rise, film, k, rayleigh = solve(0.1, 0.09, 1e6, 8.0, 10, emissivity=0.0)
    exact = 0.68 + 0.670 * rayleigh**0.25 / (1 + (0.492 / PR) ** (9 / 16)) ** (4 / 9)
    print(f"plate of one temperature: {film * 0.1 / k:.2f}, Churchill and Chu {exact:.2f}")
    print("board, watts for each metre, kelvin on average over the track")
    for high, wide, along, watts in [(0.142, 2.54e-3, 0.6, 10.0), (0.1, 10e-3, 9.1, 40.0), (0.1, 10e-3, 51.8, 60.0)]:
        rise, *_ = solve(high, wide, along, watts, 35)
        print(f"{wide * 1e3:.2f} mm across {high * 1e3:.0f} mm, {along} W/mK: {watts} W/m, {rise:.1f} K", flush=True)
