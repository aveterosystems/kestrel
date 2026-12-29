//! What holds the tracks on their way: the thing that they lie against, the gap, and the rule that asks for it.

use ecad_render::{Item, Mark, Tone};
use ecad_route::{ClashKind, Hold, held_by};
use gpui::{Div, ParentElement, Styled, div};

use super::{UnderWay, picture::drawn};
use crate::workspace::Workspace;

impl Workspace {
    /// `None` when there is room on all sides. What they are too close to is told as something in the way.
    fn hold(&self) -> Option<Hold<'_>> {
        let has_clashes = match self.routing.now.as_ref()? {
            UnderWay::Track(track) => !track.in_the_way.is_empty(),
            UnderWay::Pair(pair) => !pair.preview.clashes.is_empty(),
            UnderWay::Bus(bus) => !bus.preview.clashes.is_empty(),
            _ => true,
        };
        if has_clashes {
            return None;
        }
        let (asking, kept) = self.kept_clear()?;
        let preview = self.preview_under_way()?;
        // Before a via is laid, the layer to come has other things on it.
        let tracks = preview.head.tracks.iter().filter(|track| track.layer == asking.layer);
        let hold = held_by(kept, &tracks.copied().collect::<Vec<_>>(), preview.end)?;
        (!hold.is_too_close()).then_some(hold)
    }

    /// The thing to outline, and how far round it.
    pub(super) fn held_by(&self) -> Option<(Item, ecad_model::Nm)> {
        let hold = self.hold()?;
        Some((drawn(hold.kept.item?), hold.kept.gap))
    }

    /// The gap between the two.
    pub(super) fn hold_mark(&self) -> Option<Mark> {
        let hold = self.hold().filter(|hold| hold.found > 0)?;
        Some(Mark::Gap(hold.from, hold.to, Tone::Gold))
    }

    /// The same in words: how far from what, and who asks for that.
    pub(crate) fn hold_lines(&self) -> Vec<Div> {
        let Some(hold) = self.hold() else { return vec![] };
        let show = |length| self.unit().full(length as f64, 3);
        let what = match hold.kept.kind {
            ClashKind::Edge => "the edge of the board".to_owned(),
            ClashKind::Hole => format!("the hole of {}", self.name_in_the_way(hold.kept.item)),
            _ => self.name_in_the_way(hold.kept.item),
        };
        let who = self
            .routing
            .world
            .as_ref()
            .map(|(_, world)| world.rules().explain(hold.kept.reason));
        let who = who.unwrap_or_default();
        let words = match hold.kept.kind {
            ClashKind::Forbidden => vec!["At the edge of a rule area".to_owned()],
            _ => vec![
                format!("{} to {what}", show(hold.found)),
                format!("Clearance {}, {who}", show(hold.kept.gap)),
            ],
        };
        let colours = [self.theme.gold_text, self.theme.ink3];
        let line = |(words, colour)| div().text_color(colour).child(words);
        words.into_iter().zip(colours).map(line).collect()
    }
}
