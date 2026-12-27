//! Whether two boards are the same, exactly or apart from what a file cannot keep.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_edit::{Groups, Item};
use ecad_model::*;

/// Panics at the first item of a list that is not the same.
fn same_list<T: PartialEq + std::fmt::Debug>(what: &str, a: &Arc<Vec<T>>, b: &Arc<Vec<T>>) {
    if Arc::ptr_eq(a, b) {
        return;
    }
    assert_eq!(a.len(), b.len(), "{what}");
    for (n, (a, b)) in a.iter().zip(&**b).enumerate() {
        assert!(a == b, "{what} {n}\n{a:?}\n{b:?}");
    }
}

pub fn assert_same(a: &Board, b: &Board) {
    same_list("track", &a.tracks, &b.tracks);
    same_list("via", &a.vias, &b.vias);
    same_list("zone", &a.zones, &b.zones);
    same_list("footprint", &a.footprints, &b.footprints);
    same_list("shape", &a.shapes, &b.shapes);
    same_list("text", &a.texts, &b.texts);
    assert_eq!(a.dimensions, b.dimensions);
    same_list("net", &a.nets, &b.nets);
    same_list("group", &a.groups, &b.groups);
    same_list("copy", &a.made, &b.made);
    assert_eq!((&a.locked, &a.free_texts), (&b.locked, &b.free_texts));
}

/// Angles are kept to about ten digits in a file, and places to a nanometre each time they are turned.
const NEAR: Nm = 3;

/// What is different between a board that was read from a file and the one it was written from, apart from
/// the numbers and names of things and rounding.
pub fn difference_but_names(read: &Board, made: &Board) -> Option<String> {
    // An area without a name gets one in the file when it is grouped.
    let mut read = read.clone();
    for zone in Arc::make_mut(&mut read.zones) {
        if made.zones.iter().all(|z| z.uuid != zone.uuid) {
            Arc::make_mut(zone).uuid = 0;
        }
    }
    let (a, b) = (plain(&read), plain(made));
    macro_rules! compare {
        ($list:ident) => {
            if let Some(at) = unmatched(a.$list, b.$list) {
                return Some(format!("{}: {at}", stringify!($list)));
            }
        };
    }
    compare!(tracks);
    compare!(vias);
    compare!(zones);
    compare!(footprints);
    compare!(shapes);
    compare!(texts);
    compare!(dimensions);
    compare!(groups);
    None
}

pub fn assert_same_but_names(read: &Board, made: &Board) {
    if let Some(at) = difference_but_names(read, made) {
        panic!("{at}");
    }
}

/// The first item that has no partner in the other list. Files have their own order.
fn unmatched(read: Vec<String>, made: Vec<String>) -> Option<String> {
    let mut left: HashMap<&str, usize> = HashMap::new();
    made.iter().for_each(|m| *left.entry(m).or_default() += 1);
    let mut others = Vec::new();
    for r in &read {
        match left.get_mut(&**r).filter(|n| **n > 0) {
            Some(n) => *n -= 1,
            None => others.push(r),
        }
    }
    let mut left: Vec<&str> = left.into_iter().flat_map(|(m, n)| std::iter::repeat_n(m, n)).collect();
    for r in others {
        match left.iter().position(|m| near(r, m)) {
            Some(n) => drop(left.swap_remove(n)),
            None => {
                let alike = |m: &&&str| m.bytes().zip(r.bytes()).filter(|(a, b)| a == b).count();
                return Some(format!(
                    "\nread {r}\nmade {}",
                    left.iter().max_by_key(alike).unwrap_or(&"nothing")
                ));
            }
        }
    }
    left.first().map(|m| format!("\nread nothing\nmade {m}"))
}

/// Lines from left to right and boxes one way round from their first corner, as a dimension, table or text box may
/// come back the other way round.
fn settled(s: &Shape) -> Shape {
    let mut s = Shape {
        src: None,
        net: NetId::NONE,
        ..s.clone()
    };
    // Not by x alone, as the ends of an upright line may be a nanometre apart in x.
    let place = |p: &Point| 3 * p.x + 7 * p.y;
    match &mut s.kind {
        ShapeKind::Line { start, end } if place(start) > place(end) => std::mem::swap(start, end),
        ShapeKind::Polygon(rings) if rings.len() == 1 && rings[0].len() == 4 => {
            let ring = &mut rings[0];
            let (across, up) = (ring[1] - ring[0], ring[3] - ring[0]);
            if (across.x as f64 * up.y as f64) < across.y as f64 * up.x as f64 {
                ring.reverse();
            }
            let first = (0..4).min_by_key(|&n| place(&ring[n])).unwrap_or(0);
            ring.rotate_left(first);
        }
        _ => {}
    }
    s
}

/// Every item as words.
struct Plain {
    tracks: Vec<String>,
    vias: Vec<String>,
    zones: Vec<String>,
    footprints: Vec<String>,
    shapes: Vec<String>,
    texts: Vec<String>,
    dimensions: Vec<String>,
    groups: Vec<String>,
}

fn plain(b: &Board) -> Plain {
    fn words<T: std::fmt::Debug>(items: impl Iterator<Item = T>) -> Vec<String> {
        items.map(|i| format!("{i:?}")).collect()
    }
    let net = |n: NetId| b.nets[n.0 as usize].name.clone();
    let locked = |src: Source| src.is_some_and(|n| b.locked.contains(&n));
    Plain {
        tracks: words(b.tracks.iter().map(|t| {
            (
                net(t.net),
                Track {
                    src: None,
                    net: NetId::NONE,
                    ..*t
                },
            )
        })),
        vias: words(b.vias.iter().map(|v| {
            (
                net(v.net),
                Via {
                    src: None,
                    net: NetId::NONE,
                    pads: LayerSet(0),
                    others: b.copper().map(|l| ([l].into_iter().collect(), v.size_on(l))).collect(),
                    ..v.clone()
                },
            )
        })),
        zones: words(b.zones.iter().map(|z| (net(z.net), without_numbers(z)))),
        footprints: words(b.footprints.iter().map(|f| part_words(b, f))),
        shapes: words(b.shapes.iter().map(|s| (net(s.net), locked(s.src), settled(s)))),
        texts: words(b.texts.iter().map(|t| (locked(t.src), Text { src: None, ..t.clone() }))),
        dimensions: words(b.dimensions.values().map(|d| {
            let text = d.text.clone().map(|text| Text { src: None, ..text });
            Dimension { text, ..d.clone() }
        })),
        groups: words(b.groups.iter().map(|g| (&g.name, g.locked, g.has_more, members(b, g)))),
    }
}

/// What is in a group and in the groups in it, in words that do not depend on numbers.
fn members(b: &Board, group: &Group) -> Vec<String> {
    let groups = Groups::on(b);
    let word = |i: Item| match i {
        Item::Footprint(n) => b.footprints[n as usize].reference().to_owned(),
        Item::Track(n) => format!("track {}", b.tracks[n as usize].width),
        Item::Via(n) => format!("via {}", b.vias[n as usize].size),
        other => format!("{other:?}").split('(').next().unwrap_or_default().to_owned(),
    };
    let inner = group.members.iter().filter(|m| groups.get(**m).is_some());
    let mut words: Vec<String> = groups.items(group.src.unwrap()).into_iter().map(word).collect();
    words.extend(inner.map(|_| "group".to_owned()));
    words.sort_unstable();
    words
}

/// The copper of a zone that is put on another layer may come back in another order.
fn without_numbers(z: &Zone) -> Zone {
    let mut fills = z.fills.clone();
    fills.sort_by_cached_key(|fill| format!("{fill:?}"));
    Zone {
        src: None,
        net: NetId::NONE,
        fills,
        ..z.clone()
    }
}

fn part_words(b: &Board, f: &Footprint) -> (Footprint, Vec<Arc<str>>, Vec<bool>) {
    let net = |n: NetId| b.nets[n.0 as usize].name.clone();
    // Those of a footprint from a library are in its order in the file.
    let mut f = f.clone();
    f.properties.sort_by(|a, b| a.name.cmp(&b.name));
    let nets = f
        .pads
        .iter()
        .map(|p| net(p.net))
        .chain(f.zones.iter().map(|z| net(z.net)))
        .collect();
    let texts = f
        .properties
        .iter()
        .filter_map(|p| p.text.as_ref())
        .chain(&f.texts)
        .chain(&f.private.texts);
    let marks = |t: &Text| {
        t.src
            .map_or([false; 2], |n| [b.locked.contains(&n), b.free_texts.contains(&n)])
    };
    let marks: Vec<bool> = texts.flat_map(marks).collect();
    // Whether a ring is needed on a layer depends on what is joined there.
    let copper: LayerSet = b.copper().collect();
    (f.src, f.uuid, f.template) = (None, "".into(), None);
    f.pads.iter_mut().for_each(|p| {
        (p.src, p.net) = (None, NetId::NONE);
        p.others = b.copper().map(|l| look_on(p, l)).collect();
        if p.kind == PadKind::Through {
            p.layers.0 &= !copper.0;
        }
        without_sources(&mut p.shape);
    });
    f.shapes.iter_mut().chain(&mut f.private.shapes).for_each(|s| {
        *s = Shape {
            net: s.net,
            ..settled(s)
        }
    });
    f.texts
        .iter_mut()
        .chain(&mut f.private.texts)
        .for_each(|t| t.src = None);
    f.properties
        .iter_mut()
        .filter_map(|p| p.text.as_mut())
        .for_each(|t| t.src = None);
    for z in &mut f.zones {
        // One in a copied part gets its own only when it is saved.
        *z = Arc::new(Zone {
            uuid: 0,
            ..without_numbers(z)
        });
    }
    (f, nets, marks)
}

/// What a pad looks like on a layer, as other layers may be said to look the same in more than one way.
fn look_on(p: &Pad, layer: LayerId) -> PadLook {
    let p = p.on(layer);
    let mut shape = p.shape.clone();
    without_sources(&mut shape);
    PadLook {
        layers: [layer].into_iter().collect(),
        shape,
        size: p.size,
        offset: p.offset,
    }
}

fn without_sources(shape: &mut PadShape) {
    if let PadShape::Custom { parts, .. } = shape {
        parts.iter_mut().for_each(|s| s.src = None);
    }
}

/// Whether two items in words differ only in the last digits of their numbers.
fn near(a: &str, b: &str) -> bool {
    let split = |s: &str| {
        let digit = |c: char| c.is_ascii_digit() || matches!(c, '-' | '.');
        let numbers: Vec<f64> = s.split(|c| !digit(c)).filter_map(|n| n.parse().ok()).collect();
        let rest: String = s.chars().filter(|&c| !digit(c)).collect();
        (numbers, rest)
    };
    let ((a, rest), (b, other)) = (split(a), split(b));
    // Lengths are whole and angles are not, but both may be off by a little.
    rest == other && a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() <= NEAR as f64)
}
