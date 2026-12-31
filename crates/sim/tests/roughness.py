#!/usr/bin/env python3
"""Rough copper by Huray's snowballs, sized by Simonovich's cannonball stack, worked out without the crate.

The loss factor is eq. 4 of Simonovich, "Practical method for modeling conductor surface roughness using the
cannonball stack principle", white paper 2.0, 2015, with 14 spheres on a tile of (6r)^2 and r from Rz by its
eqs. 6 and the pyramid height above them. The inductance factor is not taken from any closed form: it is the
Kramers-Kronig transform of that loss alone, by numbers, so it checks the causal form in
`crates/sim/src/impedance/rough.rs`, which `tests/rough.rs` compares with what this prints. Needs numpy.
"""
import numpy as np

MAGNETIC = 1.25663706212e-6
RESISTIVITY = 1.7241e-8
SPHERES, TILES = 14, 36.0


def radius(rz):
    """Simonovich 2015: the stack is as high as Rz / (2 sqrt 3), two pyramids of side 2r and one sphere."""
    height = rz / (2.0 * np.sqrt(3.0))
    return height / (2.0 * (1.0 + np.sqrt(2.0)))


def skin_depth(hertz):
    return np.sqrt(RESISTIVITY / (np.pi * hertz * MAGNETIC))


def loss_factor(rz, hertz):
    """Huray's eq. as Simonovich's eq. 4, with A_matte / A_flat = 1."""
    r = radius(rz)
    depth = skin_depth(hertz)
    share = SPHERES * 4.0 * np.pi * r * r / (TILES * r * r)
    return 1.0 + 1.5 * share / (1.0 + depth / r + depth * depth / (2.0 * r * r))


def added_resistance(rz, omega):
    """Of a square, over the resistance of a smooth square at 1 rad/s."""
    hertz = omega / (2.0 * np.pi)
    return np.sqrt(omega) * (loss_factor(rz, hertz) - 1.0)


def inductance_factor(rz, hertz):
    """Kramers and Kronig for the added inductance L(w) = 2/pi P-integral of R(x) / (x^2 - w^2) dx, with the pole
    taken away by subtracting R(w), whose principal value integral is zero. The added reactance over that of a
    smooth square, plus one, is then comparable with the loss factor."""
    omega = 2.0 * np.pi * hertz
    # An even count, so that no point falls on the pole itself.
    logs = np.linspace(np.log(omega) - 40.0, np.log(omega) + 40.0, 2_000_000)
    x = np.exp(logs)
    here = added_resistance(rz, omega)
    integrand = (added_resistance(rz, x) - here) / (x * x - omega * omega) * x
    inductance = 2.0 / np.pi * np.trapezoid(integrand, logs)
    return 1.0 + omega * inductance / np.sqrt(omega)


if __name__ == "__main__":
    print("Radii, um:", [round(radius(rz) * 1e6, 4) for rz in (3.175e-6, 4.443e-6, 3.048e-6, 4.445e-6)])
    for rz in (1e-6, 4.445e-6, 10e-6):
        for hertz in (1e7, 1e8, 1e9, 1e10, 5e10):
            print(f"({rz:e}, {hertz:e}, {loss_factor(rz, hertz):.12f}, {inductance_factor(rz, hertz):.9f}),")
