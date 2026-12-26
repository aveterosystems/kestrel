//! Gives nets their own settings in every rule file of KiCad's demos and tests, and takes them away again.
//!
//! Run it with `cargo test --release -p ecad-check --test net_rules_corpus -- --ignored --nocapture`.

mod boards;

use std::path::{Path, PathBuf};

use boards::{corpus, draw};
use ecad_model::*;
use ecad_rules::{NetRange, NetRules, Rules};

fn rule_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => rule_files(&path, found),
            false if path.extension().is_some_and(|e| e == "kicad_dru") => found.push(path),
            false => {}
        }
    }
}

fn some_settings(own: &NetRules, layer: LayerId) -> NetRules {
    let mut settings = own.clone();
    settings.length.max = Some(mm(400.0));
    settings.clearance = NetRange {
        min: Some(mm(3.0)),
        ..NetRange::default()
    };
    settings.join = Some(PadJoin::Solid);
    settings.layers_off.insert(layer);
    settings
}

#[test]
#[ignore]
fn settings_come_and_go_and_leave_every_file_as_it_was() {
    let mut files = vec![];
    rule_files(&corpus(), &mut files);
    files.sort();
    let (mut tried, mut refused, mut alone, mut ruled) = (0, 0, 0, 0);
    for file in &files {
        let board = file.with_extension("kicad_pcb");
        let source = String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned();
        let Ok(loaded) = ecad_kicad::load_board(&board) else {
            alone += 1;
            continue;
        };
        let settings = ecad_kicad::load_settings(&board, &loaded).unwrap();
        let rules = Rules::new(&loaded.board, &settings, draw);
        assert_eq!(rules.source(), source);
        let nets = (0..loaded.board.nets.len() as u32)
            .map(NetId)
            .filter(|net| *net != NetId::NONE);
        let nets = nets.step_by((loaded.board.nets.len() / 12).max(1));
        // Those that have a rule already get its figures in our words, such as 13.3mm for 13.30mm.
        let was: Vec<(NetId, NetRules)> = nets.map(|net| (net, rules.net_rules(net))).collect();
        ruled += was.iter().filter(|(_, own)| *own != NetRules::default()).count();
        let was: Vec<_> = was
            .into_iter()
            .filter(|(_, own)| *own == NetRules::default())
            .collect();
        let layer = loaded.board.copper().last().unwrap();
        let to: Vec<_> = was.iter().map(|(net, own)| (*net, some_settings(own, layer))).collect();
        let same = rules.change_nets(&was).unwrap();
        assert_eq!(same.custom_rules, None, "{}", file.display());
        if to.is_empty() {
            alone += 1;
            continue;
        }
        let done = match rules.change_nets(&to) {
            Ok(done) => done,
            Err(why) => {
                println!("{}: {why}", file.display());
                assert!(!rules.problems().is_empty());
                refused += 1;
                continue;
            }
        };
        let changed = Board {
            custom_rules: done.custom_rules,
            ..loaded.board.clone()
        };
        let after = rules.after(&changed);
        assert_eq!(after.problems(), &[], "{}", file.display());
        for (net, settings) in &to {
            assert_eq!(after.net_rules(*net), *settings, "{}", file.display());
        }
        let back = after.change_nets(&was).unwrap().custom_rules.unwrap();
        // A file with nothing but comments has got its version, and one without a last line end that.
        let (back, source) = (back.trim_end(), source.trim_end());
        let is_same = back == source || back.strip_suffix("(version 1)").is_some_and(|b| b.trim_end() == source);
        assert!(is_same, "{}\n{back}", file.display());
        tried += 1;
    }
    println!("{ruled} nets had rules already");
    println!(
        "{} files: {tried} changed and back, {refused} refused, {alone} without a board",
        files.len()
    );
    assert!(tried > 40);
}
