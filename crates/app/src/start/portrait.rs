//! Taking pictures of boards in 3D, and keeping them in a folder of this computer.

use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_render::{Painting, Scene, three::Library};
use gpui::{AppContext, AsyncWindowContext, Context, WeakEntity, Window};

use crate::{
    design::{board_file::Stamp, open::board_alone, project_file::write_whole},
    drawings::{
        board::Of,
        board_3d::{
            Board3dDraw,
            portrait::{Made, Portrait, load_whole},
        },
    },
    settings,
    widgets::ms,
    workspace::Workspace,
};

/// How long a project has been open before its picture is taken, so that this holds up nothing.
const REST: u64 = 2000;

/// How often the graphics card is asked whether it is ready, and how many times.
const AGAIN: u64 = 250;
const TIMES: usize = 80;

/// The name of the picture of a board as its file is now. Another state of the board has another name.
fn name_of(board: &Path, stamp: Stamp) -> String {
    // It may come out another way in a later version of the program, and then the picture is taken again.
    let mut hasher = DefaultHasher::new();
    (board, stamp).hash(&mut hasher);
    format!("{:016x}.png", hasher.finish())
}

/// Removes the pictures that nothing goes by any more.
pub(super) fn sweep(folder: &Path, used: &[String]) {
    let Ok(files) = fs::read_dir(folder) else { return };
    for file in files.flatten() {
        if !used.iter().any(|name| *file.file_name() == **name) {
            // One that stays is swept the next time.
            let _ = fs::remove_file(file.path());
        }
    }
}

impl Workspace {
    /// The folder of the pictures. Without a place for the settings nothing goes by them, and there is none.
    pub(super) fn portraits(&self) -> Option<PathBuf> {
        self.settings_file.path.as_ref().and_then(|_| settings::portraits())
    }

    /// Takes a picture of the board that was just opened, unless there is one of it as it is.
    pub(crate) fn picture_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start.taking = None;
        let (Some(project), Some(board)) = (self.file.clone(), self.design.file.clone()) else {
            return;
        };
        if !self.design.has_board || board.is_restored || !self.wants_picture(&project, board.stamp) {
            return;
        }
        let (scene, library) = (self.design.scene.clone(), self.design.library.clone());
        self.start.taking = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(ms(REST)).await;
            take(&this, project, board.stamp, scene, library, cx).await;
        }));
    }

    /// Whether there is no picture yet of a project's board in this state.
    fn wants_picture(&self, project: &Path, stamp: Stamp) -> bool {
        let name = name_of(&project.with_extension("kicad_pcb"), stamp);
        self.settings.recent.iter().any(|recent| recent == project)
            && self.portraits().is_some_and(|folder| !folder.join(&name).exists())
    }

    /// Draws a board out of sight, with results over it if there are any. `None` until the graphics card is ready.
    pub(crate) fn draw_portrait(
        &self,
        made: &Made,
        results: Option<Of<Painting>>,
        cx: &mut Context<Self>,
    ) -> Option<Portrait> {
        let scene = made.scene().clone();
        let copper: Vec<_> = scene.board.copper().collect();
        let theme = self.theme_of_board(&scene.board, &copper);
        let mut draw = Board3dDraw::at_rest(scene.clone(), Library::default(), self.on_card.clone());
        draw.painting = results;
        let shot = draw.portrait(made, &theme);
        cx.notify();
        shot
    }

    fn portrait_taken(&mut self, project: &Path, name: String, cx: &mut Context<Self>) {
        let picture = self.portraits().map(|folder| folder.join(&name));
        if let Some(listed) = self.start.listed.iter_mut().find(|listed| listed.path == project) {
            listed.picture = picture;
        }
        if self.settings.recent.iter().any(|recent| recent == project) {
            // A project from before there were pictures has nothing kept of it yet.
            self.settings.glances.entry(project.to_owned()).or_default().picture = Some(name);
            self.save_settings_soon(cx);
        }
        cx.notify();
    }
}

/// Takes the pictures that the projects opened lately have not got, or that show an earlier state of the board.
pub(super) async fn take_missing(this: &WeakEntity<Workspace>, projects: Vec<PathBuf>, cx: &mut AsyncWindowContext) {
    for project in projects {
        let board = project.with_extension("kicad_pcb");
        let Some(stamp) = Stamp::of(&board) else { continue };
        if !this
            .update(cx, |this, _| this.wants_picture(&project, stamp))
            .unwrap_or(false)
        {
            continue;
        }
        let read = cx.background_spawn(async move { careful(|| board_alone(&board)) });
        let Ok((scene, library)) = read.await else { continue };
        take(this, project, stamp, scene, library, cx).await;
    }
}

/// Takes a picture of a board and keeps it. Without one the opening screen has a blank there, which is no reason to
/// tell anybody.
async fn take(
    this: &WeakEntity<Workspace>,
    project: PathBuf,
    stamp: Stamp,
    scene: Arc<Scene>,
    library: Library,
    cx: &mut AsyncWindowContext,
) -> Option<()> {
    let name = name_of(&project.with_extension("kicad_pcb"), stamp);
    let to = this.read_with(cx, |this, _| this.portraits()).ok()??.join(&name);
    let (device, queue) = until(cx, |cx| {
        let on_card = this.read_with(cx, |this, _| this.on_card.clone()).ok()?;
        let (device, queue) = cx.update(|window, cx| ecad_canvas::device(window, cx)).ok()??;
        on_card.borrow_mut().prepare(&device, &queue);
        Some((device, queue))
    })
    .await?;
    let made = cx.background_spawn(async move { careful(|| load_whole(&device, &queue, scene, library)) });
    let made = made.await.ok()?;
    let shot = until(cx, |cx| {
        let drawn = this.update(cx, |this, cx| this.draw_portrait(&made, None, cx));
        drawn.ok().flatten()
    })
    .await?;
    let write = move || {
        fs::create_dir_all(to.parent()?).ok()?;
        write_whole(&shot.png().ok()?, &to).ok()
    };
    cx.background_spawn(async move { write() }).await?;
    this.update(cx, |this, cx| this.portrait_taken(&project, name, cx)).ok()
}

/// Asks again and again for something the graphics card is getting ready.
async fn until<T>(cx: &mut AsyncWindowContext, mut ask: impl FnMut(&mut AsyncWindowContext) -> Option<T>) -> Option<T> {
    for _ in 0..TIMES {
        if let Some(found) = ask(cx) {
            return Some(found);
        }
        cx.background_executor().timer(ms(AGAIN)).await;
    }
    None
}

/// A fault in reading or preparing a board that is only looked at must take nothing down.
pub(super) fn careful<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err("Internal error.".into()))
}
