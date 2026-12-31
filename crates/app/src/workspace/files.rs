//! Opening a design and saving files.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{AppContext, Context, PathPromptOptions, Window};

use crate::{
    board_setup::{ClassesPage, LimitsPage, SignalsPage, StackPage, TestingPage},
    design::{Design, open::open_with},
    design_rules::DesignRules,
    drawings::shows::BoardShows,
    editing::{RecoveryCopy, Then},
    net_rules::NetRulesPanel,
    outlines::Outlines,
    settings::home::home,
    sheet_shapes::is_picture,
    sheet_tools::SheetTools,
    simulate::Simulation,
    start::Start,
    workspace::{Workspace, motion::Sliding, selection::Selection, views::View},
};

impl Workspace {
    pub(crate) fn ask_for_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(Some(paths)) => {
                    if let Some(p) = paths.into_iter().next() {
                        this.open_file(p, window, cx);
                    }
                }
                Ok(None) => {}
                Err(e) => this.flash(format!("Couldn't open the file dialogue: {e}"), cx),
            });
        })
        .detach();
    }

    /// Opens a design, and asks first if there are changes that would be lost. What comes in a zip is a part from a
    /// part site, a PDF is a datasheet, and a picture goes on the sheet.
    pub(crate) fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let is = |kind| path.extension().is_some_and(|end| end.eq_ignore_ascii_case(kind));
        if is("zip") {
            self.import_zip(path, window, cx);
        } else if is("pdf") {
            self.take_document(path, cx);
        } else if is_picture(&path) {
            self.place_picture_of(path, window, cx);
        } else {
            self.leave(Then::Open(path), window, cx);
        }
    }

    /// Asks for a name and makes an empty project of that name, in a folder of its own.
    pub(crate) fn ask_for_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_new_path(&self.folder_beside(), Some("New project"));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut folder))) = asked.await else { return };
            if folder
                .extension()
                .is_some_and(|kind| kind.to_string_lossy().starts_with("kicad_"))
            {
                folder.set_extension("");
            }
            let made = cx
                .background_spawn(async move { ecad_kicad::new_project(&folder) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match made {
                Ok(project) => {
                    this.run_when_open = vec!["vsch"];
                    this.read_file(project, None, window, cx);
                }
                Err(e) => this.flash(format!("Couldn't create the project. {e}"), cx),
            });
        })
        .detach();
    }

    /// The folder that the open project's folder is in, or the user's own.
    fn folder_beside(&self) -> PathBuf {
        let project = self.file.as_deref().and_then(Path::parent);
        project.and_then(Path::parent).map_or_else(home, Path::to_owned)
    }

    /// Reads a design away from the interface, with what a recovery copy has if there is one.
    pub(crate) fn read_file(
        &mut self,
        path: PathBuf,
        copy: Option<RecoveryCopy>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let revisions = self.revisions();
        // Another project starts as it is drawn.
        let style = ecad_render::SheetStyle {
            variant: None,
            ..self.sheet_style()
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.flash(format!("Opening {name}."), cx);
        let read = {
            let path = path.clone();
            let failed = format!("Couldn't open {name} (internal error).");
            // A fault while reading must not take down what is already open.
            cx.background_spawn(async move {
                let read = AssertUnwindSafe(|| open_with(&path, copy.as_ref(), style));
                (catch_unwind(read).unwrap_or(Err(failed)), copy)
            })
        };
        cx.spawn_in(window, async move |this, cx| {
            let (found, copy) = read.await;
            let _ = this.update_in(cx, |this, window, cx| match found {
                // Something was changed while it was being read.
                Ok(_) if this.revisions() != revisions && this.has_changes() => this.open_file(path, window, cx),
                Ok(d) => {
                    this.settings.opened(&path);
                    this.menu_stamp = Default::default();
                    this.save_settings_soon(cx);
                    match d.note.clone() {
                        Some(note) => this.flash(note, cx),
                        None => this.toast = None,
                    }
                    this.set_design(d, Some(path), cx);
                    this.recovery_opened(copy, window, cx);
                    this.picture_soon(window, cx);
                    let name = this.select_when_open.take();
                    this.select_named(name, cx);
                    for id in std::mem::take(&mut this.run_when_open) {
                        this.run(id, window, cx);
                    }
                }
                Err(e) => {
                    this.run_when_open.clear();
                    this.flash(e, cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn set_design(&mut self, design: Design, file: Option<PathBuf>, cx: &mut Context<Self>) {
        self.solo = None;
        self.assembly = None;
        if let Err(e) = self.save_setup() {
            self.flash(format!("Couldn't save the previous simulation setup: {e}"), cx);
        }
        self.keep_glance();
        self.start = Start::default();
        if self.has_nothing_open() {
            // The design appears in its place, and doesn't slide there from the opening screen.
            self.sliding = Sliding::default();
        }
        self.forget_checks(cx);
        self.forget_refilling(cx);
        self.forget_routing(cx);
        self.proposals = Default::default();
        self.drop_films(cx);
        self.report = None;
        self.editing.open(&design);
        self.drafting.open(&design);
        self.sheet_tools = SheetTools::default();
        self.find_text.forget_design();
        self.open_pages(&design);
        self.colouring = None;
        self.layout_needs = Default::default();
        self.design = Arc::new(design);
        // Another project stops a circuit run of the last one.
        self.circuit_follows_project();
        self.edition += 1;
        let is_same_project = self.file == file;
        self.forget_versions(is_same_project);
        self.file = file;
        self.forget_assistant(is_same_project);
        self.browse_opened();
        self.names_opened();
        self.selection = Selection::Nothing;
        self.tables.only = None;
        self.tool = "select";
        self.pointer.forget_design();
        self.connect(cx);
        self.watch_new_schematic(cx);
        self.board_opened(cx);
        self.set_sheet(0, cx);
        self.follow_sheet_style(cx);
        match (self.design.has_board, self.design.sheets.is_empty()) {
            (false, false) => self.set_view(View::Schematic, cx),
            _ if self.view == View::Simulate => self.simulate(self.result_kind, cx),
            (true, true) => self.set_view(View::Board, cx),
            _ => {}
        }
        self.fill_browser(cx);
        cx.notify();
    }

    /// Everything that shows or sets something of a board begins again for another one.
    fn open_pages(&mut self, design: &Design) {
        self.outlines = Outlines::default();
        self.export.open(design);
        self.stack_page = StackPage::default();
        self.classes_page = ClassesPage::default();
        self.limits_page = LimitsPage::default();
        self.net_rules = NetRulesPanel::default();
        self.design_rules = DesignRules::default();
        self.signals_page = SignalsPage::default();
        self.testing_page = TestingPage::default();
        self.simulation = Simulation::new(design);
        self.board_shows = BoardShows::opened(design, &self.settings);
    }

    /// Goes over to a design with another board but the same schematic, whose steps can still be undone.
    pub(crate) fn go_to_board(&mut self, design: Arc<Design>, history: ecad_edit::History, cx: &mut Context<Self>) {
        self.forget_checks(cx);
        self.forget_refilling(cx);
        self.forget_routing(cx);
        self.editing.replace_history(history);
        self.open_pages(&design);
        self.layout_needs = Default::default();
        self.design = design;
        self.selection = Selection::Nothing;
        self.pointer.forget_design();
        self.connect(cx);
        self.board_opened(cx);
        self.fill_browser(cx);
        if !self.design.has_board && self.view == View::Board {
            self.set_view(View::Schematic, cx);
        }
        self.catch_up_draft(cx);
        cx.notify();
    }

    /// Asks where a file should go and writes it there.
    pub(crate) fn save_as(
        &mut self,
        name: String,
        make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = self
            .file
            .as_deref()
            .and_then(Path::parent)
            .map_or_else(home, Path::to_owned);
        let asked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let write = move || std::fs::write(&path, make()?).map_err(|e| e.to_string());
            let done = cx.background_spawn(async move { write() }).await;
            let _ = this.update(cx, |this, cx| match done {
                Ok(()) => this.flash(format!("Saved {name}."), cx),
                Err(e) => this.flash(format!("Couldn't save {name}: {e}"), cx),
            });
        })
        .detach();
    }
}
