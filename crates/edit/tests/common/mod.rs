//! Boards to edit, and how to compare them.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_edit::*;
use ecad_kicad::{LoadedBoard, load_board};
use ecad_model::*;

pub fn small() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files/small.kicad_pcb")
}

pub fn load(path: &Path) -> LoadedBoard {
    load_board(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every board of the corpus that is meant to be read, or those with `ONLY` in their name.
pub fn boards() -> Vec<PathBuf> {
    let set = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus");
    let corpus = set.unwrap_or_else(home).join("kicad");
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut folders = vec![corpus.join("demos"), corpus.join("qa/data/pcbnew")];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "kicad_pcb") && path.to_string_lossy().contains(&only) {
                found.push(path);
            }
        }
    }
    // This one is not a board at all.
    found.retain(|p| !p.ends_with("fakeboard.kicad_pcb"));
    found.sort();
    found
}

/// Panics at the first item of a list that is not the same.
fn same_list<T: PartialEq + std::fmt::Debug>(what: &str, a: &Arc<Vec<T>>, b: &Arc<Vec<T>>) {
    if Arc::ptr_eq(a, b) {
        return;
    }
    assert_eq!(a.len(), b.len(), "{what}");
    for (n, (a, b)) in a.iter().zip(&**b).enumerate() {
        assert!(a == b, "{what} {n}\n{a:?}\n{b:?}");
    }
}

pub fn assert_same(a: &Board, b: &Board) {
    same_list("track", &a.tracks, &b.tracks);
    same_list("via", &a.vias, &b.vias);
    same_list("zone", &a.zones, &b.zones);
    same_list("footprint", &a.footprints, &b.footprints);
    same_list("shape", &a.shapes, &b.shapes);
    same_list("text", &a.texts, &b.texts);
    same_list("net", &a.nets, &b.nets);
    same_list("copy", &a.made, &b.made);
    assert_eq!((&a.locked, &a.free_texts), (&b.locked, &b.free_texts));
}

pub fn all_items(b: &Board) -> Vec<Item> {
    fn numbered<T>(list: &[T], kind: fn(u32) -> Item) -> impl Iterator<Item = Item> {
        (0..list.len() as u32).map(kind)
    }
    let whole = numbered(&b.tracks, Item::Track)
        .chain(numbered(&b.vias, Item::Via))
        .chain(numbered(&b.zones, Item::Zone))
        .chain(numbered(&b.footprints, Item::Footprint))
        .chain(numbered(&b.shapes, Item::Shape))
        .chain(numbered(&b.texts, Item::Text));
    let texts = (0..).zip(&*b.footprints).flat_map(|(f, part)| {
        let drawn = (0..).zip(&part.properties).filter(|(_, p)| p.text.is_some());
        drawn.map(move |(p, _)| Item::Property(f, p))
    });
    whole.chain(texts).collect()
}

/// Numbers that look random and are the same every time.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n.max(1)
    }

    pub fn point(&mut self) -> Point {
        let mut side = || (self.below(200_001) as Nm - 100_000) * 100;
        Point::new(side(), side())
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn items(&mut self, b: &Board, most: usize) -> Vec<Item> {
        let all = all_items(b);
        let count = 1 + self.below(most);
        (0..count)
            .filter(|_| !all.is_empty())
            .map(|_| self.pick(&all))
            .collect()
    }

    /// A change that a user might make.
    pub fn command(&mut self, b: &Board) -> Command {
        let no_texts = |items: Vec<Item>| {
            let keep = |i: &Item| !matches!(i, Item::Property(..));
            items.into_iter().filter(keep).collect::<Vec<_>>()
        };
        let about = if self.below(2) == 0 {
            Pivot::Each
        } else {
            Pivot::Point(self.point())
        };
        match self.below(12) {
            0 | 1 => Command::Move {
                items: self.items(b, 20),
                by: self.point(),
            },
            2 | 3 => Command::Rotate {
                items: self.items(b, 20),
                angle: self.pick(&[90.0, 180.0, 270.0, 45.0, 12.5, -33.3]),
                about,
            },
            4 | 5 => Command::TurnOver {
                items: self.items(b, 20),
                about,
            },
            6 => Command::Delete {
                items: no_texts(self.items(b, 5)),
            },
            7 => Command::Duplicate {
                items: no_texts(self.items(b, 5)),
                by: self.point(),
            },
            8 => Command::Lock {
                items: self.items(b, 5),
                locked: self.below(2) == 0,
            },
            9 => Command::Align {
                items: self.items(b, 6),
                to: self.pick(&[
                    Edge::Left,
                    Edge::Centre,
                    Edge::Right,
                    Edge::Top,
                    Edge::Middle,
                    Edge::Bottom,
                ]),
            },
            10 => Command::Space {
                items: self.items(b, 8),
                along: self.pick(&[Axis::X, Axis::Y]),
            },
            _ => Command::Set {
                items: self.items(b, 1),
                to: self.setting(b),
            },
        }
    }

    fn setting(&mut self, b: &Board) -> Setting {
        let copper = b.copper().count();
        match self.below(10) {
            0 => Setting::Reference(format!("X{}", self.below(100)).into()),
            1 => Setting::Value(format!("\"{}\" µF", self.below(100)).into()),
            2 => Setting::At(self.point()),
            3 => Setting::Angle(self.below(720) as f64 / 2.0),
            4 => Setting::Side(self.pick(&[Side::Top, Side::Bottom])),
            5 => Setting::Width(1000 * (1 + self.below(2000) as Nm)),
            6 => Setting::ViaSize(1000 * (1 + self.below(2000) as Nm)),
            7 => Setting::ViaDrill(1000 * (1 + self.below(500) as Nm)),
            8 => Setting::Layer(LayerId(self.below(copper) as u8)),
            _ => Setting::Net(NetId(self.below(b.nets.len()) as u32)),
        }
    }
}
