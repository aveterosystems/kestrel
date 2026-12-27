//! Transistor packages with a cooling tab or a cooling back, such as TO-220 and TO-247: upright on their leads, or bent
//! down onto the board. The sizes that a footprint does not show come from the maker's drawings in [`CASES`].

use super::{
    Form, Generic, Terminal,
    cases::pin_radius,
    solid::{Solid, colour},
    through_hole::PIN_BELOW,
};

/// A package seen on its back, in millimetres.
pub(super) struct Case {
    /// Part of the footprint's name.
    key: &'static str,
    /// From the leads' end of the plastic to the far end of the tab.
    long: f64,
    /// Of that, the part that is as thick as the whole.
    plastic: f64,
    /// Of the plastic, and of the tab.
    thick: [f64; 2],
    /// The tab is plastic too.
    covered: bool,
    /// The middle of the leads over the back.
    leads: f64,
    /// From the board to the plastic when it stands: to the shoulders of its leads.
    stand: f64,
    /// The hole for a screw: its diameter, and its middle from the far end.
    hole: Option<[f64; 2]>,
    /// The drawing that gives these sizes. Without one they are those of a near relative.
    pub sheet: Option<&'static str>,
}

const TO_220: Case = Case {
    key: "TO-220",
    long: 15.5,
    plastic: 9.1,
    thick: [4.5, 1.27],
    covered: false,
    leads: 2.55,
    stand: 3.7,
    hole: Some([3.8, 2.8]),
    sheet: Some("ST STP20NM60"),
};
const TO_220F: Case = Case {
    key: "TO-220F",
    long: 16.15,
    plastic: 9.15,
    thick: [4.5, 2.6],
    covered: true,
    leads: 2.6,
    stand: 3.25,
    hole: Some([3.1, 3.3]),
    sheet: Some("ST STP20NM60FP"),
};
const MULTIWATT: Case = Case {
    key: "TO-220-15",
    long: 17.5,
    plastic: 10.7,
    thick: [5.0, 1.6],
    covered: false,
    leads: 2.65,
    stand: 4.5,
    hole: Some([3.75, 2.8]),
    sheet: Some("ST L298, Multiwatt 15"),
};
const TO_3PB: Case = Case {
    key: "TO-3P",
    long: 20.0,
    plastic: 17.4,
    thick: [4.8, 2.0],
    covered: false,
    leads: 1.7,
    stand: 3.5,
    hole: Some([3.2, 5.0]),
    sheet: Some("onsemi case 340AC"),
};
const TO_247: Case = Case {
    key: "TO-247",
    long: 20.0,
    plastic: 20.0,
    thick: [5.0, 2.0],
    covered: true,
    leads: 2.4,
    stand: 4.0,
    hole: Some([3.6, 5.5]),
    sheet: Some("ST STW20NM60"),
};
const TO_263: Case = Case {
    key: "TO-262",
    long: 10.4,
    plastic: 9.15,
    thick: [4.5, 1.3],
    covered: false,
    leads: 2.6,
    stand: 3.7,
    hole: None,
    sheet: Some("ST STB20NM60"),
};
const IPAK: Case = Case {
    key: "SIPAK",
    long: 7.1,
    plastic: 6.1,
    thick: [2.3, 0.5],
    leads: 1.1,
    stand: 2.0,
    sheet: None,
    ..TO_263
};

const CASES: &[Case] = &[
    TO_220,
    TO_220F,
    MULTIWATT,
    Case {
        key: "TO-220-11",
        ..MULTIWATT
    },
    Case {
        key: "TO-220-8",
        ..MULTIWATT
    },
    Case {
        key: "TO-220F-15",
        covered: true,
        ..MULTIWATT
    },
    Case {
        key: "TO-220F-11",
        covered: true,
        ..MULTIWATT
    },
    TO_3PB,
    TO_247,
    Case {
        key: "TO-218",
        sheet: None,
        ..TO_3PB
    },
    Case {
        key: "TO-264",
        long: 26.0,
        plastic: 26.0,
        sheet: None,
        ..TO_247
    },
    Case {
        key: "TO-126",
        long: 10.9,
        plastic: 10.9,
        thick: [2.65, 1.3],
        covered: true,
        leads: 1.3,
        stand: 1.9,
        hole: Some([3.3, 3.75]),
        sheet: Some("Diodes TO126"),
    },
    TO_263,
    Case {
        key: "DO-247",
        ..TO_247
    },
    Case { key: "NDQ", ..TO_263 },
    Case { key: "NDW", ..TO_263 },
    Case {
        key: "NDY",
        long: 15.0,
        plastic: 15.0,
        thick: [5.9, 0.6],
        covered: true,
        sheet: Some("TI NDY0011A"),
        ..TO_263
    },
    Case {
        key: "TO-263",
        ..TO_263
    },
    IPAK,
    Case { key: "TO-251", ..IPAK },
    Case { key: "TO-252", ..IPAK },
];

/// The package that a footprint's name says, if it is one of these.
pub(super) fn case(name: &str) -> Option<&'static Case> {
    let named = CASES.iter().filter(|c| name.contains(c.key));
    named.max_by_key(|c| c.key.len())
}

impl Case {
    /// How far it reaches over the board.
    pub fn height(&self, upright: bool) -> f64 {
        if upright { self.stand + self.long } else { self.thick[0] }
    }
}

/// A package on its leads, or lying with its tab down or up. The tab is at the front, away from the leads' pads, and
/// one that stands has its back there.
pub(super) fn tabbed(generic: &Generic, solid: &mut Solid) {
    let Some(case) = case(&generic.name) else { return };
    let [length, width, _] = generic.mm();
    let upright = generic.form == Form::Upright;
    let face_down = generic.name.contains("TABUP");
    let body = body(case, length);
    let front = -width / 2.0;
    let thick = case.thick[0] as f32;
    let (front32, stand, long) = (front as f32, case.stand as f32, case.long as f32);
    if upright {
        solid.add(body, |[x, y, z]| [x, z + front32, stand + y], |[x, y, z]| [x, z, y]);
    } else if face_down {
        let end = front32 + long;
        solid.add(body, |[x, y, z]| [x, end - y, thick - z], |[x, y, z]| [x, -y, -z]);
    } else {
        let end = front32 + long;
        solid.add(body, |[x, y, z]| [-x, end - y, z], |[x, y, z]| [-x, -y, z]);
    }
    for terminal in &generic.terminals {
        // The tab stands on its own pad, or on the copper around the hole for its screw.
        if !terminal.hole && terminal.at[1] < front + case.long {
            continue;
        }
        if upright {
            standing_lead(case, terminal, solid, front + case.leads);
        } else {
            let height = if face_down {
                case.thick[0] - case.leads
            } else {
                case.leads
            };
            lying_lead(terminal, solid, front + case.long, height);
        }
    }
}

/// The package on its back: y runs from its leads' end to its far end, and z from its back to its face.
fn body(case: &Case, length: f64) -> Solid {
    let mut body = Solid::default();
    let half = length / 2.0;
    let [thick, tab] = case.thick;
    let tab_colour = if case.covered { colour::BODY } else { colour::TIN };
    let plastic = [length, case.plastic];
    let middle = [0.0, case.plastic / 2.0];
    // The metal back shows behind the plastic too.
    if !case.covered || case.plastic == case.long {
        let inset = if case.covered { half * 0.15 } else { 0.0 };
        let back = [inset - half, inset];
        let end = case.long - inset;
        body.cuboid(colour::TIN, [back[0], back[1], 0.0], [-back[0], end, tab * 0.6]);
    }
    body.moulded(colour::BODY, middle, plastic, [tab * 0.6, thick], 0.3);
    if case.plastic < case.long {
        // A wide tab has its corners cut.
        let cut = if length > 15.0 && !case.covered { 2.2 } else { 0.4 };
        let (from, end) = (case.plastic - 0.2, case.long);
        let ring = vec![
            [-half, from],
            [half, from],
            [half, end - cut],
            [half - cut, end],
            [cut - half, end],
            [-half, end - cut],
        ];
        body.loft(tab_colour, &[(0.0, ring.clone()), (tab, ring)], false);
    }
    if let Some([across, from_end]) = case.hole {
        let top = if case.plastic == case.long { thick } else { tab };
        let at = [0.0, case.long - from_end];
        body.cylinder(colour::HOLE, at, [across / 2.0; 2], [-0.01, top + 0.02]);
    }
    body
}

/// A lead of a package that stands: up from its hole, back to under the plastic, and up into it.
fn standing_lead(case: &Case, terminal: &Terminal, solid: &mut Solid, y: f64) {
    let half = pin_radius(terminal).min(0.5);
    let [x, pad] = terminal.at;
    let thin = 0.25;
    if (pad - y).abs() < 0.8 {
        solid.cuboid(
            colour::TIN,
            [x - half, pad - thin, -PIN_BELOW],
            [x + half, pad + thin, case.stand + 0.1],
        );
        return;
    }
    let bend = case.stand * 0.5;
    let (low, high) = (pad.min(y), pad.max(y));
    solid.cuboid(
        colour::TIN,
        [x - half, pad - thin, -PIN_BELOW],
        [x + half, pad + thin, bend + thin],
    );
    solid.cuboid(
        colour::TIN,
        [x - half, low - thin, bend - thin],
        [x + half, high + thin, bend + thin],
    );
    solid.cuboid(
        colour::TIN,
        [x - half, y - thin, bend - thin],
        [x + half, y + thin, case.stand + 0.1],
    );
}

/// A lead of a package that lies: out of the plastic at `edge`, and down into its hole or onto its pad.
fn lying_lead(terminal: &Terminal, solid: &mut Solid, edge: f64, height: f64) {
    let half = pin_radius(terminal).min(0.5);
    let [x, y] = terminal.at;
    let thin = 0.25;
    if terminal.hole {
        solid.cuboid(
            colour::TIN,
            [x - half, edge - 0.1, height - thin],
            [x + half, y + thin, height + thin],
        );
        solid.cuboid(
            colour::TIN,
            [x - half, y - thin, -PIN_BELOW],
            [x + half, y + thin, height + thin],
        );
        return;
    }
    let heel = (y - terminal.half[1] * 0.7).max(edge + 0.6);
    solid.cuboid(
        colour::TIN,
        [x - half, edge - 0.1, height - thin],
        [x + half, heel + thin, height + thin],
    );
    solid.cuboid(
        colour::TIN,
        [x - half, heel - thin, 0.0],
        [x + half, heel + thin, height + thin],
    );
    solid.cuboid(
        colour::TIN,
        [x - half, heel, 0.0],
        [x + half, y + terminal.half[1] * 0.7, 2.0 * thin],
    );
}
