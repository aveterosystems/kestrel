//! Routing whole nets: those that are selected, or all that are open. What that means is up to `ecad_route`; this
//! runs it away from the interface, shows how far it is, and lands it as one step.
//!
//! - `popover`: the choices, which open from the command
//! - `summary`: what became of the connections, in words

mod popover;
mod summary;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

use ecad_edit::Item;
use ecad_model::{LayerSet, NetId};
use ecad_route::{Many, ManyOptions, Progress, Watch, World, route_nets};
use ecad_rules::Rules;
use gpui::{Context, Task, Window};

use crate::{
    background::in_background,
    checks::strokes_of,
    overlays::Popover,
    workspace::{Workspace, drawn},
};

/// What is chosen for routing nets, and the work while it runs.
#[derive(Default)]
pub(crate) struct Autorouting {
    /// Every open net, even though some are selected.
    pub all: bool,
    /// The layers not to use.
    pub without: LayerSet,
    running: Option<Running>,
}

/// Work on its way. It stops when this goes.
struct Running {
    along: Arc<Along>,
    /// How far it is, as last shown.
    progress: Option<Progress>,
    _tasks: [Task<()>; 2],
}

#[derive(Default)]
struct Along {
    stop: AtomicBool,
    progress: Mutex<Option<Progress>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.along.stop.store(true, Ordering::Relaxed);
    }
}

/// How often the status bar follows the work.
const LOOK: Duration = Duration::from_millis(200);

impl Workspace {
    /// Opens the choices for routing nets.
    pub(crate) fn ask_to_autoroute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.autorouting.running.is_some() {
            return self.flash("Already routing. Click the status bar to stop.", cx);
        }
        self.autorouting.all = self.open_nets_selected().is_empty();
        self.open_popover(Popover::Autoroute, None, window, cx);
    }

    /// Why nets cannot be routed now.
    pub(crate) fn why_not_autoroute(&self) -> Option<&'static str> {
        (self.to_route() == Some(0)).then_some("Everything is routed.")
    }

    /// The nets of what is selected that have connections left to route. Those of a part are the nets of its pads.
    fn open_nets_selected(&self) -> Vec<NetId> {
        let board = &self.design.board;
        let mut nets = self.lit_nets();
        for item in self.selected_on_board() {
            match item {
                Item::Footprint(n) => {
                    let part = board.footprints.get(n as usize);
                    nets.extend(part.iter().flat_map(|part| part.pads.iter()).map(|pad| pad.net));
                }
                item => nets.push(drawn(item).net(board)),
            }
        }
        nets.sort_unstable();
        nets.dedup();
        nets.retain(|net| *net != NetId::NONE);
        let connections = self.connections.as_ref();
        connections.map_or(Vec::new(), |known| known.state.nets_to_route(nets))
    }

    /// Routes the chosen nets away from the interface.
    pub(crate) fn autoroute(&mut self, cx: &mut Context<Self>) {
        let Ok(settings) = self.design.demands.board.clone() else {
            return self.flash("Couldn't read this board's rules.", cx);
        };
        let board = self.editing.history().board().clone();
        let layers = board
            .copper()
            .filter(|&layer| !self.autorouting.without.contains(layer));
        let options = ManyOptions {
            nets: if self.autorouting.all {
                Vec::new()
            } else {
                self.open_nets_selected()
            },
            layers: layers.collect(),
            ..ManyOptions::default()
        };
        let (revision, ready) = (self.editing.revision, self.ready_world(cx));
        let along = Arc::<Along>::default();
        let theirs = along.clone();
        let routed = in_background(
            move || {
                let world =
                    ready.unwrap_or_else(|| Arc::new(World::new(Arc::new(Rules::new(&board, &settings, strokes_of)))));
                let tell = |progress| {
                    if let Ok(mut last) = theirs.progress.lock() {
                        *last = Some(progress);
                    }
                };
                let watch = Watch {
                    stop: Some(&theirs.stop),
                    progress: Some(&tell),
                };
                route_nets(&world, &options, watch)
            },
            cx,
        );
        let landing = cx.spawn(async move |this, cx| {
            let routed = routed.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.autorouting.running = None;
                match routed {
                    Some(Some(many)) => this.land_autoroute(&many, revision, cx),
                    Some(None) => this.flash("Stopped. Nothing was routed.", cx),
                    None => this.flash("Internal error. Nothing was routed.", cx),
                }
            });
        });
        self.autorouting.running = Some(Running {
            along,
            progress: None,
            _tasks: [landing, self.follow_autoroute(cx)],
        });
        cx.notify();
    }

    fn follow_autoroute(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let is_on = this.update(cx, |this, cx| {
                    let Some(running) = &mut this.autorouting.running else {
                        return false;
                    };
                    let now = running.along.progress.lock().ok().and_then(|progress| *progress);
                    if now != running.progress {
                        running.progress = now;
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

    fn land_autoroute(&mut self, many: &Many, revision: u64, cx: &mut Context<Self>) {
        if self.editing.revision != revision {
            return self.flash("The board changed in the meantime. Try again.", cx);
        }
        if let Some(command) = many.command() {
            // Hundreds of selected tracks would hide what was laid.
            let selection = self.selection.clone();
            self.edit(&command, cx);
            self.select(selection, false, cx);
        }
        self.flash(summary::of(many, self.settings.unit), cx);
    }

    /// Stops routing. What was found by then is thrown away.
    pub(crate) fn stop_autoroute(&mut self, cx: &mut Context<Self>) {
        if self.autorouting.running.take().is_some() {
            self.flash("Stopped. Nothing was routed.", cx);
        }
    }

    /// What the status bar says while nets are being routed.
    pub(crate) fn autoroute_status(&self) -> Option<String> {
        let running = self.autorouting.running.as_ref()?;
        Some(summary::so_far(running.progress))
    }
}
