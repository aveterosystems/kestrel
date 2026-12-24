# Return paths at a layer change: the proof, and where it ends

Written 2026-12-24. When a signal changes layer through two planes, its return current has to cross from one plane to the other. Ground vias carry it. Without them the space between the planes does, and part of the signal is lost there and disturbs others. This page shows how Kestrel can work that out, what is proven about it, and what is not. Nothing of it is in the program yet.

"Is it right?" is three questions, and each needs its own kind of proof:

| | Question | Kind of proof | Answer |
|---|---|---|---|
| 1 | Do the equations solve Maxwell's for the shape we state? | Mathematics | **Yes**, derived below, with no fitted figure |
| 2 | Does the program solve those equations? | Laws it must obey, and a second method | **Yes**, within 0.001 in any S-parameter on the cases below |
| 3 | Is a real via like the shape we state? | Comparison. Mathematics cannot answer it | **Only in part.** Power lost is close for a single via and well low for a pair. Reflection is not usable |

A real board adds a fourth: are the board and its materials as the file says? Only a measurement answers that, and we have none for this yet.

## 1. The equations

**The shape.** Two flat planes without end, a height *h* apart, with one even material between them. Round barrels of perfect metal: ground vias join both planes, signal vias pass through a round opening in each. Outside each opening the barrel goes on as a coaxial line. Time goes as e^(jωt), and k² = ω²με.

**Step 1: close the openings.** By the equivalence theorem, the field between the planes is the same if each opening is closed with metal and a magnetic current stands in front of it, set by the electric field **e** that was in the opening. So everything follows from **e**.

**Step 2: split by height.** With the openings closed, both planes are perfect metal. E_z can then be written in cos(nπz/h) and H_z in sin(nπz/h) for n = 0, 1, 2 and so on. These functions are complete, so nothing is left out. Putting this into Maxwell's equations and integrating by parts over the height gives, for **e** in the lower opening and k_n² = k² − (nπ/h)²:

- (∇² + k_n²) E_n = −∇·**e**, with E_n = 0 on every barrel
- (∇² + k_n²) H_n = −(nπ/h)(j/ωμ) (∇×**e**)_z, with no slope of H_n across the surface of any barrel
- H_t,n = [(nπ/h) ∇H_n − jωε ẑ×(∇E_n + **e**)] / k_n²

An upper opening adds the same with a factor −(−1)ⁿ. A 3D problem has become a row of separate flat ones.

**Step 3: solve each flat problem.** Outside the barrels, any solution that only travels outwards is a sum of K_m(qr)e^(jmφ) around each barrel, where q = jk_n. Graf's addition theorem writes a wave that leaves one barrel as waves arriving at another, exactly. The condition on each barrel then links what arrives to what leaves, by one factor for each m. The result is a set of linear equations. It is the multiple scattering method of the literature on vias.

**Step 4: match the openings.** In a coaxial line, the field **e** is a sum of the line's own patterns: TEM, TE and TM. These are complete too. Asking that the magnetic field be the same on both sides of the opening gives one linear equation for each pattern.

**So** every step is an identity, and the answer is exact once all heights, waves and patterns are kept. A computer keeps some of each. How much that costs is question 2. Nothing in it was adjusted to agree with anything.

The usual short cut keeps only the TEM pattern. For two vias of a pair, 1 mm apart, this makes the reflection 7 % too small. We found that by the comparison below, and it is why the other patterns are here.

## 2. The program

**Laws.** These need no second solver. `laws.py` prints them:

| Law | Result, at 1 and 20 GHz, four layouts |
|---|---|
| Energy: what goes in equals what the wave carries through a far circle | Differs by 4·10⁻¹³ or less (TEM pattern alone) |
| Reciprocity: Y is symmetric | 4·10⁻¹⁵ or less |
| Passivity: no more comes out than went in | Gain of 2·10⁻¹⁶ or less, which is rounding |
| A closed ring of 24 ground vias lets nothing out | 1.5·10⁻¹³ of the power, against 0.21 with none |

They catch a wrong sign, factor or wave. They do not show that enough patterns are kept, as fewer patterns obey them too.

**Keeping more.** The largest change of any S-parameter at 10 GHz against the finest run, over three layouts:

| Patterns for each opening | Change |
|---|---|
| TEM only | 0.007 |
| 3 | 0.0009 |
| 15, as used | 0.0002 |
| 33 | 0.0001 |

This is evidence of convergence and not a strict bound. A strict bound for this kind of problem is not something we have.

**A second method.** `three_d.py ideal` solves the same shape by finite elements in NGSolve, which shares neither code nor method. Over eight layouts at 1, 3, 10 and 20 GHz, no S-parameter differs by more than 0.0005, and the size of the reflection by no more than 0.4 %. The layouts are one via with 0, 1, 2 and 4 ground vias, an opposed pair with 0 and 1, and two vias 2 mm apart with and without a ground via between them, all with 0.5 mm between the planes.

## 3. A real via

`three_d.py real` adds what the shape above leaves out: tracks on both sides, pads, 0.2 mm of prepreg and air. The board is 1 mm between planes, dielectric constant 4.2, no material loss. A pair is driven opposed. Lost is the share of the power that does not come out at any port.

| | Lost at 3 GHz: 3D | Series | Lost at 10 GHz: 3D | Series |
|---|---|---|---|---|
| One, no ground via | 10.8 % | 10.4 % | 27.2 % | 25.5 % |
| One, ground via at 3 mm | 6.0 % | 5.7 % | 27.7 % | 26.2 % |
| One, ground via at 1 mm | 2.5 % | 2.3 % | 14.2 % | 12.6 % |
| One, four at 1 mm | 0.14 % | 0.03 % | 1.2 % | 0.3 % |
| Pair, no ground via | 0.08 % | 0.05 % | 2.3 % | 1.7 % |
| Pair, ground via on one side | 0.21 % | 0.18 % | 1.7 % | 1.3 % |
| Pair, one on each side | 0.02 % | 0.01 % | 0.34 % | 0.16 % |
| Pair, no ground via, shared opening | 0.09 % | 0.05 % | 2.4 % | 1.7 % |

A mesh twice as fine moves the 3D loss at 10 GHz by less than 2 %.

What this says:

- **Power lost** is the figure to use. For a single via that loses more than 2 %, the series reads 4 to 11 % low. For a pair it reads 14 to 53 % low, though the largest of these are of losses under 0.5 %. It is low in every case tried, which is a pattern and not a law.
- **Reflection cannot be judged this way.** At 3 GHz a real via with four ground vias reflects 2.7 %, and the series says 0.1 %, because the pads and the outer layers make most of it. A plan to grade a missing ground via by its reflection was dropped for this reason.
- **A ground via 3 mm away does nothing at 10 GHz.** Distance only means something together with frequency.
- **A pair hardly needs ground vias for its own sake.** Without any it loses 0.1 % at 3 GHz. Flagging each such pair would be noise. A ground via on one side only can be worse than none at 3 GHz, as it upsets the balance.

**Not covered:** planes with edges, gaps or poor joints; planes joined only through capacitors; more than one space between planes; pads on inner layers; vias with stubs; lossy material; tracks near each other. The ends of the tracks in the 3D runs are fed by sheets, whose own effect is part of the reflection there.

## What a finding may claim

1. A finding speaks of the power lost between the planes, at the frequency the signal's edge reaches. It never speaks of pass or fail.
2. The figure carries its range, from the table above. A limit is only crossed when the whole range is past it. Otherwise it says *cannot tell*.
3. A layout outside what was tested says *cannot tell*, and names why.
4. Each new kind of layout is compared with 3D before it is allowed to say more.

A figure for one real via, good enough to sign off, needs that via solved in 3D. That is a later step of [SIGNALS.md](SIGNALS.md).

## Running it

The scripts are in `crates/sim/tests/return_path`. They need numpy, scipy and, for `three_d.py`, ngsolve (6.2.2608 was used).

## Sources

The method is not new. The derivation above is our own working. These are known from their abstracts, and are to be read in full before code in the program rests on them:

- L. Tsang and others, US patent [7149666](https://patents.google.com/patent/US7149666B2/en), 2006: vias as scatterers between planes, each height by itself. Google Patents lists it as expired in June 2024. That is not legal advice, and later patents were not searched.
- Y. Zhang, J. Fan, A. R. Chada and J. L. Drewniak, [A concise multiple scattering method for via array analysis in a circular plate pair](https://scholarsmine.mst.edu/ele_comeng_facwork/2700), IEEE EDAPS, 2008.
- X. Chang, [dissertation, University of Washington](https://digital.lib.washington.edu/researchworks/items/ef630c21-2798-4387-b19d-36ab7f2c03ad), 2015: openings of any shape and planes with edges. Its abstract says "accurate mostly within 5%" of a commercial 3D solver.
