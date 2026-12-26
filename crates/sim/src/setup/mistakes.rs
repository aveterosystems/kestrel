//! What makes no sense in a setup, in words that say what to change.

use super::{Air, Cable, Copper, Demand, Laminate, Load, Neck, PartHeat, Reading, Setup, Supply};

/// Everything found wrong so far.
#[derive(Default)]
struct Mistakes(Vec<String>);

impl Setup {
    /// Everything that makes no sense as a number, in words that say what to change.
    pub(crate) fn mistakes(&self) -> Vec<String> {
        let mut found = Mistakes::default();
        self.sources.iter().for_each(|s| found.in_source(s));
        self.loads.iter().for_each(|l| found.in_load(l));
        self.parts.iter().for_each(|p| found.in_part(p));
        self.cables.iter().for_each(|c| found.in_cable(c));
        self.readings.iter().for_each(|r| found.in_reading(r));
        self.necks.iter().for_each(|n| found.in_neck(n));
        found.in_air(&self.air);
        found.in_copper(&self.copper);
        found.in_laminate(&self.laminate);
        found.in_thickness(&self.copper);
        found.0
    }
}

/// °C that a board can have at all.
const REAL: std::ops::Range<f64> = -273.15..1000.0;

fn zero_up(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}

fn above_zero(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

impl Mistakes {
    fn need(&mut self, ok: bool, text: impl Into<String>) {
        if !ok {
            self.0.push(text.into());
        }
    }

    fn in_source(&mut self, s: &Supply) {
        let n = &s.name;
        self.need(s.volts.is_finite(), format!("Source {n}: enter a voltage."));
        self.need(
            zero_up(s.ohms) && zero_up(s.pin_ohms),
            format!("Source {n}: resistance can't be negative."),
        );
    }

    fn in_load(&mut self, l: &Load) {
        let n = &l.name;
        let (Demand::Amps(v) | Demand::Watts(v)) = l.draws;
        self.need(zero_up(v), format!("Load {n}: current or power can't be negative."));
        let pins = l.pin_ohms.is_none_or(above_zero);
        self.need(
            pins,
            format!("Load {n}: pin resistance must be greater than 0, or empty."),
        );
    }

    fn in_part(&mut self, p: &PartHeat) {
        let n = &p.part;
        self.need(zero_up(p.watts), format!("Part {n}: power can't be negative."));
        self.need(
            p.junction_to_case.is_none() || p.junction_to_board.is_some(),
            format!("Part {n}: set both junction-to-case and junction-to-board, or neither."),
        );
        for v in [
            p.junction_to_board,
            p.junction_to_case,
            p.case_mm2,
            p.metal_mm2,
            p.height_mm,
        ]
        .into_iter()
        .flatten()
        {
            self.need(
                above_zero(v),
                format!("Part {n}: thermal resistance must be greater than 0."),
            );
        }
        self.need(
            p.stand_off_mm.is_none_or(zero_up),
            format!("Part {n}: the stand-off can't be negative."),
        );
    }

    fn in_cable(&mut self, c: &Cable) {
        let n = &c.part;
        self.need(above_zero(c.mm2), format!("Cable at {n}: size must be greater than 0."));
        self.need(
            c.amps.is_none_or(zero_up),
            format!("Cable at {n}: current can't be negative."),
        );
    }

    fn in_reading(&mut self, r: &Reading) {
        let kept = r.against.iter();
        let numbers = kept.flat_map(|a| a.shares.into_iter().chain([a.ambient_c, a.celsius]));
        self.need(
            REAL.contains(&r.celsius) && numbers.into_iter().all(f64::is_finite),
            "A measured temperature is outside any real range.",
        );
    }

    fn in_neck(&mut self, n: &Neck) {
        self.need(
            n.ends[0] != n.ends[1],
            format!("Neck {} needs two different ends.", n.name),
        );
    }

    fn in_air(&mut self, air: &Air) {
        self.need(
            REAL.contains(&air.ambient_c),
            "The ambient temperature isn't realistic.",
        );
        self.need(zero_up(air.speed), "The air speed can't be negative.");
        self.need(
            (0.0..=1.0).contains(&air.emissivity),
            "The emissivity must be between 0 and 1.",
        );
        self.need(
            air.film.is_none_or(|f| f.iter().all(|&v| zero_up(v))),
            "Cooling can't be negative.",
        );
    }

    fn in_copper(&mut self, c: &Copper) {
        self.need(above_zero(c.resistivity), "Copper resistivity must be greater than 0.");
        self.need(
            zero_up(c.per_kelvin),
            "The copper temperature coefficient can't be negative.",
        );
        self.need(above_zero(c.joint), "Solder joint resistance must be greater than 0.");
        self.need(
            above_zero(c.plating_um),
            "Hole plating thickness must be greater than 0.",
        );
        self.need(
            c.unset_hole_mm.is_none_or(|v| (0.05..=10.0).contains(&v)),
            "The size for unset holes must be 0.05 to 10 mm.",
        );
    }

    fn in_laminate(&mut self, l: &Laminate) {
        self.need(
            above_zero(l.through) && above_zero(l.along),
            "Laminate conductivity must be greater than 0.",
        );
    }

    fn in_thickness(&mut self, c: &Copper) {
        for (layer, t) in &c.thickness_um {
            self.need(
                above_zero(*t),
                format!("Copper thickness on {layer} must be greater than 0."),
            );
        }
    }
}
