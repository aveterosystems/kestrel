//! Telling a marking that is on a board from others. Its uuid says what it is about and what the program wrote, as KiCad
//! keeps uuids. So one whose words were changed since is known, on the board or in KiCad, and its words are kept.

use ecad_model::{Board, MARKING_TAG};

use super::{Marking, MarkingAbout};

/// What the uuid of a marking says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The part or pin, the kind and the side.
    about: u64,
    /// The words that the design gave when it was written.
    words: u32,
}

/// The bits for what it is about, and the bits for the words. The rest of a uuid is the mark, its version and variant.
const ABOUT_BITS: u32 = 48;
const WORDS_LOW_BITS: u32 = 14;

impl Identity {
    /// `is_far` is for one of a pair that says the same on both sides, on the side that the part isn't on.
    pub fn of(marking: &Marking, board: &Board, is_far: bool) -> Self {
        let about = match &marking.about {
            MarkingAbout::Board => "board".to_owned(),
            MarkingAbout::Part(part) => lasting_name(board, *part),
            MarkingAbout::Pin(part, pin) => format!("{} {pin}", lasting_name(board, *part)),
        };
        let kind = marking.kind as u8;
        Self {
            about: hash(&format!("{about} {kind} {is_far}")) & ((1 << ABOUT_BITS) - 1),
            words: words_hash(&marking.words),
        }
    }

    /// Whether both are about the same, whatever they say.
    pub fn is_about(&self, other: &Self) -> bool {
        self.about == other.about
    }

    /// Whether a marking with this identity no longer says what the program wrote.
    pub fn is_corrected(&self, says: &str) -> bool {
        self.words != words_hash(says)
    }

    /// A uuid of version 8 of RFC 9562, which is for uses like this.
    pub fn uuid(&self) -> u128 {
        let (high, low) = (self.words >> WORDS_LOW_BITS, self.words & ((1 << WORDS_LOW_BITS) - 1));
        MARKING_TAG << 80
            | 0x8 << 76
            | u128::from(high) << 64
            | 0b10 << 62
            | u128::from(low) << 48
            | u128::from(self.about)
    }

    pub fn from_uuid(uuid: u128) -> Self {
        let bits = |from: u32, count: u32| (uuid >> from) as u32 & ((1 << count) - 1);
        Self {
            about: uuid as u64 & ((1 << ABOUT_BITS) - 1),
            words: bits(64, 12) << WORDS_LOW_BITS | bits(48, WORDS_LOW_BITS),
        }
    }
}

/// What a part is known by after its reference was changed: its symbol, or else itself.
fn lasting_name(board: &Board, part: usize) -> String {
    let part = &board.footprints[part];
    let path = part.path.as_deref().filter(|path| !path.is_empty());
    let own = path.or(Some(&*part.uuid).filter(|uuid| !uuid.is_empty()));
    own.unwrap_or(part.reference()).to_owned()
}

fn words_hash(words: &str) -> u32 {
    (hash(words) >> 38) as u32
}

/// FNV-1a, as it has to be the same in every version of the program.
fn hash(text: &str) -> u64 {
    let step = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    text.bytes().fold(0xcbf2_9ce4_8422_2325, step)
}

#[cfg(test)]
mod tests {
    use super::super::MarkingKind;
    use super::*;

    #[test]
    fn a_uuid_says_what_a_marking_is_about_and_whether_it_was_corrected() {
        let marking = |about: MarkingAbout, words: &str| Marking {
            kind: MarkingKind::Title,
            about,
            words: words.into(),
        };
        let board = Board::default();
        let one = Identity::of(&marking(MarkingAbout::Board, "Relay board"), &board, false);
        assert!(ecad_model::is_marking(one.uuid()));
        assert_eq!(Identity::from_uuid(one.uuid()), one);
        assert!(!one.is_corrected("Relay board") && one.is_corrected("Relay board 2"));
        let far = Identity::of(&marking(MarkingAbout::Board, "Relay board"), &board, true);
        let renamed = Identity::of(&marking(MarkingAbout::Board, "Other"), &board, false);
        assert!(!far.is_about(&one) && renamed.is_about(&one) && renamed.uuid() != one.uuid());
        // The version and the variant are where RFC 9562 has them.
        assert_eq!((one.uuid() >> 76 & 0xf, one.uuid() >> 62 & 0b11), (8, 0b10));
    }
}
