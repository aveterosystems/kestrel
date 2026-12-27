//! The limits that board makers publish, read on [`MAKER_LIMITS_READ`]. A figure that no page gives is left out, and
//! KiCad's own counts for it. They are of the usual service of each maker:
//!
//! - **JLCPCB** charges more for holes under 0.2 mm, and for vias under 0.45 mm with a hole under 0.3 mm. The ring is
//!   half of the 0.15 mm by which it prefers a via to be wider than its hole. It asks more of pads, as the note says.
//! - **OSH Park** gives them for KiCad, and the distance to the edge with each service.
//! - **Multi-CB** has a standard and a special production, and these are of the first. It gives no distance between
//!   holes, and the least via only for copper up to 35 µm.
//! - **AISLER** has other figures for HASL than for ENIG, and HASL is the simpler board. The least via is from its files
//!   for KiCad, which there are for 35 µm.

use ecad_model::Nm;

use super::makers::MakerLimits;

/// The day the pages were read.
pub const MAKER_LIMITS_READ: &str = "2026-12-27";

const JLCPCB: MakerLimits = MakerLimits {
    maker: "JLCPCB",
    name: "JLCPCB",
    pages: &["https://jlcpcb.com/capabilities/pcb-capabilities"],
    copper_layers: 2..=2,
    copper: 35_000,
    figures: jlcpcb(100.0),
    pad_gap: Some(150_000),
    note: "Parts need more: 0.15 mm between SMD pads, 0.45 mm between pad holes, 0.28 mm from a plated pad hole to a \
           track, and a ring of 0.18 mm. V-cut edges need 0.4 mm.",
};

const JLCPCB_MORE: MakerLimits = MakerLimits {
    copper_layers: 4..=32,
    figures: jlcpcb(90.0),
    note: "Parts need more: 0.15 mm between SMD pads, 0.45 mm between pad holes, 0.28 mm from a plated pad hole to a \
           track, and a ring of 0.15 mm. V-cut edges need 0.4 mm.",
    ..JLCPCB
};

const JLCPCB_THICK: &str = "Parts need more: 0.15 mm between SMD pads, 0.45 mm between pad holes, 0.28 mm from a \
                            plated pad hole to a track, and a ring of 0.254 mm. V-cut edges need 0.4 mm.";

const OSH_PARK_KICAD: &str = "https://docs.oshpark.com/design-tools/kicad/kicad-design-rules/";

const OSH_PARK: MakerLimits = MakerLimits {
    maker: "OSH Park",
    name: "OSH Park",
    pages: &[
        OSH_PARK_KICAD,
        "https://docs.oshpark.com/services/two-layer/",
        "https://docs.oshpark.com/services/two-layer-hhdc/",
    ],
    copper_layers: 2..=2,
    copper: 70_000,
    figures: um([152.4, 152.4, 508.0, 127.0, 254.0, 127.0, 127.0, 381.0]),
    pad_gap: None,
    note: "",
};

const MULTI_CB: MakerLimits = MakerLimits {
    maker: "Multi-CB",
    name: "Multi-CB",
    pages: &[
        "https://www.multi-circuit-boards.eu/fileadmin/user_upload/downloads/leiterplatten_design-hilfe/Multi-CB-Leiterplatten_Basic-Design-Rules_en.pdf",
    ],
    copper_layers: 2..=32,
    copper: 35_000,
    figures: um([100.0, 100.0, 400.0, 100.0, 200.0, NONE, 200.0, 200.0]),
    pad_gap: None,
    note: "Pads with holes need a ring 0.025 mm wider. Scored edges need 0.5 mm.",
};

const AISLER_HASL: MakerLimits = MakerLimits {
    maker: "AISLER",
    name: "AISLER HASL",
    pages: &[
        "https://community.aisler.net/t/2-layer-1-6-mm-35-m-hasl-design-rules/3735",
        "https://github.com/AislerHQ/aisler-support/tree/HEAD/kicad",
    ],
    copper_layers: 2..=2,
    copper: 35_000,
    figures: um([150.0, 200.0, 700.0, 200.0, 300.0, 300.0, 250.0, 300.0]),
    pad_gap: None,
    note: "Pads with holes need a ring of 0.3 mm. Unplated slots need 0.3 mm to copper.",
};

const AISLER_ENIG: MakerLimits = MakerLimits {
    name: "AISLER ENIG",
    pages: &[
        "https://community.aisler.net/t/2-layer-1-6mm-35-m-enig-design-rules/3732",
        "https://github.com/AislerHQ/aisler-support/tree/HEAD/kicad",
    ],
    figures: um([125.0, 125.0, 450.0, 100.0, 250.0, 300.0, 250.0, 300.0]),
    note: "Pads with holes need a ring of 0.2 mm. Unplated slots need 0.3 mm to copper.",
    ..AISLER_HASL
};

/// All of them. Of a maker's figures for the same copper, those of its simplest board come first.
pub static MAKER_LIMITS: [MakerLimits; 24] = [
    JLCPCB,
    MakerLimits {
        copper: 70_000,
        figures: jlcpcb(160.0),
        note: JLCPCB_THICK,
        ..JLCPCB
    },
    MakerLimits {
        copper: 87_500,
        figures: jlcpcb(200.0),
        note: JLCPCB_THICK,
        ..JLCPCB
    },
    MakerLimits {
        copper: 122_500,
        figures: jlcpcb(250.0),
        note: JLCPCB_THICK,
        ..JLCPCB
    },
    MakerLimits {
        copper: 157_500,
        figures: jlcpcb(300.0),
        note: JLCPCB_THICK,
        ..JLCPCB
    },
    JLCPCB_MORE,
    MakerLimits {
        copper: 70_000,
        figures: jlcpcb(150.0),
        note: JLCPCB_THICK,
        ..JLCPCB_MORE
    },
    OSH_PARK,
    MakerLimits {
        pages: &[OSH_PARK_KICAD, "https://docs.oshpark.com/services/four-layer/"],
        copper_layers: 4..=4,
        copper: 35_000,
        figures: um([127.0, 127.0, 457.2, 101.6, 254.0, 127.0, 127.0, 381.0]),
        note: "Inner copper needs 0.254 mm to plated holes.",
        ..OSH_PARK
    },
    MakerLimits {
        pages: &[OSH_PARK_KICAD, "https://docs.oshpark.com/services/six-layer/"],
        copper_layers: 6..=6,
        copper: 35_000,
        figures: um([127.0, 127.0, 406.4, 101.6, 203.2, 127.0, 127.0, 381.0]),
        note: "Inner copper needs 0.254 mm to plated holes.",
        ..OSH_PARK
    },
    MULTI_CB,
    MakerLimits {
        copper: 70_000,
        figures: multi_cb(150.0),
        ..MULTI_CB
    },
    MakerLimits {
        copper: 105_000,
        figures: multi_cb(225.0),
        ..MULTI_CB
    },
    MakerLimits {
        copper: 140_000,
        figures: multi_cb(300.0),
        ..MULTI_CB
    },
    MakerLimits {
        copper: 175_000,
        figures: multi_cb(400.0),
        ..MULTI_CB
    },
    MakerLimits {
        copper: 210_000,
        figures: multi_cb(450.0),
        ..MULTI_CB
    },
    AISLER_HASL,
    MakerLimits {
        pages: &["https://community.aisler.net/t/2-layer-1-6mm-70-m-hasl-design-rules/5464"],
        copper: 70_000,
        figures: um([225.0, 225.0, NONE, 200.0, 300.0, 300.0, 250.0, 300.0]),
        ..AISLER_HASL
    },
    // The outer layers need more than the 0.125 mm of the inner ones.
    MakerLimits {
        pages: &["https://community.aisler.net/t/4-layer-70-m-hasl-design-rules/5773"],
        copper_layers: 4..=4,
        copper: 70_000,
        figures: um([175.0, 175.0, NONE, 150.0, 250.0, 300.0, 250.0, 300.0]),
        ..AISLER_HASL
    },
    AISLER_ENIG,
    MakerLimits {
        pages: &["https://community.aisler.net/t/2-layer-1-6mm-70-m-enig-design-rules/5465"],
        copper: 70_000,
        figures: um([175.0, 175.0, NONE, 175.0, 250.0, 300.0, 250.0, 300.0]),
        note: AISLER_HASL.note,
        ..AISLER_ENIG
    },
    MakerLimits {
        pages: &[
            "https://community.aisler.net/t/4-layer-35-m-enig-design-rules/3733",
            "https://github.com/AislerHQ/aisler-support/tree/HEAD/kicad",
        ],
        copper_layers: 4..=4,
        ..AISLER_ENIG
    },
    MakerLimits {
        pages: &["https://community.aisler.net/t/4-layer-70-m-enig-design-rules/5772"],
        copper_layers: 4..=4,
        copper: 70_000,
        figures: um([175.0, 175.0, NONE, 150.0, 250.0, 300.0, 250.0, 300.0]),
        note: AISLER_HASL.note,
        ..AISLER_ENIG
    },
    // Its file for KiCad has a hole of 0.25 mm still, and the page is what counts.
    MakerLimits {
        pages: &[
            "https://community.aisler.net/t/6-layer-8-layer-and-more-35-m-enig-design-rules/5467",
            "https://github.com/AislerHQ/aisler-support/tree/HEAD/kicad",
        ],
        copper_layers: 6..=32,
        figures: um([100.0, 100.0, 450.0, 100.0, 200.0, 300.0, 250.0, 300.0]),
        ..AISLER_ENIG
    },
];

const NONE: f64 = -1.0;

/// Lengths in micrometres, in the order of [`Limit::ALL`](ecad_model::Limit::ALL).
const fn um(figures: [f64; 8]) -> [Option<Nm>; 8] {
    let mut lengths = [None; 8];
    let mut n = 0;
    while n < 8 {
        if figures[n] >= 0.0 {
            lengths[n] = Some((figures[n] * 1000.0 + 0.5) as Nm);
        }
        n += 1;
    }
    lengths
}

/// Tracks and their distance follow from the copper, and the rest is the same for all.
const fn jlcpcb(track: f64) -> [Option<Nm>; 8] {
    um([track, track, 450.0, 75.0, 200.0, 200.0, 200.0, 200.0])
}

/// For copper of more than 35 µm.
const fn multi_cb(track: f64) -> [Option<Nm>; 8] {
    um([track, track, NONE, track, 200.0, NONE, 200.0, 200.0])
}
