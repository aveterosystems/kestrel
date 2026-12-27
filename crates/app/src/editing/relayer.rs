//! Going over to the board with other copper layers, and back.
//!
//! That is another file, read again, and nothing that was worked out from the board holds for it. So it is made ready
//! away from the interface, and then takes over at once.

use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_edit::{History, Relayered};
use ecad_model::LayerId;
use ecad_sim::Neck;
use gpui::{AppContext, Context};

use crate::{
    design::{
        Design,
        board_file::BoardFile,
        relayered::{OtherLayers, rules_name_layers},
    },
    drawings::shows::BoardShows,
    editing::{Editing, groups::Grouped},
    workspace::{Selection, Workspace},
};

/// The steps that give a board other copper layers.
pub(crate) const ADD_LAYERS: &str = "Add copper layers";
pub(crate) const REMOVE_LAYERS: &str = "Remove copper layers";
pub(crate) const SET_STACKUP: &str = "Set stackup";

/// A file of the board with some copper layers.
pub(super) struct Layered {
    file: Arc<BoardFile>,
    /// What the simulation setup says of layers, by their names in this file.
    setup: OfLayers,
}

type OfLayers = (BTreeMap<String, f64>, Vec<Neck>);

/// The same for layers that have other names now. What is said of a layer that went is dropped.
pub(crate) fn under_new_names((thickness, necks): &OfLayers, names: &BTreeMap<String, String>) -> OfLayers {
    let thickness = thickness
        .iter()
        .filter_map(|(name, um)| Some((names.get(name)?.clone(), *um)));
    let necks = necks.iter().cloned().filter_map(|neck| {
        let layer = names.get(&neck.layer)?.clone();
        Some(Neck { layer, ..neck })
    });
    (thickness.collect(), necks.collect())
}

impl Layered {
    /// The file that the design was opened from.
    pub fn first(design: &Design) -> Vec<Self> {
        let first = |file: &Arc<BoardFile>| Self {
            file: file.clone(),
            setup: OfLayers::default(),
        };
        design.file.iter().map(first).collect()
    }
}

impl Editing {
    /// How many files the states of the board belong to.
    pub(crate) fn files(&self) -> usize {
        self.files.len()
    }

    /// Leaves out the files of states that are gone from the history.
    pub(crate) fn forget_files(&mut self, left: usize) {
        self.files.truncate(left);
    }

    /// Whether the board with other copper layers is still being worked out.
    pub(crate) fn is_relayering(&self) -> bool {
        self.relayering.is_some()
    }
}

impl Workspace {
    /// Gives the board the copper layers of a plan, as one step. What is on a layer that goes is deleted with it.
    pub(crate) fn relayer(&mut self, plan: Relayered, name: &'static str, cx: &mut Context<Self>) {
        self.put_back(cx);
        self.show_proposal(false, cx);
        let board = self.editing.history.board();
        let old = |layer: LayerId| board.layers.get(usize::from(layer.0)).map(|l| l.name.to_string());
        let names = plan
            .copper
            .iter()
            .filter_map(|(new, was)| Some((old((*was)?)?, new.name.to_string())));
        let names: BTreeMap<String, String> = names.collect();
        let (design, history) = (self.design.clone(), self.editing.history.clone());
        let work = move || design.relayered(history, &plan, name);
        self.go_to_other_layers(work, Some(names), cx);
    }

    /// Whether the board has other copper layers after so many steps. Then it is on its way there.
    pub(super) fn goes_to_other_layers(&mut self, step: usize, cx: &mut Context<Self>) -> bool {
        let to = self.editing.history.file_at(step);
        if to == self.editing.history.file() {
            return false;
        }
        if let Some(layered) = self.editing.files.get(to) {
            let (file, design, mut history) = (layered.file.clone(), self.design.clone(), self.editing.history.clone());
            let work = move || {
                history.go_to(step);
                Ok(design.with_file(history, file))
            };
            self.go_to_other_layers(work, None, cx);
        }
        true
    }

    /// Goes over to the board of a proposal that has other copper layers, as one step. `names` has what each layer of
    /// the board as it is now is called there.
    pub(crate) fn go_to_whole(
        &mut self,
        whole: &Design,
        names: &BTreeMap<String, String>,
        name: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.forget_refilling(cx);
        let made = self.design.with_board_of(whole, self.editing.history.clone(), name);
        self.take_other_layers(made, Some(names.clone()), cx);
        self.catch_up_draft(cx);
    }

    /// Goes back to the design from before that, as if it had never been gone to. `files` is how many files its history
    /// had then.
    pub(crate) fn leave_whole(&mut self, design: &Design, history: History, files: usize, cx: &mut Context<Self>) {
        self.forget_refilling(cx);
        self.editing.forget_files(files);
        let design = design.clone();
        self.take_other_layers(OtherLayers { history, design }, None, cx);
        self.refill_changes(&[], cx);
        self.catch_up_draft(cx);
    }

    /// Works out the board with other layers and goes over to it, unless something else has changed meanwhile. For new
    /// layers `names` has what each of the old ones is called from then on.
    fn go_to_other_layers(
        &mut self,
        work: impl FnOnce() -> Result<OtherLayers, String> + Send + 'static,
        names: Option<BTreeMap<String, String>>,
        cx: &mut Context<Self>,
    ) {
        if self.editing.relayering.is_some() {
            return;
        }
        // Copper that arrived meanwhile would be another state of the board.
        self.forget_refilling(cx);
        let before = self.revisions();
        let work = move || {
            let made = work()?;
            let has_rules = rules_name_layers(&made.design.board);
            Ok((made, has_rules))
        };
        // A fault in this must not take down a board with changes that are not saved.
        let made = cx.background_spawn(async move {
            let fault = Err("Internal error.".to_owned());
            catch_unwind(AssertUnwindSafe(work)).unwrap_or(fault)
        });
        self.editing.relayering = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.editing.relayering = None;
                let is_same = this.revisions() == before;
                match made {
                    Ok((made, has_rules)) if is_same => {
                        this.take_other_layers(made, names, cx);
                        if has_rules {
                            this.flash("Some custom rules refer to inner layers. Check they still apply.", cx);
                        }
                    }
                    Ok(_) => this.flash("The design changed in the meantime. The layers weren't changed.", cx),
                    Err(why) => this.flash(why, cx),
                }
                this.refill_changes(&[], cx);
                // The nets of the schematic waited for it.
                this.catch_up_draft(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Goes over to the board with other layers, and starts everything over that is worked out from it.
    fn take_other_layers(
        &mut self,
        made: OtherLayers,
        names: Option<BTreeMap<String, String>>,
        cx: &mut Context<Self>,
    ) {
        self.setup_follows(&made, names, cx);
        self.solo = None;
        self.forget_checks(cx);
        self.forget_routing(cx);
        let editing = &mut self.editing;
        editing.history = made.history;
        editing.since.clear();
        editing.nudged = None;
        editing.grouped = Grouped::default();
        (editing.patching, editing.patch_again, editing.catching_up) = (None, false, None);
        editing.revision += 1;
        editing.version += 1;
        editing.caught_up += 1;
        self.design = Arc::new(made.design);
        self.board_shows = BoardShows {
            layer: 0,
            seen: BoardShows::new(&self.design).seen,
            ..self.board_shows.clone()
        };
        self.selection = Selection::Nothing;
        self.pointer.forget_design();
        self.stack_page.restacked();
        self.results_are_old(cx);
        self.connect(cx);
        self.board_replaced(cx);
        self.fill_browser(cx);
        self.get_ready_to_route(cx);
        self.keep_recovery(cx);
        self.library_follows(cx);
    }

    /// Takes the simulation setup along, which names some layers.
    fn setup_follows(&mut self, made: &OtherLayers, names: Option<BTreeMap<String, String>>, cx: &mut Context<Self>) {
        let setup = &self.simulation.setup;
        let now: OfLayers = (setup.copper.thickness_um.clone(), setup.necks.clone());
        let files = &mut self.editing.files;
        if let Some(last) = files.get_mut(self.editing.history.file()) {
            last.setup = now.clone();
        }
        if let (Some(names), Some(file)) = (names, &made.design.file) {
            files.push(Layered {
                file: file.clone(),
                setup: under_new_names(&now, &names),
            });
        }
        let layered = files.get(made.history.file()).map(|layered| layered.setup.clone());
        if let Some(there) = layered.filter(|there| *there != now) {
            self.change_setup(cx, |s| (s.setup.copper.thickness_um, s.setup.necks) = there);
        }
    }
}
