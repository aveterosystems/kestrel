//! How high a package stands, and how far its body is off its pads, by the name of its footprint.
//!
//! The app knows more names, in `three/generic` of the render crate, and the 3D model of a part knows its height.
//! What either says goes into the setup, and comes before this table.

/// Millimetres from the board to the top, and from the seating plane to the underside. Each is the middle of what
/// the outline allows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stands {
    pub height: f64,
    pub off: f64,
}

/// The start of a name, the height and the stand-off (A and A1 in the outlines).
const OUTLINES: [(&str, f64, f64); 21] = [
    // JEDEC TO-261, TO-252, TO-263, TO-236 and MO-178.
    ("SOT-223", 1.66, 0.06),
    ("TO-252", 2.3, 0.065),
    ("TO-263", 4.45, 0.125),
    ("SOT-23", 1.0, 0.055),
    // MS-012, MO-150, MO-153 and MO-187.
    ("SOIC", 1.55, 0.175),
    ("SO-", 1.55, 0.175),
    ("SSOP", 1.8, 0.125),
    ("TSSOP", 1.1, 0.1),
    ("HTSSOP", 1.1, 0.075),
    ("MSOP", 1.0, 0.075),
    ("VSSOP", 1.0, 0.075),
    // MS-026.
    ("LQFP", 1.5, 0.1),
    ("TQFP", 1.1, 0.1),
    // MO-220 and MO-229.
    ("QFN", 0.9, 0.025),
    ("VQFN", 0.9, 0.025),
    ("WQFN", 0.75, 0.025),
    ("DFN", 0.9, 0.025),
    ("WSON", 0.75, 0.025),
    // Chip parts lie on their solder. IPC-7351B gives 0.55 mm for 0603 and 0.7 for the large ones.
    ("R_", 0.6, 0.0),
    ("C_", 0.8, 0.0),
    ("L_", 0.8, 0.0),
];

/// What the standard says of a footprint called `Library:Name`, or `None` for a name it does not know.
pub(super) fn stands(library: &str) -> Option<Stands> {
    let name = library.rsplit(':').next().unwrap_or(library);
    let (_, height, off) = OUTLINES.into_iter().find(|(start, ..)| name.starts_with(start))?;
    Some(Stands { height, off })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_matched_from_its_start() {
        let off = |name| stands(name).map(|s| s.off);
        assert_eq!(off("Package_TO_SOT_SMD:SOT-223-3_TabPin2"), Some(0.06));
        assert_eq!(off("Package_TO_SOT_SMD:SOT-23-5"), Some(0.055));
        assert_eq!(off("SOIC-8_3.9x4.9mm_P1.27mm"), Some(0.175));
        assert_eq!(off("Connector:Conn_01x04"), None);
    }
}
