//! Giving nets other settings, as one step however many they are.

use std::sync::Arc;

use ecad_edit::Command;
use ecad_model::NetId;
use ecad_rules::{NetChange, NetRules, Rules};
use gpui::Context;

use super::{Ready, shown::Shown};
use crate::{checks::strokes_of, workspace::Workspace};

impl Workspace {
    /// What single nets ask for on the board as it is now. The error says why nobody knows.
    pub(super) fn ready_net_rules(&mut self) -> Result<&Ready, String> {
        let revision = self.editing.revision;
        let ready = self.net_rules.ready.take().filter(|ready| ready.revision == revision);
        let ready = match ready {
            Some(ready) => ready,
            None => {
                let settings = self.design.demands.board.as_ref().map_err(String::clone)?;
                let rules = Arc::new(Rules::new(self.editing.history().board(), settings, strokes_of));
                let gone = rules.nets_gone();
                Ready { revision, rules, gone }
            }
        };
        Ok(self.net_rules.ready.insert(ready))
    }

    /// The rules of the board as it is now.
    pub(crate) fn rules_now(&mut self) -> Result<Arc<Rules>, String> {
        Ok(self.ready_net_rules()?.rules.clone())
    }

    /// What these nets ask for and what counts for them.
    pub(super) fn shown_net_rules(&mut self, nets: &[NetId]) -> Result<Arc<Shown>, String> {
        let rules = self.ready_net_rules()?.rules.clone();
        if let Some((of, known, shown)) = &self.net_rules.shown
            && Arc::ptr_eq(of, &rules)
            && known == nets
        {
            return Ok(shown.clone());
        }
        let shown = Arc::new(Shown::new(&rules, nets));
        self.net_rules.shown = Some((rules, nets.to_vec(), shown.clone()));
        Ok(shown)
    }

    /// Changes what nets ask for, and says what the user should know of it. The error says why they can't have it.
    pub(super) fn change_net_rules(
        &mut self,
        nets: &[NetId],
        change: impl Fn(NetId, &mut NetRules) -> Result<(), String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let rules = self.ready_net_rules()?.rules.clone();
        let to = nets.iter().map(|&net| {
            let mut own = rules.net_rules(net);
            change(net, &mut own).map(|()| (net, own))
        });
        let to = to.collect::<Result<Vec<_>, _>>()?;
        self.take_in(rules.change_nets(&to)?, cx);
        Ok(())
    }

    /// The same where there is no box to say the error beneath.
    pub(super) fn choose_net_rules(
        &mut self,
        nets: &[NetId],
        change: impl Fn(NetId, &mut NetRules) -> Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        if let Err(why) = self.change_net_rules(nets, change, cx) {
            self.flash(why, cx);
        }
    }

    /// Goes over to other rules, as one step.
    pub(crate) fn take_in(&mut self, change: NetChange, cx: &mut Context<Self>) {
        let note = in_short(&change.notes);
        // What is on its way with the pointer was worked out for the rules as they are.
        self.put_back(cx);
        self.edit(&Command::NetRules(change), cx);
        if let Some(note) = note {
            self.flash(note, cx);
        }
    }
}

/// The first of the notes, and how many there are besides.
fn in_short(notes: &[String]) -> Option<String> {
    let (first, others) = notes.split_first()?;
    Some(match others.len() {
        0 => first.clone(),
        1 => format!("{first} {}", others[0]),
        more => format!("{first} And {more} more like it."),
    })
}
