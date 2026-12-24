//! Names in a text that stand for something else, such as the reference of a part.

use ecad_model::*;

/// Fills in `${...}`. Names nobody knows stay as written.
pub(crate) fn resolve(text: &str, layer: LayerId, part: Option<&Footprint>, board: &Board) -> String {
    // One variable can hold another, but a circle of them has to end.
    let mut out = text.to_owned();
    for _ in 0..8 {
        if !out.contains("${") {
            break;
        }
        let mut next = String::new();
        let mut rest = out.as_str();
        while let Some(i) = rest.find("${") {
            next.push_str(&rest[..i]);
            rest = &rest[i..];
            // Names that keep filling in more names must not fill the memory too.
            let Some(end) = rest.find('}').filter(|_| next.len() < 1 << 16) else {
                break;
            };
            let name = &rest[2..end];
            match variable(name, layer, part, board) {
                Some(v) => next.push_str(&v),
                None => next.push_str(&rest[..=end]),
            }
            rest = &rest[end + 1..];
        }
        next.push_str(rest);
        if next == out {
            break;
        }
        out = next;
    }
    out
}

fn variable(name: &str, layer: LayerId, part: Option<&Footprint>, board: &Board) -> Option<String> {
    if name == "LAYER" {
        let l = board.layers.get(layer.0 as usize)?;
        return Some(l.title.as_ref().unwrap_or(&l.name).to_string());
    }
    if let Some(found) = part.and_then(|f| of_part(name, f, board)) {
        return Some(found);
    }
    if let Some((reference, rest)) = name.split_once(':') {
        let f = board
            .footprints
            .iter()
            .find(|f| f.reference().eq_ignore_ascii_case(reference) || *f.uuid == *reference)?;
        return variable(rest, layer, Some(f), board);
    }
    let t = &board.title;
    let comment = name.strip_prefix("COMMENT").and_then(|n| n.parse::<usize>().ok());
    Some(match name {
        "TITLE" => t.title.to_string(),
        "ISSUE_DATE" => t.date.to_string(),
        "REVISION" => t.revision.to_string(),
        "COMPANY" => t.company.to_string(),
        "PAPER" => t.paper.to_string(),
        _ => t.comments.get(comment?.checked_sub(1)?)?.to_string(),
    })
}

/// What a name stands for on a part: one of its own values, or something of one of its pads.
fn of_part(name: &str, part: &Footprint, board: &Board) -> Option<String> {
    let (library, short) = part.library.split_once(':').unwrap_or(("", &part.library));
    let pad = |rest: &str| part.pads.iter().find(|p| Some(&*p.number) == rest.strip_suffix(')'));
    let net = |p: &Pad| {
        let net = board.nets.get(p.net.0 as usize);
        net.map_or("".into(), |n| n.name.to_string())
    };
    match name {
        "REFERENCE" => return Some(part.reference().to_owned()),
        "VALUE" => return Some(part.value().to_owned()),
        "FOOTPRINT_LIBRARY" => return Some(library.to_owned()),
        "FOOTPRINT_NAME" => return Some(short.to_owned()),
        _ => {}
    }
    match name.split_once('(') {
        Some(("NET_NAME", n)) => pad(n).map(net),
        Some(("SHORT_NET_NAME", n)) => pad(n).map(net).map(|n| n.rsplit('/').next().unwrap_or("").to_owned()),
        Some(("PIN_NAME", n)) => pad(n).map(|p| p.function.as_deref().unwrap_or("").to_owned()),
        _ => {
            let own = part.properties.iter().find(|p| p.name.eq_ignore_ascii_case(name));
            own.map(|p| p.value.to_string())
        }
    }
}
