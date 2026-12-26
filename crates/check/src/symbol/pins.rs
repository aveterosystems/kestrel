//! Pins on top of each other, pins off the grid, numbers used twice, and power pins that are not marked as such.
//!
//! Pins with the same name may stand on top of each other, as KiCad's libraries stack the pins of one supply. A supply
//! pin may be passive, as those of connectors and filters are by KiCad's library rules.

use ecad_model::{PinDef, PinKind, SymbolDef, UnitDef};

use super::{Finding, PIN_GRID, Subject};

/// The start of names that say a pin is a supply.
const SUPPLIES: [&str; 14] = [
    "VCC", "VDD", "VSS", "VEE", "GND", "AGND", "DGND", "PGND", "AVDD", "DVDD", "AVSS", "DVSS", "V+", "V-",
];

pub(super) fn check(s: &SymbolDef) -> Vec<Finding> {
    let pins: Vec<(usize, usize, &UnitDef, &PinDef)> = (s.units.iter().enumerate())
        .flat_map(|(u, unit)| unit.pins.iter().enumerate().map(move |(k, pin)| (u, k, unit, pin)))
        .collect();
    let mut found = vec![];
    for (i, &(u, k, unit, pin)) in pins.iter().enumerate() {
        let me = Subject::Pin(u, k);
        if pin.at.x % PIN_GRID != 0 || pin.at.y % PIN_GRID != 0 {
            found.push(finding(
                format!("Pin {} is off the 50 mil grid.", pin.number),
                vec![me],
                pin,
            ));
        }
        if is_supply(&pin.name)
            && pin.visible
            && !matches!(pin.kind, PinKind::PowerIn | PinKind::PowerOut | PinKind::Passive)
        {
            let text = format!(
                "Pin {} ({}) looks like a supply but isn't a power pin.",
                pin.number, pin.name
            );
            found.push(finding(text, vec![me], pin));
        }
        for &(v, j, other_unit, other) in &pins[i + 1..] {
            let both = vec![me, Subject::Pin(v, j)];
            let together = shown_together(unit, other_unit);
            if together && pin.at == other.at && pin.name != other.name {
                let text = format!("Pins {} and {} overlap.", pin.number, other.number);
                found.push(finding(text, both.clone(), pin));
            }
            let same_body = unit.body == other_unit.body || unit.body == 0 || other_unit.body == 0;
            if same_body && pin.number == other.number && !s.same_numbers_join {
                found.push(finding(
                    format!("Pin number {} is used twice.", pin.number),
                    both,
                    other,
                ));
            }
        }
    }
    found
}

fn finding(text: String, subjects: Vec<Subject>, pin: &PinDef) -> Finding {
    Finding {
        text,
        subjects,
        at: pin.at,
    }
}

/// Whether two drawings are on show at once in some unit and body style.
fn shown_together(a: &UnitDef, b: &UnitDef) -> bool {
    let unit = a.unit == b.unit || a.unit == 0 || b.unit == 0;
    unit && (a.body == b.body || a.body == 0 || b.body == 0)
}

fn is_supply(name: &str) -> bool {
    let name = name
        .trim_start_matches('~')
        .trim_start_matches('{')
        .to_ascii_uppercase();
    SUPPLIES.iter().any(|supply| name.starts_with(supply))
}
