//! The sizes a family has when no name gives them, in millimetres. Nominal values, the middle of each range:
//! chip sizes from EIA-198 and IEC 60115-8, chip heights from the IPC-7351B land pattern names (RESC1608X55 is
//! 0.55 high, CAPC2012X127 1.27), SOT from JEDEC TO-236 and MO-178, SOIC from MS-012, SSOP from MO-150,
//! TSSOP from MO-153, MSOP from MO-187, QFP from MS-026, QFN from MO-220 and DFN from MO-229.

use super::Family;

/// The sizes of a package that the name may leave out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Standard {
    pub length: Option<f64>,
    pub width: Option<f64>,
    pub height: f64,
    pub span: Option<f64>,
    pub pitch: Option<f64>,
    pub leads: Option<usize>,
}

/// Length and width of chip parts by their imperial code.
const CHIPS: [(&str, f64, f64); 11] = [
    ("0201", 0.6, 0.3),
    ("0402", 1.0, 0.5),
    ("0603", 1.6, 0.8),
    ("0805", 2.0, 1.25),
    ("1008", 2.5, 2.0),
    ("1206", 3.2, 1.6),
    ("1210", 3.2, 2.5),
    ("1812", 4.5, 3.2),
    ("2010", 5.0, 2.5),
    ("2220", 5.7, 5.0),
    ("2512", 6.3, 3.2),
];

/// Heights by code for resistors, capacitors and inductors, LEDs, from the IPC-7351B names.
const CHIP_HEIGHTS: [(&str, [f64; 3]); 11] = [
    ("0201", [0.26, 0.33, 0.3]),
    ("0402", [0.4, 0.55, 0.5]),
    ("0603", [0.55, 0.87, 0.75]),
    ("0805", [0.65, 1.27, 0.8]),
    ("1008", [0.65, 1.6, 1.0]),
    ("1206", [0.7, 1.6, 1.1]),
    ("1210", [0.7, 2.0, 1.1]),
    ("1812", [0.7, 2.0, 1.1]),
    ("2010", [0.7, 2.0, 1.1]),
    ("2220", [0.7, 2.0, 1.1]),
    ("2512", [0.7, 2.0, 1.1]),
];

/// Sizes of the named packages: length, width, height, span and leads.
const PACKAGES: [(&str, [f64; 4], usize); 21] = [
    ("SOD-123", [2.7, 1.6, 1.1, 3.7], 2),
    ("SOD-323", [1.7, 1.25, 0.95, 2.5], 2),
    ("SOD-523", [1.2, 0.8, 0.6, 1.6], 2),
    ("SOD-923", [0.8, 0.6, 0.4, 1.0], 2),
    ("SMA", [4.3, 2.6, 2.1, 5.2], 2),
    ("DO-214AC", [4.3, 2.6, 2.1, 5.2], 2),
    ("SMB", [4.4, 3.6, 2.2, 5.4], 2),
    ("DO-214AA", [4.4, 3.6, 2.2, 5.4], 2),
    ("SMC", [6.9, 5.9, 2.2, 7.9], 2),
    ("DO-214AB", [6.9, 5.9, 2.2, 7.9], 2),
    ("SOT-23", [2.9, 1.3, 1.0, 2.4], 3),
    ("SOT-23-5", [2.9, 1.6, 1.1, 2.8], 5),
    ("SOT-23-6", [2.9, 1.6, 1.1, 2.8], 6),
    ("TSOT-23", [2.9, 1.6, 0.9, 2.8], 6),
    ("SOT-323", [2.0, 1.25, 0.95, 2.1], 3),
    ("SC-70", [2.0, 1.25, 0.95, 2.1], 3),
    ("SOT-363", [2.0, 1.25, 0.95, 2.1], 6),
    ("SOT-563", [1.6, 1.2, 0.55, 1.6], 6),
    ("SOT-583", [1.6, 1.2, 0.55, 1.6], 8),
    ("SOT-223", [6.5, 3.5, 1.6, 7.0], 4),
    ("SOT-89", [4.5, 2.5, 1.5, 4.1], 3),
];

/// Width, height and span of packages whose length grows with their leads.
const ROWS: [(&str, [f64; 3]); 9] = [
    ("SOIC", [3.9, 1.55, 6.0]),
    ("SSOP", [5.3, 1.75, 7.8]),
    ("TSSOP", [4.4, 1.0, 6.4]),
    ("HTSSOP", [4.4, 1.0, 6.4]),
    ("QSOP", [3.9, 1.5, 6.0]),
    ("MSOP", [3.0, 0.95, 4.9]),
    ("VSSOP", [3.0, 0.9, 4.9]),
    ("HVSSOP", [3.0, 0.9, 4.9]),
    ("TSOP", [7.6, 1.1, 9.2]),
];

/// Heights of thin packages by the letter in front of their name, from MO-220 and MS-026.
const THIN: [(&str, f64); 9] = [
    ("XQFN", 0.4),
    ("UQFN", 0.55),
    ("WQFN", 0.75),
    ("WDFN", 0.75),
    ("WSON", 0.75),
    ("USON", 0.55),
    ("PQFN", 1.0),
    ("LQFP", 1.6),
    ("TQFP", 1.2),
];

/// What the standard says for a package the name only gives the family and kind of.
pub(super) fn standard(family: Family, kind: &str) -> Standard {
    let chip = |row: usize| {
        let (_, length, width) = *CHIPS.iter().find(|(code, ..)| *code == kind)?;
        let heights = CHIP_HEIGHTS.iter().find(|(code, _)| *code == kind)?.1;
        Some((length, width, heights[row]))
    };
    let chip_row = match family {
        Family::ChipResistor | Family::ChipFuse => Some(0),
        Family::ChipCapacitor | Family::ChipInductor => Some(1),
        Family::ChipLed => Some(2),
        _ => None,
    };
    if let Some((length, width, height)) = chip_row.and_then(chip) {
        return Standard {
            length: Some(length),
            width: Some(width),
            height,
            ..Default::default()
        };
    }
    // `SOT-583-8` is a `SOT-583`.
    let shorter = kind.rsplit_once('-').map_or(kind, |(k, _)| k);
    let package = PACKAGES
        .iter()
        .find(|(k, ..)| *k == kind)
        .or_else(|| PACKAGES.iter().find(|(k, ..)| *k == shorter));
    if let Some((_, [length, width, height, span], leads)) = package {
        return Standard {
            length: Some(*length),
            width: Some(*width),
            height: *height,
            span: Some(*span),
            leads: Some(*leads),
            ..Default::default()
        };
    }
    if let Some((_, [width, height, span])) = ROWS.iter().find(|(k, _)| *k == kind) {
        return Standard {
            width: Some(*width),
            height: *height,
            span: Some(*span),
            ..Default::default()
        };
    }
    if family == Family::UsbC {
        // The shell of the USB Type-C receptacle in the USB-IF specification: across its mouth, and deep.
        return Standard {
            length: Some(7.35),
            width: Some(8.94),
            height: 3.26,
            leads: Some(16),
            ..Default::default()
        };
    }
    let thin = THIN.iter().find(|(k, _)| kind.starts_with(k)).map(|(_, h)| *h);
    Standard {
        height: thin.unwrap_or_else(|| height(family)),
        ..Default::default()
    }
}

/// Heights by family alone, where nothing narrower is known.
fn height(family: Family) -> f64 {
    match family {
        Family::Sot | Family::Soic => 1.5,
        Family::Ssop => 1.0,
        // VQFN and VDFN in MO-220 and MO-229, under 1 mm.
        Family::Qfn => 0.9,
        Family::Qfp => 1.6,
        // A common fine-pitch BGA, under 1.2 mm in JEDEC MO-275.
        Family::Bga => 1.2,
        // HC-49 and 5032 cans are near 1 mm, 3225 and smaller under that.
        Family::Crystal => 1.0,
        // A common 6 × 6 mm switch, such as Omron's B3F series.
        Family::TactileSwitch => 5.0,
        // Plastic of a 2.54 mm header, and the body of a socket, as in Samtec's TSW and SSW series.
        Family::PinHeader => 2.5,
        Family::Socket => 8.5,
        // A 3 mm LED's dome, as in Kingbright's L-934 series.
        Family::ThroughHoleLed => 5.3,
        Family::Electrolytic => 11.0,
        Family::PowerInductor => 3.0,
        _ => 0.6,
    }
}
