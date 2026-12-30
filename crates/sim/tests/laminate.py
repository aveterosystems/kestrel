#!/usr/bin/env python3
"""Dielectric constant and loss tangent of laminates against frequency, by scikit-rf.

scikit-rf's `DefinedAEpTandZ0` medium has the wideband Debye model of Djordjevic and others (IEEE Trans.
EMC 43, 2001) with a band of 1 kHz to 1 THz. `crates/sim/src/impedance/tests/laminate.rs` quotes what
this prints. Needs scikit-rf (tested with 1.9.0).
"""
import numpy as np
from skrf import Frequency
from skrf.media import DefinedAEpTandZ0

FREQUENCIES = [1e3, 1e5, 1e7, 1e8, 1e9, 1e10, 5e10, 1e12]
# Dielectric constant, loss tangent, and the frequency they were given at.
LAMINATES = [(4.4, 0.02, 1e9), (3.66, 0.0037, 1e10), (4.0, 0.008, 1e6)]

for permittivity, loss, given in LAMINATES:
    frequency = Frequency.from_f(FREQUENCIES, unit="Hz")
    medium = DefinedAEpTandZ0(frequency, ep_r=permittivity, tanD=loss, f_ep=given,
                              model="djordjevicsvensson")
    print(f"({permittivity}, {loss}, {given:e}): [")
    for f, e, t in zip(FREQUENCIES, np.real(medium.ep_r_f), medium.tand_f):
        print(f"    ({f:e}, {e:.12e}, {t:.12e}),")
    print("],")
