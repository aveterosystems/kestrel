//! What a copy of the board calls its nets, and the ids of its items, so that no two copies share either.
//!
//! Nets are renamed `Board_<n>-<name>`, in the style KiKit uses by default, with `n` counting copies from 1. Copies
//! share no net, so KiCad's checks do not ask for them to be joined.

use std::hash::{DefaultHasher, Hash, Hasher};

/// The names of one copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Names {
    /// Which copy, from 0.
    pub copy: usize,
    /// How far net numbers move for each copy, in files that number their nets. One more than the highest number.
    pub stride: i64,
}

impl Names {
    /// The name of a net in this copy. The empty name of no net stays.
    pub fn net(&self, name: &str) -> String {
        if name.is_empty() {
            return String::new();
        }
        format!("{}{name}", prefix(self.copy))
    }

    /// The number of a net in this copy. Net 0 is no net and stays.
    pub fn number(&self, number: i64) -> i64 {
        if number <= 0 {
            number
        } else {
            number + self.stride * self.copy as i64
        }
    }

    /// The id of an item in this copy. The first copy keeps the board's own.
    pub fn uuid(&self, uuid: &str) -> String {
        if self.copy == 0 {
            return uuid.to_owned();
        }
        let mut hasher = DefaultHasher::new();
        (uuid, self.copy).hash(&mut hasher);
        format!("{}{:012x}", &uuid[..24], hasher.finish() & 0xffff_ffff_ffff)
    }
}

/// What every net name of a copy starts with.
pub(crate) fn prefix(copy: usize) -> String {
    format!("Board_{}-", copy + 1)
}

/// Whether a word is an id, such as `0b3e4c4e-0f1d-4f3a-9c49-3f5f7a5a4c21`.
pub(crate) fn is_uuid(word: &str) -> bool {
    let dashes = [8, 13, 18, 23];
    word.len() == 36
        && word.bytes().enumerate().all(|(i, c)| {
            if dashes.contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_copy_has_its_own_nets_and_ids() {
        let first = Names { copy: 0, stride: 10 };
        let third = Names { copy: 2, stride: 10 };
        assert_eq!(third.net("GND"), "Board_3-GND");
        assert_eq!(third.net(""), "");
        assert_eq!((third.number(4), third.number(0)), (24, 0));
        let id = "0b3e4c4e-0f1d-4f3a-9c49-3f5f7a5a4c21";
        assert!(is_uuid(id) && !is_uuid("/0b3e4c4e-0f1d-4f3a-9c49-3f5f7a5a4c2"));
        assert_eq!(first.uuid(id), id);
        let other = third.uuid(id);
        assert!(is_uuid(&other) && other != id && other.starts_with("0b3e4c4e-0f1d-4f3a-9c49-"));
        assert_eq!(other, third.uuid(id));
    }
}
