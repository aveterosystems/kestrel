//! USB pairs of real boards taken away and laid again as pairs, sized for 90 Ω, with KiCad's design rule check after.
//! Run it with `cargo test --release -p ecad-actions --test pairs_kicad -- --ignored --nocapture`. `PAIR_BOARD=<file>`
//! takes another board, and `PAIR_NETS=A,B` two nets of it.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
mod common;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;

use std::{path::PathBuf, time::Instant};

use common::take;
use ecad_actions::{Draft, Size, Start};
use ecad_model::*;
use ecad_rules::Rules;
use kicad_trial::{Trial, faults, new_faults};
use serde_json::json;

const BOARDS: [&str; 3] = [
    "demos/royalblue54L_feather/RoyalBlue54L-Feather.kicad_pcb",
    "demos/stickhub/StickHub.kicad_pcb",
    "demos/tiny_tapeout/tinytapeout-demo.kicad_pcb",
];

/// The pairs of USB, by the names of their nets.
fn usb(board: &Board) -> Vec<[String; 2]> {
    let settings = DesignSettings::default();
    let rules = Rules::new(board, &settings, ecad_actions::strokes_of);
    let nets = (1..board.nets.len() as u32).map(NetId);
    let name = |net: NetId| board.nets[net.0 as usize].name.to_string();
    let positive = nets.filter_map(|net| Some((net, rules.pair(net).filter(|pair| pair.is_positive)?.other)));
    let pairs = positive.map(|(net, other)| [name(net), name(other)]);
    pairs
        .filter(|[one, _]| one.to_uppercase().contains("USB") || one.ends_with("D+"))
        .collect()
}

/// The width and gap that the designers of the demos gave their pairs, in mm.
fn own_sizes(path: &std::path::Path) -> Option<[f64; 2]> {
    let sizes = [[0.125, 0.2032], [0.15, 0.15], [0.23, 0.165]];
    BOARDS
        .iter()
        .zip(sizes)
        .find(|(board, _)| path.ends_with(board))
        .map(|(_, sizes)| sizes)
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn usb_is_laid_as_pairs() {
    let paths: Vec<PathBuf> = match std::env::var_os("PAIR_BOARD") {
        Some(path) => vec![path.into()],
        None => BOARDS.map(|path| boards::corpus().join("kicad").join(path)).into(),
    };
    let mut worse = Vec::new();
    for path in paths {
        let trial = Trial::read(&path);
        let start = Start {
            board: trial.loaded.board.clone(),
            settings: trial.settings.clone(),
            ..Start::default()
        };
        let mut draft = Draft::new(start).unwrap();
        let pairs = match std::env::var("PAIR_NETS") {
            Ok(names) => vec![{
                let mut names = names.split(',').map(str::to_owned);
                [names.next().unwrap(), names.next().unwrap()]
            }],
            Err(_) => usb(draft.board()),
        };
        let nets = pairs.concat();
        let before = faults(&trial.save(draft.board(), "before"));
        let open = Size::of(draft.board()).open;
        // Those of the tracks that go would stay behind.
        let _ = take(&mut draft, "remove_teardrops", json!({}));
        let everything = std::env::var_os("PAIR_ALL").is_some();
        let all = draft.board().nets.iter().skip(1).map(|net| net.name.to_string());
        let which = if everything { all.collect() } else { nets.clone() };
        if !which.is_empty() {
            take(&mut draft, "unroute", json!({ "nets": which })).unwrap();
        }
        let mut class = json!({ "class": "USB pair", "nets": nets, "pair_ohm": 90 });
        if let Some([width, gap]) = own_sizes(&path).filter(|_| std::env::var_os("PAIR_OWN").is_some()) {
            class = json!({ "class": "USB pair", "nets": nets, "track_mm": width, "pair_track_mm": width, "pair_gap_mm": gap });
        }
        let class = take(&mut draft, "set_net_class", class);
        println!(
            "== {}: {}",
            path.display(),
            class.map_or_else(|why| why, |done| done.said)
        );
        let first = std::env::var("PAIR_ALL").is_ok_and(|how| how == "pairs");
        let calls = match everything && !first {
            true => vec![json!({})],
            false => pairs.iter().map(|pair| json!({ "nets": pair })).collect::<Vec<_>>(),
        };
        for call in calls {
            let since = Instant::now();
            let done = take(&mut draft, "route_nets", call.clone());
            match done {
                Ok(done) => println!(
                    "{:.1} s: {}\n  {}",
                    since.elapsed().as_secs_f64(),
                    done.said,
                    done.left.join("\n  ")
                ),
                Err(why) => println!("{call}: {why}"),
            }
        }
        let groups = pairs.iter().map(|pair| pair.to_vec());
        let group = std::env::var("PAIR_GROUP").ok();
        let group = group.map(|names| names.split(',').map(str::to_owned).collect());
        for nets in groups.chain(group) {
            let since = Instant::now();
            match take(&mut draft, "match_lengths", json!({ "nets": nets })) {
                Ok(done) => println!(
                    "{:.1} s: {}\n  {}",
                    since.elapsed().as_secs_f64(),
                    done.said,
                    done.left.join("\n  ")
                ),
                Err(why) => println!("{nets:?} not matched: {why}"),
            }
        }
        let after = trial.save(draft.board(), "after");
        if let Some(folder) = std::env::var_os("PAIR_KEEP") {
            std::fs::copy(&after, PathBuf::from(folder).join(path.file_name().unwrap())).unwrap();
        }
        let more = new_faults(&before, &faults(&after));
        println!(
            "open {open} before, {} after; new faults {more:?}",
            Size::of(draft.board()).open
        );
        worse.extend((!more.is_empty()).then_some(path));
    }
    assert!(worse.is_empty(), "{worse:?}");
}
