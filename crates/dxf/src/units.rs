//! What one unit of a drawing is, from `$INSUNITS` or as the user chooses.

/// A unit a drawing can be in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    /// For the user, in the plural.
    pub name: &'static str,
    pub mm: f64,
}

/// The units a user can choose, as KiCad offers them.
pub const CHOICES: [Unit; 5] = [
    Unit {
        name: "Millimetres",
        mm: 1.0,
    },
    Unit {
        name: "Centimetres",
        mm: 10.0,
    },
    Unit {
        name: "Inches",
        mm: 25.4,
    },
    Unit {
        name: "Mils",
        mm: 0.0254,
    },
    Unit {
        name: "Feet",
        mm: 304.8,
    },
];

/// The unit `$INSUNITS` names. `None` when it names none, or one too large for a board, and the drawing is then
/// taken to be in millimetres as KiCad takes it.
pub fn from_insunits(code: i32) -> Option<Unit> {
    let (name, mm) = match code {
        1 => ("Inches", 25.4),
        2 => ("Feet", 304.8),
        4 => ("Millimetres", 1.0),
        5 => ("Centimetres", 10.0),
        6 => ("Metres", 1000.0),
        8 => ("Microinches", 2.54e-5),
        9 => ("Mils", 0.0254),
        10 => ("Yards", 914.4),
        11 => ("Ångströms", 1.0e-7),
        12 => ("Nanometres", 1.0e-6),
        13 => ("Micrometres", 1.0e-3),
        14 => ("Decimetres", 100.0),
        _ => return None,
    };
    Some(Unit { name, mm })
}
