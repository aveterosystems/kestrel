"""The magnetic field close to a square loop of wire by NEC-2, for crates/sim/src/emissions/near_field.rs.

NEC-2 solves the current along the wire by the method of moments and gives the whole dynamic field, so it checks both the
law of Biot and Savart as it is added up there and how far out a steady current's field holds. Run it in a scratch
environment:

    uv venv /tmp/nec && uv pip install --python /tmp/nec necpp
    /tmp/nec/bin/python crates/sim/tests/near_field_nec.py

It prints the field in amperes a metre for one ampere at the feed, at the middle of one side. The table in
`near_the_loop_the_field_is_that_of_nec` in tests_near_field.rs is from here.
"""

import math

import PyNEC

LIGHT = 299_792_458.0


def nec_field(side, hertz, at, radius=0.1e-3, pieces=21):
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
    context.nh_card(0, 1, 1, 1, *at, 0, 0, 0)
    amps = abs(context.get_input_parameters(0).get_current()[0])
    near = context.get_near_field_pattern(0)
    field = [near.get_field_x()[0], near.get_field_y()[0], near.get_field_z()[0]]
    return math.sqrt(sum(abs(v) ** 2 for v in field)) / amps


def main():
    print("side mm, MHz, x mm, y mm, height mm, 2 pi r / wavelength, NEC-2 A/m for 1 A")
    for side, hertz in [(0.01, 30e6), (0.01, 300e6), (0.01, 1e9), (0.03, 30e6), (0.03, 300e6)]:
        for x, y, height in [(0, 0, 2), (5, 0, 2), (5, 5, 5), (0, 0, 20), (30, 0, 10), (40, 40, 20)]:
            field = nec_field(side, hertz, (x * 1e-3, y * 1e-3, height * 1e-3))
            away = 2 * math.pi * math.hypot(x, y, height) * 1e-3 * hertz / LIGHT
            print(f"({side * 1e3:.0f}.0, {hertz / 1e6:.0f}.0, [{x}.0, {y}.0, {height}.0], {field:.5g}), // {away:.3f}")


if __name__ == "__main__":
    main()
