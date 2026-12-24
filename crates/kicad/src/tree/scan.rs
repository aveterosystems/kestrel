//! Finds the brackets and words of undamaged text.

use super::tokens::{Token, has_many_roots, token};

/// Set in the end of a list, to tell it from a word.
const LIST: u32 = 1 << 31;

/// The number of bytes that is too many, as places are kept in 31 bits.
pub(super) const TOO_LARGE: usize = LIST as usize;

/// One bracket or word, in the order they stand in the file.
#[derive(Clone, Copy, Debug)]
pub(super) struct Slot {
    /// The byte it starts at.
    pub start: u32,
    /// For a list, the slot after everything in it, with `LIST` set. For a word, the byte it ends at.
    end: u32,
}

/// Where a [`Slot`] ends.
pub(super) enum End {
    /// A word, before this byte.
    Byte(usize),
    /// A list, before this slot.
    Slot(u32),
}

impl Slot {
    /// The root of an empty file.
    pub const EMPTY_LIST: Self = Self { start: 0, end: LIST };

    #[inline]
    pub fn end(self) -> End {
        if self.end & LIST != 0 {
            End::Slot(self.end & !LIST)
        } else {
            End::Byte(self.end as usize)
        }
    }
}

/// A byte position and what is wrong there.
pub(super) type Fault = (usize, &'static str);

/// Reads undamaged text. Also gives the place where the file ends early, if other text follows, which
/// KiCad ignores.
pub(super) fn scan(text: &[u8]) -> Result<(Vec<Slot>, Option<usize>), Fault> {
    if text.len() >= TOO_LARGE {
        return Err((0, "the file is larger than 2 GB"));
    }
    let mut slots: Vec<Slot> = Vec::with_capacity(text.len() / 6);
    let mut open: Vec<u32> = Vec::new();
    let many_roots = has_many_roots(text);
    let mut at = 0;
    loop {
        let (kind, range) = token(text, at);
        at = range.end;
        if open.is_empty()
            && !slots.is_empty()
            && !many_roots
            && kind != Token::End
            && !text[range.start..].contains(&b'(')
        {
            return Ok((slots, Some(range.start)));
        }
        match kind {
            Token::Open => {
                if open.is_empty() && !many_roots && !slots.is_empty() {
                    return Err((range.start, "there is more after the last closing bracket"));
                }
                open.push(slots.len() as u32);
                slots.push(Slot {
                    start: range.start as u32,
                    end: LIST,
                });
            }
            Token::Close => {
                let Some(list) = open.pop() else {
                    return Err((range.start, "there is a closing bracket too many"));
                };
                slots[list as usize].end = LIST | slots.len() as u32;
            }
            Token::Word if open.is_empty() => return Err((range.start, "there is text outside the brackets")),
            Token::Word => slots.push(Slot {
                start: range.start as u32,
                end: range.end as u32,
            }),
            Token::Unclosed => return Err((range.start, "a text has no closing quote")),
            Token::End => break,
        }
    }
    match open.last() {
        Some(&list) => Err((slots[list as usize].start as usize, "a closing bracket is missing")),
        None => Ok((slots, None)),
    }
}
