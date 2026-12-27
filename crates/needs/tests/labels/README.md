# What is right on ten boards

Written by hand from the schematics of KiCad's demo projects, before the finder was run on them. It was improved on seven of
them afterwards. `interf_u`, `complex_hierarchy` and `sonde_xilinx` were labelled when that was done.

One line for each thing: its kind, then its fields. `|` stands between answers that are equally right, `*` accepts any answer, and `U1` alone
accepts every pin of U1. A line that starts with `?` may be found or not: a designer could argue either way.

| Kind | Fields |
|---|---|
| `supply` | net, volts, the part that makes it |
| `decoupling`, `bulk`, `input`, `output` | capacitor, the pin it serves |
| `bootstrap`, `flying`, `feedback`, `setting`, `reset`, `inductor`, `crystal-resistor`, `series`, `matching` | part, the pin it belongs at |
| `loop` | capacitor, the part that switches |
| `crystal` | crystal, its two pins |
| `load` | capacitor, the pin of the crystal |
| `sense` | resistor, the two pins that measure it |
| `esd` | pin of the connector, pin of the protector, pin of the chip |
| `pair` | the two nets |
| `pull`, `edge`, `antenna`, `hot` | part |
| `group` | small part, the part it belongs with |
