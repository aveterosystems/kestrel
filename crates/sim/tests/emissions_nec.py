"""The field of a square loop of wire by NEC-2, against the formula that crates/sim/src/emissions uses.

NEC-2 solves the current along the wire by the method of moments, so it also shows where the current stops being the
same all round. Run it in a scratch environment:

    uv venv /tmp/nec && uv pip install --python /tmp/nec necpp
    /tmp/nec/bin/python crates/sim/tests/emissions_nec.py

It prints the field at 3 m broadside for a loop driven at the middle of one side, with the formula given the current
NEC-2 finds at that feed.
"""

import cmath
import math

import PyNEC

LIGHT = 299_792_458.0
FREE_SPACE = 376.730313
FLOOR = 1.0  # free space here: NEC-2 has no test-site floor in this model


def formula(hertz, area, amps, metres):
    beta = 2 * math.pi * hertz / LIGHT
    far = FREE_SPACE * beta * beta * area * amps / (4 * math.pi * metres)
    return FLOOR * far * math.sqrt(1 + 1 / (beta * metres) ** 2)


def nec_field(side, hertz, metres, radius=0.1e-3, pieces=21):
    context = PyNEC.nec_context()
    geometry = context.get_geometry()
    half = side / 2
    corners = [(-half, -half), (half, -half), (half, half), (-half, half)]
    for tag, (a, b) in enumerate(zip(corners, corners[1:] + corners[:1]), start=1):
        geometry.wire(tag, pieces, a[0], a[1], 0, b[0], b[1], 0, radius, 1, 1)
    context.geometry_complete(0)
    context.fr_card(0, 1, hertz / 1e6, 0)
    # A volt at the middle piece of the first side.
    context.ex_card(0, 1, pieces // 2 + 1, 0, 1.0, 0, 0, 0, 0, 0)
    context.ne_card(0, 1, 1, 1, metres, 0, 0, 0, 0, 0)
    amps = abs(context.get_input_parameters(0).get_current()[0])
    near = context.get_near_field_pattern(0)
    field = [near.get_field_x()[0], near.get_field_y()[0], near.get_field_z()[0]]
    volts = math.sqrt(sum(abs(v) ** 2 for v in field))
    return volts, amps


def main():
    print("side mm, MHz, side/wavelength, NEC-2 V/m, formula V/m, formula - NEC-2 dB")
    for side in [0.01, 0.03, 0.1]:
        for hertz in [30e6, 100e6, 300e6, 1e9]:
            volts, amps = nec_field(side, hertz, 3.0)
            ours = formula(hertz, side * side, amps, 3.0)
            off = 20 * math.log10(ours / volts)
            share = side * hertz / LIGHT
            print(f"{side * 1e3:.0f}, {hertz / 1e6:.0f}, {share:.3f}, {volts:.4g}, {ours:.4g}, {off:+.2f}")


if __name__ == "__main__":
    main()
