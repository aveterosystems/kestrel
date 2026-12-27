//! Every circuit is joined as asked, on the sheet and in KiCad.

use std::time::Instant;

use crate::common::Folder;
use crate::made::CIRCUITS;
use crate::read_back::{asked, draw, erc, ours, picture, save, theirs};
use crate::words::request;

#[test]
#[ignore = "needs KiCad and its libraries"]
fn circuits_are_joined_as_asked() {
    let only = std::env::var("ONLY").unwrap_or_default();
    for (name, text) in CIRCUITS.iter().filter(|c| c.0.contains(&only)) {
        let folder = Folder::new(name);
        let request = request(text);
        let start = Instant::now();
        let (loaded, drawing) = draw(&folder, &request).unwrap();
        println!("{name}: {:?} in {:?}", drawing.figures, start.elapsed());
        assert_eq!(drawing.figures.overlaps, 0, "{name}");
        let wanted = asked(&request);
        assert_eq!(ours(&drawing.schematic), wanted, "{name}");
        let path = save(&loaded, &drawing);
        picture(name, &path);
        let kicads = theirs(&path);
        let joined = kicads.values().filter(|pins| pins.len() > 1).cloned().collect();
        assert_eq!(wanted, joined, "{name} in KiCad");
        for net in request.nets.iter().filter_map(|n| n.name.as_deref()) {
            assert!(
                drawing.unnamed.iter().any(|name| &**name == net)
                    || kicads.contains_key(net)
                    || kicads.contains_key(&format!("/{net}")),
                "{name}: no {net}"
            );
        }
        println!("    {:?}", erc(&path));
    }
}
