# Circuit simulation

`crates/spice` simulates the circuit of a schematic with ngspice, as KiCad does: it reads the same models from the same fields, writes the same netlist and keeps its settings in the same workbook. A project simulated in one gives the same answers in the other. This page says how, how that was checked and what it leaves out.

## Method

**Models.** Each part's model comes from its `Sim.*` fields: `Sim.Device`, `Sim.Type`, `Sim.Library`, `Sim.Name`, `Sim.Params`, `Sim.Pins` and `Sim.Enable`. A part without them is read by its reference and value, as KiCad infers a resistor, capacitor, inductor or source. Libraries are found beside the project and in KiCad's shared folder. Ported from KiCad's `eeschema/sim/sim_model.cpp`, `sim_model_serializer.cpp`, `spice_grammar.h` and `sim_model_subckt.cpp`.

**Older fields.** Before that, the fields of KiCad 6 and early 7 are turned into these as KiCad does when it opens a schematic, after `SIM_MODEL::MigrateSimModel` in `eeschema/sim/sim_model.cpp`. `Spice_Primitive`, `Spice_Model`, `Spice_Lib_File` and `Spice_Node_Sequence` become a model of the library when it is found there, a resistor, capacitor, inductor or source read from the Value, a built-in source from a function such as `sin(0 1 60)`, or else SPICE passed on as written. `Spice_Netlist_Enabled` set to `N` leaves the part out, as `sch_io_kicad_sexpr_parser.cpp` reads it. `Sim_Device`, `Sim_Type`, `Sim_Pins` and `Sim_Params` of 7.0 are renamed, potentiometer pins `+` and `-` become `r1` and `r0`, and random sources take their names of KiCad 8.

**Netlist.** Written as `eeschema/netlist_exporters/netlist_exporter_spice.cpp` writes it: nets named as KiCad names them, values to six significant figures, the parts in KiCad's order, and the directives in text on the sheet. Where the newest KiCad source and kicad-cli 10.0.0 differ, the source is followed:

- a pulse without a period gets ` 0 1`, so that ngspice 46 doesn't repeat it;
- a local net called `0` is ground.

One thing differs from KiCad on purpose. A resistor, capacitor, inductor or potentiometer takes the value alone from a Value that goes on with a tolerance or rating: `1k 5%`, `22uF 10V`, `10u/350V`, `10 uF 50V X7R`. KiCad writes the whole text, and ngspice takes the last figure as the value: 5 Ω and 10 F for the first two, with no error. What may be SPICE, such as `1k tc1=0.01` or `{r}`, is passed on as it is.

**Running.** ngspice runs in batch mode in a folder of its own, behind the window, with `set ngbehavior=ltpsa` as KiCad's default. Its raw file is read in binary or text. `.save all` and `.probe alli` give the currents of the parts. When ngspice isn't installed, the panel says how to install it.

**Analyses.** Options written under an analysis, such as `.option reltol=0.01` under `.tran`, stay when another analysis is chosen, on the sheet and in the workbook. Operating point, DC sweep of a source, AC by decade, octave or in a line, transient, and noise, as in `eeschema/sim/simulator_frame_ui.cpp`. Settings that don't fit together are refused with the reason.

**Noise.** `.noise v(out[, ref]) source dec points start stop`, written and read as `dialog_sim_command.cpp` and `spice_circuit_model.cpp` do. ngspice gives the output and input-referred spectral densities, and their totals over the band in a second plot of the raw file; both are read.

**Runs of more than one.** A sweep, Monte Carlo and worst case run ngspice once with a control block: for each run it changes the parts with `alter` (`altermod` for a potentiometer's wiper), runs the analysis, writes the raw file and starts afresh. One run with nothing changed is written as before, so its answers stay KiCad's. Only parts KiCad's tuner can change take part: R, L and C by their value, a potentiometer by its wiper, and DC voltage and current sources, as `eeschema/sim/sim_tuning_tool.cpp`.

- **Sweep:** a list of values, or 2 to 100 steps in a line or by decade between two values, as KiCad's multi-run. One trace for each step.
- **Tuning:** a slider for a part, from half to twice its value, or 0 to 1 for a wiper, as KiCad's tuner. Moving it runs again 150 ms after it stops, behind the window.
- **Monte Carlo:** each part with a tolerance is drawn anew for each run, from 2 to 2000 runs, from a seed that is kept so a run can be repeated. A tolerance is the `Tolerance` field, such as `±1%` or `5 %`, or a suffix of the value, such as `10k 1%`. Uniform draws across ±tolerance, whose standard uncertainty is tolerance/√3 (GUM 4.3.7); Gaussian takes the tolerance as 3σ (GUM 4.3.4). The numbers come from SplitMix64 (Steele, Lea and Flood 2014) and Box–Muller. What is found is propagated by sampling as in JCGM 101:2008: the mean, the sample standard deviation with n − 1 (GUM 4.2.2), the lowest and highest, and a histogram with √n bins.
- **Worst case:** every corner of the tolerances, each part at its lowest or highest, for up to 10 parts (1024 runs).

**Signals.** Named as KiCad names them (`eeschema/sim/spice_generator.cpp`, `sim_model_ngspice.cpp`, `sim_model_subckt.cpp`): `V(/out)` for a net and `I(R1)` for a part of two pins. Parts with more have a current for each pin, as `.probe alli` gives it: `I(Q1:c)` for a transistor, `I(XU1:OUT)` for a subcircuit, by the names of its pins. A current is positive into the pin it is named for, and with two pins into the first of the model, which the probe names. That is the convention of ngspice's manual, 4.1: "positive current is assumed to flow from the positive node, through the source, to the negative node". So a source that delivers power reads negative. Altium has it positive into the pin too.

**Kept.** The way of running, its settings and the tuners go in the project's `.kestrel` file, under `circuit`, as KiCad keeps its tuners nowhere.

**Assistant.** The `simulate` tool runs the same with `what: circuit`: the analysis and its settings, a sweep, Monte Carlo or worst case, tuned values, the signals and the points to read them at. A signal is asked for by its name, or as a click of the probe does: a net such as `/out` for its voltage, a pin such as `Q1.1` for its current. It answers values for each run, or the mean, σ and range.

**Workbook.** The analyses and the signals plotted are kept in KiCad's `.wbk` file, named in the project file or after the project. A tab that is run moves to the front, its other commands and the colours of its traces stay, and tabs Kestrel doesn't know are left alone. A workbook that can't be read is never written over. These settings aren't part of the design, so they are no step to undo.

**Electrical rules check.** A part whose model can't be read gives `simulation_model_issue`, as `eeschema/erc.cpp` does.

## In the window

The Simulation panel has Circuit beside Board. Choose an analysis, set it and press Run. An AC run shows gain in dB and phase in degrees against frequency on a log scale; the others plot voltages and currents apart. A press or a drag on a plot reads every trace at that place. Noise shows the output and input-referred densities in a chart each, and the totals over the band.

Below the analysis, choose Once, Sweep, Monte Carlo or Worst case. A sweep draws a trace for each step, fainter at the first value and stronger at the last; a sweep of an operating point is plotted against the swept value. Monte Carlo and worst case draw the lowest and highest of all runs over 40 of them drawn faintly, list the parts varied with their tolerances, and give a histogram of each signal where the cursor is, with its mean, σ, lowest and highest (worst case gives only the range, as its corners aren't a sample). Tune holds a slider for each part named. While runs go on, the panel says which of how many it is at, and Stop ends them. An operating point lists every voltage and current, and writes each net's voltage beside one of its wires on the sheet. Voltages inside a model, such as `V(xu1.4)`, aren't listed. While ngspice runs, Run becomes Stop; stopping, starting another run or opening another project ends ngspice, and what the last run found stays.

Tick the signals to plot under Signals, or take the probe there, in the Simulate menu or with Shift+P, as in KiCad. With it in hand, a click on a wire or label plots its voltage and one on a pin the current into it. A second click takes it out again, and Escape puts the probe away. Pointing at something shows what a click would plot, by its name in the list and with the pin a current is positive into, or why it can't be plotted: ground, a part excluded from simulation, a net with no simulated part, or a pin ngspice gives no current for. On a sheet used more than once, it's the net or part of the use that is open. A signal chosen before a run is plotted after it. While the results are on show, each wire and pin that is plotted has the colour of its trace, as Altium's probes do. An operating point has no plot, and noise plots only densities, so neither takes the probe. After a change to the schematic, the panel says that the results are old.

What the probe takes from which program:

| | KiCad | Altium | Kestrel |
|---|---|---|---|
| Voltage | Click a wire | Place a probe on a wire or pin | Click a wire or label |
| Current | Click a pin | Place a probe on the end of a pin | Click a pin |
| Several | The probe stays in hand until Escape | The same, until a right click | The same, until either |
| Before a run | Needs results first | Yes | Yes |
| Taking one out | In the list | Delete the probe | Click it again, or in the list |
| Mark on the sheet | None | The probe, in the colour of its trace | The wire or pin, in the colour of its trace |

## Checked against exact answers

`crates/spice/tests/exact_circuits.rs` runs ngspice on small schematics whose answers are known:

| Circuit | Exact | ngspice |
|---|---|---|
| Divider, 10 V over 1 k and 3 k | 7.5 V, 2.5 mA | 7.5 V, 2.5 mA |
| RC low-pass, 1 k and 159.155 nF, AC | −3.0103 dB and −45° at 1 kHz | −3.010301509521267 dB and −45.00001024345707°; every point within 1e-6 dB and 1e-6° |
| RC step, transient | 1 − e^(−t/RC), 0.6321206 at t = RC | 0.6321203968961074 at t = RC; every point within 2e-4 |
| Series RLC, 1 mH, 25.3303 µF, 10 Ω | peak of 1 at 999.99992 Hz | 0.999999999999995 at 999.9999999999969 Hz; every point within 1e-9 |

The same file checks that an RLC circuit gives the same answer with `1k 5%`, `100n 10%` and `1m 20%`, and with `1k 1/4W`, `100n/50V` and `1m 2A`, as with the bare values.

`crates/spice/tests/signals.rs` checks what the probe names, by the net or pin clicked:

| Check | Exact | ngspice |
|---|---|---|
| Divider, 10 V over 1 k and 3 k | 7.5 V; 2.5 mA into pin 1 of each resistor, −2.5 mA into pin 1 of the source | the same |
| The same sheet used twice, on 10 V and 20 V | 7.5 V and 2.5 mA; 15 V and 5 mA | the same |
| RC step, current of 1 mA falling as e^(−t/RC) | | worst difference 4.9e-10 A |
| RC low-pass, AC, current of up to 1 mA | | worst difference 5e-17 A |
| Kirchhoff's current law on every net of KiCad's simulation demos and tests whose pins all have a current | 0 A into 239 nets | at most 1.9e-9 A |

`crates/spice/tests/exact_runs.rs` checks noise, sweeps and spreads:

| Check | Exact | Found |
|---|---|---|
| Thermal noise of 1 kΩ at 300.15 K, √(4kTR) | 4.0713722 nV/√Hz | 4.0713715 nV/√Hz; ngspice's k is 1.38064852e-23 |
| RC, 1 kΩ and 1 nF, output noise 1 Hz to 1 MHz | 1.930703724 µV, the integral of 4kTR·\|H\|² | 1.930703152 µV at 1000 points a decade; √(kT/C) over all frequencies is 2.0357 µV |
| RC corner swept with R of 159.155 Ω, 318.31 Ω, 636.62 Ω | 1000, 500, 250 Hz | 999.99964, 499.98746, 249.98900 Hz; every point within 1e-9 of \|H\| |
| Divider, 10 V over 1 k ±1% and 1 k ±1%, uniform | σ of 20.41 mV | RMS error of the mean over 32 seeds 2.070, 0.983, 0.518 mV at N of 100, 400, 1600, against σ/√N of 2.041, 1.021, 0.510 mV: 4.00 times less for 16 times the runs |
| The same, Gaussian | σ of 11.785 mV | 1.238, 0.642, 0.358 mV against 1.179, 0.589, 0.295 mV: 3.46 times less |
| The same, worst case | 4.95 V to 5.05 V | 4.95 V to 5.05 V |

## Checked against KiCad

`crates/spice/tests/kicad_netlists.rs` compares our netlist with `kicad-cli sch export netlist --format spice` on every schematic of KiCad's simulation demos and tests in the corpus. They match except those named in the test, below under Limits.

`crates/spice/tests/kicad_results.rs` runs ngspice on both netlists and compares every vector. With the lines in KiCad's order the results are the same to the last bit, a worst difference of 0 of full scale, on amplifier-ac, analog-multiplier, laser_driver, LM317_power_supply, both rectifiers, sallen_key, subsheets, chirp, cmos_not, directives, fliege_filter, legacy_laser_driver, legacy_pot, legacy_rectifier, legacy_sallen_key, npn_ce_amp, opamp, parallel_caps, potentiometers and tlines. legacy_sources and v_i_sources have random sources, which draw other numbers on each run. In our own order the transient of the LM317 supply moved by up to 1.3 of full scale, as ngspice's time steps follow the order of its matrix; so the order is KiCad's. instance_params, legacy_opamp and sources fail in ngspice alike on both netlists.

The electrical rules check finds 39 of the 61 simulation model issues kicad-cli finds on the corpus. The other 22 are on q17, whose library kicad-cli 10.0.0 stops reading.

## Limits

- IBIS models aren't read.
- q17: kicad-cli 10.0.0 stops reading `all_devices.lib` part way, so its netlist and ours differ.
- Random sources give other answers on each run, here as in KiCad.
- ngspice has no time limit; a long run, such as the four minutes of the hv_converter demo, is stopped by hand.
- The compatibility mode is always `ltpsa`; KiCad's setting for it isn't read.
- Measurements, user-defined signals and the second axis of KiCad's plots aren't shown, but are kept in the workbook.
- Only parts a tuner can change are swept or varied; a model parameter, such as a transistor's gain, isn't.
- Tuners always span half to twice the value, without KiCad's boxes for the ends or rounding to E-series values.
- Input-referred noise is given in V/√Hz even when the input is a current source.
- The noise command comes from the workbook, which kicad-cli doesn't read, so noise was checked against exact answers and not against kicad-cli.

## Next

The other analyses, such as pole-zero and S-parameters, IBIS models, and measurements in the plot.
