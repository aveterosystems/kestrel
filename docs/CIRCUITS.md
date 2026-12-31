# Circuit simulation

`crates/spice` simulates the circuit of a schematic with ngspice, as KiCad does: it reads the same models from the same fields, writes the same netlist and keeps its settings in the same workbook. A project simulated in one gives the same answers in the other. This page says how, how that was checked and what it leaves out.

## Method

**Models.** Each part's model comes from its `Sim.*` fields: `Sim.Device`, `Sim.Type`, `Sim.Library`, `Sim.Name`, `Sim.Params`, `Sim.Pins` and `Sim.Enable`. A part without them is read by its reference and value, as KiCad infers a resistor, capacitor, inductor or source. Libraries are found beside the project and in KiCad's shared folder. Ported from KiCad's `eeschema/sim/sim_model.cpp`, `sim_model_serializer.cpp`, `spice_grammar.h` and `sim_model_subckt.cpp`.

**Older fields.** Before that, the fields of KiCad 6 and early 7 are turned into these as KiCad does when it opens a schematic, after `SIM_MODEL::MigrateSimModel` in `eeschema/sim/sim_model.cpp`. `Spice_Primitive`, `Spice_Model`, `Spice_Lib_File` and `Spice_Node_Sequence` become a model of the library when it is found there, a resistor, capacitor, inductor or source read from the Value, a built-in source from a function such as `sin(0 1 60)`, or else SPICE passed on as written. `Spice_Netlist_Enabled` set to `N` leaves the part out, as `sch_io_kicad_sexpr_parser.cpp` reads it. `Sim_Device`, `Sim_Type`, `Sim_Pins` and `Sim_Params` of 7.0 are renamed, potentiometer pins `+` and `-` become `r1` and `r0`, and random sources take their names of KiCad 8.

**Netlist.** Written as `eeschema/netlist_exporters/netlist_exporter_spice.cpp` writes it: nets named as KiCad names them, values to six significant figures, the parts in KiCad's order, and the directives in text on the sheet. Where the newest KiCad source and kicad-cli 10.0.0 differ, the source is followed:

- a pulse without a period gets ` 0 1`, so that ngspice 46 doesn't repeat it;
- a local net called `0` is ground.

**Running.** ngspice runs in batch mode in a folder of its own, behind the window, with `set ngbehavior=ltpsa` as KiCad's default. Its raw file is read in binary or text. `.save all` and `.probe alli` give the currents of the parts. When ngspice isn't installed, the panel says how to install it.

**Analyses.** Options written under an analysis, such as `.option reltol=0.01` under `.tran`, stay when another analysis is chosen, on the sheet and in the workbook. Operating point, DC sweep of a source, AC by decade, octave or in a line, and transient, as in `eeschema/sim/simulator_frame_ui.cpp`. Settings that don't fit together are refused with the reason.

**Workbook.** The analyses and the signals plotted are kept in KiCad's `.wbk` file, named in the project file or after the project. A tab that is run moves to the front, its other commands and the colours of its traces stay, and tabs Kestrel doesn't know are left alone. A workbook that can't be read is never written over. These settings aren't part of the design, so they are no step to undo.

**Electrical rules check.** A part whose model can't be read gives `simulation_model_issue`, as `eeschema/erc.cpp` does.

## In the window

The Simulation panel has Circuit beside Board. Choose an analysis, set it and press Run. An AC run shows gain in dB and phase in degrees against frequency on a log scale; the others plot voltages and currents apart. A press or a drag on a plot reads every trace at that place. An operating point lists every voltage and current, and writes each net's voltage beside one of its wires on the sheet. Signals inside a model, such as `V(xu1.4)` or `I(xu1:45)`, aren't listed. While ngspice runs, Run becomes Stop; stopping, starting another run or opening another project ends ngspice, and what the last run found stays.

## Checked against exact answers

`crates/spice/tests/exact_circuits.rs` runs ngspice on small schematics whose answers are known:

| Circuit | Exact | ngspice |
|---|---|---|
| Divider, 10 V over 1 k and 3 k | 7.5 V, 2.5 mA | 7.5 V, 2.5 mA |
| RC low-pass, 1 k and 159.155 nF, AC | −3.0103 dB and −45° at 1 kHz | −3.010301509521267 dB and −45.00001024345707°; every point within 1e-6 dB and 1e-6° |
| RC step, transient | 1 − e^(−t/RC), 0.6321206 at t = RC | 0.6321203968961074 at t = RC; every point within 2e-4 |
| Series RLC, 1 mH, 25.3303 µF, 10 Ω | peak of 1 at 999.99992 Hz | 0.999999999999995 at 999.9999999999969 Hz; every point within 1e-9 |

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

## Next

Parameter sweeps and tuning, Monte Carlo, noise and the other analyses, IBIS models and S-parameters.
