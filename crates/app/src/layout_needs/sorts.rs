//! The sorts of needs that can be added by hand: what each is called, and which boxes it has.

use ecad_actions::needs::Sort;

/// A box: its name, and what stands in it while it is empty.
type Named = (&'static str, &'static str);

pub(super) struct Boxes {
    pub name: &'static str,
    /// The names of parts or pins.
    pub first: Named,
    /// Whether that box takes several names, with spaces between them.
    pub takes_many: bool,
    /// Another name, in a box of its own.
    pub second: Option<Named>,
    pub length: Option<Named>,
    /// Said when a name is missing.
    pub missing: &'static str,
}

impl Boxes {
    pub fn of(sort: Sort) -> Self {
        let many = |name, first, missing| Self {
            name,
            first,
            takes_many: true,
            second: None,
            length: None,
            missing,
        };
        let one = |name, missing| Self {
            takes_many: false,
            ..many(name, ("Part", "J1"), missing)
        };
        match sort {
            Sort::Near => Self {
                first: ("Part", "C4"),
                second: Some(("Close to pin", "U1.6")),
                length: Some(("At most", "As close as possible")),
                ..one("Close to a pin", "Enter a part and a pin, such as C4 and U1.6.")
            },
            Sort::Loop => many(
                "Small current loop",
                ("Pins", "C4.1 U1.6 U1.7 C4.2"),
                "Enter the pins of the loop, in the order of the current.",
            ),
            Sort::Order => many(
                "Pins in order",
                ("Pins", "J1.2 D1.1 U1.4"),
                "Enter the pins, in the order of the signal.",
            ),
            Sort::Together => many(
                "Parts close together",
                ("Parts", "U1 L1 C4"),
                "Enter the parts, the main one first.",
            ),
            Sort::Edge => one("At the board edge", "Enter a part, such as J1."),
            Sort::Apart => Self {
                first: ("Part", "L1"),
                second: Some(("Away from", "All other parts")),
                length: Some(("At least", "5")),
                ..one("Kept apart", "Enter a part, such as L1.")
            },
            Sort::SameSide => many(
                "On the same side",
                ("Parts", "U1 C4 C5"),
                "Enter two parts or more, such as U1 C4.",
            ),
            Sort::Within => Self {
                second: Some(("Corners", "10 10 40 25")),
                ..many(
                    "In a room",
                    ("Parts", "U1 L1 C4"),
                    "Enter the parts and two corners, such as 10 10 40 25.",
                )
            },
        }
    }
}
