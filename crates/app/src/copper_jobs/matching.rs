//! Making nets as long as each other with bends in their tracks. The length and how near it they have to come are
//! chosen in the popover, which shows how long each is now.

use ecad_actions::{Action, Matching};
use ecad_model::{MM, NetId, Nm};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    editing::{amount, boxes::Figure},
    widgets::{
        heading, main_button,
        rows::{pairs, row},
    },
    workspace::Workspace,
};

/// The bounds of the length, and of how near it.
const LENGTHS: std::ops::RangeInclusive<Nm> = MM / 10..=10_000 * MM;
const WITHIN: std::ops::RangeInclusive<Nm> = MM / 1000..=100 * MM;
/// So many nets are listed with their lengths.
const SHOWN: usize = 10;

impl Workspace {
    pub(crate) fn match_lengths_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let nets = self.nets_to_match();
        let small = |text: String| {
            let small = div().text_size(px(12.)).text_color(theme.ink3).mb(px(8.));
            small.child(text).into_any_element()
        };
        let mut rows = vec![heading("Match lengths").into_any_element()];
        if nets.is_empty() {
            rows.push(small("Select a track of each net, or one of a pair.".into()));
            return rows;
        }
        let lengths = nets.iter().take(SHOWN).map(|&net| {
            let long = self.length_to_match(net, &nets);
            let long = long.map_or("Not routed".to_owned(), |long| self.unit().full(long, 2));
            row(self.design.net_name(net).to_owned(), long)
        });
        rows.push(pairs(&theme, lengths.collect()));
        if nets.len() > SHOWN {
            rows.push(small(format!("and {} more", nets.len() - SHOWN)));
        }
        let boxes = self.figure_boxes(&[Figure::MatchLength, Figure::MatchWithin], window, cx);
        rows.push(div().mt(px(8.)).child(boxes).into_any_element());
        let go = main_button("matchnow", "Match", &theme)
            .debug_selector(|| "matchnow".into())
            .w_full()
            .mt(px(12.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.match_lengths(cx);
            }));
        rows.push(go.into_any_element());
        rows
    }

    /// The nets that are selected. The other half of a pair goes with one that is selected alone.
    fn nets_to_match(&self) -> Vec<NetId> {
        let mut nets = self.nets_selected();
        if let [net] = nets[..] {
            nets.extend(self.mate_of(net));
        }
        nets
    }

    fn mate_of(&self, net: NetId) -> Option<NetId> {
        let pair = self.browser.pairs.get(net.0 as usize)?.as_ref()?;
        Some(pair.other)
    }

    /// Half of a pair counts from part to part, if the other one is among the nets. `None` while it has no tracks.
    pub(crate) fn length_to_match(&self, net: NetId, nets: &[NetId]) -> Option<f64> {
        let mate = self.mate_of(net).filter(|other| nets.contains(other));
        let long = Matching::length_of(&self.design.board, &self.connections.as_ref()?.state, net, mate);
        (long > 0).then_some(long as f64)
    }

    fn match_lengths(&mut self, cx: &mut Context<Self>) {
        let (length, within) = self.copper_jobs.matching;
        let nets = self.nets_to_match();
        self.act(Action::MatchLengths(Matching { nets, length, within }), cx);
    }

    /// Takes the length that was typed, where none is the longest, or how near it.
    pub(super) fn set_matching(&mut self, figure: Figure, words: &str) -> Result<(), &'static str> {
        if figure == Figure::MatchLength && words.trim().is_empty() {
            self.copper_jobs.matching.0 = None;
            return Ok(());
        }
        let length = amount::length(words, self.unit())?;
        match figure {
            Figure::MatchLength if LENGTHS.contains(&length) => self.copper_jobs.matching.0 = Some(length),
            Figure::MatchLength => return Err("The length must be 0.1 mm to 10 m."),
            _ if WITHIN.contains(&length) => self.copper_jobs.matching.1 = length,
            _ => return Err("The tolerance must be 0.001 to 100 mm."),
        }
        Ok(())
    }
}
