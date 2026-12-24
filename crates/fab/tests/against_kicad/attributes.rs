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
        println!("== {}", export.name);
        let set = exports::ours(&export, &loaded.board, &exports::options(""));
        // KiCad gives its vias the net of the pad they touch, whatever the file says.
        let joined_anew = export.name.contains("issue25670");
        for layer in loaded.board.layers.iter() {
            let ours = set.files.iter().find(|f| f.name == exports::file_name(layer));
            let (Some(ours), Some(theirs)) = (ours, export.gerber(layer)) else {
                continue;
            };
            let (ours, theirs) = (gerber::read(&ours.contents), gerber::read(&theirs));
            layers += 1;
            let mut say = |what: &str| wrong.push(format!("{} {}: {what}", export.name, layer.name));
            // For drawings KiCad says little more than "user", where we give the name of the layer.
            let named = |p: &Picture| {
                p.attributes
                    .get(".FileFunction")
                    .is_some_and(|f| f[0].starts_with("Other"))
            };
            for name in [".FileFunction", ".FilePolarity"] {
                let (a, b) = (ours.attributes.get(name), theirs.attributes.get(name));
                if a != b && !(named(&ours) && named(&theirs)) {
                    say(&format!("{name} {a:?} {b:?}"));
                }
            }
            if matches!(layer.kind, LayerKind::Copper(_)) {
                for kind in [".N", ".C", ".P"] {
                    let ours = names(&ours, kind);
                    let missing: Vec<_> = names(&theirs, kind).difference(&ours).cloned().collect();
                    if !missing.is_empty() && !joined_anew {
                        say(&format!("{kind} lacks {missing:?}"));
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
    // KiCad names pins of parts without a name. Only we mark copper that is in no net as such.
    let is_named = |value: &str| !value.is_empty() && !value.starts_with(',');
    let owners = picture.owners.keys();
    let owners = owners.filter(|(k, value)| k == kind && is_named(value));
    owners.map(|(_, value)| value.clone()).collect()
}
