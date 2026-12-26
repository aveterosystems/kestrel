//! What makes no sense in a setup, in words that say what to change.

use super::{Air, Cable, Copper, Demand, Laminate, Load, Neck, PartHeat, Setup, Supply};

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
        self.necks.iter().for_each(|n| found.in_neck(n));
        found.in_air(&self.air);
        found.in_copper(&self.copper);
        found.in_laminate(&self.laminate);
        found.in_thickness(&self.copper);
        found.0
    }
}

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
        self.need(s.volts.is_finite(), format!("Source {n} needs a voltage."));
        self.need(
            zero_up(s.ohms) && zero_up(s.pin_ohms),
            format!("Source {n} needs a resistance of zero or more."),
        );
    }

    fn in_load(&mut self, l: &Load) {
        let n = &l.name;
        let (Demand::Amps(v) | Demand::Watts(v)) = l.draws;
        self.need(
            zero_up(v),
            format!("Load {n} needs a current or power of zero or more."),
        );
        let pins = l.pin_ohms.is_none_or(above_zero);
        self.need(
            pins,
            format!("Load {n} needs a pin resistance above zero, or none at all."),
        );
    }

    fn in_part(&mut self, p: &PartHeat) {
        let n = &p.part;
        self.need(zero_up(p.watts), format!("Part {n} needs a power of zero or more."));
        self.need(
            p.junction_to_case.is_none() || p.junction_to_board.is_some(),
            format!("Part {n} has a junction-to-case figure but no junction-to-board one. Give both, or neither."),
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
                format!("Part {n} has a thermal figure that is not above zero."),
            );
        }
        self.need(
            p.stand_off_mm.is_none_or(zero_up),
            format!("Part {n} needs a stand-off of zero or more."),
        );
    }

    fn in_cable(&mut self, c: &Cable) {
        let n = &c.part;
        self.need(above_zero(c.mm2), format!("The cable at {n} needs a size above zero."));
        self.need(
            c.amps.is_none_or(zero_up),
            format!("The cable at {n} needs a current of zero or more."),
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
            (-273.15..1000.0).contains(&air.ambient_c),
            "The ambient temperature is outside any real range.",
        );
        self.need(zero_up(air.speed), "The air speed must be zero or more.");
        self.need(
            (0.0..=1.0).contains(&air.emissivity),
            "The emissivity must be between 0 and 1.",
        );
        self.need(
            air.film.is_none_or(|f| f.iter().all(|&v| zero_up(v))),
            "The cooling of each face must be zero or more.",
        );
    }

    fn in_copper(&mut self, c: &Copper) {
        self.need(above_zero(c.resistivity), "The copper resistivity must be above zero.");
        self.need(
            zero_up(c.per_kelvin),
            "The copper temperature coefficient must be zero or more.",
        );
        self.need(above_zero(c.joint), "The solder joint resistance must be above zero.");
        self.need(above_zero(c.plating_um), "The hole plating must be thicker than zero.");
        self.need(
            c.unset_hole_mm.is_none_or(|v| (0.05..=10.0).contains(&v)),
            "The size for unset holes must be from 0.05 to 10 mm.",
        );
    }

    fn in_laminate(&mut self, l: &Laminate) {
        self.need(
            above_zero(l.through) && above_zero(l.along),
            "The laminate must conduct some heat: use figures above zero.",
        );
    }

    fn in_thickness(&mut self, c: &Copper) {
        for (layer, t) in &c.thickness_um {
            self.need(
                above_zero(*t),
                format!("The copper on {layer} must be thicker than zero."),
            );
        }
    }
}
