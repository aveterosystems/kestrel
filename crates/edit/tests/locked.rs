//! That files say what is locked where KiCad looks for it. It opens no board that says so elsewhere.

mod common;

use common::*;
use ecad_edit::*;

/// The small board as an older or stranger file, and what is written once some of it is locked.
fn locked(change: impl Fn(String) -> String, items: Option<Vec<Item>>) -> (String, String) {
    let folder = Folder::new("locked");
    let path = folder.0.join("a.kicad_pcb");
    let text = change(std::fs::read_to_string(small()).unwrap());
    std::fs::write(&path, &text).unwrap();
    let loaded = load(&path);
    let items = items.unwrap_or_else(|| all_items(&loaded.board));
    let new = written(&loaded, &edited(&loaded, &[Command::Lock { items, locked: true }]));
    (text, new)
}

#[test]
fn old_files_have_a_word_but_a_list_in_properties() {
    let old = |text: String| text.replace("(version 20260206)", "(version 20230620)");
    let (text, new) = locked(old, Some(vec![Item::Track(0), Item::Property(0, 0)]));
    let count = |text: &str, what: &str| text.matches(what).count();
    assert_eq!(count(&new, "(locked yes)"), count(&text, "(locked yes)") + 1);
    assert_eq!(count(&new, "(segment locked"), 1);
}

#[test]
fn a_group_keeps_its_name_beside_an_old_word() {
    for start in ["(group locked \"Input\"", "(group \"Input\" locked"] {
        let folder = Folder::new("named");
        let path = folder.0.join("a.kicad_pcb");
        let text = std::fs::read_to_string(small()).unwrap();
        std::fs::write(&path, text.replace("(group \"Input\"", start)).unwrap();
        let group = &load(&path).board.groups[0];
        assert_eq!((&*group.name, group.locked), ("Input", true), "{start}");
    }
}

#[test]
fn a_dimension_still_starts_with_its_type() {
    let (_, new) = locked(|text| text, None);
    let start = new.split_once("(dimension").unwrap().1;
    let words: Vec<_> = start.split_whitespace().take(4).collect();
    assert_eq!(words, ["(type", "aligned)", "(locked", "yes)"]);
}

#[test]
fn generated_tracks_still_start_with_their_name() {
    let (_, new) = locked(|text| text.replace("(group \"Input\"", "(generated"), None);
    let start = new.split_once("(generated").unwrap().1;
    let words: Vec<_> = start.split_whitespace().step_by(2).take(2).collect();
    assert_eq!(words, ["(uuid", "(locked"]);
}

#[test]
fn a_target_is_left_as_it_is() {
    let target = "(target plus (at 1 2) (size 5) (width 0.15) (layer \"Edge.Cuts\"))";
    let with = |text: String| text.replacen("\t(dimension", &format!("\t{target}\n\t(dimension"), 1);
    let (text, new) = locked(with, None);
    assert!(text.contains(target) && new.contains(target));
}
