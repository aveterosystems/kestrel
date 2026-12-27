//! Where each supply, load and power is from: a line beneath it, and the popover to write that in.

use ecad_actions::loads::Subject;
use ecad_sim::Basis;
use gpui::{AnyElement, Context, Entity, IntoElement, Styled, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{InputEvent, InputState};

use crate::{
    layout::Rect,
    overlays::Popover,
    widgets::{Seg, choice, field, heading, main_button, opens, press, refusal, rows::named, seg, tip},
    workspace::Workspace,
};

/// What a figure can be from, in the order of the buttons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum From {
    User,
    Document,
    Assumed,
}

const ALL: [(From, &str); 3] = [
    (From::User, "User"),
    (From::Document, "Document"),
    (From::Assumed, "Assumed"),
];

/// What is typed in the popover.
pub(super) struct Sourcing {
    subject: Subject,
    pub from: From,
    /// A note, the title of the document, or why it is assumed.
    pub words: Entity<InputState>,
    pub page: Entity<InputState>,
    /// How the figure follows from the document.
    pub note: Entity<InputState>,
    /// Why it can't be saved as it is.
    pub refused: Option<&'static str>,
    _entered: [Subscription; 3],
}

impl Workspace {
    /// Says beneath a figure where it is from, and opens the popover. `None` while there is no figure.
    pub(super) fn where_from(&self, subject: Subject, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = &self.theme;
        let words = subject.basis(&self.simulation.setup)?.in_words();
        let name = subject.in_words();
        let line = press(format!("from {name}"), format!("Source of {name}: {words}"), theme)
            .debug_selector(|| format!("from {name}"))
            .max_w_full()
            .text_size(px(12.))
            .text_color(theme.ink3)
            .hover(|s| s.text_color(theme.ink))
            .tooltip(tip(theme, words.clone(), String::new()))
            .child(div().min_w_0().truncate().child(words));
        let line = opens(line, cx, move |this, at, window, cx| {
            this.ask_where_from(subject.clone(), Some(at), window, cx);
        });
        Some(div().flex().min_w_0().child(line).into_any_element())
    }

    pub(super) fn ask_where_from(
        &mut self,
        subject: Subject,
        at: Option<Rect>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let none = String::new;
        let (from, words, page, note) = match subject.basis(&self.simulation.setup) {
            Some(Basis::User(note)) => (From::User, note.clone(), none(), none()),
            Some(Basis::Document { title, page, note }) => (From::Document, title.clone(), page.clone(), note.clone()),
            Some(Basis::Assumed(why)) => (From::Assumed, why.clone(), none(), none()),
            Some(Basis::Design) | None => (From::User, none(), none(), none()),
        };
        let inputs = [words, page, note].map(|words| cx.new(|cx| InputState::new(window, cx).default_value(words)));
        let entered = inputs.each_ref().map(|input| {
            cx.subscribe_in(input, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.keep_where_from(window, cx);
                }
            })
        });
        let [words, page, note] = inputs;
        let first = words.clone();
        self.simulation.sourcing = Some(Sourcing {
            subject,
            from,
            words,
            page,
            note,
            refused: None,
            _entered: entered,
        });
        self.open_popover(Popover::Sourcing, at, window, cx);
        first.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(crate) fn sourcing_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(sourcing) = &self.simulation.sourcing else {
            return vec![];
        };
        let theme = &self.theme;
        let row = |name: &'static str, input: &Entity<InputState>| {
            let typed = field(input, theme, window, cx).debug_selector(move || name.into());
            named(theme, name, div().pr(px(6.)).child(typed)).mb(px(6.))
        };
        let words = match sourcing.from {
            From::User => "Note",
            From::Document => "Title",
            From::Assumed => "Reason",
        };
        let title = match sourcing.subject.figure(&self.simulation.setup) {
            Some(figure) => format!("{}, {figure}", sourcing.subject.in_words()),
            None => sourcing.subject.in_words(),
        };
        let title = title[..1].to_uppercase() + &title[1..];
        let typed = row(words, &sourcing.words).into_any_element();
        let of_document = [("Page", &sourcing.page), ("Note", &sourcing.note)];
        let of_document = of_document.map(|(name, input)| row(name, input).into_any_element());
        let of_document = of_document.into_iter().filter(|_| sourcing.from == From::Document);
        let refused = refusal(sourcing.refused, theme).map(IntoElement::into_any_element);
        let on = ALL.iter().position(|(from, _)| *from == sourcing.from);
        let list = ALL.map(|(_, name)| choice(name)).into();
        let pick = |this: &mut Self, at: usize, window: &mut Window, cx: &mut Context<Self>| {
            if let Some(sourcing) = &mut this.simulation.sourcing {
                (sourcing.from, sourcing.refused) = (ALL[at].0, None);
                sourcing.words.update(cx, |input, cx| input.focus(window, cx));
            }
            cx.notify();
        };
        let from = seg("where from", Seg::Wide, list, on, theme, cx, pick)
            .w_full()
            .mt(px(2.))
            .mb(px(8.));
        let save = main_button("savesource", "Save", theme)
            .debug_selector(|| "savesource".into())
            .w_full()
            .mt(px(8.))
            .on_click(cx.listener(|this, _, window, cx| this.keep_where_from(window, cx)));
        let top = [heading(title).into_any_element(), from.into_any_element(), typed];
        let below = of_document.chain(refused).chain([save.into_any_element()]);
        top.into_iter().chain(below).collect()
    }

    /// Keeps what is typed, or says beneath it why that can't be.
    pub(super) fn keep_where_from(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sourcing) = &mut self.simulation.sourcing else {
            return;
        };
        let inputs = [&sourcing.words, &sourcing.page, &sourcing.note];
        let [words, page, note] = inputs.map(|input| input.read(cx).value().trim().to_owned());
        if sourcing.from == From::Document && words.is_empty() {
            sourcing.refused = Some("Enter the title of the document.");
            return cx.notify();
        }
        let basis = match sourcing.from {
            From::User => Basis::User(words),
            From::Document => Basis::Document {
                title: words,
                page,
                note,
            },
            From::Assumed => Basis::Assumed(words),
        };
        let subject = sourcing.subject.clone();
        self.close_overlay(window, cx);
        self.simulation.sourcing = None;
        self.change_setup(cx, |s| subject.set_basis(s.setup, basis));
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::{example, workspace::tests::open};

    fn first_load(this: &Workspace) -> Subject {
        let mut all = Subject::all(&this.simulation.setup).into_iter();
        all.find(|one| matches!(one, Subject::Load { .. })).unwrap()
    }

    #[gpui::test]
    fn a_source_is_written_by_hand_and_undone(cx: &mut TestAppContext) {
        let (view, cx) = open(example::design(), cx);
        let load = view.read_with(cx, |this, _| first_load(this));
        let of = |this: &Workspace| load.basis(&this.simulation.setup).unwrap().clone();
        let was = view.read_with(cx, |this, _| of(this));
        view.update_in(cx, |this, window, cx| {
            this.ask_where_from(load.clone(), None, window, cx);
            this.simulation.sourcing.as_mut().unwrap().from = From::Document;
            this.keep_where_from(window, cx);
            let sourcing = this.simulation.sourcing.as_ref().unwrap();
            assert_eq!(sourcing.refused, Some("Enter the title of the document."));
            let typed = [
                (&sourcing.words, " STM32G4 datasheet "),
                (&sourcing.page, "88"),
                (&sourcing.note, "all timers on"),
            ];
            for (input, words) in typed.map(|(input, words)| (input.clone(), words)) {
                input.update(cx, |input, cx| input.set_value(words, window, cx));
            }
            this.keep_where_from(window, cx);
            assert_eq!(of(this).in_words(), "STM32G4 datasheet, page 88: all timers on");
            assert!(this.simulation.sourcing.is_none());
            this.run("undo", window, cx);
            assert_eq!(of(this), was);
            // A new figure is the user's, whatever the last one was from.
            this.run("redo", window, cx);
            let Subject::Load { part, net } = &load else { panic!() };
            let (part, net) = (
                this.design.facts.part_of[part.as_str()],
                this.design.board.net(net).unwrap(),
            );
            this.figure_typed(super::super::Figure::Takes(net, part), "0.123", cx);
            assert_eq!(of(this), Basis::default());
        });
    }
}
