//! Changes that a user might make, made up but the same every time.

use ecad_edit::*;
use ecad_model::*;

use super::all_items;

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
        // Some of them a whole group, which is what a click on one selects.
        if !b.groups.is_empty() && self.below(3) == 0 {
            let group = &b.groups[self.below(b.groups.len())];
            return Groups::on(b).items(group.src.unwrap());
        }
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
        match self.below(15) {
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
            11 => {
                let mut again = no_texts(self.items(b, 5));
                let on = |i: &Item| match *i {
                    Item::Track(n) => Some(New::Track(b.tracks[n as usize])),
                    Item::Via(n) => Some(New::Via(b.vias[n as usize].clone())),
                    _ => None,
                };
                again.retain(|i| on(i).is_some());
                Command::Route {
                    what: ecad_edit::Laying::Route,
                    add: again.iter().filter_map(on).collect(),
                    remove: again,
                }
            }
            12 => Command::Group {
                items: no_texts(self.items(b, 5)),
            },
            13 => Command::Ungroup {
                items: self.items(b, 5),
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
