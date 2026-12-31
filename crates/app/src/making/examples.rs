//! A package of each kind, which stands in the boxes until something else is typed. The sizes are those that datasheets
//! commonly give for the outlines named beside them.

use ecad_make::footprint::Style;

use super::package_form::Field;

/// What a box holds at first.
pub(super) fn words(style: Style, field: Field) -> &'static str {
    let example = of(style);
    let found = example.iter().find(|(other, _)| *other == field);
    found.map_or("", |(_, words)| words)
}

/// What stands faintly in a box that may stay empty.
pub(super) fn when_empty(field: Field) -> &'static str {
    use Field::*;
    match field {
        Left | Bottom | Right | Top | Edge | OffX | OffY | ViasX | ViasY => "0",
        ViaHole => "0.3",
        Missing | SpanY | ApartY | BoardEdgeX | BoardEdgeY => "None",
        _ => "",
    }
}

fn of(style: Style) -> &'static [(Field, &'static str)] {
    use Field::*;
    match style {
        // SOIC-8, JEDEC MS-012 AA.
        Style::GullWing => &[
            (Left, "4"),
            (Right, "4"),
            (Pitch, "1.27"),
            (BodyX, "3.9"),
            (BodyY, "4.9"),
            (SpanX, "5.8-6.2"),
            (LeadLength, "0.4-1.27"),
            (LeadWidth, "0.31-0.51"),
            (PadLength, "1.95"),
            (PadWidth, "0.6"),
            (ApartX, "4.95"),
            (ExposedX, "2.41"),
            (ExposedY, "3.3"),
        ],
        // QFN-16, JEDEC MO-220 VEED.
        Style::NoLead => &[
            (Left, "4"),
            (Bottom, "4"),
            (Right, "4"),
            (Top, "4"),
            (Pitch, "0.5"),
            (BodyX, "2.9-3.1"),
            (BodyY, "2.9-3.1"),
            (LeadLength, "0.3-0.5"),
            (LeadWidth, "0.18-0.3"),
            (PadLength, "0.85"),
            (PadWidth, "0.25"),
            (ApartX, "2.95"),
            (ApartY, "2.95"),
            (ExposedX, "1.7"),
            (ExposedY, "1.7"),
        ],
        // 0603, EIA-481 1608 metric.
        Style::Chip => &[
            (BodyX, "1.5-1.7"),
            (BodyY, "0.7-0.9"),
            (LeadLength, "0.2-0.5"),
            (PadLength, "0.8"),
            (PadWidth, "0.95"),
            (ApartX, "1.6"),
        ],
        // SMA, JEDEC DO-214 AC.
        Style::Folded => &[
            (BodyX, "4.0-4.6"),
            (BodyY, "2.4-2.8"),
            (SpanX, "4.8-5.28"),
            (LeadLength, "0.76-1.52"),
            (LeadWidth, "1.25-1.65"),
            (PadLength, "2.5"),
            (PadWidth, "1.8"),
            (ApartX, "4"),
        ],
        // SOD-80, JEDEC DO-213 AA.
        Style::Melf => &[
            (BodyX, "3.3-3.7"),
            (BodyY, "1.4-1.6"),
            (LeadLength, "0.41-0.55"),
            (PadLength, "1.25"),
            (PadWidth, "1.6"),
            (ApartX, "3.4"),
        ],
        // SOT-563, JEITA SC-107.
        Style::FlatLead => &[
            (Left, "3"),
            (Right, "3"),
            (Pitch, "0.5"),
            (BodyX, "1.2"),
            (BodyY, "1.6"),
            (SpanX, "1.5-1.7"),
            (LeadLength, "0.1-0.3"),
            (LeadWidth, "0.17-0.27"),
            (PadLength, "0.45"),
            (PadWidth, "0.3"),
            (ApartX, "1.35"),
            (ExposedX, "0.6"),
            (ExposedY, "1"),
        ],
        Style::Balls => &[
            (Columns, "8"),
            (Rows, "8"),
            (Pitch, "0.8"),
            (BodyX, "7"),
            (BodyY, "7"),
            (LeadWidth, "0.45-0.55"),
            (PadWidth, "0.4"),
        ],
        Style::Lands => &[
            (Columns, "6"),
            (Rows, "6"),
            (Pitch, "0.65"),
            (BodyX, "4.5"),
            (BodyY, "4.5"),
            (LeadWidth, "0.35"),
            (PadWidth, "0.4"),
        ],
        // Square pins of 0.64 mm, over their corners.
        Style::Holes => &[
            (Columns, "2"),
            (Rows, "5"),
            (ColumnPitch, "2.54"),
            (Pitch, "2.54"),
            (LeadWidth, "0.91"),
            (PadWidth, "1.7"),
        ],
        Style::Drawn => &[(BodyX, "2"), (BodyY, "2"), (ExposedX, "0.8"), (ExposedY, "0.8")],
    }
}
