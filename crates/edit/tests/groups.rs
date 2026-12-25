//! Things in groups, and groups in groups: what goes together, and what the file says of it afterwards.

mod common;

use common::*;
use ecad_edit::*;
use ecad_kicad::LoadedBoard;
use ecad_model::*;

/// In the small board this track is in a group with R1.
const TRACK: Item = Item::Track(0);
const LOOSE: Item = Item::Via(0);

fn group(items: &[Item]) -> Command {
    Command::Group { items: items.to_vec() }
}

fn shift(items: &[Item]) -> Command {
    Command::Move {
        items: items.to_vec(),
        by: Point::mm(1.0, 0.0),
    }
}

/// The things in each group of a board that was read from a file.
fn saved(loaded: &LoadedBoard, board: &Board) -> Vec<Vec<Item>> {
    let folder = Folder::new("groups");
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, written(loaded, board)).unwrap();
    let again = load(&path);
    let groups = Groups::on(&again.board);
    let items = |g: &Group| groups.items(g.src.unwrap());
    again.board.groups.iter().map(items).collect()
}

#[test]
fn a_group_is_known_from_its_file() {
    let h = history();
    let groups = Groups::on(h.board());
    let input = groups.outermost(R1, None).unwrap();
    assert_eq!(&*groups.get(input).unwrap().name, "Input");
    assert_eq!(groups.items(input), [TRACK, R1]);
    assert_eq!(groups.outermost(TRACK, None), Some(input));
    assert_eq!(groups.outermost(TRACK, Some(input)), None);
    assert_eq!(groups.outermost(J1, None), None);
}

#[test]
fn groups_are_made_nested_and_taken_apart() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    let outcome = step(&mut h, group(&[R1, TRACK, LOOSE]));
    assert!(outcome.change.regrouped && !outcome.change.is_empty());
    let groups = Groups::on(h.board());
    let outer = groups.outermost(LOOSE, None).unwrap();
    assert_eq!(groups.items(outer), [TRACK, LOOSE, R1]);
    assert_eq!(groups.get(outer).unwrap().members.len(), 2);
    let inner = groups.outermost(R1, Some(outer)).unwrap();
    assert_eq!(&*groups.get(inner).unwrap().name, "Input");
    assert_eq!(saved(&loaded, h.board()), [vec![TRACK, R1], vec![TRACK, LOOSE, R1]]);

    // The same again is no other group, and one thing is none at all.
    for items in [&[R1, TRACK, LOOSE][..], &[J1]] {
        assert!(matches!(h.apply(&group(items)), Err(Error::Unfit(_))));
    }
    let ungroup = |items: &[Item]| Command::Ungroup { items: items.to_vec() };
    step(&mut h, ungroup(&[R1, TRACK, LOOSE]));
    assert_eq!(*h.board().groups, *loaded.board.groups);
    step(&mut h, ungroup(&[R1, TRACK]));
    assert!(h.board().groups.is_empty());
    assert!(!written(&loaded, h.board()).contains("(group"));
    assert!(matches!(h.apply(&ungroup(&[R1, TRACK])), Err(Error::Unfit(_))));
}

#[test]
fn a_thing_brings_the_rest_of_its_group() {
    let mut h = history();
    let input = Groups::on(h.board()).outermost(R1, None);
    step(&mut h, group(&[R1, TRACK, LOOSE]));
    let groups = Groups::on(h.board());
    let outer = groups.outermost(R1, None);
    let around = |items: &[Item], inside| groups.whole_around(items.to_vec(), inside);
    assert_eq!(around(&[J1, R1], None), [J1, R1, TRACK, LOOSE]);
    assert_eq!(around(&[R1], outer), [R1, TRACK]);
    assert_eq!(around(&[LOOSE], outer), [LOOSE]);
    assert_eq!(around(&[R1], input), [R1]);
    assert_eq!(around(&[J1], None), [J1]);
}

#[test]
fn a_group_made_inside_another_stays_in_there() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    step(&mut h, group(&[R1, TRACK, LOOSE, J1]));
    step(&mut h, group(&[LOOSE, J1]));
    let groups = Groups::on(h.board());
    let outer = groups.outermost(LOOSE, None).unwrap();
    assert_eq!(groups.items(outer), [TRACK, LOOSE, R1, J1]);
    let inner = groups.outermost(J1, Some(outer)).unwrap();
    assert_eq!(groups.items(inner), [LOOSE, J1]);
    // One taken out of there with something else leaves it.
    step(&mut h, group(&[J1, Item::Via(1)]));
    let groups = Groups::on(h.board());
    assert_eq!(groups.items(groups.outermost(J1, None).unwrap()), [Item::Via(1), J1]);
    assert_eq!(groups.items(outer), [TRACK, LOOSE, R1]);
    assert_eq!(saved(&loaded, h.board()).len(), 4);
}

#[test]
fn a_group_locked_as_a_whole_stays() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    let lock = |items: &[Item], locked| Command::Lock {
        items: items.to_vec(),
        locked,
    };
    step(&mut h, lock(&[R1, TRACK], true));
    assert!(!h.board().footprints[0].locked && R1.is_locked(h.board()));
    let text = written(&loaded, h.board());
    let line = text.split("(group \"Input\"").nth(1).unwrap();
    assert!(line.split("(members").next().unwrap().contains("(locked yes)"));
    // Alone or together, nothing in it moves, and all of it is said to be locked.
    assert_eq!(step(&mut h, shift(&[TRACK])).locked, [TRACK]);
    let outcome = step(&mut h, shift(&[R1, TRACK, LOOSE]));
    assert_eq!((outcome.locked, outcome.change.changed), (vec![TRACK, R1], vec![LOOSE]));
    step(&mut h, lock(&[R1, TRACK], false));
    assert_eq!(step(&mut h, shift(&[R1, TRACK])).change.changed, [TRACK, R1]);

    // One locked thing in it keeps the rest from being torn away.
    step(&mut h, lock(&[TRACK], true));
    assert_eq!(step(&mut h, shift(&[R1, TRACK])).locked, [TRACK, R1]);
    assert_eq!(step(&mut h, shift(&[R1])).change.changed, [R1]);
}

#[test]
fn a_copied_group_is_a_group_of_its_own() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    step(&mut h, group(&[R1, TRACK, LOOSE]));
    let copy = Command::Duplicate {
        items: vec![R1, TRACK, LOOSE],
        by: Point::mm(20.0, 0.0),
    };
    let added = step(&mut h, copy.clone()).change.added;
    let groups = Groups::on(h.board());
    let outer = groups.outermost(added[0], None).unwrap();
    assert_eq!((groups.items(outer), h.board().groups.len()), (added.clone(), 4));
    let sizes: Vec<_> = saved(&loaded, h.board()).iter().map(Vec::len).collect();
    assert_eq!(sizes, [2, 3, 2, 3]);
    // Copying part of a group makes no group.
    let part = Command::Duplicate {
        items: vec![R1],
        by: Point::mm(0.0, 9.0),
    };
    step(&mut h, part);
    assert_eq!(h.board().groups.len(), 4);
    // Of a copy that is deleted nothing is left.
    step(&mut h, Command::Delete { items: added });
    assert_eq!(h.board().groups.len(), 2);

    // Another board gets the groups as well.
    let clipboard = Clipboard::copy(h.board(), &[R1, TRACK, LOOSE]).unwrap().into();
    let mut other = History::new(load(&small()).board);
    let by = Point::ZERO;
    let added = step(&mut other, Command::Paste { clipboard, by }).change.added;
    let groups = Groups::on(other.board());
    assert_eq!(groups.items(groups.outermost(added[0], None).unwrap()), added);
}

#[test]
fn a_group_is_lined_up_and_turned_as_one_thing() {
    let mut h = history();
    let apart = |b: &Board| match b.tracks[0].shape {
        TrackShape::Line { start, .. } => start - b.footprints[0].place.at,
        TrackShape::Arc(arc) => arc.start - b.footprints[0].place.at,
    };
    let before = apart(h.board());
    let items = vec![R1, TRACK, J1];
    step(&mut h, Command::Align { items, to: Edge::Top });
    assert_eq!(apart(h.board()), before);
    let turn = Command::Rotate {
        items: vec![R1, TRACK],
        angle: 90.0,
        about: Pivot::Each,
    };
    step(&mut h, turn);
    assert_eq!(apart(h.board()), before.rotated(90.0));
}

#[test]
fn a_group_with_an_image_stays_where_it_is() {
    let folder = Folder::new("image");
    let path = folder.0.join("a.kicad_pcb");
    let uuid = "70000000-0000-4000-8000-000000000001";
    let text = std::fs::read_to_string(small()).unwrap();
    let image =
        format!("\t(image\n\t\t(at 1 1)\n\t\t(layer \"F.SilkS\")\n\t\t(uuid \"{uuid}\")\n\t)\n\t(group \"Input\"");
    let text = text.replace("\t(group \"Input\"", &image);
    let text = text.replace("(members ", &format!("(members \"{uuid}\" "));
    std::fs::write(&path, text).unwrap();
    let loaded = load(&path);
    let mut h = History::new(loaded.board.clone());
    assert!(matches!(h.apply(&shift(&[R1, TRACK])), Err(Error::Unfit(_))));
    // What is deleted from it leaves the image where it was.
    step(&mut h, Command::Delete { items: vec![R1] });
    step(&mut h, Command::Delete { items: vec![TRACK] });
    let text = written(&loaded, h.board());
    assert!(text.contains(&format!("(members \"{uuid}\")")), "{text}");
}

/// KiCad names no teardrops, and keeps a pattern of tracks that has none left.
#[test]
fn what_has_no_name_in_the_file_gets_one_in_a_group() {
    let folder = Folder::new("nameless");
    let path = folder.0.join("a.kicad_pcb");
    let text = std::fs::read_to_string(small()).unwrap();
    let start = text.find("\t(group \"Input\"").unwrap();
    let empty = "\t(generated\n\t\t(uuid \"60000000-0000-4000-8000-000000000001\")\n\t\t(members)\n\t)\n";
    let text = text[..start].replacen("\t\t(uuid \"50000000-0000-4000-8000-000000000001\")\n", "", 1) + empty + ")\n";
    std::fs::write(&path, text).unwrap();
    let loaded = load(&path);
    assert!(loaded.board.groups.len() == 1 && loaded.board.groups[0].members.is_empty());
    let mut h = History::new(loaded.board.clone());
    let area = Item::Zone(0);
    let copy = Command::Duplicate {
        items: vec![area],
        by: Point::mm(0.0, 40.0),
    };
    let copy = step(&mut h, copy).change.added[0];
    step(&mut h, group(&[LOOSE, copy]));
    step(&mut h, group(&[TRACK, area]));
    assert_eq!(
        saved(&loaded, h.board()),
        [vec![LOOSE, copy], vec![TRACK, area], vec![]]
    );
}

#[test]
fn a_copy_of_a_thing_without_a_name_stays_in_its_group() {
    let folder = Folder::new("nameless");
    let path = folder.0.join("a.kicad_pcb");
    let text = std::fs::read_to_string(small()).unwrap();
    let name = "\t\t(uuid \"50000000-0000-4000-8000-000000000001\")\n";
    assert_eq!(text.matches(name).count(), 1);
    std::fs::write(&path, text.replace(name, "")).unwrap();
    let loaded = load(&path);
    let copy = Command::Duplicate {
        items: vec![Item::Zone(0)],
        by: Point::mm(40.0, 0.0),
    };
    let copied = Item::Zone(loaded.board.zones.len() as u32);
    let board = edited(&loaded, &[copy, group(&[LOOSE, copied])]);
    assert_eq!(saved(&loaded, &board)[1], [LOOSE, copied]);
}

#[test]
fn tracks_that_were_made_together_say_where_they_are() {
    let folder = Folder::new("generated");
    let path = folder.0.join("a.kicad_pcb");
    let text = std::fs::read_to_string(small()).unwrap();
    let made = "\t(generated\n\t\t(uuid \"60000000-0000-4000-8000-000000000001\")\n\t\t(type tuning_pattern)\n\t\t(layer \"F.Cu\")\n\t\t(base_line\n\t\t\t(pts\n\t\t\t\t(xy 1 1) (xy 2 1)\n\t\t\t)\n\t\t)\n\t\t(end\n\t\t\t(xy 2 1)\n\t\t)\n\t\t(length 5)";
    let old = "\t(group \"Input\"\n\t\t(uuid \"60000000-0000-4000-8000-000000000001\")";
    assert!(text.contains(old));
    let text = text.replace(old, made);
    std::fs::write(
        &path,
        text.replace("\"10000000-0000-4000-8000-000000000001\" \"4", "\"4"),
    )
    .unwrap();
    let loaded = load(&path);
    let text = written(&loaded, &edited(&loaded, &[shift(&[TRACK])]));
    assert!(text.contains("(xy 2 1) (xy 3 1)") && text.contains("(end\n\t\t\t(xy 3 1)") && text.contains("(length 5)"));
    // A copy has its own, beside the first.
    let copy = Command::Duplicate {
        items: vec![TRACK],
        by: Point::mm(0.0, 4.0),
    };
    let text = written(&loaded, &edited(&loaded, &[copy]));
    assert!(
        text.contains("(xy 1 1) (xy 2 1)") && text.contains("(xy 1 5) (xy 2 5)"),
        "{text}"
    );
    assert_eq!(text.matches("(generated").count(), 2);
}

#[test]
fn old_files_have_groups_in_their_own_words() {
    let folder = Folder::new("old");
    let path = folder.0.join("a.kicad_pcb");
    let old = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad/tests/files/old.kicad_pcb");
    std::fs::copy(old, &path).unwrap();
    let loaded = load(&path);
    let items: Vec<Item> = all_items(&loaded.board)
        .into_iter()
        .filter(|i| !matches!(i, Item::Property(..)))
        .collect();
    let mut h = History::new(loaded.board.clone());
    step(&mut h, group(&items));
    let lock = Command::Lock {
        items: items.clone(),
        locked: true,
    };
    step(&mut h, lock);
    let text = written(&loaded, h.board());
    assert!(text.contains("(group \"\" locked (id "), "{text}");
    assert_eq!(saved(&loaded, h.board()), [items]);
}
