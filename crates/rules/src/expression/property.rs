//! What `A.Width`, `A.Reference` and the like are for each kind of item.
//!
//! The names and values are those KiCad 10 registers in `pcbnew/pcb_track.cpp`, `pcbnew/pad.cpp`,
//! `pcbnew/zone.cpp`, `pcbnew/footprint.cpp`, `pcbnew/pcb_shape.cpp`, `common/eda_shape.cpp` and
//! `common/eda_text.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{
    Arc3, Footprint, HAlign, NetId, Nm, Pad, PadJoin, PadShape, Point, Rect, Shape, ShapeKind, Text, TrackShape,
    VAlign, Via, Zone,
};

use super::{Value, names};
use crate::Item;
use crate::facts::Facts;

macro_rules! properties {
    ($($name:ident = $written:literal),* $(,)?) => {
        // Some are named after the word they stand for.
        #[allow(clippy::enum_variant_names)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum Property { $($name),* }

        const NAMES: &[(&str, Property)] = &[$(($written, Property::$name)),*];
    };
}

properties! {
    Type = "type",
    NetClass = "netclass",
    NetClassWithSpace = "net class",
    NetName = "netname",
    Net = "net",
    ComponentClass = "componentclass",
    ComponentClassWithSpace = "component class",
    Layer = "layer",
    LayerTop = "layer top",
    LayerBottom = "layer bottom",
    Locked = "locked",
    PositionX = "position x",
    PositionY = "position y",
    StartX = "start x",
    StartY = "start y",
    EndX = "end x",
    EndY = "end y",
    CentreX = "center x",
    CentreY = "center y",
    Orientation = "orientation",
    Width = "width",
    Height = "height",
    LineWidth = "line width",
    LineStyle = "line style",
    Radius = "radius",
    CornerRadius = "corner radius",
    Angle = "angle",
    Shape = "shape",
    Fill = "fill",
    Diameter = "diameter",
    Hole = "hole",
    ViaType = "via type",
    FrontTenting = "front tenting",
    BackTenting = "back tenting",
    FrontCovering = "front covering",
    BackCovering = "back covering",
    FrontPlugging = "front plugging",
    BackPlugging = "back plugging",
    Capping = "capping",
    Filling = "filling",
    PadType = "pad type",
    PadShape = "pad shape",
    PadNumber = "pad number",
    PinName = "pin name",
    PinType = "pin type",
    SizeX = "size x",
    SizeY = "size y",
    CornerRadiusRatio = "corner radius ratio",
    CornerRadiusSize = "corner radius size",
    RoundRadiusRatio = "round radius ratio",
    HoleShape = "hole shape",
    HoleSizeX = "hole size x",
    HoleSizeY = "hole size y",
    FabricationProperty = "fabrication property",
    ClearanceOverride = "clearance override",
    MaskMarginOverride = "soldermask margin override",
    PasteMarginOverride = "solderpaste margin override",
    PasteRatioOverride = "solderpaste margin ratio override",
    ZoneConnectionStyle = "zone connection style",
    ReliefSpokeWidth = "thermal relief spoke width",
    ReliefGap = "thermal relief gap",
    Name = "name",
    Priority = "priority",
    Clearance = "clearance",
    MinimumWidth = "minimum width",
    MinWidth = "min width",
    PadConnections = "pad connections",
    KeepOutTracks = "keep out tracks",
    KeepOutVias = "keep out vias",
    KeepOutPads = "keep out pads",
    KeepOutZoneFills = "keep out zone fills",
    KeepOutFootprints = "keep out footprints",
    Reference = "reference",
    Value = "value",
    LibraryLink = "library link",
    LibraryDescription = "library description",
    FootprintType = "footprint type",
    NotInSchematic = "not in schematic",
    NotInPositions = "exclude from position files",
    NotInParts = "exclude from bill of materials",
    DoNotPopulate = "do not populate",
    NoCourtyard = "exempt from courtyard requirement",
    Text = "text",
    Thickness = "thickness",
    Bold = "bold",
    Italic = "italic",
    Mirrored = "mirrored",
    Visible = "visible",
    Knockout = "knockout",
    HorizontalJustification = "horizontal justification",
    VerticalJustification = "vertical justification",
}

impl Property {
    /// Whether any net or net class has this name. Other properties are not looked at.
    pub fn has_any(self, name: &Value, facts: &Facts) -> bool {
        let is_name = |own: Value| own.equals(name, facts) == Some(true);
        match self {
            Self::NetName => (0..facts.board.nets.len() as u32).any(|net| is_name(Value::Net(NetId(net)))),
            Self::NetClass | Self::NetClassWithSpace => facts.has_class(|class| is_name(Value::text(class))),
            _ => true,
        }
    }
}

fn length(of: Nm) -> Value {
    Value::Number(of as f64)
}

/// A setting that an item may leave to others.
fn own(of: Option<f64>) -> Value {
    of.map_or(Value::Null, Value::Number)
}

impl Property {
    /// Small and capital letters are the same, and `_` stands for a space.
    pub fn named(written: &str) -> Option<Self> {
        let name = written.to_lowercase().replace('_', " ");
        let name = match name.as_str() {
            // What older rules call them.
            "origin x" => "start x",
            "origin y" => "start y",
            other => other,
        };
        NAMES
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, property)| *property)
    }

    /// What it is for `item`, or for the footprint around it if the item has no such thing.
    pub fn of(self, item: Item, facts: &Facts) -> Value {
        let item = item.whole();
        self.own(item, facts)
            .or_else(|| self.own(Item::Footprint(item.footprint()?), facts))
            .unwrap_or(Value::Undefined)
    }

    fn own(self, item: Item, facts: &Facts) -> Option<Value> {
        self.of_any(item, facts).or_else(|| match item {
            Item::Track(t) => (self == Self::Width).then(|| length(t.width)),
            Item::Via(v) | Item::ViaHole(v) => self.of_via(v),
            Item::Pad(_, p) | Item::PadHole(_, p) => self.of_pad(p),
            Item::Zone(z, _) => self.of_zone(z),
            Item::Shape(s, f) => self.of_shape(s, f),
            Item::Text(t, _) => self.of_text(t),
            Item::Footprint(f) => self.of_footprint(f, facts),
        })
    }

    fn of_any(self, item: Item, facts: &Facts) -> Option<Value> {
        let net = item.net(&facts.board);
        Some(match self {
            Self::Type => Value::text(names::item(item)),
            Self::Net => Value::Number(net?.0.into()),
            Self::NetName => Value::Net(net?),
            Self::NetClass | Self::NetClassWithSpace => Value::NetClass(facts.class_of(net?)),
            Self::ComponentClass | Self::ComponentClassWithSpace => {
                let footprint = match item {
                    Item::Footprint(f) => f,
                    other => other.footprint()?,
                };
                Value::ComponentClasses(facts.component_classes(footprint).to_vec())
            }
            Self::Layer => match item {
                Item::Via(_) | Item::ViaHole(_) | Item::Pad(..) | Item::PadHole(..) => return None,
                _ => Value::Layer(item.layers(&facts.board).iter().next()?),
            },
            Self::Locked => Value::from(is_locked(item)),
            Self::PositionX | Self::PositionY | Self::StartX | Self::StartY | Self::EndX | Self::EndY => {
                self.coordinate(item)?
            }
            _ => return None,
        })
    }

    fn coordinate(self, item: Item) -> Option<Value> {
        let place = item.placement();
        let (start, end) = match item {
            Item::Track(t) => match t.shape {
                TrackShape::Line { start, end } => (start, end),
                TrackShape::Arc(arc) => (arc.start, arc.end),
            },
            Item::Via(v) | Item::ViaHole(v) => (v.at, v.at),
            Item::Pad(_, p) | Item::PadHole(_, p) => (place.apply(p.at), place.apply(p.at)),
            Item::Zone(z, _) => {
                let bounds = Rect::around(z.outline.iter().flatten().copied());
                (bounds.min, bounds.min)
            }
            Item::Shape(s, _) => {
                let (start, end) = shape_ends(s)?;
                (place.apply(start), place.apply(end))
            }
            Item::Text(t, _) => (place.apply(t.at), place.apply(t.at)),
            Item::Footprint(f) => (f.place.at, f.place.at),
        };
        let has_ends = matches!(item, Item::Track(_) | Item::Shape(..));
        match self {
            Self::PositionX => Some(length(start.x)),
            Self::PositionY => Some(length(start.y)),
            Self::StartX if has_ends => Some(length(start.x)),
            Self::StartY if has_ends => Some(length(start.y)),
            Self::EndX if has_ends => Some(length(end.x)),
            Self::EndY if has_ends => Some(length(end.y)),
            _ => None,
        }
    }

    fn of_via(self, v: &Via) -> Option<Value> {
        Some(match self {
            Self::Diameter => length(v.size),
            Self::Hole => length(v.drill),
            Self::LayerTop => Value::Layer(v.span.0),
            Self::LayerBottom => Value::Layer(v.span.1),
            Self::ViaType => Value::text(names::via_kind(v.kind)),
            Self::FrontTenting => mode(v.cover.tented[0], "Tented"),
            Self::BackTenting => mode(v.cover.tented[1], "Tented"),
            Self::FrontCovering => mode(v.cover.covered[0], "Covered"),
            Self::BackCovering => mode(v.cover.covered[1], "Covered"),
            Self::FrontPlugging => mode(v.cover.plugged[0], "Plugged"),
            Self::BackPlugging => mode(v.cover.plugged[1], "Plugged"),
            Self::Capping => mode(v.cover.capped, "Capped"),
            Self::Filling => mode(v.cover.filled, "Filled"),
            _ => return None,
        })
    }

    fn of_pad(self, p: &Pad) -> Option<Value> {
        let short = p.size.0.min(p.size.1) as f64;
        let ratio = match p.shape {
            PadShape::RoundRect { ratio } | PadShape::Chamfered { round: ratio, .. } => ratio,
            _ => 0.0,
        };
        Some(match self {
            Self::PadType => Value::text(names::pad_kind(p.kind)),
            Self::PadShape => Value::text(names::pad_shape(&p.shape)),
            Self::PadNumber => Value::text_or_number(&p.number),
            Self::PinName => Value::text_or_number(p.function.as_deref().unwrap_or("")),
            Self::PinType => Value::PinType(p.pin_type.clone()),
            Self::SizeX => length(p.size.0),
            Self::SizeY => length(p.size.1),
            Self::CornerRadiusRatio | Self::RoundRadiusRatio => Value::Number(ratio),
            Self::CornerRadiusSize => Value::Number(ratio * short),
            Self::HoleShape => Value::text(match p.drill {
                Some((w, h)) if w != h => "Oblong",
                _ => "Round",
            }),
            Self::HoleSizeX => length(p.drill.map_or(0, |d| d.0)),
            Self::HoleSizeY => length(p.drill.map_or(0, |d| d.1)),
            Self::Orientation => Value::Number(p.angle),
            Self::FabricationProperty => Value::text(names::pad_use(p.used_as)),
            // The model gives a pad the margins of its footprint where it has none of its own.
            Self::ClearanceOverride => own(p.clearance.map(|c| c as f64)),
            Self::MaskMarginOverride => own(p.mask_margin.map(|c| c as f64)),
            Self::PasteMarginOverride => own(p.paste_margin.map(|c| c as f64)),
            Self::PasteRatioOverride => own(p.paste_ratio),
            Self::ReliefSpokeWidth => own(p.joining.spoke_width.map(|w| w as f64)),
            Self::ReliefGap => own(p.joining.gap.map(|w| w as f64)),
            Self::ZoneConnectionStyle => join_value(p.joining.join),
            _ => return None,
        })
    }

    fn of_zone(self, z: &Zone) -> Option<Value> {
        let keepout = z.keepout.unwrap_or_default();
        Some(match self {
            Self::Name => Value::text_or_number(z.name.as_deref().unwrap_or("")),
            Self::Priority => Value::Number(z.priority.into()),
            Self::Clearance => length(z.clearance),
            Self::MinimumWidth | Self::MinWidth => length(z.min_width),
            Self::PadConnections => Value::text(names::join(z.join)),
            Self::ReliefGap => length(z.spoke_gap),
            Self::ReliefSpokeWidth => length(z.spoke_width),
            Self::KeepOutTracks => Value::from(keepout.tracks),
            Self::KeepOutVias => Value::from(keepout.vias),
            Self::KeepOutPads => Value::from(keepout.pads),
            Self::KeepOutZoneFills => Value::from(keepout.copper),
            Self::KeepOutFootprints => Value::from(keepout.footprints),
            _ => return None,
        })
    }

    fn of_shape(self, s: &Shape, footprint: Option<&Footprint>) -> Option<Value> {
        let place = footprint.map(|f| f.place).unwrap_or_default();
        Some(match (self, &s.kind) {
            (Self::Shape, kind) => Value::text(names::shape(kind)),
            (Self::LineWidth, _) => length(s.width),
            (Self::LineStyle, _) => Value::text(names::line_style(s.style)),
            (Self::Fill, _) => Value::text(names::fill(s.fill)),
            (Self::Width, ShapeKind::Rect { a, b, .. }) => length((b.x - a.x).abs()),
            (Self::Height, ShapeKind::Rect { a, b, .. }) => length((b.y - a.y).abs()),
            (Self::CornerRadius, ShapeKind::Rect { radius, .. }) => length(*radius),
            (Self::Radius, ShapeKind::Circle { radius, .. }) => length(*radius),
            (Self::CentreX, ShapeKind::Circle { centre, .. }) => length(place.apply(*centre).x),
            (Self::CentreY, ShapeKind::Circle { centre, .. }) => length(place.apply(*centre).y),
            (Self::Radius, ShapeKind::Arc(arc)) => Value::Number(arc.sweep()?.radius.round()),
            (Self::Angle, ShapeKind::Arc(arc)) => Value::Number(-arc.sweep()?.by.to_degrees()),
            (Self::CentreX | Self::CentreY, ShapeKind::Arc(arc)) => {
                let centre = place.apply(centre_of(arc)?);
                length(if self == Self::CentreX { centre.x } else { centre.y })
            }
            _ => return None,
        })
    }

    fn of_text(self, t: &Text) -> Option<Value> {
        Some(match self {
            Self::Text => Value::text_or_number(&t.text),
            Self::Width => length(t.style.size.0),
            Self::Height => length(t.style.size.1),
            Self::Thickness => length(t.style.thickness.unwrap_or(0)),
            Self::Bold => Value::from(t.style.bold),
            Self::Italic => Value::from(t.style.italic),
            Self::Mirrored => Value::from(t.style.mirrored),
            Self::Visible => Value::from(t.visible),
            Self::Knockout => Value::from(t.knockout),
            Self::Orientation => Value::Number(t.angle),
            Self::HorizontalJustification => Value::text(match t.style.h {
                HAlign::Left => "Left",
                HAlign::Centre => "Center",
                HAlign::Right => "Right",
            }),
            Self::VerticalJustification => Value::text(match t.style.v {
                VAlign::Top => "Top",
                VAlign::Middle => "Center",
                VAlign::Bottom => "Bottom",
            }),
            _ => return None,
        })
    }

    fn of_footprint(self, f: &Footprint, facts: &Facts) -> Option<Value> {
        Some(match self {
            Self::Reference => Value::text_or_number(f.reference()),
            Self::Value => Value::text_or_number(f.value()),
            Self::LibraryLink => Value::text(&f.library),
            Self::LibraryDescription => Value::text(f.description.as_deref().unwrap_or("")),
            Self::Orientation => Value::Number(f.place.angle.rem_euclid(360.0)),
            Self::FootprintType => Value::text(match (f.flags.through_hole, f.flags.smd) {
                (true, _) => "Through hole",
                (false, true) => "SMD",
                (false, false) => "Unspecified",
            }),
            Self::NotInSchematic => Value::from(f.flags.board_only),
            Self::NotInPositions => Value::from(f.flags.not_in_positions),
            Self::NotInParts => Value::from(f.flags.not_in_bom),
            Self::DoNotPopulate => Value::from(f.flags.do_not_fit),
            Self::NoCourtyard => Value::from(facts.footprint_details(f).no_courtyard),
            Self::ClearanceOverride => own(f.clearance.map(|c| c as f64)),
            Self::ZoneConnectionStyle => join_value(f.pad_join),
            _ => return None,
        })
    }
}

fn is_locked(item: Item) -> bool {
    match item {
        Item::Track(t) => t.locked,
        Item::Via(v) | Item::ViaHole(v) => v.locked,
        Item::Zone(z, _) => z.locked,
        Item::Footprint(f) => f.locked,
        _ => item.footprint().is_some_and(|f| f.locked),
    }
}

fn shape_ends(s: &Shape) -> Option<(Point, Point)> {
    Some(match &s.kind {
        ShapeKind::Line { start, end } => (*start, *end),
        ShapeKind::Arc(arc) => (arc.start, arc.end),
        ShapeKind::Circle { centre, radius } => (*centre, *centre + Point::new(*radius, 0)),
        ShapeKind::Rect { a, b, .. } => (*a, *b),
        ShapeKind::Polygon(rings) => {
            let first = *rings.first()?.first()?;
            (first, first)
        }
        ShapeKind::Bezier(points) => (points[0], points[3]),
    })
}

fn centre_of(arc: &Arc3) -> Option<Point> {
    let sweep = arc.sweep()?;
    Some(Point::new(sweep.cx.round() as Nm, sweep.cy.round() as Nm))
}

/// What a via says of one way of closing its hole, in KiCad's words: its own setting and not the board's.
fn mode(own: Option<bool>, done: &str) -> Value {
    match own {
        None => Value::text("From board stackup"),
        Some(true) => Value::text(done),
        Some(false) => Value::text(&format!("Not {}", done.to_lowercase())),
    }
}

fn join_value(own: Option<PadJoin>) -> Value {
    Value::text(own.map_or("Inherited", names::join))
}
