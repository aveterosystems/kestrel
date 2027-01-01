//! What is known of a package, in the words of its drawing.

use serde::{Deserialize, Serialize};

use super::{Density, Size, pads::Pad, size::one_or_two};

/// How a package meets the board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Two ends that are solder all round, as of chip resistors and ceramic capacitors.
    Chip,
    /// Two round ends.
    Melf,
    /// A moulded body with two leads folded under it, as of tantalum capacitors and SMA diodes.
    Folded,
    /// Leads bent down and out: SOT-23, SOIC, TSSOP, QFP.
    #[default]
    GullWing,
    /// Leads that come out flat at the board: SOT-563, SOD-523.
    FlatLead,
    /// Leads in the underside, up to its edges: QFN, DFN, SON, and LGA with lands along its edges.
    NoLead,
    /// Solder balls in a grid.
    Balls,
    /// Flat lands in a grid.
    Lands,
    /// Pins through the board: headers and DIP.
    Holes,
    /// The pads are those of a land pattern, each given by itself.
    Drawn,
}

impl Style {
    pub const ALL: [Self; 10] = [
        Self::GullWing,
        Self::NoLead,
        Self::Chip,
        Self::Folded,
        Self::Melf,
        Self::FlatLead,
        Self::Balls,
        Self::Lands,
        Self::Holes,
        Self::Drawn,
    ];

    /// Whether it has just two ends.
    pub fn has_two_ends(self) -> bool {
        matches!(self, Self::Chip | Self::Melf | Self::Folded)
    }

    /// Whether its leads are along the edges of the body.
    pub fn has_sides(self) -> bool {
        matches!(self, Self::GullWing | Self::FlatLead | Self::NoLead)
    }

    /// Whether its leads are in rows and columns.
    pub fn has_grid(self) -> bool {
        matches!(self, Self::Balls | Self::Lands | Self::Holes)
    }

    pub(super) fn tags(self) -> &'static str {
        match self {
            Self::Chip => "chip two-terminal SMD",
            Self::Melf => "MELF two-terminal SMD",
            Self::Folded => "moulded two-terminal SMD",
            Self::GullWing => "gullwing SMD",
            Self::FlatLead => "flat-lead SMD",
            Self::NoLead => "no-lead SMD",
            Self::Balls => "BGA SMD",
            Self::Lands => "LGA SMD",
            Self::Holes => "through-hole THT",
            Self::Drawn => "land-pattern",
        }
    }
}

/// A package from above, with x to the right and y down, and pin 1 at the top left unless `first` says otherwise.
/// Which of these are needed goes by the style.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Package {
    pub style: Style,
    /// Of the footprint. Empty for the name that KiCad's convention gives it.
    pub name: String,
    /// Where the sizes are from, such as a datasheet and its page. It goes into the description.
    pub source: String,
    pub density: Density,
    /// The body without its leads, in x and y.
    pub body: Option<[Size; 2]>,
    /// How many leads are along the left, the bottom, the right and the top, places without one included.
    pub sides: [u32; 4],
    /// Of a grid or of pins through the board.
    pub columns: u32,
    pub rows: u32,
    /// From one lead to the next along a side, or from row to row.
    pub pitch: Option<Size>,
    /// From column to column, where that isn't the pitch.
    pub column_pitch: Option<Size>,
    /// From tip to tip of the leads across the body, in x and y.
    pub span: Option<[Size; 2]>,
    /// The part of a lead that is soldered, for the left and right sides, and for the bottom and top if they differ.
    #[serde(deserialize_with = "one_or_two")]
    pub lead_length: Vec<Size>,
    /// In the same way. The diameter of balls, round lands and pins, over the corners for square ones.
    #[serde(deserialize_with = "one_or_two")]
    pub lead_width: Vec<Size>,
    /// How far leads in the underside end from the edge of the body.
    pub edge: Option<Size>,
    /// Places without a lead: `5` as counted round the body with every place, or `B2` in a grid.
    pub missing: Vec<String>,
    /// The place of pad 1, counted down the left side and on round the body. Zero and 1 are the top left.
    pub first: u32,
    pub clockwise: bool,
    /// Pins through the board are numbered down one row and up the other, as on a DIP, and not from side to side.
    pub around: bool,
    /// Pad 1 is marked as the end that matters: a cathode or a plus.
    pub polarised: bool,
    /// The pads by their sizes, from a land pattern that is dimensioned so. They are taken as they are.
    pub land: Option<Land>,
    pub exposed: Option<Exposed>,
    /// The pads one by one, from a land pattern.
    pub pads: Vec<DrawnPad>,
    /// The drawing that `pads` are from shows the package from below.
    pub from_below: bool,
    /// Of a connector that a plug goes into from the side: where the edge of the board is, straight out from the middle
    /// of the body, in x and y. One of them is 0.
    pub board_edge: Option<[f64; 2]>,
}

/// The pads of a land pattern whose drawing gives their size and how far they are apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Land {
    /// Of a pad, away from the body.
    pub length: Size,
    /// Of a pad, along the row.
    pub width: Size,
    /// From the middle of a pad to that of the one across, in x and y.
    pub apart: [Size; 2],
}

/// The pad under the body that takes the heat away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Exposed {
    pub size: [Size; 2],
    /// Its middle, in millimetres from that of the body.
    pub at: [f64; 2],
    /// Columns and rows of thermal vias. None unless asked for.
    pub vias: [u32; 2],
    /// Of the vias. Never less than the board allows.
    pub hole: Option<Size>,
}

/// One pad of a land pattern, in millimetres from the middle of the package.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DrawnPad {
    pub number: String,
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub shape: DrawnShape,
    /// How wide and high its hole is, if it has one. A hole without a pad number has no copper, as for a locating peg,
    /// unless the pad is larger.
    pub hole: [f64; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawnShape {
    /// Its corners are rounded a little, as KLC F6.3 asks for. A land pattern has square ones, but paste comes off
    /// rounded ones better.
    #[default]
    Rounded,
    Square,
    /// A circle, or an oval if its sides differ.
    Round,
}

impl Package {
    pub(super) fn needed<T: Copy>(&self, what: Option<T>, name: &str) -> Result<T, String> {
        what.ok_or_else(|| format!("{name} is missing."))
    }

    pub(super) fn pitch(&self) -> Result<f64, String> {
        let pitch = self.needed(self.pitch, "The pitch")?.usual_mm();
        match pitch > 0. {
            true => Ok(pitch),
            false => Err("The pitch must be greater than 0.".into()),
        }
    }

    /// Length or width of the leads: that of the left and right sides, and that of the bottom and top.
    pub(super) fn leads(&self, sizes: &[Size], name: &str) -> Result<[Size; 2], String> {
        match sizes {
            [] => Err(format!("{name} is missing.")),
            [both] => Ok([*both; 2]),
            [first, second, ..] => Ok([*first, *second]),
        }
    }

    /// The body in millimetres. Pins and pads tell enough where it isn't given.
    pub(super) fn body_size(&self, pads: &[Pad]) -> Result<[f64; 2], String> {
        let given = self.body.map(|body| body.map(Size::usual_mm));
        let size = match given {
            Some(size) => size,
            None if self.style == Style::Holes => {
                // A DIP has its body between the rows, and a header all round its pins.
                let across = match self.around {
                    true => self.column_pitch()? - 1.27,
                    false => f64::from(self.columns) * self.column_pitch()?,
                };
                [across, f64::from(self.rows) * self.pitch()?]
            }
            None => return Err("The size of the body is missing.".into()),
        };
        let reach = pads
            .iter()
            .flat_map(|pad| pad.at)
            .fold(0., |all: f64, at| all.max(at.abs()));
        if size.iter().any(|side| *side <= 0. || *side > 200.) || reach > 200. {
            return Err("The body and its pads must be larger than 0 and at most 200 mm.".into());
        }
        Ok(size)
    }

    /// Where the edge of the board is from above: along x or y, and how far.
    pub(super) fn board_edge(&self) -> Result<Option<(usize, f64)>, String> {
        let is_far = |out: f64| out != 0. && out.abs() <= 200.;
        match self.board_edge {
            None | Some([0., 0.]) => Ok(None),
            Some([x, 0.]) if is_far(x) => Ok(Some((0, if self.from_below { -x } else { x }))),
            Some([0., y]) if is_far(y) => Ok(Some((1, y))),
            Some(_) => Err("The board edge must be straight out from the middle of the body, such as 0, 7.2.".into()),
        }
    }

    pub(super) fn column_pitch(&self) -> Result<f64, String> {
        match self.column_pitch {
            Some(pitch) if pitch.usual > 0 => Ok(pitch.usual_mm()),
            Some(_) => Err("The pitch must be greater than 0.".into()),
            None => self.pitch(),
        }
    }

    pub(super) fn is_missing(&self, place: &str) -> bool {
        self.missing.iter().any(|missing| missing.eq_ignore_ascii_case(place))
    }

    /// What the footprint says of itself.
    pub(super) fn words(&self, name: &str) -> String {
        let from = match (self.style, &self.land) {
            (Style::Drawn, _) | (_, Some(_)) => "pads from a land pattern".to_owned(),
            (Style::Holes, _) => format!("IPC-2222 and IPC-2221 level {}", self.density.level()),
            _ => format!("IPC-7351 level {}", self.density.level()),
        };
        match self.source.trim() {
            "" => format!("{name}, {from}"),
            source => format!("{name}, {from}, {source}"),
        }
    }
}
