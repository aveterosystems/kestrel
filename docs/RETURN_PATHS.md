# Return paths at a layer change: the proof, and where it ends

Written 2026-12-24, and brought up to date on 2026-12-25. When a signal changes layer through two planes, its return current has to cross from one plane to the other. Ground vias carry it. Without them the space between the planes does, and part of the signal is lost there and disturbs others. This page shows how Kestrel works that out, what is proven about it, and what is not. It is built in `crates/sim/src/signals`, and shows in the window under Simulate, Signals.

"Is it right?" is four questions, and each needs its own kind of proof:

| | Question | Kind of proof | Answer |
|---|---|---|---|
| 1 | Do the equations solve Maxwell's for the shape we state? | Mathematics | **Yes**, derived below, with no fitted figure |
| 2 | Does the program solve those equations? | Laws it must obey, and a second method | **Yes**, within 0.001 in any S-parameter on the cases below |
| 3 | Is a real via like the shape we state? | Comparison. Mathematics cannot answer it | **For a single via, yes**: power lost at most 10 % high and 20 % low, reflection within 0.02. **For a pair, in part**: the same for power, and reflection not usable |
| 4 | Is the figure about the signal on the board, or about a sine wave that never ends? | Causality | It follows the signal's **edge** in time, so only what is near enough to answer in time can count |

A real board adds one more: are the board and its materials as the file says? Only a measurement answers that, and we have none for this yet.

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

**More planes than two.** Two spaces that lie on each other share the field **e** in the openings of the plane between them. Asking that the magnetic field be the same on both sides there adds the equations of the two spaces, and nothing new is assumed. A ground via may be joined to a plane, pass through an opening in it, or not reach it.

**The end of the planes.** The space between two planes is thin against a wave, so hardly any current flows off its open end. There the field is that of a mirror: E_z comes back upright and H_z upside down. A wave of order m that leaves a barrel at angle φ comes back as one of order −m from the image of the barrel, turned by e^(2jmθ), where θ is the way the end runs. This is exact for a perfect mirror. That a real end is one is an assumption, and is tested below.

**The tracks.** The ends of the via meet tracks, and not coaxial lines that fit the openings. The power lost goes about with one over their impedance, so Kestrel's own 2D solver works that out for the track at each end. Before this was seen, a via of Tiny Tapeout read 14.9 % where 3D gives 11.3 %.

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

**In Rust.** The program is written again from the same equations. It agrees with the Python to 2·10⁻⁹ in every wave, with the eight layouts in 3D to 0.0005 in reflection and 0.001 in loss, and keeps the same laws. For six stacks of up to four planes `stack.py` solves the same shape in 3D at 3, 10 and 20 GHz: every wave is within 0.003, and more patterns come closer in all 18 cases. Image barrels written out by hand give the same as the mirror to 10⁻¹¹.

**What it leaves out to be quick.** Waves round far ground vias are followed to a lower order. Over 441 layer changes on three boards this moves no figure of 0.2 % or more by more than 0.2 % of itself.

## 3. The edge, and not a sine wave

**The trouble.** At a steady frequency a wave has been there for ever. The planes and the ground vias around ring like a bell, and the loss depends on vias centimetres away. On Tiny Tapeout at 5 GHz, 40 ground vias within 20 mm instead of 24 within 15 mm moved 38 of 57 figures by more than 10 %, and one by 85 %. Such a figure is true for a sine wave and says nothing useful of a signal.

Adding up the loss over all frequencies in an edge does not cure it. By Parseval's theorem that is the energy lost over all time, and counts what rings between the vias and comes back long after. Doubling the reach still moved figures by up to 45 %.

**The cure.** Kestrel follows the edge in time, and asks what share of its energy has not come out when it is over.

- The edge is the sum of a bell curve, so its slope is x(t) = exp(−t²/2σ²), with the energy √π·σ. From 20 to 80 %, as IBIS states edges, takes 1.683 σ.
- The waves that come out are b(t) = (1/2π) ∫ B(ω) X(ω) e^(jωt) dω. The integral may run along ω − jα instead, as nothing in B grows without end below the real line. That is the wave for a signal that fades as e^(−αt), made up for afterwards.
- A sum over steps Δω instead of the integral repeats itself after 2π/Δω. What comes n repetitions late is felt only by e^(−nα·2π/Δω). With α = 0.5/σ and Δω = 0.4/σ that is under 0.0004 in height, and nine frequencies are enough.
- The energy of b(t) is added up to 4σ after the middle of the edge, and the rest is lost to it.

**What is far cannot count.** This is not a rule of thumb. A thing at a distance d is met after d/v, and is felt at the via after 2d/v. An echo after a time τ overlaps the edge by exp(−(τ/2σ)²). Kestrel counts everything up to d = 2·v·t, where t is the rise from 20 to 80 %, and there the overlap is 0.00001. For 50 ps in FR4 that is 15 mm.

Twice the reach and twice as many ground vias move the figures of 0.2 % and more by at most:

| | 30 ps | 50 ps | 100 ps | 200 ps |
|---|---|---|---|---|
| Tiny Tapeout, 314 layer changes | 0.1 % | 0.1 % | 0.0 % | 0.0 % |
| CM5 Minima, 58 | 0.3 % | 0.0 % | None that large | None that large |
| Jetson Thor, 69, from every twelfth signal | 0.3 % | 0.1 % | 5.6 % | None that large |

The 5.6 % is one small figure, 0.08 points off. At most 80 ground vias are followed, which is not all of them there.

**A fault this found.** A ground via that passes a layer without copper near it was given an opening so wide that it reached into its neighbours, where the series does not hold. One figure on CM5 Minima then had more energy come out than went in. Openings of ground vias now keep clear of each other, and an answer with energy from nothing is refused.

**Checks.** An echo made by hand counts as the formula above says. Where nothing comes back, the figure is that of the steady frequencies added up by their share, within 2 %. A fence of ground vias 1.5 mm around the via leaves 0.00 % of a 50 ps edge lost, and one at the reach changes less than 0.1 %.

**What the figure leaves out:** the heat in the laminate, which a track of the same length loses as well.

## 4. A real via

`three_d.py real` adds what the shape above leaves out: tracks on both sides, pads, 0.2 mm of prepreg and air. The board is 1 mm between planes, dielectric constant 4.2, no material loss. A pair is driven opposed. Lost is the share of the power that does not come out at any port.

**Can the 3D solver be trusted here?** It was held against a second method that has nothing in common with it, Yee's time steps on a grid (`three_d.py grid`). For that, a via with square parts stands in a closed box, so that both solve the same drawing. The grid's error halves with its cells, measured on three grids, and its limit follows from that. For a single via and for a pair with one ground via, at 2, 5, 10 and 20 GHz:

| | Largest gap |
|---|---|
| What gets through | 0.016 dB |
| What is reflected, all of it above −30 dB | 0.15 dB |
| Any S-parameter | 0.003 |

The first version of this page rested on a worse 3D solution, and its figures were wrong. Thin copper has its strongest field at its edges, and elements of one size there left small reflections up to 2 dB off, and several times too large on some of the round vias, though finer meshes hardly moved them. Elements that shrink towards each edge cured it. Only the second method showed the fault.

| Lost | 3 GHz: 3D | Series | 10 GHz: 3D | Series |
|---|---|---|---|---|
| One, no ground via | 10.4 % | 10.4 % | 25.1 % | 25.5 % |
| One, ground via at 3 mm | 5.8 % | 5.7 % | 25.8 % | 26.2 % |
| One, ground via at 1 mm | 2.4 % | 2.3 % | 12.9 % | 12.6 % |
| One, four at 1 mm | 0.14 % | 0.03 % | 1.1 % | 0.3 % |
| Pair, no ground via | 0.08 % | 0.05 % | 2.0 % | 1.7 % |
| Pair, ground via on one side | 0.20 % | 0.18 % | 1.6 % | 1.3 % |
| Pair, one on each side | 0.02 % | 0.01 % | 0.32 % | 0.16 % |
| Pair, no ground via, shared opening | 0.09 % | 0.05 % | 2.1 % | 1.7 % |
| Pair, one side, shared opening | 0.21 % | 0.18 % | 1.7 % | 1.3 % |

| Reflected | 3 GHz: 3D | Series | 10 GHz: 3D | Series |
|---|---|---|---|---|
| One, no ground via | 0.100 | 0.092 | 0.169 | 0.176 |
| One, ground via at 3 mm | 0.091 | 0.082 | 0.191 | 0.199 |
| One, ground via at 1 mm | 0.051 | 0.040 | 0.113 | 0.115 |
| One, four at 1 mm | 0.019 | 0.001 | 0.013 | 0.003 |
| Pair, no ground via | 0.024 | 0.007 | 0.017 | 0.016 |
| Pair, ground via on one side | 0.030 | 0.017 | 0.036 | 0.047 |
| Pair, one on each side | 0.031 | 0.014 | 0.014 | 0.040 |
| Pair, one on each side, shared opening | 0.025 | 0.014 | 0.003 | 0.040 |

More and smaller elements move the 3D loss by less than 1 % of itself, and the reflection by less than 0.001 against the finest run.

What this says:

- **Power lost by a single via** is right within 5 % of itself wherever it is above 2 %. Below that the series reads low. The wider set below widens this to 10 % high and 20 % low.
- **Power lost by a pair** reads 13 to 20 % low where it is above 1 %. Below that it can be half of the truth.
- **Reflection of a single via** is within 0.02. That is good for a large one and says nothing of a small one. **For a pair it is not usable**: it is up to 0.04 off, which is more than the reflection itself.
- **A ground via 3 mm away does nothing at 10 GHz.** Distance only means something together with frequency.
- **A pair hardly needs ground vias for its own sake.** Without any it loses 0.1 % at 3 GHz. Flagging each such pair would be noise. A ground via on one side only loses more than none at 3 GHz, as it upsets the balance.

**Stacks like those of real boards.** `layers.py` solves a second set, with thin and thick cores, power planes to pass, tracks on inner layers and vias with stubs. Lost, at 1, 3 and 10 GHz:

| Layout | 3D | Series |
|---|---|---|
| 1.13 mm, no ground via | 4.2, 11.3, 24.8 % | 4.3, 11.5, 27.0 % |
| 1.13 mm, ground via at 1.6 mm | 0.84, 3.8, 17.8 % | 0.81, 3.8, 19.3 % |
| 1.13 mm, pair | 0.01, 0.09, 2.1 % | 0.00, 0.06, 2.1 % |
| 1.13 mm, pair, one ground via at 1.5 mm | 0.05, 0.23, 1.6 % | 0.04, 0.22, 1.5 % |
| 0.2 mm, no ground via | 0.78, 2.3, 7.0 % | 0.78, 2.3, 7.1 % |
| 0.2 mm, ground via at 0.8 mm | 0.10, 0.47, 2.8 % | 0.09, 0.43, 2.7 % |
| 0.2 mm, ground via at 3 mm | 0.28, 1.3, 7.4 % | 0.26, 1.3, 7.6 % |
| 0.2 mm, pair | 0.00, 0.02, 0.43 % | 0.00, 0.01, 0.39 % |
| Past a power plane, no ground via | 3.1, 8.4, 21.7 % | 3.1, 8.5, 22.6 % |
| Past a power plane, ground via at 0.8 mm | 0.38, 1.7, 9.5 % | 0.36, 1.7, 9.7 % |
| Past a power plane, ground via at 2 mm | 0.82, 3.6, 18.7 % | 0.80, 3.7, 19.4 % |
| Past a power plane, pair, ground via at 1.5 mm | 0.03, 0.14, 1.1 % | 0.03, 0.13, 1.1 % |
| Three spaces, ground via at 0.8 mm | 0.47, 2.1, 11.2 % | 0.45, 2.0, 11.4 % |
| Past two power planes, ground via at 0.8 mm | 0.47, 2.1, 11.7 % | 0.45, 2.1, 11.8 % |

**To a track on an inner layer** the return current runs on the planes above and below it, and its share in each is not worked out. Kestrel gives two figures: one for only the planes that lie between the two layers, and one for the outer neighbours as well. In all ten layouts tried, at each frequency, the 3D figure lies between the two. They were single vias and a pair, with and without ground vias and stubs, with the track 0.1, 0.2 and 0.3 mm above its plane.

**Between thin tracks**, of 98 Ω, planes 0.5 mm apart: without a ground via 1.0, 3.0 and 9.9 % in 3D, against 1.0, 2.9 and 8.9 % by the series. With one at 0.8 mm, 0.13, 0.61 and 4.1 % in 3D against 0.12, 0.54 and 3.3 %. That is the lowest a single via read, a fifth under the truth.

**Beside the edge of the board**, 3 mm away, planes 0.5 mm apart:

| Layout | 3D | Series with the mirror | Series without |
|---|---|---|---|
| No ground via | 3.6, 9.6, 13.9 % | 3.8, 9.8, 14.8 % | 1.9, 5.5, 15.6 % |
| Ground via at 1.5 mm | 0.42, 2.7, 13.0 % | 0.43, 2.7, 14.3 % | 0.40, 1.9, 10.8 % |

Near an edge up to twice as much is lost, as half of the space is gone, and the mirror gets this right within a tenth. The first 3D figures were up to a fifth lower. Their round box of 8 mm was too small for waves that no longer spread around its middle, and boxes of 12 and 16 mm moved them towards the series. Only one edge is counted, so a via in a corner reads low.

**Not covered:** planes with slots or poor joints; planes joined only through capacitors; pads on inner layers that are joined to nothing; lossy material; tracks near each other. The ends of the tracks in the 3D runs are fed by sheets, and the tracks are not quite 50 Ω. Both are part of the reflection there. A larger board around the open vias was not tried.

## Which edge a signal has

A layer change that costs an edge of 30 ps a tenth costs one of 800 ps nothing that can be measured. So each signal is taken with an edge of its own (`speeds` and `links.rs`). The user says which. In this order:

1. A rise time typed for the net.
2. A protocol set on the net, or on a net that a part in series joins to it.
3. A protocol set on its net class, or on the class of such a net.
4. A guess, by the names of the net, of the nets behind parts in series and of its net class, and by the pins it goes to. Where none of them says anything it is ordinary logic, or LVDS if it is a pair.

A protocol is one of the table below, one of the user's own with a name and a rise time, or *slow*, which leaves the signal out. All of it is kept in the project's `.kestrel` file. A guess carries a question mark wherever it is shown, with what it goes by. Without guesses a board on which nobody has set anything would have its USB 3 pairs taken for ordinary logic, and the review would find nothing wrong with them. The guess also leaves out resets, enables, slow buses and the like.

Each figure is the **quickest** edge that a transmitter of the link may have, so real ones lose less than what is shown. It holds at the transmitter, and copper only makes an edge slower. "Second hand" means read in what a maker or a test house quotes, and not in the standard.

| Link | Quickest edge used | Read in | |
|---|---|---|---|
| PCI Express, taken at 5 GT/s | 30 ps, 20 to 80 % | [Tektronix 071-1772-00](https://download.tek.com/manual/071177200.pdf), table 2: "0.15 UI (min)" of 200 ps, from draft 0.3 of the second generation | Second hand |
| Its clock | 75 ps, 20 to 80 % | [TI SNAA386](https://ti.com/lit/SNAA386), table 4-2: "0.6 V/ns to 4 V/ns", from −150 to +150 mV | Second hand |
| USB 3 | 40 ps, 20 to 80 % | A TI TUSB546-DCI data sheet. USB 3.2 states no limit. Whether 40 ps is that part's least or its usual figure was not confirmed | One part |
| USB 2.0 High Speed | 300 ps, 10 to 90 % | [USB 2.0 electrical test 1.08](https://www.usb.org/sites/default/files/USB2%20Electrical%20Compliance%20Specification%20v1.08.pdf), EL_6: "greater than 300 ps". The specification says 500 ps, and [update 87](https://compliance.usb.org/index.asp?UpdateFile=Electrical&Format=Standard) lets 100 ps pass with a warning | First hand |
| HDMI 2.0, and its clock | 42.5 and 75 ps, 20 to 80 % | [Diodes, a test report](https://www.diodes.com/assets/Part-Support-Files/PI3HDX1204B1/PI3HDX1204B1_App_HDMI2.0-CTS2.0-compliance-test-report.pdf), test HF1-2: "VALUE >= 42.500 ps" | Second hand |
| DisplayPort | 40 ps, 20 to 80 % | The USB 3 figure of the same TI part. No public limit was found | One part |
| MIPI D-PHY 1.2 | 50 ps, 20 to 80 % | [Synopsys, slides at the MIPI Alliance](https://www.mipi.org/hubfs/Bangaloe-Synopsys-Enabling-Higher-Data-Rates-1.pdf), 2017 | Second hand |
| SFI at 10 Gb/s | 34 ps, 20 to 80 % | SFF-8431 4.1, table 12, at the host's connector | First hand |
| SGMII | 100 ps, 20 to 80 % | TI DP83869HM data sheet | One part |
| SATA at 6 Gb/s | 33 ps, 20 to 80 % | [Serial ATA 3.5a](https://sata-io.org/system/files/specifications/Serial%20ATA%20Revision%203.5a.pdf), table 54 | First hand |
| LVDS, and any pair that nothing names | 200 ps, 20 to 80 % | [TI DS90LV049Q-Q1](https://www.ti.com/lit/gpn/ds90lv049q-q1), SNLS300D | One part |
| DDR3 | 48.6 ps | Micron's data sheet: 5 V/ns, over 0.24 V | Second hand |
| DDR4 | 40 ps | JESD79-4, tables 74 and 77: 9 V/ns, over 0.36 V. A lone data line may do 12 V/ns | First hand |
| LPDDR4 | 24.4 ps | Micron's data sheet: 9 V/ns. That is quicker than the 25 ps this was checked for, so it says *cannot tell* | Second hand |
| Ethernet to 1 Gb/s | 3 ns, 10 to 90 % | ANSI X3.263 9.1.6, as the [UNH InterOperability Lab](https://www.iol.unh.edu/sites/default/files/testsuites/ethernet/CL25_PMD/PMD_Test_Suite_v3.5.pdf) quotes it, test 25.1.2 | Second hand |
| Ordinary logic | 800 ps, 10 to 90 % | Microchip SAM9X60 data sheet, tables 58-16 and 58-17, into 10 pF. Most makers state only how slow a pin may be. A receiver by TI goes down to 300 ps, so this is no floor | One part |

Memory limits are for what the memory drives. Controllers are not covered by them. PCI Express at 8 GT/s and more, eMMC, SD cards and RGMII had no figure for their quickest edge in anything that could be read. A link that is faster than its row needs its figure typed.

**What that does on real boards.** Each signal with its own edge, slow ones left out, on four cores of a MacBook that was busy with other work:

| Board | Signals | Layer changes | May lose 1 % or more | Cannot tell | Time |
|---|---|---|---|---|---|
| Tiny Tapeout | 88 | 226 | 0 | 4 | 5 s |
| CM5 Minima | 33 | 39 | 0 | 13 | 4 s |
| RoyalBlue54L | 38 | 45 | 0 | 14 | 4 s |
| Jetson AGX Thor | 286 | 393 | 0 | 135 | 24 s |
| VME-WREN | 1013 | 1422 | 35, on DDR4 | 632 | 39 s |

With every signal at 50 ps, the slow ones too, Tiny Tapeout had 242 such places and the Jetson 278. Two more on the Jetson were false: the halves of a USB 3 pair, `Net-(U21-USB3DN_RXDP3)` and `…RXDM3)`, that KiCad's rule for names does not join. Kestrel's now does. Nearly all of what cannot be told is between ground and a supply.

**Two looks.** Following 80 ground vias takes most of the time, and most places lose nothing. So each is first worked out with the ten nearest ground vias. Below 1 % it is let go, with nought as its lower end. All others are worked out again in full. This rests on measurement and not on a proof. On four boards, at five edges from 30 to 525 ps, 2040 figures were worked out with ten vias and with 80. Twenty of them read lower with ten, by at most 0.019 points, and none was cleared that the full answer would have shown. All five boards above list the same places with the first look as without it, in a fifth to a tenth of the time for the large ones.

## The field that is played over the board

*Play the edge* shows the voltage between two planes while an edge of one volt goes past a layer change. It comes from the same equations as the loss, with the waves of every barrel added up at 128 by 128 places. Nothing is drawn that was not worked out.

- **What it is.** The mean over the height between the planes. Further from an opening than about that height it is the field itself, as only the wave that is flat over the height gets there.
- **In time.** The edge is a sum of 13 frequencies, from 3.5 of its σ before the middle of the edge to 10 after it. Added up without a board in the way, they give a step to within 0.1 %.
- **With an inner layer** it shows the most planes that the signal may cross, which is the upper end of the range in the finding.
- **Its border.** Over the outer 8 % on each side the picture fades out. The waves go on there, but are not worked out further. It ends when less than a thirtieth of the most voltage is left, and at 10 σ at the latest, where some may still ring.
- **What it leaves out** is the rest of the board: planes are whole but for one straight end nearby, as for the loss, so there is no ringing between the far ends of a real plane.

| Check | Against | Found |
|---|---|---|
| Power that runs out through a circle of 8 mm, 9 cases at 1, 5 and 20 GHz | The loss from the S-parameters | Within 1 % |
| Voltage at an opening | Faraday's law round the barrel | Within 0.1 % |
| Voltage beside a via that joins the planes | None | Under 1 % of what it is by the signal |
| Slope at the open end of the planes | None, as in a mirror | Under 0.2 % of what it is halfway |

These show that the field agrees with the loss and with the laws it rests on.

**Against 3D.** `stack.py field` gives the voltage between the planes by finite elements, at five places from 0.6 to 5.8 mm from the middle, in size and in phase. The largest difference, as a share of the step that comes in:

| Shape | 1 and 5 GHz | 20 GHz | 40 GHz |
|---|---|---|---|
| One space, with none and with two ground vias; a pair with one; two spaces with one | 0.1 % | 0.2 % | 0.5 % |
| Three spaces, with two ground vias that pass through two power planes | 0.1 % | 0.4 % | 1.7 % |

A box of 16 mm in place of 12 for the shapes with one space, and elements of a higher order for the first of them, move the 3D figures by up to 0.05 %, and by 0.2 % at 40 GHz.

The comparison found a fault. With only the ordinary pattern in the openings of the ground vias, as for the loss, the last shape was up to 1.2 % of the step off at 20 GHz and 6.6 % at 40 GHz. At one place with little voltage, that was more than all there is. The field now has the pattern that fades the least after it as well. In eleven tries on two real boards, with edges of 25 and 40 ps, the picture is then within 0.1 % of its own highest voltage from one with all patterns, and was within 0.5 % before.

The field was not compared with a measurement, nor in 3D with an end of the planes nearby.

## What a finding may claim

1. A finding speaks of the share of the edge's energy that is lost between the planes. It never speaks of pass or fail.
2. The figure carries its range: 10 % down and 25 % up, and half a point more for what tracks and pads lose by themselves. These come from the tables above. One layout there falls outside, four ground vias at 1 mm at a steady 10 GHz, with 1.1 % for 0.3 %. Over an edge of 25 ps, estimated from its figures at 3 and 10 GHz, it is inside. A limit is only crossed when the whole range is past it. Otherwise it says *cannot tell*.
3. A layout outside what was tested says *cannot tell*, and names why.
4. Nothing is said of edges quicker than 25 ps, as much of what is in them lies past the 10 GHz to which real vias were compared.
5. Each new kind of layout is compared with 3D before it is allowed to say more.

A figure for one real via, good enough to sign off, needs that via solved in 3D. That is a later step of [SIGNALS.md](SIGNALS.md).

## Running it

The scripts are in `crates/sim/tests/return_path`. They need numpy, scipy and, for the 3D ones, ngsolve (6.2.2608 was used). `three_d.py grid` also needs numba. The longest takes about half an hour on four cores.

## Sources

The method is not new. The derivation above is our own working. The program rests on it and on the checks above, and not on these, which are known from their abstracts only:

- L. Tsang and others, US patent [7149666](https://patents.google.com/patent/US7149666B2/en), 2006: vias as scatterers between planes, each height by itself. Google Patents lists it as expired in June 2024. That is not legal advice, and later patents were not searched.
- Y. Zhang, J. Fan, A. R. Chada and J. L. Drewniak, [A concise multiple scattering method for via array analysis in a circular plate pair](https://scholarsmine.mst.edu/ele_comeng_facwork/2700), IEEE EDAPS, 2008.
- X. Chang, [dissertation, University of Washington](https://digital.lib.washington.edu/researchworks/items/ef630c21-2798-4387-b19d-36ab7f2c03ad), 2015: openings of any shape and planes with edges. Its abstract says "accurate mostly within 5%" of a commercial 3D solver.
- The [IBIS specification](https://ibis.org/specs/) states the ramp of a driver from 20 to 80 % of its swing, and Kestrel's edges are stated the same way.
