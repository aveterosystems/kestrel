//! Text that comes in word by word and is shown a paragraph or a point at a time, so that no line is seen half made and
//! the page doesn't jump. The pace is that of T3 Code.

use std::time::{Duration, Instant};

use super::words::Words;

/// The least time between two pieces.
const PACE: Duration = Duration::from_millis(400);
/// After so long without a word, what there is is shown as it is.
const SILENCE: Duration = Duration::from_millis(800);

#[derive(Default)]
pub(in crate::assistant) struct Paced {
    /// All that has come in.
    pub text: String,
    /// What of it is shown.
    pub words: Words,
    /// How far it is shown.
    shown: usize,
    released: Option<Instant>,
    heard: Option<Instant>,
}

impl Paced {
    pub(in crate::assistant) fn add(&mut self, more: &str, now: Instant) {
        self.text.push_str(more);
        self.heard = Some(now);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.text[..self.shown].trim().is_empty()
    }

    /// Shows as much as is due. True if that is more than before.
    pub(super) fn release(&mut self, now: Instant) -> bool {
        let since = |at: Option<Instant>| at.map(|at| now.duration_since(at));
        if since(self.released).is_some_and(|time| time < PACE) {
            return false;
        }
        let end = match since(self.heard) {
            Some(silent) if silent >= SILENCE => self.text.len(),
            _ => whole_blocks(&self.text),
        };
        if end <= self.shown {
            return false;
        }
        (self.shown, self.released) = (end, Some(now));
        true
    }

    /// No more is coming, so all of it is shown.
    pub(in crate::assistant) fn finish(&mut self) {
        self.shown = self.text.len();
    }

    pub(super) fn read(&mut self, is_name: &impl Fn(&str, bool) -> bool, sources: &[&str]) {
        if self.words.text.len() != self.shown {
            self.text[..self.shown].clone_into(&mut self.words.text);
            self.words.read(is_name, sources);
        }
    }
}

/// How far the text goes before the paragraph or point that is still being written. A title waits for what is under it.
fn whole_blocks(text: &str) -> usize {
    let (mut end, mut at, mut after_title) = (0, 0, false);
    for line in text.split_inclusive('\n') {
        let words = line.trim();
        let is_title = words.starts_with('#');
        let begins = is_title || is_point(words);
        if begins && !after_title {
            end = at;
        }
        at += line.len();
        if words.is_empty() && line.ends_with('\n') {
            if !after_title {
                end = at;
            }
        } else {
            after_title = is_title;
        }
    }
    end
}

/// Whether a line begins a point of a list. One star or figure alone may still become something else.
fn is_point(line: &str) -> bool {
    let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let mark = line.strip_prefix(['-', '*', '•']);
    let mark = mark.or(number.strip_prefix('.').filter(|_| number.len() < line.len()));
    mark.is_some_and(|rest| rest.starts_with(' ') && !rest.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_shown_once_the_next_one_begins() {
        let shown = |text: &str| text[..whole_blocks(text)].to_owned();
        assert_eq!(shown("Half a sentence"), "");
        assert_eq!(shown("One.\n\nTw"), "One.\n\n");
        assert_eq!(shown("One:\n- a"), "One:\n");
        assert_eq!(shown("One:\n- a\n-"), "One:\n");
        assert_eq!(shown("One:\n- a\n- b"), "One:\n- a\n");
        assert_eq!(shown("1. a\n2. b"), "1. a\n");
        assert_eq!(shown("One.\n**Bold** go"), "");
        // A title alone would jump once its text comes.
        assert_eq!(shown("One.\n\n## Why\n\nBec"), "One.\n\n");
        assert_eq!(shown("## Why\n\nBecause.\n\n"), "## Why\n\nBecause.\n\n");
    }

    #[test]
    fn pieces_keep_their_pace_and_silence_shows_the_rest() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut text = Paced::default();
        text.add("One.\n\nTwo.\n\nThr", at(0));
        assert!(text.release(at(0)));
        assert_eq!(text.shown, 12);
        text.add("ee.\n\nFo", at(100));
        assert!(!text.release(at(300)), "too soon");
        assert!(text.release(at(400)));
        assert_eq!(&text.text[..text.shown], "One.\n\nTwo.\n\nThree.\n\n");
        assert!(!text.release(at(850)), "it may go on");
        assert!(text.release(at(900)));
        assert_eq!(text.shown, text.text.len());
        assert!(!text.release(at(5000)));
    }
}
