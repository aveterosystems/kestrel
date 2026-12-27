//! Whether the pin that each decoupling capacitor is given is the one its designer put it at.
//!
//! The finder reads the schematic alone, and the finished board says who is right: the supply pin on the same net that
//! is nearest to the capacitor. `cargo test --release -p ecad-needs --test placed -- --ignored --nocapture` prints it.

mod corpus;

use std::collections::HashMap;
use std::time::Instant;

use corpus::Design;
use ecad_connect::pad_gap;
use ecad_model::{Board, Footprint, Pad};
use ecad_needs::{Ask, Kind, Measured, find, judge, part_with};

#[derive(Default)]
struct Share {
    all: usize,
    same_pin: usize,
    same_part: usize,
    /// The same pin once capacitors of one value on one net may change places, for nobody can tell those apart.
    swapped: usize,
    /// What picking any of the supply pins on the net would get right.
    by_chance: f64,
    /// How much further away than the nearest pin the chosen one is, in millimetres, for each that differs.
    further: Vec<f64>,
}

impl Share {
    fn add(&mut self, other: &Self) {
        self.all += other.all;
        self.same_pin += other.same_pin;
        self.same_part += other.same_part;
        self.swapped += other.swapped;
        self.by_chance += other.by_chance;
        self.further.extend(&other.further);
    }

    fn print(&mut self, name: &str) {
        self.further.sort_by(f64::total_cmp);
        let percent = |count: f64| 100.0 * count / self.all.max(1) as f64;
        println!(
            "{name:26} {:4} capacitors  same pin {:3.0} %  alike swapped {:3.0} %  same part {:3.0} %  by chance {:3.0} %  else further by {:.1} mm",
            self.all,
            percent(self.same_pin as f64),
            percent(self.swapped as f64),
            percent(self.same_part as f64),
            percent(self.by_chance),
            self.further.get(self.further.len() / 2).copied().unwrap_or(0.0),
        );
    }
}

/// The supply pins on the net of a pad, each with its part. Not every symbol says which pins take power, so all those
/// of `chip` count.
fn supply_pins<'a>(
    board: &'a Board,
    chip: &'a Footprint,
    net: &'a Pad,
) -> impl Iterator<Item = (&'a Footprint, &'a Pad)> {
    let pads = board
        .footprints
        .iter()
        .flat_map(|f| f.pads.iter().map(move |pad| (&**f, pad)));
    pads.filter(move |(part, pad)| pad.net == net.net && (pad.pin_type.starts_with("power_") || part.uuid == chip.uuid))
}

fn share(design: &Design) -> Share {
    let board = &design.board;
    let mut out = Share::default();
    // For each net and value the pins that were chosen, and those that are nearest.
    let mut alike: HashMap<_, (Vec<_>, Vec<_>)> = HashMap::new();
    for need in find(board, &design.schematic)
        .needs
        .iter()
        .filter(|need| need.kind == Kind::Decoupling)
    {
        let Ask::Near { what, to, .. } = &need.ask else {
            continue;
        };
        let part = |id: &str| part_with(board, id).map(|at| &board.footprints[at]);
        let (Some(capacitor), Some(chip)) = (part(what.part()), part(&to.part)) else {
            continue;
        };
        let Some(pin) = chip.pads.iter().find(|pad| pad.number == to.number) else {
            continue;
        };
        let Some(own) = capacitor.pads.iter().find(|pad| pad.net == pin.net) else {
            continue;
        };
        let gap = |(other, pad): (&Footprint, &Pad)| pad_gap((own, &capacitor.place), (pad, &other.place));
        let mut pins: Vec<(f64, &Footprint, &Pad)> = supply_pins(board, chip, pin)
            .map(|(other, pad)| (gap((other, pad)), other, pad))
            .collect();
        pins.sort_by(|a, b| a.0.total_cmp(&b.0));
        // With one supply pin on the net there is nothing to choose.
        let mut different: Vec<_> = pins.iter().map(|(_, other, pad)| (&other.uuid, &pad.number)).collect();
        different.sort_unstable();
        different.dedup();
        if different.len() < 2 {
            continue;
        }
        let mine = chip
            .pads
            .iter()
            .filter(|pad| pad.number == to.number)
            .map(|pad| gap((chip, pad)));
        let mine = mine.fold(f64::MAX, f64::min);
        let is_chip = pins[0].1.uuid == chip.uuid;
        let alike = alike.entry((pin.net, capacitor.value().to_owned())).or_default();
        alike.0.push((chip.uuid.clone(), pin.number.clone()));
        alike.1.push((pins[0].1.uuid.clone(), pins[0].2.number.clone()));
        if std::env::var("SHOW").is_ok() {
            println!(
                "{} {}.{} but {}.{}",
                capacitor.reference(),
                chip.reference(),
                pin.number,
                pins[0].1.reference(),
                pins[0].2.number
            );
        }
        out.all += 1;
        out.by_chance += 1.0 / different.len() as f64;
        out.same_part += usize::from(is_chip);
        if is_chip && pins[0].2.number == to.number {
            out.same_pin += 1;
        } else {
            out.further.push((mine - pins[0].0) / 1e6);
        }
    }
    for (chosen, mut nearest) in alike.into_values() {
        for pin in chosen {
            if let Some(at) = nearest.iter().position(|other| *other == pin) {
                nearest.swap_remove(at);
                out.swapped += 1;
            }
        }
    }
    out
}

#[test]
#[ignore = "needs scripts/corpus.sh"]
fn capacitors_are_at_the_pin_they_are_given() {
    let mut all = Share::default();
    for name in [
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "stickhub/StickHub",
        "cm5_minima/CM5_MINIMA_3",
        "openair-max/One-Air-Max",
        "tiny_tapeout/tinytapeout-demo",
        "kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213",
        "multichannel/multichannel_mixer",
        "video/video",
        "vme-wren/vme-wren",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
    ] {
        let mut own = share(&Design::open(name));
        own.print(name.rsplit('/').next().unwrap_or(name));
        all.add(&own);
    }
    all.print("all");
}

/// A finished board has all of its parts, so nothing may be missing. `SHOW=1` lists what they do not meet.
#[test]
#[ignore = "needs scripts/corpus.sh"]
fn finished_boards_can_be_judged() {
    for name in [
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "stickhub/StickHub",
        "cm5_minima/CM5_MINIMA_3",
        "openair-max/One-Air-Max",
        "tiny_tapeout/tinytapeout-demo",
        "vme-wren/vme-wren",
    ] {
        let design = Design::open(name);
        let start = Instant::now();
        let needs = find(&design.board, &design.schematic).needs;
        let found = start.elapsed();
        let judged = judge(&design.board, &needs);
        let took = start.elapsed() - found;
        let count = |met: Option<bool>| judged.iter().filter(|j| j.met == met).count();
        let missing = needs
            .iter()
            .zip(&judged)
            .filter(|(_, j)| j.measured == Measured::Missing);
        let missing: Vec<&str> = missing.map(|(need, _)| &*need.reason).collect();
        println!(
            "{:22} {:4} needs  met {:3}  not met {:3}  no figure {:3}  found in {found:.1?}, judged in {took:.1?}",
            name.rsplit('/').next().unwrap_or(name),
            needs.len(),
            count(Some(true)),
            count(Some(false)),
            count(None),
        );
        assert!(missing.is_empty(), "{missing:?}");
        if std::env::var("SHOW").is_ok() {
            let unmet = needs.iter().zip(&judged).filter(|(_, j)| j.met == Some(false));
            unmet.for_each(|(need, j)| println!("  {:?} {} {:?}", need.kind, need.reason, j.measured));
        }
    }
}
