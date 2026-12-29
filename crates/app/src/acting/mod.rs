//! Running the actions of `ecad_actions` from the window: away from the interface, one at a time, with how far it is in
//! the status bar and a way to stop it. What comes of one lands as one step.
//!
//! - this file: running one, following it and stopping it, and those that change the board
//! - `report`: the places that one asks to be looked at, listed until they are closed
//! - `sheets`: arranging a sheet

mod report;
mod sheets;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use ecad_actions::{Action, Done, Run, Watch, world_of};
use ecad_edit::Item;
use ecad_model::NetId;
use gpui::{Context, Task};

pub(crate) use report::Report;

use crate::{
    background::in_background,
    drawings::film::Snapshot,
    layout::TableTab,
    workspace::{Selection, Workspace},
};

/// The action on its way. It stops when this goes.
pub(crate) struct Acting {
    /// Such as "Routing nets".
    doing: String,
    along: Arc<Along>,
    /// How far it was when it was last shown.
    so_far: String,
    /// Most are done before anyone could read what is said of them.
    is_shown: bool,
    _tasks: [Task<()>; 2],
}

#[derive(Default)]
struct Along {
    stop: AtomicBool,
    so_far: Mutex<String>,
    /// The board as it stands, if it wasn't shown yet.
    stands: Mutex<Option<Snapshot>>,
}

impl Drop for Acting {
    fn drop(&mut self) {
        self.along.stop.store(true, Ordering::Relaxed);
    }
}

/// What is selected once an action has landed.
enum Selects {
    New,
    Arcs,
    /// The tracks in place of those that were selected.
    Tracks,
    /// Hundreds of selected tracks would hide what was laid.
    AsBefore,
    /// A track of each net that was selected, as the bends of one are in place of the selected track.
    SameNets,
}

/// How often the status bar follows the work.
const LOOK: Duration = Duration::from_millis(200);

impl Workspace {
    /// Why no action can be started now.
    pub(crate) fn why_not_act(&self) -> Option<String> {
        let acting = self.acting.as_ref()?;
        let doing = lower(&acting.doing);
        Some(format!("Already {doing}. Click the status bar to stop."))
    }

    /// Takes an action on the board as it is now.
    pub(crate) fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_act() {
            return self.flash(why, cx);
        }
        let Ok(settings) = self.design.demands.board.clone() else {
            return self.flash("Couldn't read this board's rules.", cx);
        };
        let (board, schematic) = (self.editing.history().board().clone(), self.design.schematic.clone());
        let doing = action.doing(&board);
        // Its last command only says how pads are joined.
        let name = matches!(action, Action::AddSupplyAreas(_)).then_some("Add supply areas");
        let is_placing = matches!(action, Action::PlaceParts(_));
        let selects = match action {
            Action::RouteNets(_) | Action::PlaceParts(_) | Action::AddSupplyAreas(_) => Selects::AsBefore,
            Action::MatchLengths(_) => Selects::SameNets,
            Action::RoundCorners { .. } => Selects::Arcs,
            Action::SmoothTracks { .. } => Selects::Tracks,
            _ => Selects::New,
        };
        let (revision, ready) = (self.editing.revision, self.ready_world(cx));
        let unit = self.unit();
        let work = move |watch: Watch| {
            let world = ready.unwrap_or_else(|| world_of(&board, &settings));
            action.run(&Run {
                world: &world,
                schematic: &schematic,
                watch,
                length: &|length| format!("{} {}", unit.short(length as f64), unit.name()),
            })
        };
        let land = move |this: &mut Self, done: Done, cx: &mut Context<Self>| {
            if this.editing.revision != revision {
                return this.flash("The board changed in the meantime. Try again.", cx);
            }
            let shows_needs = is_placing && !done.left.is_empty() && !this.is_trying();
            this.land_action(done, name, selects, cx);
            // The list says which needs the new places miss.
            if shows_needs {
                this.keep_table(Some(TableTab::Needs), cx);
            }
        };
        self.carry_out(doing, work, land, cx);
    }

    /// Does the work away from the interface and hands what comes of it to `land`, or says why nothing did.
    fn carry_out<T: Send + 'static>(
        &mut self,
        doing: String,
        work: impl FnOnce(Watch) -> Result<T, String> + Send + 'static,
        land: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        // What the one before had to say may be out of date by the time this one lands.
        self.report = None;
        let along = Arc::<Along>::default();
        let (theirs, before) = (along.clone(), self.snapshot());
        let work = move || {
            work(Watch {
                stop: Some(&theirs.stop),
                so_far: Some(&|so_far| theirs.tell(so_far)),
                board: Some(&|board| theirs.show(before.clone().with(board))),
            })
        };
        let done = in_background(work, cx);
        let landing = cx.spawn(async move |this, cx| {
            let done = done.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.acting = None;
                cx.notify();
                match done {
                    Some(Ok(done)) => land(this, done, cx),
                    Some(Err(why)) => this.flash(why, cx),
                    None => this.flash("Internal error. Nothing was changed.", cx),
                }
                this.end_action(cx);
            });
        });
        self.acting = Some(Acting {
            doing,
            along,
            so_far: String::new(),
            is_shown: false,
            _tasks: [landing, self.follow_action(cx)],
        });
    }

    fn follow_action(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let is_on = this.update(cx, |this, cx| {
                    let Some(acting) = &mut this.acting else {
                        return false;
                    };
                    let now = acting
                        .along
                        .so_far
                        .lock()
                        .map_or_else(|_| String::new(), |now| now.clone());
                    if now != acting.so_far || !acting.is_shown {
                        (acting.so_far, acting.is_shown) = (now, true);
                        cx.notify();
                    }
                    let stands = acting.along.stands.lock().ok().and_then(|mut stands| stands.take());
                    if let Some(stands) = stands {
                        this.action_moved(stands, cx);
                    }
                    true
                });
                if !is_on.unwrap_or(false) {
                    return;
                }
            }
        })
    }

    /// As a step called `name`, or else as its last command is called.
    fn land_action(&mut self, done: Done, name: Option<&'static str>, selects: Selects, cx: &mut Context<Self>) {
        let (selection, nets) = (self.selection.clone(), self.nets_selected());
        // Whoever watched sees only what comes after that.
        let before = self.end_action(cx).unwrap_or_else(|| self.snapshot());
        let change = match name {
            Some(name) => self.edit_as(&done.commands, name, cx),
            None => self.edit_all(&done.commands, cx),
        };
        if let Some(change) = change
            && !change.is_empty()
        {
            self.film_from(&before, cx);
            match selects {
                Selects::New => {}
                Selects::Arcs => self.select_new_arcs(&change, cx),
                Selects::Tracks => self.select_smoothed(selection, &change, cx),
                Selects::AsBefore => self.select(selection, false, cx),
                Selects::SameNets => {
                    let tracks = &self.design.board.tracks;
                    let on = |net: &NetId| tracks.iter().position(|track| track.net == *net);
                    let on = nets.iter().filter_map(on).map(|at| Item::Track(at as u32));
                    // Set here, as `select` would also move the view there.
                    self.selection = Selection::of(on.collect::<Vec<_>>());
                    self.find_groups();
                    self.light_selected(None, cx);
                }
            }
        }
        match done.places.is_empty() {
            true => self.flash(done.said, cx),
            false => self.report(done.said, done.places, cx),
        }
    }

    /// Stops the action. What was found by then is thrown away.
    pub(crate) fn stop_action(&mut self, cx: &mut Context<Self>) {
        if self.acting.take().is_some() {
            self.end_action(cx);
            self.flash("Stopped. Nothing was changed.", cx);
        }
    }

    /// What the status bar says while an action runs.
    pub(crate) fn action_status(&self) -> Option<String> {
        let acting = self.acting.as_ref().filter(|acting| acting.is_shown)?;
        Some(with_so_far(&acting.doing, &acting.so_far))
    }
}

impl Along {
    fn tell(&self, so_far: String) {
        if let Ok(mut last) = self.so_far.lock() {
            *last = so_far;
        }
    }

    fn show(&self, snapshot: Snapshot) {
        if let Ok(mut stands) = self.stands.lock() {
            *stands = Some(snapshot);
        }
    }
}

/// Such as "Routing nets, 3 in the way".
pub(crate) fn with_so_far(doing: &str, so_far: &str) -> String {
    match so_far {
        "" => format!("{doing}…"),
        so_far => format!("{doing}, {so_far}"),
    }
}

fn lower(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().map(|first| first.to_ascii_lowercase());
    first.into_iter().chain(letters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_bar_says_how_far_it_is() {
        assert_eq!(with_so_far("Fanning out U3", ""), "Fanning out U3…");
        assert_eq!(
            with_so_far("Routing nets", "3 in the way"),
            "Routing nets, 3 in the way"
        );
        assert_eq!(lower("Routing nets"), "routing nets");
    }
}
