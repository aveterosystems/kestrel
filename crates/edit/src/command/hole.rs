//! Mounting holes, made as the footprints of KiCad's `MountingHole` library are, which come from
//! `mounting_hardware/mounting_hole` of the KiCad footprint generator: a ring on the comments layer as wide as the
//! head of the screw, a courtyard a quarter of a millimetre outside it, and the reference above.

use std::sync::Arc;

use ecad_model::*;

use super::references::next_reference;
use super::{Error, New};

/// A hole for a screw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MountingHole {
    /// Of the hole.
    pub drill: Nm,
    pub kind: HoleKind,
}

/// How the hole is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoleKind {
    /// A bare hole, which joins nothing.
    #[default]
    Unplated,
    /// Copper on the wall of the hole, and no more.
    Plated,
    /// Copper on the wall and a ring round it on every copper layer, twice as wide as the hole, for the screw to
    /// join to ground.
    PlatedWithRing,
}

impl MountingHole {
    /// The common sizes, by the screw they take, with the holes of KiCad's library.
    pub const COMMON: [(&str, Nm); 4] = [
        ("M2", 2_200_000),
        ("M2.5", 2_700_000),
        ("M3", 3_200_000),
        ("M4", 4_300_000),
    ];

    /// What KiCad's library calls it, such as `MountingHole_3.2mm_M3_Pad`.
    pub fn name(&self) -> String {
        let screw = Self::COMMON.iter().find(|(_, drill)| *drill == self.drill);
        let screw = screw.map_or(String::new(), |(name, _)| format!("_{name}"));
        let pad = match self.kind {
            HoleKind::Unplated => "",
            HoleKind::Plated => "_Plated",
            HoleKind::PlatedWithRing => "_Pad",
        };
        format!("MountingHole_{}mm{screw}{pad}", to_mm(self.drill))
    }
}

/// The largest hole, so the ring round it stays on a board.
const LARGEST: Nm = 100 * MM;

impl New {
    /// A mounting hole at a place on the top, with the next free reference that starts with H.
    pub fn mounting_hole(board: &Board, hole: MountingHole, at: Point) -> Result<Self, Error> {
        if !(MM / 10..=LARGEST).contains(&hole.drill) {
            return Err(Error::Unfit("The hole diameter must be 0.1 to 100 mm."));
        }
        // The head of the screw is twice as wide as the hole, so the hole's width is the radius of its ring.
        let head = hole.drill;
        let look = PadLook {
            library: "MountingHole",
            name: hole.name(),
            about: format!("Mounting Hole {}mm", to_mm(hole.drill)),
            letters: "H",
            words_at: [-(head + MM * 95 / 100), head + MM * 95 / 100, 0],
            rings: [(head, MM * 15 / 100, "Cmts.User"), (head + MM / 4, MM / 20, "F.CrtYd")],
        };
        Ok(Self::Footprint(Arc::new(look.part(board, pad(board, hole), at))))
    }
}

/// How a part that is one pad is called and drawn.
pub(super) struct PadLook {
    pub library: &'static str,
    pub name: String,
    pub about: String,
    /// What its reference starts with.
    pub letters: &'static str,
    /// How far down from the middle its reference, its name and the reference on the fabrication layer are.
    pub words_at: [Nm; 3],
    /// Radius, line width and layer.
    pub rings: [(Nm, Nm, &'static str); 2],
}

impl PadLook {
    /// The part on the top, with the next free reference. It is in no parts list, as there is nothing to buy.
    pub fn part(&self, board: &Board, pad: Pad, at: Point) -> Footprint {
        let reference = next_reference(board, self.letters);
        let name = &self.name;
        let [reference_at, name_at, inner_at] = self.words_at;
        let words_at = |words: &str, y: Nm, on: &str| board.layer(on).map(|on| text(words, Point::new(0, y), on));
        // A board without one of these layers goes without what is drawn on it.
        let ring = |&(radius, width, on): &(Nm, Nm, &str)| Some(circle(radius, width, board.layer(on)?));
        Footprint {
            library: format!("{}:{name}", self.library).into(),
            uuid: Arc::default(),
            place: Placement { at, angle: 0.0 },
            side: Side::Top,
            properties: vec![
                property("Reference", &reference, words_at(&reference, reference_at, "F.SilkS")),
                property("Value", name, words_at(name, name_at, "F.Fab")),
            ],
            description: Some(self.about.as_str().into()),
            flags: FootprintFlags {
                not_in_bom: true,
                not_in_positions: true,
                ..FootprintFlags::default()
            },
            pads: vec![pad],
            shapes: self.rings.iter().filter_map(ring).collect(),
            texts: words_at("${REFERENCE}", inner_at, "F.Fab").into_iter().collect(),
            ..Footprint::default()
        }
    }
}

fn pad(board: &Board, hole: MountingHole) -> Pad {
    let drill = hole.drill;
    let (kind, number, size) = match hole.kind {
        HoleKind::Unplated => (PadKind::Unplated, "", drill),
        HoleKind::Plated => (PadKind::Through, "1", drill),
        HoleKind::PlatedWithRing => (PadKind::Through, "1", 2 * drill),
    };
    let masks = ["F.Mask", "B.Mask"].into_iter().filter_map(|name| board.layer(name));
    Pad {
        number: number.into(),
        kind,
        shape: PadShape::Circle,
        at: Point::ZERO,
        angle: 0.0,
        size: (size, size),
        offset: Point::ZERO,
        drill: Some((drill, drill)),
        layers: board.copper().chain(masks).collect(),
        net: NetId::NONE,
        ..Pad::default()
    }
}

fn circle(radius: Nm, width: Nm, layer: LayerId) -> Shape {
    Shape {
        kind: ShapeKind::Circle {
            centre: Point::ZERO,
            radius,
        },
        width,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer,
        net: NetId::NONE,
        src: None,
    }
}

fn property(name: &str, value: &str, text: Option<Text>) -> Property {
    Property {
        name: name.into(),
        value: value.into(),
        text,
    }
}

/// Letters 1 mm high with strokes of 0.15 mm, as the library has them.
fn text(words: &str, at: Point, layer: LayerId) -> Text {
    Text {
        text: words.into(),
        at,
        angle: 0.0,
        style: TextStyle {
            size: (MM, MM),
            thickness: Some(MM * 15 / 100),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        layer,
        knockout: false,
        outlines: None,
        visible: true,
        room: None,
        src: None,
    }
}
