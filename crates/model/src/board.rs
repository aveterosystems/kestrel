//! A printed circuit board.

use std::collections::HashSet;
use std::sync::Arc;

use crate::{Arc3, Nm, Placement, Point, Source};

/// A place in [`Board::layers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(pub u8);

/// Which layers something is on. It has room for 128, and one past those is never in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LayerSet(pub u128);

impl LayerSet {
    pub fn contains(self, l: LayerId) -> bool {
        l.0 < 128 && self.0 >> l.0 & 1 == 1
    }

    pub fn insert(&mut self, l: LayerId) {
        self.0 |= 1u128.checked_shl(l.0.into()).unwrap_or(0);
    }

    pub fn iter(self) -> impl Iterator<Item = LayerId> {
        (0..128).map(LayerId).filter(move |&l| self.contains(l))
    }
}

impl FromIterator<LayerId> for LayerSet {
    fn from_iter<T: IntoIterator<Item = LayerId>>(iter: T) -> Self {
        let mut set = Self::default();
        iter.into_iter().for_each(|l| set.insert(l));
        set
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerKind {
    Copper(CopperUse),
    Silk,
    Mask,
    Paste,
    Adhesive,
    Courtyard,
    Fab,
    /// The board's outline and cut-outs.
    Edge,
    Margin,
    /// Drawings, comments and the user's own layers.
    User,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CopperUse {
    #[default]
    Signal,
    Power,
    Mixed,
    Jumper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Top,
    Inner,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// The fixed name, such as `F.Cu`.
    pub name: Arc<str>,
    /// What the user calls it, if that differs.
    pub title: Option<Arc<str>>,
    pub kind: LayerKind,
    pub side: Side,
}

/// A place in [`Board::nets`]. Net 0 is always "no net".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetId(pub u32);

impl NetId {
    pub const NONE: Self = Self(0);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: Arc<str>,
    /// A place in [`Board::classes`]. Class 0 is always the default class.
    pub class: u32,
}

/// The widths and gaps a group of nets asks for. `None` falls back to class 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetClass {
    pub name: Arc<str>,
    pub clearance: Option<Nm>,
    pub track_width: Option<Nm>,
    pub via_size: Option<Nm>,
    pub via_drill: Option<Nm>,
    pub pair_width: Option<Nm>,
    pub pair_gap: Option<Nm>,
}

/// One sheet of the physical stack, top first.
#[derive(Clone, Debug, PartialEq)]
pub struct StackLayer {
    pub name: Arc<str>,
    pub kind: StackKind,
    pub thickness: Nm,
    pub material: Option<Arc<str>>,
    pub colour: Option<Arc<str>>,
    /// Relative dielectric constant.
    pub permittivity: Option<f64>,
    pub loss_tangent: Option<f64>,
    /// Copper surface roughness, RMS.
    pub roughness: Option<Nm>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackKind {
    Copper(LayerId),
    Core,
    Prepreg,
    /// Mask, paste and silkscreen.
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackShape {
    Line { start: Point, end: Point },
    Arc(Arc3),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    pub shape: TrackShape,
    pub width: Nm,
    pub layer: LayerId,
    pub net: NetId,
    pub locked: bool,
    pub src: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViaKind {
    Through,
    /// From one outer layer to an inner one, or between inner layers.
    Blind,
    Buried,
    Micro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Via {
    pub at: Point,
    pub size: Nm,
    pub drill: Nm,
    pub kind: ViaKind,
    /// The two copper layers it runs between, upper first.
    pub span: (LayerId, LayerId),
    /// Layers where it has a pad. Without unused pads this is less than its span.
    pub pads: LayerSet,
    pub net: NetId,
    pub locked: bool,
    pub src: Source,
}

/// Closed outlines. The first is the outside and the rest are holes.
pub type Polygon = Vec<Vec<Point>>;

#[derive(Clone, Debug, PartialEq)]
pub enum ShapeKind {
    Line {
        start: Point,
        end: Point,
    },
    Arc(Arc3),
    Circle {
        centre: Point,
        radius: Nm,
    },
    /// Two opposite corners, with rounded corners when `radius` is above zero.
    Rect {
        a: Point,
        b: Point,
        radius: Nm,
    },
    Polygon(Polygon),
    Bezier([Point; 4]),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineStyle {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Solid,
    Hatch,
    ReverseHatch,
    CrossHatch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// Zero means no stroke.
    pub width: Nm,
    pub style: LineStyle,
    pub fill: Fill,
    pub layer: LayerId,
    pub net: NetId,
    pub src: Source,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HAlign {
    Left,
    #[default]
    Centre,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// Width and height of a letter.
    pub size: (Nm, Nm),
    /// Stroke width. `None` takes the usual one for the size.
    pub thickness: Option<Nm>,
    pub bold: bool,
    pub italic: bool,
    pub mirrored: bool,
    pub h: HAlign,
    pub v: VAlign,
    /// An outline font. `None` is the built-in stroke font.
    pub face: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// As written, so `${REFERENCE}` and the like are still in it.
    pub text: Arc<str>,
    pub at: Point,
    /// On the page, whatever the footprint's own angle.
    pub angle: f64,
    pub style: TextStyle,
    pub layer: LayerId,
    /// Cut out of a filled box instead of drawn.
    pub knockout: bool,
    /// Outlines the file already worked out for an outline font.
    pub outlines: Option<Arc<Vec<Polygon>>>,
    pub visible: bool,
    pub src: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKind {
    Smd,
    Through,
    /// A hole without copper.
    Unplated,
    /// On copper and mask but with no paste, such as an edge connector.
    Edge,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PadShape {
    Circle,
    Rect,
    Oval,
    /// Corner radius as a share of the shorter side.
    RoundRect {
        ratio: f64,
    },
    /// `delta` is how much longer one side is than the other, in x and y.
    Trapezoid {
        delta: Point,
    },
    /// Cut corners, top left first and then clockwise, as a share of the shorter side.
    Chamfered {
        ratio: f64,
        round: f64,
        corners: [bool; 4],
    },
    /// An anchor (a circle, or a box when `rect`) joined with drawn shapes, all relative to the pad.
    Custom {
        rect: bool,
        parts: Vec<Shape>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub number: Arc<str>,
    pub kind: PadKind,
    pub shape: PadShape,
    /// Relative to the footprint.
    pub at: Point,
    /// On the board, whatever the footprint's own angle.
    pub angle: f64,
    pub size: (Nm, Nm),
    /// From the hole to the middle of the copper, turned with the pad.
    pub offset: Point,
    /// Width and height of the hole. They differ for a slot.
    pub drill: Option<(Nm, Nm)>,
    pub layers: LayerSet,
    pub net: NetId,
    /// The pin's name in the schematic.
    pub function: Option<Arc<str>>,
    pub mask_margin: Option<Nm>,
    pub paste_margin: Option<Nm>,
    pub paste_ratio: Option<f64>,
    pub clearance: Option<Nm>,
    pub src: Source,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model3d {
    /// As written, with its path variables.
    pub path: Arc<str>,
    pub visible: bool,
    pub opacity: f64,
    /// Millimetres.
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    /// Degrees.
    pub rotate: [f64; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: Arc<str>,
    pub value: Arc<str>,
    /// How it is drawn. `None` when the file gives it no place.
    pub text: Option<Text>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Footprint {
    /// Library and name, such as `Capacitor_SMD:C_0402_1005Metric`.
    pub library: Arc<str>,
    pub uuid: Arc<str>,
    /// Pads, shapes and texts below are relative to this. A footprint on the bottom is stored
    /// already turned over, so this is only ever a turn and a move.
    pub place: Placement,
    pub side: Side,
    pub locked: bool,
    /// Reference, value and the rest, in file order.
    pub properties: Vec<Property>,
    pub description: Option<Arc<str>>,
    /// Which symbol it belongs to: the uuids of its sheets, then of the symbol.
    pub path: Option<Arc<str>>,
    pub flags: FootprintFlags,
    pub pads: Vec<Pad>,
    pub shapes: Vec<Shape>,
    pub texts: Vec<Text>,
    /// These are where they are on the board, not in the footprint's own coordinates.
    pub zones: Vec<Arc<Zone>>,
    pub models: Vec<Model3d>,
    /// Pad numbers that are meant to touch, for net ties.
    pub net_ties: Vec<Vec<Arc<str>>>,
    pub clearance: Option<Nm>,
    pub src: Source,
}

impl Footprint {
    pub fn property(&self, name: &str) -> Option<&str> {
        self.properties.iter().find(|p| &*p.name == name).map(|p| &*p.value)
    }

    pub fn reference(&self) -> &str {
        self.property("Reference").unwrap_or("")
    }

    pub fn value(&self) -> &str {
        self.property("Value").unwrap_or("")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FootprintFlags {
    pub smd: bool,
    pub through_hole: bool,
    pub board_only: bool,
    pub not_in_bom: bool,
    pub not_in_positions: bool,
    pub do_not_fit: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadJoin {
    #[default]
    Spokes,
    Solid,
    None,
    /// Spokes on through-hole pads, solid on the rest.
    SpokesOnHoles,
}

/// What a rule area forbids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keepout {
    pub tracks: bool,
    pub vias: bool,
    pub pads: bool,
    pub copper: bool,
    pub footprints: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub name: Option<Arc<str>>,
    pub net: NetId,
    pub layers: LayerSet,
    pub outline: Polygon,
    /// Copper as the file last filled it. Each piece has no holes: cuts join them to the outside.
    pub fills: Vec<ZoneFill>,
    pub priority: u32,
    pub clearance: Nm,
    pub min_width: Nm,
    pub join: PadJoin,
    pub spoke_gap: Nm,
    pub spoke_width: Nm,
    /// `Some` makes this a rule area with no copper of its own.
    pub keepout: Option<Keepout>,
    pub teardrop: bool,
    pub locked: bool,
    pub src: Source,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ZoneFill {
    pub layer: LayerId,
    pub outline: Vec<Point>,
    /// Joined to nothing.
    pub island: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: Arc<str>,
    /// Things on the board and other groups, by their `src`.
    pub members: Vec<u32>,
    /// There is more in it than the model holds, such as an image.
    pub has_more: bool,
    /// Locked as a whole, whatever its members say.
    pub locked: bool,
    pub src: Source,
}

/// Limits for the whole board. `None` means the file does not say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    pub clearance: Option<Nm>,
    pub track_width: Option<Nm>,
    pub via_size: Option<Nm>,
    pub annular_ring: Option<Nm>,
    pub hole: Option<Nm>,
    pub hole_to_hole: Option<Nm>,
    pub hole_clearance: Option<Nm>,
    pub edge_clearance: Option<Nm>,
    pub mask_margin: Nm,
    pub mask_min_width: Nm,
    pub paste_margin: Nm,
    pub paste_ratio: f64,
}

/// Cloning shares every list, and changing one through `Arc::make_mut` copies that list alone.
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub thickness: Nm,
    pub title: Title,
    pub layers: Arc<Vec<Layer>>,
    /// Empty when the file has no physical stack.
    pub stackup: Arc<Vec<StackLayer>>,
    /// What covers bare copper, such as "ENIG", as the maker is told.
    pub finish: Option<Arc<str>>,
    pub limits: Arc<Limits>,
    pub classes: Arc<Vec<NetClass>>,
    pub nets: Arc<Vec<Net>>,
    pub tracks: Arc<Vec<Track>>,
    pub vias: Arc<Vec<Via>>,
    pub zones: Arc<Vec<Arc<Zone>>>,
    pub footprints: Arc<Vec<Arc<Footprint>>>,
    pub shapes: Arc<Vec<Shape>>,
    pub texts: Arc<Vec<Text>>,
    pub groups: Arc<Vec<Group>>,
    /// What each thing made in the app is a copy of, if of anything. It has the number [`MADE`] plus
    /// its place here as its `src`.
    pub made: Arc<Vec<Source>>,
    /// Drawings and texts that are locked, by `src`, as they have no field for it.
    pub locked: Arc<HashSet<u32>>,
    /// Texts in footprints that may turn upside down with the part, by `src`. The others stay readable.
    pub free_texts: Arc<HashSet<u32>>,
}

/// A `src` from here up is of something made in the app, see [`Board::made`].
pub const MADE: u32 = 1 << 31;

impl Board {
    /// The `src` of everything that stands on the board by itself.
    pub fn numbers(&self) -> impl Iterator<Item = u32> {
        let copper = self.tracks.iter().map(|t| t.src).chain(self.vias.iter().map(|v| v.src));
        let areas = self.zones.iter().map(|z| z.src);
        let parts = self.footprints.iter().map(|f| f.src);
        let drawn = self
            .shapes
            .iter()
            .map(|s| s.src)
            .chain(self.texts.iter().map(|t| t.src));
        copper.chain(areas).chain(parts).chain(drawn).flatten()
    }

    /// The place in the file that something is from, or was copied from.
    pub fn origin(&self, src: Source) -> Source {
        match src?.checked_sub(MADE) {
            Some(n) => *self.made.get(n as usize)?,
            None => src,
        }
    }

    pub fn layer(&self, name: &str) -> Option<LayerId> {
        self.layers
            .iter()
            .position(|l| &*l.name == name)
            .map(|i| LayerId(i as u8))
    }

    /// The layer something is on once it is turned over. One that belongs to no side is its own opposite.
    pub fn opposite(&self, layer: LayerId) -> LayerId {
        let Some(l) = self.layers.get(layer.0 as usize) else {
            return layer;
        };
        if matches!(l.kind, LayerKind::Copper(_)) {
            return LayerId(self.copper().count() as u8 - 1 - layer.0);
        }
        // shortcut: pairs among the user's own layers are not known, read their front and back types from
        // the file once a board with such a pair turns up.
        let other = match l.name.split_once('.') {
            Some(("F", kind)) => self.layer(&format!("B.{kind}")),
            Some(("B", kind)) => self.layer(&format!("F.{kind}")),
            _ => None,
        };
        other.unwrap_or(layer)
    }

    /// Whether there is anything to look at.
    pub fn is_drawn(&self) -> bool {
        !(self.footprints.is_empty() && self.tracks.is_empty() && self.shapes.is_empty() && self.zones.is_empty())
    }

    /// Copper layers from top to bottom, which is the order they have in `layers`.
    pub fn copper(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, l)| matches!(l.kind, LayerKind::Copper(_)))
            .map(|(i, _)| LayerId(i as u8))
    }

    pub fn net(&self, name: &str) -> Option<NetId> {
        self.nets.iter().position(|n| &*n.name == name).map(|i| NetId(i as u32))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub title: Arc<str>,
    pub date: Arc<str>,
    pub revision: Arc<str>,
    pub company: Arc<str>,
    pub comments: Vec<Arc<str>>,
    /// The page size as written, such as `A4`.
    pub paper: Arc<str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_is_a_snapshot() {
        let mut board = Board {
            nets: Arc::new(vec![Net::default()]),
            ..Default::default()
        };
        let before = board.clone();
        assert!(Arc::ptr_eq(&board.nets, &before.nets));
        Arc::make_mut(&mut board.nets).push(Net {
            name: "GND".into(),
            class: 0,
        });
        assert_eq!((board.nets.len(), before.nets.len()), (2, 1));
        assert!(Arc::ptr_eq(&board.tracks, &before.tracks));
    }

    #[test]
    fn layers_have_an_opposite() {
        let layer = |name: &str| Layer {
            name: name.into(),
            title: None,
            kind: if name.ends_with(".Cu") {
                LayerKind::Copper(CopperUse::Signal)
            } else {
                LayerKind::User
            },
            side: Side::Inner,
        };
        let names = "F.Cu In1.Cu In2.Cu B.Cu F.Mask B.Mask Dwgs.User F.Fab";
        let board = Board {
            layers: Arc::new(names.split(' ').map(layer).collect()),
            ..Default::default()
        };
        let opposites = (0..8).map(|n| board.opposite(LayerId(n)).0);
        assert_eq!(opposites.collect::<Vec<_>>(), [3, 2, 1, 0, 5, 4, 6, 7]);
    }

    #[test]
    fn layer_sets_hold_the_last_layer() {
        let set: LayerSet = [LayerId(0), LayerId(127)].into_iter().collect();
        assert!(set.contains(LayerId(127)) && !set.contains(LayerId(126)));
        assert_eq!(set.iter().count(), 2);
    }
}
