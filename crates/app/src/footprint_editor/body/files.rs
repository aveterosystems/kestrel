//! The files of models: choosing one, reading a body back from one that was made here, and saving the body beside the
//! footprint, linked in KiCad's own way.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_make::body::{Body, description};
use ecad_model::{Footprint, Layer};
use gpui::{AppContext, Context, Window};

use super::{
    building::built,
    steps::{is_unsaved, model},
};
use crate::{footprint_editor::FootprintEditor, workspace::Workspace};

/// What KiCad reads.
const KINDS: [&str; 5] = ["step", "stp", "stpz", "wrl", "wrz"];

/// How the folder of the open project is written in a path.
const PROJECT: &str = "${KIPRJMOD}";

/// The bodies to write into files of their own when a footprint is saved, each with its place among the models.
pub(in crate::footprint_editor) struct Unwritten(Vec<(usize, Arc<Body>)>);

/// The path of a file as a footprint has it. One in the project goes along with it wherever that is moved.
fn linked(file: &Path, project: &Path) -> Arc<str> {
    let inside = file.strip_prefix(project).ok().filter(|_| project.is_absolute());
    let path = match inside {
        Some(inside) => Path::new(PROJECT).join(inside),
        None => file.to_owned(),
    };
    path.to_string_lossy().replace('\\', "/").into()
}

/// Where the model of a footprint goes: into the folder that KiCad has beside the library's own. A model that is there
/// already and wasn't made of solids stays, so the next free name is taken.
fn place_for(footprint: &Path, taken: &[PathBuf]) -> Option<PathBuf> {
    let library = footprint.parent()?.with_extension("3dshapes");
    let name = footprint.file_stem()?.to_string_lossy().into_owned();
    let names = std::iter::once(name.clone()).chain((2..100).map(|n| format!("{name}_{n}")));
    let mut places = names.map(|name| library.join(format!("{name}.step")));
    let is_ours = |place: &PathBuf| std::fs::read(place).is_ok_and(|file| description(&file).is_some());
    places.find(|place| !taken.contains(place) && (!place.exists() || is_ours(place)))
}

impl Unwritten {
    /// Writes them, and gives the footprint that links them. `file` is the footprint's.
    pub fn write(
        self,
        footprint: &Footprint,
        layers: &[Layer],
        file: &Path,
        project: &Path,
    ) -> Result<Footprint, String> {
        let mut footprint = footprint.clone();
        let mut taken = vec![];
        for (at, body) in self.0 {
            let (step, _) = built(&body, &footprint, layers)
                .map_err(|why| format!("The 3D body can't be built. {why} Correct it or remove it."))?;
            let place = place_for(file, &taken).ok_or("There's no free name for the 3D model.")?;
            let folder = place.parent().unwrap_or(&place);
            let written = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&place, step));
            written.map_err(|e| format!("The 3D model couldn't be written: {e}"))?;
            if let Some(model) = footprint.models.get_mut(at) {
                model.path = linked(&place, project);
            }
            taken.push(place);
        }
        Ok(footprint)
    }
}

impl FootprintEditor {
    /// Those that are in no file, and those that are, as their pins follow pads that may have changed.
    pub(in crate::footprint_editor) fn unwritten(&self) -> Unwritten {
        let models = self.history.footprint().models.iter().enumerate();
        let all = models.filter_map(|(at, model)| Some((at, self.body.known.get(&model.path)?.clone())));
        Unwritten(all.collect())
    }
}

impl Workspace {
    /// Reads the bodies back from the files of the footprint that was just opened.
    pub(in crate::footprint_editor) fn read_bodies(&mut self, cx: &mut Context<Self>) {
        let library = self.design.library.clone();
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let paths: Vec<Arc<str>> = editor
            .history
            .footprint()
            .models
            .iter()
            .map(|m| m.path.clone())
            .collect();
        if paths.is_empty() {
            return;
        }
        let read = cx.background_spawn(async move {
            let body = |path: Arc<str>| {
                let file = library.data(&path).ok()?;
                Some((path, Arc::new(Body::read(&description(&file)?).ok()?)))
            };
            paths.into_iter().filter_map(body).collect::<HashMap<_, _>>()
        });
        editor.body.reading = Some(cx.spawn(async move |this, cx| {
            let known = read.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(editor) = this.footprint.open.as_deref_mut().filter(|_| !known.is_empty()) {
                    editor.body.known.extend(known);
                    this.build_body_again(cx);
                }
            });
        }));
    }

    /// Takes a model's file in place of the model that is looked at.
    pub(crate) fn use_model_file(&mut self, file: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        let kind = file.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if !KINDS.contains(&&*kind) {
            return self.flash("Choose a STEP or WRL file.", cx);
        }
        let path = linked(&file, &self.design.library.project);
        let done = self.put_model(Some(model(path)), cx);
        self.body_done(done, cx);
        self.show_body(true, cx);
        // One that was made here can be changed again.
        self.read_bodies(cx);
    }
}

/// The name of a model's file for the panel. A body that was changed keeps a path of its own after it is saved.
pub(super) fn file_name(path: &str, is_edited: bool) -> &str {
    match is_unsaved(path) {
        true if is_edited => "Not saved yet",
        true => "Saved with the footprint",
        false => path.rsplit(['/', '\\']).next().unwrap_or(path),
    }
}
