//! Drawing the work on a message: the line that says how long it took, and the steps under it, which open and shut.

use ecad_assist::{Kind, Phase};
use gpui::{
    AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Stateful, Styled, Window, div, prelude::*, px,
};

use super::{
    Item,
    answerer::signature,
    step_view::LINE,
    view::dot,
    work::{Head, Live, Part, PartKind, Work},
};
use crate::{
    assistant::start::grey,
    panels::section::caret,
    widgets::{press, shimmering, unfolding},
    workspace::Workspace,
};

/// Over what is said, to tell it from the steps. Half of it goes under it, as a line of steps has room of its own.
const APART: f32 = 8.;

impl Workspace {
    pub(super) fn work(&self, work: &Work, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let head = work.head.as_ref();
        let id = head.map_or(0, |head| head.id);
        let mut all = div().flex().flex_col();
        if let Some(head) = head {
            all = all.child(self.work_head(head, window, cx));
        }
        for part in &work.parts {
            all = all.children(self.work_part(id, part, work.is_running, window, cx));
        }
        let beside = work.beside.iter().map(|item| self.step(item, true, window, cx));
        all = all.children(beside.collect::<Vec<_>>());
        let live = work.live.as_ref().map(|live| self.live(live, window, cx));
        all.children(live)
    }

    /// How long it took and who did it. It opens to all there is, if some of it is folded.
    fn work_head(&self, head: &Head, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let by = head.by.map(|by| signature(("by", head.id), by, theme));
        let line = match head.is_open {
            None => grey(head.words.clone(), theme)
                .min_h(px(LINE))
                .flex()
                .items_center()
                .into_any_element(),
            Some(is_open) => {
                let turn = SharedString::from(format!("turn {}", head.id));
                let caret = caret(turn.into(), !is_open, "work", theme, window, cx);
                self.opens_work("work", head.id, &head.words, is_open, cx)
                    .child(caret)
                    .into_any_element()
            }
        };
        let line = div().flex_none().child(line);
        let line = div().flex().items_center().gap(px(8.)).children(by).child(line);
        line.pb(px(5.)).mb(px(5.)).border_b_1().border_color(theme.line)
    }

    /// Words that open and shut the work on the message `id`.
    fn opens_work(
        &self,
        name: &'static str,
        id: u64,
        words: &str,
        is_open: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        press((name, id), words.to_owned(), &self.theme)
            .group("work")
            .aria_expanded(is_open)
            .self_start()
            .min_h(px(LINE))
            .gap(px(4.))
            .text_color(self.theme.ink3)
            .hover(|s| s.text_color(self.theme.ink2))
            .child(words.to_owned())
            .on_click(cx.listener(move |this, _, _, cx| {
                let open = &mut this.assistant.open_work;
                if !open.remove(&id) {
                    open.insert(id);
                }
                cx.notify();
            }))
    }

    /// Items that open and shut together, and the line that stands for them while they are shut.
    fn work_part(
        &self,
        of: u64,
        part: &Part,
        is_running: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(first) = part.items.first().map(|item| item.id) else {
            return vec![];
        };
        let items = unfolding(&format!("part {first}"), part.is_shown, window, cx, |window, cx| {
            let items = part
                .items
                .iter()
                .map(|item| self.work_item(item, part.kind, is_running, window, cx));
            let items: Vec<_> = items.collect();
            div().flex().flex_col().children(items).into_any_element()
        });
        let count = unfolding(&format!("count {first}"), part.is_counted, window, cx, |_, cx| {
            let words = format!("{} earlier steps", part.items.len());
            let line = self.opens_work("earlier", of, &words, false, cx);
            div().flex().pl(px(21.)).child(line).into_any_element()
        });
        let all = [items, count].into_iter().flatten();
        all.map(IntoElement::into_any_element).collect()
    }

    fn work_item(
        &self,
        item: &Item,
        kind: PartKind,
        is_running: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match kind {
            PartKind::Steps => self.step(item, is_running, window, cx),
            PartKind::Said => div()
                .pt(px(APART))
                .pb(px(APART / 2.))
                .child(self.said(item, window, cx))
                .into_any_element(),
        }
    }

    /// What it is doing now, when no step says so.
    fn live(&self, live: &Live, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let words = match live {
            Live::Stopping => "Stopping…".to_owned(),
            Live::Asking => "Waiting for you".to_owned(),
            Live::Preparing(words) => words.clone(),
            Live::Writing => "Writing".to_owned(),
            Live::Phase(phase) => phase_in_words(self.assistant.talk.asked.kind, *phase),
        };
        let mark = div().flex_none().size(px(14.)).flex().items_center().justify_center();
        let line = div().flex_1().min_w_0().truncate();
        let line = match live {
            // Nothing goes on until the user has answered.
            Live::Asking => line.child(words),
            _ => line.child(shimmering(words, theme, window, cx)),
        };
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .min_h(px(LINE))
            .child(mark.child(dot(theme.gold)))
            .child(line)
    }
}

fn phase_in_words(kind: Kind, phase: Phase) -> String {
    match phase {
        Phase::Starting => format!("Starting {}", kind.name()),
        Phase::Asked => format!("Waiting for {}", kind.model()),
        Phase::Thinking => "Thinking".to_owned(),
        Phase::Offline => "No connection. Trying again".to_owned(),
        Phase::Busy => format!("{} is busy. Trying again", kind.model()),
    }
}
