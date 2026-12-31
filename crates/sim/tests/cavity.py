#!/usr/bin/env python3
"""The impedance of a rectangular pair of planes by its plain double sum, worked out without the crate.

Equation 1 of M. Xu, H. Wang and T. H. Hubing, IEEE Trans. Adv. Packaging 26, 2003, with the lossy wave number of
their equation 2, summed directly over m, n = 0..300. The crate splits the sum into a part at rest and a part that
moves with frequency; `src/decoupling/tests_cavity.rs` compares what it gets with what this prints. The board is that
of Xu, Ji, Hubing, Van Doren and Drewniak, IEEE EMC Symposium 2000. Needs numpy.
"""
import numpy as np

MAGNETIC = 4e-7 * np.pi
ELECTRIC = 8.8541878128e-12
A, B, D, PERMITTIVITY, LOSS = 0.15, 0.10, 55 * 25.4e-6, 4.3, 0.01
X, Y, SIDE = 0.04, 0.05, np.sqrt(np.pi) * 10 * 25.4e-6
# A second port, for the impedance from one to the other.
X2, Y2 = 0.11, 0.03
COUNT = 300


def factors(side, at, to, wide):
    m = np.arange(COUNT + 1)
    k = m * np.pi / side
    chi2 = np.where(m == 0, 1.0, 2.0)
    return chi2 * np.cos(k * at) * np.cos(k * to) * np.sinc(k * wide / 2 / np.pi) ** 2, k**2


def impedance(hertz, x2, y2):
    omega = 2 * np.pi * hertz
    k2 = omega**2 * MAGNETIC * ELECTRIC * PERMITTIVITY * (1 - 1j * LOSS)
    wx, kx2 = factors(A, X, x2, SIDE)
    wy, ky2 = factors(B, Y, y2, SIDE)
    terms = np.outer(wx, wy) / (kx2[:, None] + ky2[None, :] - k2)
    return 1j * omega * MAGNETIC * D / (A * B) * terms.sum()


for hertz in [1e6, 1e8, 2e8, 4.8e8, 9e8]:
    for x2, y2 in [(X, Y), (X2, Y2)]:
        z = impedance(hertz, x2, y2)
        print(f"({hertz!r}, [{x2}, {y2}], {z.real:.12e}, {z.imag:.12e}),")
