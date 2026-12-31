#!/usr/bin/env python3
"""Crosstalk of coupled lines in ngspice, as a ladder of many short pieces of coupled inductors and capacitors.

It shares no code and no method with the crate: there the lines are taken apart into modes and solved exactly at
each frequency. `crates/sim/src/impedance/tests/noise.rs` quotes what this prints. Each line is held at both ends by
its own impedance, the diagonal of the impedance matrix, and the loud one is driven at its near end by a source of
two volts that rises evenly. The largest voltage of each end is printed, signed. Needs numpy and ngspice.

    coupled_noise.py [pieces, 1000 if not given]        some minutes for each case
"""
import os
import subprocess
import sys
import tempfile

import numpy as np

PIECES = int(sys.argv[1]) if len(sys.argv) > 1 else 1000

# Capacitance in pF/m and inductance in nH/m, row after row, the length in metres and the rise time in seconds.
CASES = [
    # Delbare and De Zutter, 1989, as quoted by Musa and Sadiku, 2008, table 4: three lines on two layers.
    ("delbare", [142.09, -21.765, -0.8920, -21.765, 93.529, -18.098, -0.8920, -18.098, 87.962],
     [277.7, 87.8, 36.8, 87.8, 328.6, 115.8, 36.8, 115.8, 338.0], 0.1, 100e-12),
    # Broadside strips 1 mm wide, strongly coupled, from coupled_lines.py.
    ("broadside", [323.7592, -189.7480, -189.7480, 323.7591], [209.3886, 122.7180, 122.7180, 209.3886], 0.05, 50e-12),
    # Offset broadside tracks in two dielectrics, from coupled_lines.py.
    ("offset", [128.3432, -15.94163, -15.94163, 128.3436], [383.5943, 52.78384, 52.78384, 383.5933], 0.05, 50e-12),
]


def ladder(capacitance, inductance, metres, rise, loud):
    n = len(capacitance)
    each = metres / PIECES
    product = inductance @ capacitance
    values, vectors = np.linalg.eig(product)
    root = (vectors @ np.diag(np.sqrt(values)) @ np.linalg.inv(vectors)).real
    ends = np.diag(root @ np.linalg.inv(capacitance))
    lines = ["* coupled lines"]
    for i in range(n):
        lines.append(f"R{i}s n{i}_0 s{i} {ends[i]}")
        lines.append(f"V{i} s{i} 0 " + (f"PWL(0 0 {rise} 2)" if i == loud else "0"))
        lines.append(f"R{i}l n{i}_{PIECES} 0 {ends[i]}")
    for p in range(PIECES):
        for i in range(n):
            lines.append(f"L{i}_{p} n{i}_{p} n{i}_{p + 1} {inductance[i, i] * each}")
            for j in range(i + 1, n):
                k = inductance[i, j] / np.sqrt(inductance[i, i] * inductance[j, j])
                lines.append(f"K{i}{j}_{p} L{i}_{p} L{j}_{p} {k}")
        for node in (p, p + 1):
            for i in range(n):
                lines.append(f"C{i}g_{p}_{node} n{i}_{node} 0 {capacitance[i].sum() * each / 2}")
                for j in range(i + 1, n):
                    lines.append(f"C{i}{j}_{p}_{node} n{i}_{node} n{j}_{node} {-capacitance[i, j] * each / 2}")
    delay = metres * np.sqrt(values.real.max())
    end = 24 * delay + 8 * rise
    nodes = " ".join(f"v(n{i}_0) v(n{i}_{PIECES})" for i in range(n))
    with tempfile.TemporaryDirectory() as folder:
        out = os.path.join(folder, "out.txt")
        # A coarser time step lets the ladder's far ends lag by up to 2 %.
        lines += [".options reltol=1e-6", f".tran {rise / 2000} {end}", ".control", "run", f"wrdata {out} {nodes}", ".endc", ".end"]
        deck = os.path.join(folder, "deck.cir")
        with open(deck, "w") as f:
            f.write("\n".join(lines))
        subprocess.run(["ngspice", "-b", deck], check=True, capture_output=True)
        data = np.loadtxt(out)
    columns = data[:, 1::2]
    peaks = [columns[:, k][np.argmax(np.abs(columns[:, k]))] for k in range(2 * n)]
    return peaks[0::2], peaks[1::2]


for name, farads, henries, metres, rise in CASES:
    n = int(round(len(farads) ** 0.5))
    c = np.array(farads).reshape(n, n) * 1e-12
    l = np.array(henries).reshape(n, n) * 1e-9
    near, far = ladder(c, l, metres, rise, 0)
    show = lambda v: ", ".join(f"{x:.6f}" for x in v)
    print(f'("{name}", [{show(near)}], [{show(far)}]),')
