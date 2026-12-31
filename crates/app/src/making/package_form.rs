//! What the window asks of a package, by its kind, and the package that the answers make.

use std::collections::BTreeMap;

use ecad_make::footprint::{Density, Exposed, Land, Package, Size, Style, pads_from_table};

use super::examples;

/// One thing that is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Field {
    BodyX,
    BodyY,
    Left,
    Bottom,
    Right,
    Top,
    Columns,
    Rows,
    Pitch,
    ColumnPitch,
    SpanX,
    SpanY,
    LeadLength,
    LeadWidth,
    Edge,
    Missing,
    PadLength,
    PadWidth,
    ApartX,
    ApartY,
    ExposedX,
    ExposedY,
    OffX,
    OffY,
    ViasX,
    ViasY,
    ViaHole,
    BoardEdgeX,
    BoardEdgeY,
    Pads,
    Name,
    Source,
}

/// Boxes that stand side by side, each under its name.
pub(super) type Row = Vec<(Field, &'static str)>;

/// What has been answered.
#[derive(Default)]
pub(super) struct PackageForm {
    pub style: Style,
    pub density: Density,
    /// The pads are those of a land pattern, and not worked out from the leads.
    pub by_land: bool,
    pub exposed: bool,
    pub polarised: bool,
    /// Pins through the board are counted down one row and up the other.
    pub around: bool,
    pub from_below: bool,
    /// What was typed for each kind of package. What is not there stands as in the example.
    typed: BTreeMap<(usize, Field), String>,
}

impl PackageForm {
    /// The place of the kind among all of them, which tells the boxes of one from those of another.
    pub fn kind(&self) -> usize {
        Style::ALL.iter().position(|style| *style == self.style).unwrap_or(0)
    }

    /// Goes over to another kind, which starts without a pad under the body.
    pub fn choose(&mut self, style: Style) {
        if self.style != style {
            (self.style, self.exposed) = (style, false);
        }
    }

    pub fn set(&mut self, field: Field, words: String) {
        self.typed.insert((self.kind(), field), words);
    }

    pub fn words(&self, field: Field) -> &str {
        match self.typed.get(&(self.kind(), field)) {
            Some(words) => words.trim(),
            None => examples::words(self.style, field),
        }
    }

    /// Whether the datasheet can give the pads themselves in place of the leads.
    pub fn can_have_land(&self) -> bool {
        self.style != Style::Drawn
    }

    pub fn is_by_land(&self) -> bool {
        self.by_land && self.can_have_land()
    }

    pub fn can_have_exposed(&self) -> bool {
        self.style.has_sides() || self.style == Style::Drawn
    }

    /// The boxes for body and leads, or for the pads of a land pattern.
    pub fn rows(&self) -> Vec<Row> {
        use Field::*;
        let style = self.style;
        let mut rows = vec![];
        if style.has_sides() {
            rows.push(vec![
                (Left, "Pins left"),
                (Bottom, "Bottom"),
                (Right, "Right"),
                (Top, "Top"),
            ]);
        }
        if style.has_grid() {
            rows.push(vec![(Columns, "Columns"), (Rows, "Rows")]);
        }
        if style == Style::Holes {
            rows.push(vec![(ColumnPitch, "Pitch, columns"), (Pitch, "Pitch, rows")]);
        } else if style.has_sides() || style.has_grid() {
            rows.push(vec![(Pitch, "Pitch"), (Missing, "No pin at")]);
        }
        if style != Style::Holes {
            rows.push(vec![(BodyX, "Body X"), (BodyY, "Body Y")]);
        }
        rows.extend(match (self.is_by_land(), style) {
            (true, _) => self.land_rows(),
            (false, _) => self.lead_rows(),
        });
        rows
    }

    fn land_rows(&self) -> Vec<Row> {
        use Field::*;
        match self.style {
            Style::Holes => vec![vec![(PadWidth, "Pad diameter"), (LeadWidth, "Hole diameter")]],
            style if style.has_grid() => vec![vec![(PadWidth, "Pad diameter")]],
            style if style.has_two_ends() => {
                vec![
                    vec![(PadLength, "Pad length"), (PadWidth, "Pad width")],
                    vec![(ApartX, "Between pad centres")],
                ]
            }
            _ => vec![
                vec![(PadLength, "Pad length"), (PadWidth, "Pad width")],
                vec![(ApartX, "Pad centres, X"), (ApartY, "Pad centres, Y")],
            ],
        }
    }

    fn lead_rows(&self) -> Vec<Row> {
        use Field::*;
        match self.style {
            Style::Chip | Style::Melf => vec![vec![(LeadLength, "Terminal length")]],
            Style::Folded => vec![vec![
                (SpanX, "Span"),
                (LeadLength, "Lead length"),
                (LeadWidth, "Lead width"),
            ]],
            Style::GullWing | Style::FlatLead => vec![
                vec![(SpanX, "Span X"), (SpanY, "Span Y")],
                vec![(LeadLength, "Lead length"), (LeadWidth, "Lead width")],
            ],
            Style::NoLead => vec![vec![
                (LeadLength, "Lead length"),
                (LeadWidth, "Lead width"),
                (Edge, "From body edge"),
            ]],
            Style::Balls => vec![vec![(LeadWidth, "Ball diameter")]],
            Style::Lands => vec![vec![(LeadWidth, "Land diameter")]],
            Style::Holes => vec![vec![(LeadWidth, "Pin diameter")]],
            Style::Drawn => vec![vec![(BoardEdgeX, "Board edge X"), (BoardEdgeY, "Board edge Y")]],
        }
    }

    /// The boxes for the pad under the body.
    pub fn exposed_rows(&self) -> Vec<Row> {
        use Field::*;
        if !(self.exposed && self.can_have_exposed()) {
            return vec![];
        }
        vec![
            vec![(ExposedX, "Size X"), (ExposedY, "Size Y")],
            vec![(OffX, "Offset X"), (OffY, "Offset Y")],
            vec![(ViasX, "Via columns"), (ViasY, "Via rows"), (ViaHole, "Via hole")],
        ]
    }

    /// The package that the answers describe. An error says which of them can't be read.
    pub fn package(&self) -> Result<Package, String> {
        use Field::*;
        let rows = self.rows();
        let asked = |field: Field| rows.iter().flatten().any(|(other, _)| *other == field);
        // A box that isn't on show may still hold what was typed in it before.
        let words = |field: Field| if asked(field) { self.words(field) } else { "" };
        let size = |field: Field| size(words(field));
        let count = |field: Field| count(words(field));
        let list = |field: Field| size(field).map(|size| size.into_iter().collect::<Vec<Size>>());
        let missing = words(Missing).split([',', ' ', ';']).filter(|place| !place.is_empty());
        Ok(Package {
            style: self.style,
            name: self.words(Name).to_owned(),
            source: self.words(Source).to_owned(),
            density: self.density,
            body: both(size(BodyX)?, size(BodyY)?),
            sides: [count(Left)?, count(Bottom)?, count(Right)?, count(Top)?],
            columns: count(Columns)?,
            rows: count(Rows)?,
            pitch: size(Pitch)?,
            column_pitch: size(ColumnPitch)?,
            span: self.span(size(SpanX)?, size(SpanY)?)?,
            lead_length: list(LeadLength)?,
            lead_width: list(LeadWidth)?,
            edge: size(Edge)?,
            missing: missing.map(str::to_owned).collect(),
            around: self.around && self.style == Style::Holes,
            polarised: self.polarised && self.style.has_two_ends(),
            land: match self.is_by_land() {
                true => Some(self.land(size)?),
                false => None,
            },
            exposed: self.exposed_pad()?,
            pads: match self.style {
                Style::Drawn => pads_from_table(self.words(Pads))?,
                _ => vec![],
            },
            from_below: self.from_below && self.style == Style::Drawn,
            board_edge: match self.style {
                Style::Drawn => Some([self.away(BoardEdgeX)?, self.away(BoardEdgeY)?]),
                _ => None,
            },
            ..Default::default()
        })
    }

    /// Leads on two sides only have a span one way, and the other is not asked for.
    fn span(&self, x: Option<Size>, y: Option<Size>) -> Result<Option<[Size; 2]>, String> {
        let has = |sides: [Field; 2]| sides.iter().any(|side| !matches!(self.words(*side), "" | "0"));
        let missing = |way: &str| Err(format!("Span {way} is missing."));
        match (x, y) {
            (None, None) => Ok(None),
            (None, _) if has([Field::Left, Field::Right]) => missing("X"),
            (_, None) if self.style.has_sides() && has([Field::Bottom, Field::Top]) => missing("Y"),
            _ => Ok(Some([x.or(y), y.or(x)].map(Option::unwrap_or_default))),
        }
    }

    fn land(&self, size: impl Fn(Field) -> Result<Option<Size>, String>) -> Result<Land, String> {
        use Field::*;
        let needed = |field, name: &str| match size(field)? {
            Some(size) if size.usual > 0 => Ok(size),
            _ => Err(format!("The {name} of the pads is missing.")),
        };
        let style = self.style;
        let rows = |sides: [Field; 2]| sides.iter().any(|side| !matches!(self.words(*side), "" | "0"));
        let apart = |field, is_there: bool, way: &str| match is_there {
            true => needed(field, way),
            false => Ok(Size::default()),
        };
        Ok(Land {
            width: needed(PadWidth, if style.has_grid() { "diameter" } else { "width" })?,
            length: match style.has_grid() {
                true => Size::default(),
                false => needed(PadLength, "length")?,
            },
            apart: [
                apart(
                    ApartX,
                    style.has_two_ends() || style.has_sides() && rows([Left, Right]),
                    "distance across",
                )?,
                apart(ApartY, style.has_sides() && rows([Bottom, Top]), "distance up and down")?,
            ],
        })
    }

    /// How far something is from the middle, which may be to the left or up.
    fn away(&self, field: Field) -> Result<f64, String> {
        match self.words(field).replace(',', ".").replace('−', "-") {
            words if words.is_empty() => Ok(0.),
            words => words
                .parse()
                .map_err(|_| format!("Couldn't read the offset “{words}”. Write it in mm, such as 0.1.")),
        }
    }

    fn exposed_pad(&self) -> Result<Option<Exposed>, String> {
        use Field::*;
        if self.exposed_rows().is_empty() {
            return Ok(None);
        }
        let of = |field| size(self.words(field));
        let size = both(of(ExposedX)?, of(ExposedY)?);
        Ok(Some(Exposed {
            size: size.ok_or("The size of the exposed pad is missing.")?,
            at: [self.away(OffX)?, self.away(OffY)?],
            vias: [count(self.words(ViasX))?, count(self.words(ViasY))?],
            hole: of(ViaHole)?,
        }))
    }
}

/// Nothing typed is no size.
fn size(words: &str) -> Result<Option<Size>, String> {
    match words {
        "" => Ok(None),
        words => words.parse().map(Some),
    }
}

fn both(x: Option<Size>, y: Option<Size>) -> Option<[Size; 2]> {
    Some([x?, y?])
}

fn count(words: &str) -> Result<u32, String> {
    match words {
        "" => Ok(0),
        words => words
            .parse()
            .map_err(|_| format!("Couldn't read the number “{words}”. Write a whole number.")),
    }
}
