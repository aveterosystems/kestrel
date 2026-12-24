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

/// Lines from left to right and upright boxes from their top left corner, as a dimension, table or text box may
/// come back the other way round.
fn settled(s: &Shape) -> Shape {
    let mut s = Shape {
        src: None,
        net: NetId::NONE,
        ..s.clone()
    };
    if let ShapeKind::Line { start, end } = &mut s.kind {
        // Not by x alone, as the ends of an upright line may be a nanometre apart in x.
        if 3 * start.x + 7 * start.y > 3 * end.x + 7 * end.y {
            std::mem::swap(start, end);
        }
    }
    if let ShapeKind::Polygon(rings) = &mut s.kind
        && let [ring] = &mut rings[..]
        && ring.len() == 4
    {
        let r = Rect::around(ring.iter().copied());
        let corners = vec![r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)];
        if corners
            .iter()
            .all(|c| ring.iter().any(|r| r.distance(*c) <= NEAR as f64))
        {
            *ring = corners;
        }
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
                    ..*v
                },
            )
        })),
        zones: words(b.zones.iter().map(|z| (net(z.net), without_numbers(z)))),
        footprints: words(b.footprints.iter().map(|f| part_words(b, f))),
        shapes: words(b.shapes.iter().map(|s| (net(s.net), locked(s.src), settled(s)))),
        texts: words(b.texts.iter().map(|t| (locked(t.src), Text { src: None, ..t.clone() }))),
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
    let texts = f.properties.iter().filter_map(|p| p.text.as_ref()).chain(&f.texts);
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
        if p.kind == PadKind::Through {
            p.layers.0 &= !copper.0;
        }
        if let PadShape::Custom { parts, .. } = &mut p.shape {
            parts.iter_mut().for_each(|s| s.src = None);
        }
    });
    f.shapes.iter_mut().for_each(|s| {
        *s = Shape {
            net: s.net,
            ..settled(s)
        }
    });
    f.texts.iter_mut().for_each(|t| t.src = None);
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
