//! What a rule covers on the board, worked out in the background and lit there.

use std::sync::Arc;

use ecad_render::Item;
use ecad_rules::{ClassPart, ItemId, Reason, Rules, Sides};
use gpui::{AppContext, Context, Task};

use super::RulesTab;
use crate::{
    routing::drawn,
    workspace::{Selection, Workspace},
};

/// What some rules cover together.
pub(super) struct Covered {
    by: Vec<Reason>,
    rules: Arc<Rules>,
    /// `None` until it is worked out.
    items: Option<Arc<Vec<Item>>>,
    _working: Task<()>,
}

impl Covered {
    pub fn count(&self) -> Option<usize> {
        // A rule area covers a place, not things.
        let is_area = matches!(self.by[..], [Reason::Keepout(_)]);
        self.items.as_ref().filter(|_| !is_area).map(|items| items.len())
    }
}

impl Workspace {
    /// The rules whose things are lit: the one that is chosen, or the two classes whose clearance is.
    fn rules_to_light(&self) -> Vec<Reason> {
        let class = |class| Reason::Class(class, ClassPart::Usual);
        match (&self.design_rules.chosen, self.design_rules.picked) {
            (Some(chosen), _) if self.shows_rules(RulesTab::All) => vec![chosen.from],
            (_, Some(Sides::Classes(a, b))) if self.shows_rules(RulesTab::Clearances) => vec![class(a), class(b)],
            _ => vec![],
        }
    }

    /// Works out what the rules on show cover, unless that is known or on its way.
    pub(super) fn cover_on_show(&mut self, rules: &Arc<Rules>, cx: &mut Context<Self>) {
        self.find_chosen_again(rules);
        let by = self.rules_to_light();
        let covered = self.design_rules.covered.as_ref();
        if by.is_empty() || covered.is_some_and(|known| known.by == by && Arc::ptr_eq(&known.rules, rules)) {
            return;
        }
        let (asked, on) = (by.clone(), rules.clone());
        let work = cx.background_spawn(async move {
            let board = on.board();
            let is_covered = |id: &ItemId| {
                let item = id.find(board);
                item.is_some_and(|item| asked.iter().any(|rule| on.covers(*rule, item)))
            };
            ItemId::all(board).filter(is_covered).map(drawn).collect::<Vec<_>>()
        });
        let working = cx.spawn(async move |this, cx| {
            let items = work.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                if let Some(covered) = &mut this.design_rules.covered {
                    covered.items = Some(Arc::new(items));
                    this.light_selected(None, cx);
                    cx.notify();
                }
            });
        });
        self.design_rules.covered = Some(Covered {
            by,
            rules: rules.clone(),
            items: None,
            _working: working,
        });
    }

    /// The rule that is chosen may have another number since the file changed, or may be gone.
    fn find_chosen_again(&mut self, rules: &Arc<Rules>) {
        let list = self.listed_rules(rules);
        let chosen = &mut self.design_rules.chosen;
        let place = chosen.as_ref().and_then(|chosen| chosen.place(&list));
        *chosen = place.map(|place| super::Chosen::of(&list[place]));
    }

    /// Puts the light out when what it was for is no longer on show.
    pub(crate) fn rules_follow(&mut self, cx: &mut Context<Self>) {
        let wanted = self.rules_to_light();
        if self
            .design_rules
            .covered
            .take_if(|covered| covered.by != wanted)
            .is_some()
        {
            self.light_selected(None, cx);
        }
    }

    /// Leaves the rule or the value that is looked at. Its things are no longer lit.
    pub(crate) fn leave_rule(&mut self, cx: &mut Context<Self>) {
        (self.design_rules.chosen, self.design_rules.picked) = (None, None);
        self.rules_follow(cx);
    }

    /// What to light for the rules on show while nothing else is looked at. `None` also while the drawing is behind the
    /// board, as things may have other numbers on it.
    pub(crate) fn items_of_rules(&self) -> Option<Arc<Vec<Item>>> {
        let is_free = self.selection == Selection::Nothing && self.chosen_finding().is_none();
        let covered = self.design_rules.covered.as_ref();
        covered.filter(|_| is_free && !self.editing.is_behind())?.items.clone()
    }
}
