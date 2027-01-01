//! Looking at one need, whose parts are then selected on the board, and saying that it isn't needed.

use ecad_actions::{Action, Saying};
use ecad_needs::{Key, Origin};
use gpui::{AnyElement, Context, prelude::*};

use super::Listed;
use crate::{
    layout::{Panel, TableTab},
    widgets::{opens, quiet},
    workspace::{Selection, View, Workspace},
};

/// What the user can say of one that is on the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Word {
    NotNeeded,
    TakeBack,
    /// Of one that the user has asked for.
    Remove,
}

impl Word {
    pub(crate) fn on(listed: &Listed) -> Self {
        match listed.need.origin {
            _ if listed.is_wrong => Self::TakeBack,
            Origin::User => Self::Remove,
            _ => Self::NotNeeded,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::NotNeeded => "Not needed",
            Self::TakeBack => "Needed after all",
            Self::Remove => "Remove",
        }
    }
}

impl Workspace {
    /// The one that is looked at, for as long as its parts are what is selected.
    pub(crate) fn chosen_need(&self) -> Option<&Listed> {
        let key = self.layout_needs.chosen.as_ref()?;
        let list = self.layout_needs.list.as_ref()?;
        let chosen = list.iter().find(|one| one.need.ask.key().as_ref() == Some(key))?;
        let is_selected = matches!(&self.selection, Selection::Parts(parts) if *parts == chosen.parts);
        is_selected.then_some(chosen)
    }

    pub(crate) fn is_chosen_need(&self, row: usize) -> bool {
        let one = self.layout_needs.list.as_ref().and_then(|list| list.get(row));
        one.is_some_and(|one| self.chosen_need().is_some_and(|chosen| std::ptr::eq(one, chosen)))
    }

    /// Selects the parts of one of the list, and brings them into view on the board.
    pub(crate) fn choose_need(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(list) = self.layout_needs.list.clone() else {
            return;
        };
        let Some(one) = list.get(row).filter(|one| !one.parts.is_empty()) else {
            return;
        };
        self.layout_needs.chosen = one.need.ask.key();
        self.choose_parts_from_table(one.parts.clone(), cx);
    }

    /// The same for something that looks unfinished.
    pub(crate) fn choose_unfinished(&mut self, row: usize, cx: &mut Context<Self>) {
        let list = self.layout_needs.unfinished.as_ref();
        if let Some(one) = list.and_then(|list| list.get(row)) {
            let parts = one.parts().to_vec();
            self.choose_parts_from_table(parts, cx);
        }
    }

    fn choose_parts_from_table(&mut self, parts: Vec<usize>, cx: &mut Context<Self>) {
        let table = self.settings.layout.dock;
        if matches!(self.view, View::Schematic | View::Simulate) {
            self.set_view(View::Board, cx);
        }
        self.select(Selection::Parts(parts), false, cx);
        self.keep_table(table, cx);
        cx.notify();
    }

    /// Keeps a table open that something was chosen from, also if the view gone to has a layout of its own.
    pub(crate) fn keep_table(&mut self, table: Option<TableTab>, cx: &mut Context<Self>) {
        if table.is_some() && self.settings.layout.dock != table {
            self.change_layout(cx, |l| {
                l.dock = table;
                l.show(Panel::Tables, true);
            });
        }
    }

    /// What stands over the rows of the table: a button to add one, and what can be said of the one looked at.
    pub(crate) fn layout_needs_head(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let add = quiet("add need", "Add", false, &self.theme)
            .debug_selector(|| "add need".into())
            .flex_none();
        let add = opens(add, cx, |this, at, window, cx| {
            this.ask_for_layout_need(Some(at), window, cx)
        });
        let chosen = self
            .chosen_need()
            .and_then(|one| Some((Word::on(one), one.need.ask.key()?)));
        let say = chosen.map(|(word, key)| {
            quiet("say of need", word.name(), false, &self.theme)
                .debug_selector(|| "say of need".into())
                .flex_none()
                .on_click(cx.listener(move |this, _, _, cx| this.say_of_need(word, key.clone(), cx)))
                .into_any_element()
        });
        [add.into_any_element()].into_iter().chain(say).collect()
    }

    /// Says of a need that it is wrong, or takes back what was said of it.
    pub(crate) fn say_of_need(&mut self, word: Word, key: Key, cx: &mut Context<Self>) {
        let saying = match word {
            Word::NotNeeded => Saying::Wrong(key),
            Word::TakeBack | Word::Remove => Saying::TakenBack(key),
        };
        self.act(Action::SetLayoutNeeds(vec![saying]), cx);
    }
}
