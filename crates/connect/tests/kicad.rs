//! Compares every board of the corpus with what KiCad's own design rule check says.
//!
//! Needs KiCad 10 and `scripts/corpus.sh`. Run with `cargo test --release -p ecad-connect --test kicad -- --ignored`.

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use common::*;
use ecad_connect::{Connectivity, ItemId};
use ecad_model::Board;
use serde_json::Value;

/// KiCad stops a list here, or one further, which differs from run to run.
const FULL: usize = 199;

/// How many things of one kind only KiCad has, and how many only we have.
type Apart = (&'static str, usize, usize);

/// Where the two differ, and why.
#[rustfmt::skip]
const KNOWN: &[(&str, &[Apart])] = &[
    // Copper without a net on both sides, which shorts nothing.
    ("microwave.kicad_pcb", &[("shorts", 8, 0)]),
    // Vias without rings that the file joins to zones by position alone. KiCad looks for zones as
    // far as the ring would reach, even where there is none, and one reaches a second piece.
    ("issue12964.kicad_pcb", &[("missing", 0, 1)]),
    // The file says that holes do not join the zones around them, but the zones cover them.
    // Filling the zones again in KiCad makes the two agree.
    ("issue5830.kicad_pcb", &[("missing", 3, 0), ("loose vias", 6, 0)]),
    // 52 arcs with a middle that lies past an end. KiCad 10.0.0 takes the long way round for them here, and the
    // short way in its own Gerber files, as we do.
    ("issue22475.kicad_pcb", &[("shorts", 199, 0)]),
    // KiCad 10.0.0 overlooks the last pad of a net tie, which the file is there to show.
    ("issue24974.kicad_pcb", &[("shorts", 2, 0)]),
    // Pads marked as free may touch what they like. The model does not hold the mark.
    ("issue26293.kicad_pcb", &[("shorts", 0, 3)]),
    // Pads of a negative size, which count here as copper and which the checks report as impossible. One of
    // the tracks is an arc that KiCad finds loose though it starts in the middle of a via and ends on the very
    // point where another arc starts.
    ("8851_HW-U1-VCU118_REV2-0_071417.kicad_pcb", &[("loose tracks", 22, 0), ("loose vias", 3, 0)]),
    // The edges of a track and a pad meet exactly, without overlap.
    ("soldermask_track_to_pad.kicad_pcb", &[("shorts", 1, 0)]),
    // Text in copper, which is not looked at here.
    ("test_copper_graphics.kicad_pcb", &[("shorts", 2, 0)]),
    // A track 4 um long meets the ring of a via, where KiCad looks at the hole only.
    ("pcbnew/vme-wren.kicad_pcb", &[("loose tracks", 1, 0)]),
];

#[test]
#[ignore = "needs KiCad and the corpus"]
fn agrees_with_kicad() {
    let mut wrong = Vec::new();
    let mut compared = 0;
    for name in boards(&["demos", "qa/data/pcbnew"]) {
        let (Some(report), Ok(loaded)) = (report(&name), ecad_kicad::load_board(&corpus().join(&name))) else {
            println!("{name}: skipped, as one of the two cannot open it");
            continue;
        };
        compared += 1;
        let state = Connectivity::new(&loaded.board);
        let said = Said {
            report,
            items: by_uuid(&loaded),
        };
        let found: Vec<Apart> = [
            ("missing", missing(&said, &state, &loaded.board)),
            ("loose tracks", loose(&said, &state, "track_dangling")),
            ("loose vias", loose(&said, &state, "via_dangling")),
            ("shorts", shorts(&said, &state)),
        ]
        .into_iter()
        .filter(|(_, apart)| *apart != (0, 0))
        .map(|(kind, (theirs, ours))| (kind, theirs, ours))
        .collect();
        let known = KNOWN.iter().find(|(board, _)| name.ends_with(board));
        if found != known.map_or(&[][..], |(_, apart)| apart) {
            wrong.push(format!("{name}: {found:?}"));
        }
    }
    println!("{compared} boards compared");
    assert!(compared > 0 && wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A report, and which items it names.
struct Said {
    report: Value,
    items: HashMap<String, Vec<ItemId>>,
}

impl Said {
    fn list(&self, key: &str) -> &[Value] {
        self.report[key].as_array().unwrap()
    }

    fn violations(&self, kind: &str) -> impl Iterator<Item = &Value> {
        self.list("violations").iter().filter(move |v| v["type"] == kind)
    }

    /// What the items named in a violation may be. A zone is one item in KiCad and one for each
    /// filled piece here.
    fn named(&self, violation: &Value) -> Vec<&[ItemId]> {
        let items = violation["items"].as_array().unwrap().iter();
        items
            .map(|item| {
                self.items
                    .get(item["uuid"].as_str().unwrap())
                    .map_or(&[][..], Vec::as_slice)
            })
            .collect()
    }
}

/// Connections left to make, counted for each net.
fn missing(said: &Said, state: &Connectivity, board: &Board) -> (usize, usize) {
    let theirs = said.list("unconnected_items");
    let ours: Vec<_> = state.lines().collect();
    if theirs.len() >= FULL {
        return (theirs.len().saturating_sub(ours.len()), 0);
    }
    let nets_said: Vec<_> = board.nets.iter().map(|net| net.name.replace("{slash}", "/")).collect();
    let mut nets: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for missing in theirs {
        let text = missing["items"][0]["description"].as_str().unwrap();
        let net = text
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .unwrap()
            .0;
        nets.entry(net).or_default().0 += 1;
    }
    for line in &ours {
        let net = &nets_said[line.net.0 as usize];
        nets.entry(net).or_default().1 += 1;
    }
    let apart = nets.values().map(|&(a, b)| (a.saturating_sub(b), b.saturating_sub(a)));
    apart.fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
}

fn loose(said: &Said, state: &Connectivity, kind: &str) -> (usize, usize) {
    let is_via = |item: &ItemId| matches!(item, ItemId::Via(_));
    let ends = state.loose_ends().into_iter().map(|end| end.item);
    let ours: BTreeSet<_> = ends.filter(|item| is_via(item) == (kind == "via_dangling")).collect();
    let theirs: Vec<_> = said.violations(kind).take(FULL).collect();
    let hits = theirs
        .iter()
        .filter(|v| said.named(v)[0].iter().any(|item| ours.contains(item)));
    let hits = hits.count();
    let spare = if theirs.len() < FULL { ours.len() - hits } else { 0 };
    (theirs.len() - hits, spare)
}

fn shorts(said: &Said, state: &Connectivity) -> (usize, usize) {
    let ours: BTreeSet<[ItemId; 2]> = state.shorts().iter().map(|short| short.items).collect();
    let mut hit: BTreeSet<[ItemId; 2]> = BTreeSet::new();
    let mut find = |violation: &Value| {
        let [a, b] = said.named(violation)[..] else {
            return false;
        };
        let pairs = a.iter().flat_map(|&a| b.iter().map(move |&b| [a.min(b), a.max(b)]));
        let pairs: Vec<_> = pairs.filter(|pair| ours.contains(pair)).collect();
        hit.extend(&pairs);
        !pairs.is_empty()
    };
    let theirs: Vec<_> = said
        .violations("shorting_items")
        .take(FULL)
        .chain(said.violations("tracks_crossing"))
        .collect();
    let missed = theirs.iter().filter(|v| !find(v)).count();
    // Copper that touches a zone, or a pad without a net, is only too close to it in KiCad's words.
    let touching = |v: &&Value| v["description"].as_str().unwrap().contains("actual 0.0000 mm");
    said.violations("clearance").filter(touching).for_each(|v| {
        find(v);
    });
    (missed, if theirs.len() < FULL { ours.len() - hit.len() } else { 0 })
}
