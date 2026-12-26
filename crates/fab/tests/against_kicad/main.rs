//! Every file beside the one that KiCad makes of the same board: Gerber files layer by layer, drill
//! files hole by hole, positions part by part, and the parts list line by line.
//!
//! Needs the corpus from `scripts/corpus.sh` and `kicad-cli`, whose place `$KICAD_CLI` can give.
//! `cargo test --release -p ecad-fab --test against_kicad -- --ignored --nocapture --test-threads=1`
//! prints all that differs. `BOARD=cm5,video` takes only boards with these words in their names, and
//! `DUMP=<folder>` keeps our files. KiCad's files stay in the target folder for the next run.
//! `OURS=<folder>` compares files that are there already, which the test `beside_kicad` of the app makes by its window.
//!
//! - `exports`: KiCad's files, and the reasons why some differ.
//! - `reader`: reading Gerber and Excellon files, and comparing areas.
//! - `marked`: a board with test points and back drills set here, beside what KiCad makes of it.

mod attributes;
mod drills;
mod exports;
mod gerbers;
mod ipc2581;
mod job;
mod marked;
mod marks;
mod odb;
mod parts;
mod positions;
mod reader;
mod test_netlist;
mod times;
