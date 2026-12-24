//! Files that were loaded, edited and saved here give KiCad the same boards, holes and netlists as before.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

mod boards;
#[path = "../common/mod.rs"]
mod common;
mod schematics;

use std::path::Path;
use std::sync::Mutex;

use common::on_one_line;
use ecad_kicad::{Error, Tree, save};

/// Writes about 200 of the outermost lists again, half in place and half by taking them out and putting them back.
fn rewrite(path: &Path) {
    let mut tree = Tree::read(path).unwrap();
    let before = tree.to_bytes().into_owned();
    let items: Vec<_> = tree
        .root()
        .args()
        .filter(|n| n.is_list())
        .map(|n| (n.id(), n.span()))
        .collect();
    for (n, pair) in items.windows(2).step_by((items.len() / 200).max(1)).enumerate() {
        let (id, span) = pair[1].clone();
        let text = on_one_line(&String::from_utf8_lossy(&before[span]));
        if n % 2 == 0 {
            tree.replace(id, &text).unwrap();
        } else {
            tree.insert(0, Some(pair[0].0), &text).unwrap();
            tree.remove(id).unwrap();
        }
    }
    let saved = match save(&tree, path) {
        Err(Error::Newer { .. }) => return,
        saved => saved.unwrap(),
    };
    assert!(std::fs::read(saved.backup.unwrap()).unwrap() == before);
}

/// Prints what differs, and fails if anything does.
fn nothing_wrong(wrong: Mutex<Vec<String>>) {
    let wrong = wrong.into_inner().unwrap();
    wrong.iter().for_each(|w| println!("{w}"));
    assert!(wrong.is_empty());
}
