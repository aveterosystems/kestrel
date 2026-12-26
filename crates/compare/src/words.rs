//! How a change is said: each item is described as a few fields, and the fields that differ are named.

use std::borrow::Cow;

use ecad_model::{Board, LayerId, LayerSet, NetId, Nm, Point, to_mm};

/// One thing about an item that can change.
pub(crate) enum Field {
    /// Said as `name before to now`.
    Value(Cow<'static, str>, String),
    /// Where it is: said as how far it moved, from one point of it, or as its shape when that stayed.
    Place { at: Point, all: String },
}

/// What differs between the fields of two versions of an item, in a few words, such as `value 10k to 4k7, moved
/// 1.27 mm`. Empty when nothing does.
pub(crate) fn what_changed(before: &[Field], now: &[Field]) -> String {
    let said: Vec<String> = before
        .iter()
        .zip(now)
        .filter_map(|pair| match pair {
            (Field::Value(name, was), Field::Value(_, is)) if was != is => Some(format!("{name} {was} to {is}")),
            (Field::Place { at: a, .. }, Field::Place { at: b, .. }) if a != b => {
                Some(format!("moved {}", length(a.distance(*b).round() as Nm)))
            }
            (Field::Place { all: a, .. }, Field::Place { all: b, .. }) if a != b => Some("reshaped".to_owned()),
            _ => None,
        })
        .collect();
    let mut sentence = said.join(", ");
    if let Some(first) = sentence.get(..1) {
        sentence = first.to_uppercase() + &sentence[1..];
    }
    sentence
}

/// All the fields in one line, which is what an item without a uuid is known by.
pub(crate) fn key(fields: &[Field]) -> String {
    let each = fields.iter().map(|f| match f {
        Field::Value(_, v) => v.as_str(),
        Field::Place { all, .. } => all.as_str(),
    });
    format!("~{}", each.collect::<Vec<_>>().join("|"))
}

/// In millimetres, without trailing zeros.
pub(crate) fn length(nm: Nm) -> String {
    let text = format!("{:.4}", to_mm(nm));
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} mm")
}

pub(crate) fn net(board: &Board, net: NetId) -> String {
    let name = board.nets.get(net.0 as usize).map_or("", |n| &n.name);
    if name.is_empty() {
        "no net".to_owned()
    } else {
        ecad_nets::unescape(name)
    }
}

pub(crate) fn layer(board: &Board, layer: LayerId) -> String {
    board
        .layers
        .get(layer.0 as usize)
        .map_or_else(|| format!("layer {}", layer.0), |l| l.name.to_string())
}

pub(crate) fn layers(board: &Board, set: LayerSet) -> String {
    set.iter().map(|l| layer(board, l)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_differs_is_said() {
        let before = [
            Field::Value("value".into(), "10k".into()),
            Field::Value("width".into(), length(250_000)),
            Field::Place {
                at: Point::new(0, 0),
                all: "a".into(),
            },
        ];
        let now = [
            Field::Value("value".into(), "4k7".into()),
            Field::Value("width".into(), length(250_000)),
            Field::Place {
                at: Point::new(3_000_000, 4_000_000),
                all: "b".into(),
            },
        ];
        assert_eq!(what_changed(&before, &now), "Value 10k to 4k7, moved 5 mm");
        assert_eq!(what_changed(&before, &before), "");
        assert_eq!(length(1_270_000), "1.27 mm");
    }
}
