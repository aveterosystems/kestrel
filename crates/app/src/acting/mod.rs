//! Running the actions of `ecad_actions` from the window: away from the interface, one at a time, with how far it is in
//! the status bar and a way to stop it. What comes of one lands as one step.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use ecad_actions::{Action, Done, Run, world_of};
use ecad_route::{Progress, Watch};
use gpui::{Context, Task};

use crate::{background::in_background, workspace::Workspace};

/// The action on its way. It stops when this goes.
pub(crate) struct Acting {
    /// Such as "Routing nets".
    doing: String,
    along: Arc<Along>,
    progress: Option<Progress>,
    /// Most are done before anyone could read what is said of them.
    is_shown: bool,
    _tasks: [Task<()>; 2],
}

#[derive(Default)]
struct Along {
    stop: AtomicBool,
    progress: Mutex<Option<Progress>>,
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
    /// Hundreds of selected tracks would hide what was laid.
    AsBefore,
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
        let selects = match action {
            Action::RouteNets(_) => Selects::AsBefore,
            Action::RoundCorners { .. } => Selects::Arcs,
            _ => Selects::New,
        };
        let (revision, ready) = (self.editing.revision, self.ready_world(cx));
        let (along, unit) = (Arc::<Along>::default(), self.unit());
        let theirs = along.clone();
        let work = move || {
            let world = ready.unwrap_or_else(|| world_of(&board, &settings));
            action.run(&Run {
                world: &world,
                schematic: &schematic,
                watch: theirs.watch(&|progress| theirs.tell(progress)),
                length: &|length| format!("{} {}", unit.show(length as f64, 0), unit.name()),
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
                    _ if this.editing.revision != revision => {
                        this.flash("The board changed in the meantime. Try again.", cx)
                    }
                    Some(Ok(done)) => this.land_action(&done, selects, cx),
                    Some(Err(why)) => this.flash(why, cx),
                    None => this.flash("Internal error. Nothing was changed.", cx),
                }
            });
        });
        self.acting = Some(Acting {
            doing,
            along,
            progress: None,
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
                    let now = acting.along.progress.lock().ok().and_then(|progress| *progress);
                    if now != acting.progress || !acting.is_shown {
                        (acting.progress, acting.is_shown) = (now, true);
                        cx.notify();
                    }
                    true
                });
                if !is_on.unwrap_or(false) {
                    return;
                }
            }
        })
    }

    fn land_action(&mut self, done: &Done, selects: Selects, cx: &mut Context<Self>) {
        let selection = self.selection.clone();
        if let Some(change) = self.edit_all(&done.commands, cx)
            && !change.is_empty()
        {
            match selects {
                Selects::New => {}
                Selects::Arcs => self.select_new_arcs(&change, cx),
                Selects::AsBefore => self.select(selection, false, cx),
            }
        }
        self.flash(done.said.clone(), cx);
    }

    /// Stops the action. What was found by then is thrown away.
    pub(crate) fn stop_action(&mut self, cx: &mut Context<Self>) {
        if self.acting.take().is_some() {
            self.flash("Stopped. Nothing was changed.", cx);
        }
    }

    /// What the status bar says while an action runs.
    pub(crate) fn action_status(&self) -> Option<String> {
        let acting = self.acting.as_ref().filter(|acting| acting.is_shown)?;
        Some(so_far(&acting.doing, acting.progress))
    }
}

impl Along {
    fn watch<'a>(&'a self, tell: &'a (dyn Fn(Progress) + Sync)) -> Watch<'a> {
        Watch {
            stop: Some(&self.stop),
            progress: Some(tell),
        }
    }

    fn tell(&self, progress: Progress) {
        if let Ok(mut last) = self.progress.lock() {
            *last = Some(progress);
        }
    }
}

/// Such as "Routing nets, 3 in the way".
fn so_far(doing: &str, progress: Option<Progress>) -> String {
    match progress {
        None | Some(Progress::Meeting(0)) => format!("{doing}…"),
        Some(Progress::Meeting(nets)) => format!("{doing}, {nets} in the way"),
        Some(Progress::Shortening) => format!("{doing}, shortening tracks"),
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
        assert_eq!(so_far("Fanning out U3", None), "Fanning out U3…");
        assert_eq!(
            so_far("Routing nets", Some(Progress::Meeting(3))),
            "Routing nets, 3 in the way"
        );
        assert_eq!(
            so_far("Routing nets", Some(Progress::Shortening)),
            "Routing nets, shortening tracks"
        );
        assert_eq!(lower("Routing nets"), "routing nets");
    }
}
