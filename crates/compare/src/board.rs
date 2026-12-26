//! What changed on a board: each kind of item is matched by uuid, and described in fields to say what differs.

use std::sync::Arc;

use ecad_edit::Item;
use ecad_model::{Board, Footprint, Shape, ShapeKind, Source, Text, Track, TrackShape, Via, Zone};

use crate::difference::{Difference, How, Kind, Place, in_order};
pub use crate::identity::Version;
use crate::nets;
use crate::pairs::pairs;
use crate::words::{Field, key, layer, layers, length, net, what_changed};

/// Everything added, removed and changed from the earlier board to the one now.
pub fn boards(before: Version, now: Version) -> Vec<Difference> {
    let mut all = Vec::new();
    all.extend(listed::<Arc<Footprint>>(before, now, PARTS));
    all.extend(listed::<Track>(before, now, TRACKS));
    all.extend(listed::<Via>(before, now, VIAS));
    all.extend(listed::<Arc<Zone>>(before, now, AREAS));
    all.extend(listed::<Shape>(before, now, SHAPES));
    all.extend(listed::<Text>(before, now, TEXTS));
    all.extend(nets::of_boards(before.board, now.board));
    in_order(all)
}

/// How one list of a board is compared.
struct List<T: 'static> {
    kind: Kind,
    of: fn(&Board) -> &[T],
    item: fn(u32) -> Item,
    src: fn(&T) -> Source,
    /// Footprints carry their own uuid.
    own_uuid: fn(&T) -> Option<String>,
    name: fn(&Board, &T) -> String,
    fields: fn(&Board, &T) -> Vec<Field>,
}

fn listed<T>(before: Version, now: Version, list: List<T>) -> Vec<Difference> {
    let keys = |version: Version| -> Vec<String> {
        let items = (list.of)(version.board);
        let uuid = |t: &T| (list.own_uuid)(t).or_else(|| version.uuid((list.src)(t)));
        items
            .iter()
            .map(|t| uuid(t).unwrap_or_else(|| key(&(list.fields)(version.board, t))))
            .collect()
    };
    let found = pairs(keys(before), keys(now));
    let (old, new) = ((list.of)(before.board), (list.of)(now.board));
    let place = |b: Option<usize>, n: Option<usize>| Place::Board {
        before: b.map(|i| (list.item)(i as u32)),
        now: n.map(|i| (list.item)(i as u32)),
    };
    let one = |how, name: String, what: String, b, n| Difference {
        kind: list.kind,
        how,
        name,
        what,
        place: place(b, n),
    };
    let mut all = Vec::new();
    for (b, n) in found.both {
        let what = what_changed(
            &(list.fields)(before.board, &old[b]),
            &(list.fields)(now.board, &new[n]),
        );
        if !what.is_empty() {
            all.push(one(
                How::Changed,
                (list.name)(now.board, &new[n]),
                what,
                Some(b),
                Some(n),
            ));
        }
    }
    for b in found.removed {
        all.push(one(
            How::Removed,
            (list.name)(before.board, &old[b]),
            String::new(),
            Some(b),
            None,
        ));
    }
    for n in found.added {
        all.push(one(
            How::Added,
            (list.name)(now.board, &new[n]),
            String::new(),
            None,
            Some(n),
        ));
    }
    all
}

fn no_uuid<T>(_: &T) -> Option<String> {
    None
}

const PARTS: List<Arc<Footprint>> = List {
    kind: Kind::Part,
    of: |b| &b.footprints,
    item: Item::Footprint,
    src: |f| f.src,
    own_uuid: |f| (!f.uuid.is_empty()).then(|| f.uuid.to_string()),
    name: |_, f| f.reference().to_owned(),
    fields: |_, f| {
        vec![
            Field::Value("reference".into(), f.reference().to_owned()),
            Field::Value("value".into(), f.value().to_owned()),
            Field::Value("footprint".into(), f.library.to_string()),
            Field::Value("side".into(), format!("{:?}", f.side).to_lowercase()),
            Field::Value("angle".into(), format!("{}°", f.place.angle)),
            Field::Place {
                at: f.place.at,
                all: format!("{:?}", f.place.at),
            },
        ]
    },
};

const TRACKS: List<Track> = List {
    kind: Kind::Track,
    of: |b| &b.tracks,
    item: Item::Track,
    src: |t| t.src,
    own_uuid: no_uuid,
    name: |b, t| format!("Track on {}, {}", layer(b, t.layer), net(b, t.net)),
    fields: |b, t| {
        let at = match t.shape {
            TrackShape::Line { start, .. } => start,
            TrackShape::Arc(a) => a.start,
        };
        vec![
            Field::Value("net".into(), net(b, t.net)),
            Field::Value("layer".into(), layer(b, t.layer)),
            Field::Value("width".into(), length(t.width)),
            Field::Place {
                at,
                all: format!("{:?}", t.shape),
            },
        ]
    },
};

const VIAS: List<Via> = List {
    kind: Kind::Via,
    of: |b| &b.vias,
    item: Item::Via,
    src: |v| v.src,
    own_uuid: no_uuid,
    name: |b, v| format!("Via, {}", net(b, v.net)),
    fields: |b, v| {
        vec![
            Field::Value("net".into(), net(b, v.net)),
            Field::Value("size".into(), length(v.size)),
            Field::Value("hole".into(), length(v.drill)),
            Field::Value(
                "layers".into(),
                format!("{} to {}", layer(b, v.span.0), layer(b, v.span.1)),
            ),
            Field::Place {
                at: v.at,
                all: format!("{:?}", v.at),
            },
        ]
    },
};

const AREAS: List<Arc<Zone>> = List {
    kind: Kind::Area,
    of: |b| &b.zones,
    item: Item::Zone,
    src: |z| z.src,
    own_uuid: no_uuid,
    name: |b, z| match (&z.name, &z.keepout) {
        (Some(name), _) => format!("Area {name}"),
        (None, Some(_)) => "Keep-out area".to_owned(),
        (None, None) => format!("Area, {}", net(b, z.net)),
    },
    fields: |b, z| {
        let first = z.outline.first().and_then(|r| r.first()).copied().unwrap_or_default();
        vec![
            Field::Value("net".into(), net(b, z.net)),
            Field::Value("layers".into(), layers(b, z.layers)),
            Field::Value("priority".into(), z.priority.to_string()),
            Field::Value("clearance".into(), length(z.clearance)),
            Field::Value("rules".into(), format!("{:?}", z.keepout)),
            Field::Place {
                at: first,
                all: format!("{:?}", z.outline),
            },
        ]
    },
};

const SHAPES: List<Shape> = List {
    kind: Kind::Drawing,
    of: |b| &b.shapes,
    item: Item::Shape,
    src: |s| s.src,
    own_uuid: no_uuid,
    name: |b, s| format!("{} on {}", shape_name(&s.kind), layer(b, s.layer)),
    fields: |b, s| {
        let mut points = s.kind.clone();
        let mut at = None;
        points.each_point(|p| {
            at.get_or_insert(*p);
        });
        vec![
            Field::Value("layer".into(), layer(b, s.layer)),
            Field::Value("width".into(), length(s.width)),
            Field::Place {
                at: at.unwrap_or_default(),
                all: format!("{:?}", s.kind),
            },
        ]
    },
};

const TEXTS: List<Text> = List {
    kind: Kind::Drawing,
    of: |b| &b.texts,
    item: Item::Text,
    src: |t| t.src,
    own_uuid: no_uuid,
    name: |b, t| format!("Text “{}” on {}", t.text, layer(b, t.layer)),
    fields: |b, t| {
        vec![
            Field::Value("text".into(), t.text.to_string()),
            Field::Value("layer".into(), layer(b, t.layer)),
            Field::Value("angle".into(), format!("{}°", t.angle)),
            Field::Place {
                at: t.at,
                all: format!("{:?}", t.at),
            },
        ]
    },
};

fn shape_name(kind: &ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line { .. } => "Line",
        ShapeKind::Arc(_) => "Arc",
        ShapeKind::Circle { .. } => "Circle",
        ShapeKind::Rect { .. } => "Rectangle",
        ShapeKind::Polygon(_) => "Polygon",
        ShapeKind::Bezier(_) => "Curve",
    }
}
