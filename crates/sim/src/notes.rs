//! What every result takes for granted and leaves out, in words.

use crate::Study;
use crate::setup::{Setup, Standing};

pub(crate) fn assumptions(setup: &Setup, study: Study) -> Vec<String> {
    let mut out = Vec::new();
    let (c, air, lam) = (&setup.copper, &setup.air, &setup.laminate);
    let given: Vec<&str> = c.thickness_um.keys().map(String::as_str).collect();
    out.push(match given.as_slice() {
        [] => "Copper and laminate thickness come from the board's stackup.".into(),
        names => format!(
            "Thickness comes from the board's stackup, except the copper on {}.",
            names.join(", ")
        ),
    });
    out.push(format!(
        "Holes are plated with {} µm of copper outside the drill size, and vias are not filled.",
        c.plating_um
    ));
    if let Some(v) = c.unset_hole_mm {
        out.push(format!(
            "Vias without a real hole size in the file are taken as {v} mm."
        ));
    }
    if study != Study::Heat {
        out.push(format!(
            "Copper has {:.4e} Ωm at 20 °C and gains {:.3} % per kelvin.",
            c.resistivity,
            c.per_kelvin * 100.0
        ));
        out.push(match study {
            Study::Both => "The copper's resistance follows its own temperature.".into(),
            _ => format!(
                "All copper is at {} °C. Run power and heat together to include its own warming.",
                air.ambient_c
            ),
        });
        out.push("Surface pads are soldered over their whole area, and holes with pins are full of solder.".into());
        let even: Vec<&str> = setup
            .loads
            .iter()
            .filter(|l| l.pin_ohms.is_none())
            .map(|l| &*l.name)
            .collect();
        if !even.is_empty() {
            out.push(format!("Every pin carries the same current in {}.", even.join(", ")));
        }
        let open: Vec<&str> = setup
            .sources
            .iter()
            .filter(|s| s.to.is_none())
            .map(|s| &*s.name)
            .collect();
        if !open.is_empty() {
            out.push(format!("The return path to {} is perfect.", open.join(", ")));
        }
    }
    if study != Study::Power {
        let way = match air.board {
            Standing::Flat => "lies flat",
            Standing::Upright => "stands upright",
        };
        let moving = if air.speed > 0.0 {
            format!("moves at {} m/s along it", air.speed)
        } else {
            "is still".into()
        };
        out.push(match air.film {
            None => format!(
                "The board {way} with both faces open. The air is at {} °C and {moving}.",
                air.ambient_c
            ),
            Some([t, b]) => format!(
                "The air is at {} °C and takes {t} W/m²K from the top and {b} W/m²K from the bottom.",
                air.ambient_c
            ),
        });
        out.push(format!(
            "Everything around the board is at the air's temperature, and its faces have an emissivity of {}.",
            air.emissivity
        ));
        out.push(format!(
            "The laminate conducts {} W/mK through the board and {} W/mK along it.",
            lam.through, lam.along
        ));
        out.push("Each part's heat enters evenly over its pads.".into());
    }
    out
}

pub(crate) fn left_out(setup: &Setup, study: Study) -> Vec<String> {
    let mut out = vec!["The estimated error is that of the mesh alone, not of the assumptions.".to_string()];
    if study != Study::Heat {
        out.push("Only steady current is worked out: no switching, ripple or start-up.".into());
        out.push("Tracks are as wide as drawn. Etching makes real ones slightly narrower.".into());
    }
    if study != Study::Power {
        out.push("Enclosures, heatsinks, neighbouring boards and heat that leaves by cables are not included.".into());
        out.push("Parts do not block the air or radiate, unless they have a junction-to-case figure.".into());
        if setup.air.film.is_none() {
            out.push("Air cools each face evenly, so a single hot spot on a cool board can read too hot.".into());
        }
        let heated = |part: &str| setup.parts.iter().any(|p| p.part == part);
        let mut cold: Vec<&str> = Vec::new();
        if study == Study::Both {
            let ends = setup
                .loads
                .iter()
                .map(|l| &l.from)
                .chain(setup.sources.iter().map(|s| &s.from));
            cold.extend(ends.map(|p| &*p.part).filter(|p| !heated(p)));
            cold.sort_unstable();
            cold.dedup();
        }
        if !cold.is_empty() {
            out.push(format!(
                "No heat is set for {}, so only the copper around them warms them.",
                cold.join(", ")
            ));
        }
    }
    out
}
