//! What became of the connections, in words.

use ecad_route::{Many, Progress};

use crate::settings::Unit;

pub(super) fn so_far(progress: Option<Progress>) -> String {
    match progress {
        None | Some(Progress::Meeting(0)) => "Routing…".into(),
        Some(Progress::Meeting(1)) => "Routing, 1 net in the way".into(),
        Some(Progress::Meeting(nets)) => format!("Routing, {nets} nets in the way"),
        Some(Progress::Shortening) => "Routing, shortening tracks".into(),
    }
}

/// Such as "Routed 41 connections: 812 mm, 23 vias." or "Routed 38 of 41 connections: 790 mm, 21 vias. 3 still open."
pub(super) fn of(many: &Many, unit: Unit) -> String {
    let done = many.wanted.saturating_sub(many.open.len());
    let (length, vias) = many.size();
    let laid = format!(
        "{} {}, {}",
        unit.show(length as f64, 0),
        unit.name(),
        counted(vias, "via")
    );
    match (many.wanted, many.open.len()) {
        (0, _) => "Nothing to route.".into(),
        (wanted, 0) => format!("Routed {}: {laid}.", counted(wanted, "connection")),
        (wanted, open) if done > 0 => format!("Routed {done} of {wanted} connections: {laid}. {open} still open."),
        (wanted, _) => format!("No room to route {}.", counted(wanted, "connection")),
    }
}

fn counted(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use ecad_model::NetId;
    use ecad_route::OpenConnection;

    use super::*;

    fn said(wanted: usize, open: usize) -> String {
        let one = OpenConnection {
            net: NetId(1),
            from: Vec::new(),
            to: Vec::new(),
        };
        let many = Many {
            wanted,
            open: vec![one; open],
            ..Many::default()
        };
        of(&many, Unit::Mm)
    }

    #[test]
    fn what_came_of_it_is_said_with_what_is_left() {
        assert_eq!(said(0, 0), "Nothing to route.");
        assert_eq!(said(1, 0), "Routed 1 connection: 0 mm, 0 vias.");
        assert_eq!(said(5, 2), "Routed 3 of 5 connections: 0 mm, 0 vias. 2 still open.");
        assert_eq!(said(2, 2), "No room to route 2 connections.");
    }
}
