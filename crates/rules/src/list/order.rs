//! Putting one of the project's own rules before another. The later of two in the file is the stronger one.

use std::ops::Range;

use crate::net::Block;
use crate::{NetChange, Rules};

impl Rules {
    /// Makes one of the project's own rules, counted from the first in the file, stronger than the next one, or weaker
    /// than the one before. Comments right above a rule go with it.
    pub fn move_rule(&self, rule: u32, stronger: bool) -> Result<NetChange, String> {
        let first = match stronger {
            true => Some(rule as usize),
            false => (rule as usize).checked_sub(1),
        };
        let places: Vec<_> = self
            .own_blocks()
            .map(|block| with_comment(self.source(), &block.at))
            .collect();
        let Some([before, after]) = first.and_then(|first| places.get(first..first + 2)) else {
            return Err("There is no rule to change places with.".to_owned());
        };
        let text = swapped(self.source(), before, after);
        self.changed_to(text, self.board().net_routing.clone(), vec![])
    }

    /// The rules of the file as pieces of its text, without its version.
    pub(super) fn own_blocks(&self) -> impl Iterator<Item = &Block> {
        self.blocks().iter().filter(|block| !block.is_version())
    }
}

/// A rule with the lines of comment right above it.
fn with_comment(source: &str, rule: &Range<usize>) -> Range<usize> {
    let mut start = rule.start;
    let line_of = |at: usize| source[..at].rfind('\n').map_or(0, |end| end + 1);
    let mut line = line_of(start);
    if !source[line..start].trim().is_empty() {
        return rule.clone();
    }
    while line > 0 {
        let above = line_of(line - 1);
        if !source[above..line].trim_start().starts_with('#') {
            break;
        }
        (start, line) = (above, above);
    }
    start..rule.end
}

fn swapped(source: &str, a: &Range<usize>, b: &Range<usize>) -> String {
    [
        &source[..a.start],
        &source[b.clone()],
        &source[a.end..b.start],
        &source[a.clone()],
        &source[b.end..],
    ]
    .concat()
}
