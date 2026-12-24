//! Where a square is, and the order that keeps neighbours together in memory.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// The deepest split. A 2 m root square then has squares of 2 µm.
pub(super) const DEPTH: u8 = 20;

/// A square's place: its level and its column and row at that level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub level: u8,
    pub x: u32,
    pub y: u32,
}

impl Key {
    pub(crate) const ROOT: Self = Self { level: 0, x: 0, y: 0 };

    /// The first smallest square inside this one, along the curve that orders all squares.
    pub(super) fn code(self) -> u64 {
        (spread(self.x) | spread(self.y) << 1) << (2 * (DEPTH - self.level))
    }

    /// Marks a square to be split, and with it every larger square around it.
    pub(crate) fn mark(self, marks: &mut HashSet<Key>) {
        let mut key = self;
        while marks.insert(key) && key.level > 0 {
            key = key.parent();
        }
    }

    /// Marks a square to be split `times` over.
    pub(crate) fn mark_deep(self, times: u32, marks: &mut HashSet<Key>) {
        if times > 0 {
            marks.insert(self);
            (0..4).for_each(|i| self.child(i).mark_deep(times - 1, marks));
        }
    }

    pub(super) fn parent(self) -> Self {
        Self {
            level: self.level - 1,
            x: self.x / 2,
            y: self.y / 2,
        }
    }

    pub(crate) fn child(self, i: u32) -> Self {
        Self {
            level: self.level + 1,
            x: self.x * 2 + (i & 1),
            y: self.y * 2 + (i >> 1),
        }
    }

    /// Next door: 0 left, 1 right, 2 up, 3 down.
    pub(super) fn beside(self, side: usize) -> Option<Self> {
        let (dx, dy) = [(-1, 0), (1, 0), (0, -1), (0, 1)][side];
        let end = 1i64 << self.level;
        let (x, y) = (self.x as i64 + dx, self.y as i64 + dy);
        ((0..end).contains(&x) && (0..end).contains(&y)).then_some(Self {
            level: self.level,
            x: x as u32,
            y: y as u32,
        })
    }
}

/// Hashes a code, which is already a number spread over its whole range.
#[derive(Default)]
pub(super) struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_u64(b as u64));
    }
    fn write_u64(&mut self, v: u64) {
        let h = (self.0 ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ h >> 32;
    }
}

/// A map from the codes of squares.
pub(super) type Codes<T> = HashMap<u64, T, BuildHasherDefault<Mix>>;

/// Splits the bits of `v` apart, for a code that keeps neighbours close together in memory.
fn spread(v: u32) -> u64 {
    let mut v = v as u64;
    v = (v | v << 16) & 0x0000_FFFF_0000_FFFF;
    v = (v | v << 8) & 0x00FF_00FF_00FF_00FF;
    v = (v | v << 4) & 0x0F0F_0F0F_0F0F_0F0F;
    v = (v | v << 2) & 0x3333_3333_3333_3333;
    (v | v << 1) & 0x5555_5555_5555_5555
}
