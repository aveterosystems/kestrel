//! What files say of themselves and of the objects in them.

use std::collections::BTreeSet;

use ecad_model::LayerKind;

use crate::exports;
use crate::reader::gerber::{self, Picture};

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn attributes_are_the_same() {
    let (mut layers, mut wrong) = (0, vec![]);
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        let set = ecad_fab::make(&loaded.board, &exports::options(""));
        for layer in loaded.board.layers.iter() {
            let ours = set.files.iter().find(|f| f.name == exports::file_name(layer));
            let (Some(ours), Some(theirs)) = (ours, export.gerber(layer)) else {
                continue;
            };
            let (ours, theirs) = (gerber::read(&ours.contents), gerber::read(&theirs));
            layers += 1;
            let mut say = |what: &str| wrong.push(format!("{} {}: {what}", export.name, layer.name));
            for name in [".FileFunction", ".FilePolarity"] {
                let (a, b) = (ours.attributes.get(name), theirs.attributes.get(name));
                if a != b {
                    say(&format!("{name} {a:?} {b:?}"));
                }
            }
            if matches!(layer.kind, LayerKind::Copper(_)) {
                for kind in [".N", ".C", ".P"] {
                    let (a, b) = (names(&ours, kind), names(&theirs, kind));
                    let extra: Vec<_> = a.difference(&b).take(3).collect();
                    let missing: Vec<_> = b.difference(&a).take(3).collect();
                    if !extra.is_empty() || !missing.is_empty() {
                        say(&format!("{kind} extra {extra:?}, missing {missing:?}"));
                    }
                }
            }
        }
        for file in set.files.iter().filter(|f| f.name.ends_with("-map.gbr")) {
            let map = gerber::read(&file.contents);
            wrong.extend(map.faults.iter().map(|f| format!("{} {}: {f}", export.name, file.name)));
        }
    }
    println!("{layers} layers");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Every net, part or pin that some object belongs to.
fn names(picture: &Picture, kind: &str) -> BTreeSet<String> {
    let owners = picture.owners.keys().filter(|(k, _)| k == kind);
    owners.map(|(_, value)| value.clone()).collect()
}
