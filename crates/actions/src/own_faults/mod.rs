//! What is wrong with new parts before anything stands beside them: pads, holes and lines on the board's edge that are
//! nearer to each other in the footprint itself than the board allows. Told as soon as the part comes, as the choice of
//! another footprint is cheap only then.

use std::sync::Arc;

use ecad_check::drc::{self, Finding, Kind, Limit, Progress};
use ecad_edit::MakerLimits;
use ecad_model::{Board, Footprint, LibraryFootprints, Limits, Net, NetId, Severity};
use ecad_rules::{ItemId, Rules};

use crate::words::{listed, mm};

/// Those that a footprint can break by itself, with their names in a sentence.
const KINDS: [(Kind, &str); 6] = [
    (Kind::Clearance, "clearance"),
    (Kind::HoleSize, "hole"),
    (Kind::AnnularWidth, "annular ring"),
    (Kind::HoleClearance, "hole to copper"),
    (Kind::HoleToHole, "hole to hole"),
    (Kind::EdgeClearance, "copper to edge"),
];

/// A line for each footprint that breaks the limits, of parts that stand on `board` or are to come to it.
pub(crate) fn own_faults<'a>(
    rules: &Rules,
    board: &Board,
    parts: impl IntoIterator<Item = (&'a str, Arc<Footprint>)>,
) -> Vec<String> {
    let mut kinds: Vec<(Vec<&str>, Arc<Footprint>)> = Vec::new();
    for (name, part) in parts {
        match kinds.iter_mut().find(|(_, one)| one.library == part.library) {
            Some((names, _)) => names.push(name),
            None => kinds.push((vec![name], part)),
        }
    }
    let lines = kinds.into_iter().filter_map(|(names, part)| {
        let library = part.library.clone();
        let faults = of_one(rules, board, part);
        (!faults.is_empty()).then(|| {
            format!(
                "{}: footprint {library} breaks limits by itself: {}. Take another footprint, or a maker that builds it, \
                 with a class clearance to match. Otherwise tell the user.",
                listed(names, 6),
                faults.join("; ")
            )
        })
    });
    lines.collect()
}

/// The same for footprints out of the libraries, each pin on a net of its own.
pub(crate) fn of_libraries<'a>(
    rules: &Rules,
    board: &Board,
    found: &LibraryFootprints,
    parts: impl IntoIterator<Item = (&'a str, Arc<str>)>,
) -> Vec<String> {
    let mut nets = vec![Net::default()];
    let mut joined = |footprint: &Footprint, library: Arc<str>| {
        let mut part = Footprint {
            library,
            ..footprint.clone()
        };
        for pad in &mut part.pads {
            let at = nets.iter().position(|net| net.name == pad.number).unwrap_or(nets.len());
            if at == nets.len() {
                let name = pad.number.clone();
                nets.push(Net { name, class: 0 });
            }
            pad.net = NetId(at as u32);
        }
        Arc::new(part)
    };
    let parts = parts.into_iter().filter_map(|(name, library)| {
        let footprint = found.by_name.get(&library)?.as_ref().ok()?;
        let part = joined(&footprint.as_ref().footprint, library.clone());
        Some((name, part))
    });
    let parts: Vec<_> = parts.collect();
    let board = Board {
        nets: Arc::new(nets),
        ..board.clone()
    };
    own_faults(rules, &board, parts)
}

fn of_one(rules: &Rules, board: &Board, part: Arc<Footprint>) -> Vec<String> {
    let alone = Board {
        limits: Arc::new(with_pads_apart(board)),
        footprints: Arc::new(vec![part.clone()]),
        tracks: Arc::default(),
        vias: Arc::default(),
        zones: Arc::default(),
        shapes: Arc::default(),
        texts: Arc::default(),
        groups: Arc::default(),
        ..board.clone()
    };
    let rules = rules.after(&alone);
    let faults = KINDS.iter().filter_map(|&(kind, name)| {
        let found = drc::find(&rules, kind, &Progress::default())?;
        let found = found.iter().filter(|one| one.severity > Severity::Excluded);
        let worst = found
            .clone()
            .filter_map(|one| Some((one.found?, one)))
            .min_by_key(|(least, _)| *least)?;
        Some(in_words(name, worst.1, found.count(), &part))
    });
    faults.collect()
}

/// The board's limits, with what its maker needs between pads. KiCad has no limit for that.
fn with_pads_apart(board: &Board) -> Limits {
    let mut limits = (*board.limits).clone();
    if let Some(gap) = MakerLimits::on(board).and_then(|(maker, _)| maker.pad_gap) {
        limits.clearance = limits.clearance.max(Some(gap));
    }
    limits
}

/// Such as "clearance 0.13 mm at pads 3 and 4, 0.2 mm needed, 21 places".
fn in_words(name: &str, worst: &Finding, count: usize, part: &Footprint) -> String {
    let pads = worst.items.iter().filter_map(|item| match item {
        ItemId::Pad(_, pad) => part.pads.get(*pad as usize).map(|pad| &*pad.number),
        _ => None,
    });
    let pads: Vec<&str> = pads.filter(|number| !number.is_empty()).collect();
    let mut said = format!("{name} {}", worst.found.map_or(String::new(), mm));
    if !pads.is_empty() {
        said += &format!(" at {}", pads.join(" and "));
    }
    if let Some(Limit::AtLeast(least) | Limit::AtMost(least)) = worst.wanted {
        said += &format!(", {} needed", mm(least));
    }
    if count > 1 {
        said += &format!(", {count} places");
    }
    said
}

#[cfg(test)]
mod tests {
    use ecad_edit::MAKER_LIMITS;
    use ecad_model::{mm, *};

    use super::*;

    /// Pads of 0.3 mm by 1 mm and 0.45 mm apart, two of them for one pin, and a hole of 0.2 mm in the last.
    fn footprint() -> Footprint {
        let pad = |(n, number): (i64, &str)| Pad {
            number: number.into(),
            shape: PadShape::Rect,
            at: Point::new(n * 450_000, 0),
            size: (300_000, mm(1.0)),
            layers: [LayerId(0)].into_iter().collect(),
            ..Pad::default()
        };
        let mut pads: Vec<Pad> = [(0, "1"), (1, "2"), (2, "3"), (3, "3")].map(pad).into();
        pads.push(Pad {
            kind: PadKind::Through,
            at: Point::new(0, mm(5.0)),
            size: (mm(0.6), mm(0.6)),
            drill: Some((200_000, 200_000)),
            layers: [LayerId(0), LayerId(1)].into_iter().collect(),
            ..pad((0, "9"))
        });
        Footprint {
            library: "Sensors:Fine".into(),
            pads,
            ..Footprint::default()
        }
    }

    fn told(clearance: Nm, limits: Limits) -> Vec<String> {
        let layer = |name: &str| Layer {
            name: name.into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side: Side::Inner,
        };
        let class = NetClass {
            name: "Default".into(),
            clearance: Some(clearance),
            ..NetClass::default()
        };
        let board = Board {
            layers: Arc::new(vec![layer("F.Cu"), layer("B.Cu")]),
            classes: Arc::new(vec![class]),
            limits: Arc::new(limits),
            ..Board::default()
        };
        let read = LibraryFootprint {
            footprint: footprint(),
            details: FootprintDetails::default(),
            pads: Default::default(),
            free_texts: Default::default(),
            text: "".into(),
        };
        let found = LibraryFootprints {
            by_name: [("Sensors:Fine".into(), Ok(Arc::new(read)))].into(),
            unread: vec![],
        };
        let rules = Rules::new(&board, &DesignSettings::default(), crate::strokes_of);
        let parts = ["U1", "U2"].map(|name| (name, "Sensors:Fine".into()));
        of_libraries(&rules, &board, &found, parts)
    }

    #[test]
    fn a_new_footprint_is_held_against_the_limits_alone() {
        let usual = told(mm(0.2), Limits::default());
        assert_eq!(
            usual,
            [
                "U1, U2: footprint Sensors:Fine breaks limits by itself: clearance 0.15 mm at 1 and 2, 0.2 mm \
                 needed, 2 places; hole 0.2 mm at 9, 0.3 mm needed. Take another footprint, or a maker that builds it, \
                 with a class clearance to match. Otherwise tell the user."
            ]
        );
        let jlcpcb = MAKER_LIMITS.iter().find(|one| one.name == "JLCPCB").unwrap();
        assert_eq!(
            told(mm(0.1), jlcpcb.limits()),
            [""; 0],
            "0.15 mm is what it needs between pads"
        );
        let mut closer = jlcpcb.limits();
        closer.hole = Some(250_000);
        assert!(told(mm(0.1), closer)[0].contains("itself: hole 0.2 mm"));
    }
}
