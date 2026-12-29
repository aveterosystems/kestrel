//! The text of an answer or a thought as it is drawn, with the names in it that can be clicked.

use gpui::{
    Context, Div, FontWeight, HighlightStyle, InteractiveText, ParentElement, SharedString, Styled, StyledText, Window,
    div, px,
};

use super::words::{Block, Words};
use crate::{
    assistant::start::grey,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The text of the item `id`, or a part of it.
    pub(super) fn text(&self, id: u64, blocks: &[Block], cx: &mut Context<Self>) -> Div {
        let blocks = blocks.iter().enumerate();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(blocks.map(|(i, block)| self.block(SharedString::from(format!("text {id} {i}")), block, cx)))
    }

    /// A text in which each page of a document that it names opens that page. `id` tells it from others in the window.
    pub(crate) fn with_pages(&self, id: usize, text: &str, cx: &mut Context<Self>) -> Div {
        let sources = self.assistant.documents.sources();
        let sources: Vec<&str> = sources.iter().map(|source| &*source.name).collect();
        let mut words = Words {
            text: text.to_owned(),
            ..Words::default()
        };
        words.read(|_, _| false, &sources);
        let blocks = words.blocks.iter().enumerate();
        div().children(blocks.map(|(i, block)| self.block(SharedString::from(format!("pages {id} {i}")), block, cx)))
    }

    /// Whether a text names a page of a document that was read.
    pub(crate) fn names_a_page(&self, text: &str) -> bool {
        self.assistant.documents.has_page(text)
    }

    fn block(&self, id: SharedString, block: &Block, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let bold = HighlightStyle {
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let name = HighlightStyle {
            color: Some(theme.link),
            ..Default::default()
        };
        let bold = block.bold.iter().map(|place| (place.clone(), bold));
        let names = block.names.iter().map(|place| (place.clone(), name));
        let styles = gpui::combine_highlights(bold, names);
        let text = StyledText::new(block.text.clone()).with_highlights(styles);
        let said: Vec<String> = block
            .names
            .iter()
            .map(|place| block.text[place.clone()].to_owned())
            .collect();
        let window_of = cx.weak_entity();
        let text = InteractiveText::new(id, text).on_click(block.names.clone(), move |at, window, cx| {
            // Fails only once the window has gone.
            let _ = window_of.update(cx, |this, cx| this.show_named(&said[at], window, cx));
        });
        let words = div().flex_1().min_w_0().child(text);
        match &block.mark {
            None => words,
            Some(mark) => div()
                .flex()
                .gap(px(6.))
                .child(grey(mark.clone(), theme).flex_none())
                .child(words),
        }
    }

    /// Selects what a name in an answer stands for, and brings it into view. For a page of a document, shows that.
    fn show_named(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((source, page)) = self.assistant.documents.named(name) {
            return self.show_page(source, page, window, cx);
        }
        let (facts, board) = (&self.design.facts, &self.design.board);
        let part = |name: &str| facts.part_of.get(name).copied();
        let net = || {
            let is_it = |net: &&ecad_model::NetId| *board.nets[net.0 as usize].name == *name;
            let is_short = |net: &&ecad_model::NetId| self.design.net_name(**net) == name;
            let all = &facts.net_list;
            all.iter().find(is_it).or(all.iter().find(is_short)).copied()
        };
        let part = part(name).or_else(|| part(name.rsplit_once('.')?.0));
        match (part, net()) {
            (Some(part), _) => self.select(Selection::Parts(vec![part]), false, cx),
            (None, Some(net)) => self.select(Selection::Net(net), false, cx),
            (None, None) => self.flash(format!("{name} isn't in the design any more."), cx),
        }
    }
}
