//! IBIS models on the pins of the chosen line: as the user put them there or as KiCad's `Sim.*` fields say, their files
//! read away from the interface thread, and what the edge is sent with once they are.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_sim::{
    Attached,
    ibis::{Corner, Ibis, Model, from_fields},
    signals::route::{Buffered, Buffers},
};
use gpui::{AppContext, Context, PathPromptOptions, Window};

use crate::workspace::Workspace;

/// IBIS files that were read, by where they are, and what is asked of them.
#[derive(Default)]
pub(in crate::simulate) struct Models {
    files: HashMap<PathBuf, Result<Arc<Ibis>, String>>,
    /// Each model of those once, by its file and its name, so that an edge asked for again with it is the same.
    shared: HashMap<(PathBuf, String), Arc<Model>>,
    reading: HashSet<PathBuf>,
    /// The pin of the route whose file the dialogue is choosing.
    pub(super) asked_for: Option<usize>,
}

impl Models {
    fn insert(&mut self, path: PathBuf, read: Result<Arc<Ibis>, String>) {
        if let Ok(ibis) = &read {
            for model in &ibis.models {
                let name = model.name.to_ascii_lowercase();
                self.shared.insert((path.clone(), name), Arc::new(model.clone()));
            }
        }
        self.files.insert(path, read);
    }
}

impl Workspace {
    /// The model on every pin of the chosen line that has one, and whether only KiCad's fields say so.
    pub(in crate::simulate) fn attached(&self) -> Vec<(usize, Attached, bool)> {
        let (Some(route), Some(drive)) = (self.route(), self.drive()) else {
            return vec![];
        };
        let one = |(number, pin): (usize, &ecad_sim::signals::route::Pin)| {
            let saved = self.saved_pin(pin);
            if let Some(attached) = drive.model(&saved) {
                return Some((number, attached.clone(), false));
            }
            let reference = self.part_reference(pin.part);
            let symbol = self.design.symbol_of_part(&reference);
            let footprint = &self.design.board.footprints[pin.part];
            let field = |name: &str| match symbol {
                Some(symbol) => ecad_nets::property(&symbol.properties, name),
                None => footprint.property(name),
            };
            let fields = from_fields(field).filter(|fields| fields.pad == saved.pad)?;
            let attached = Attached {
                pin: saved,
                file: fields.file,
                component: fields.component,
                ibis_pin: fields.ibis_pin,
                model: fields.model,
            };
            Some((number, attached, true))
        };
        route.pins.iter().enumerate().filter_map(one).collect()
    }

    /// A file of a model, as it is saved: from the project's folder if it is in there.
    pub(in crate::simulate) fn model_path(&self, file: &str) -> PathBuf {
        let folder = self
            .design
            .file
            .as_ref()
            .and_then(|f| f.path.parent().map(Path::to_owned));
        folder.map_or_else(|| PathBuf::from(file), |folder| folder.join(file))
    }

    /// What a file of a model came to: `None` while it is read.
    pub(in crate::simulate) fn model_file(&self, file: &str) -> Option<&Result<Arc<Ibis>, String>> {
        self.simulation.lines.models.files.get(&self.model_path(file))
    }

    /// The buffers of the pins whose models are known, with the corner and the edge asked for.
    pub(super) fn buffers(&self) -> Option<Buffers> {
        let drive = self.drive()?;
        let route = self.route()?;
        let buffered = |(pin, attached, _): (usize, Attached, bool)| {
            let Some(Ok(ibis)) = self.model_file(&attached.file) else {
                return None;
            };
            let component = ibis.component(&attached.component)?;
            let package = match component.pin(&attached.ibis_pin) {
                Some(ibis_pin) => component.package_of(ibis_pin, self.corner()),
                None => component
                    .package
                    .map(|of| self.corner().of(of))
                    .map(|v| if v.is_finite() { v } else { 0. }),
            };
            let shared = &self.simulation.lines.models.shared;
            let model = shared
                .get(&(self.model_path(&attached.file), attached.model.to_ascii_lowercase()))?
                .clone();
            route.pins.get(pin)?;
            Some(Buffered { pin, model, package })
        };
        let pins: Vec<Buffered> = self.attached().into_iter().filter_map(buffered).collect();
        (!pins.is_empty()).then(|| Buffers {
            pins,
            corner: self.corner(),
            is_rising: !drive.falling,
            series: drive.series.unwrap_or(0.),
        })
    }

    /// Whether the pin that drives has a model, which then drives instead of its resistance and rise time.
    pub(in crate::simulate) fn driver_has_model(&self) -> bool {
        let driver = self.driver().map(|d| d.0);
        self.wiring()
            .and_then(|w| w.buffers)
            .is_some_and(|b| b.pins.iter().any(|p| Some(p.pin) == driver && p.model.kind.drives()))
    }

    /// The corner the models are used at.
    pub(in crate::simulate) fn corner(&self) -> Corner {
        let said = self.drive().and_then(|drive| drive.corner);
        said.unwrap_or_default()
    }

    /// Reads every file of a model on the chosen line that isn't read yet. Each comes back to ask for the edge again.
    pub(super) fn read_model_files(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<PathBuf> = self
            .attached()
            .iter()
            .map(|(_, a, _)| self.model_path(&a.file))
            .collect();
        for path in wanted {
            let models = &mut self.simulation.lines.models;
            if models.files.contains_key(&path) || !models.reading.insert(path.clone()) {
                continue;
            }
            let read = cx.background_spawn({
                let path = path.clone();
                async move { read_file(&path) }
            });
            cx.spawn(async move |this, cx| {
                let read = read.await;
                let _ = this.update(cx, |this, cx| {
                    let models = &mut this.simulation.lines.models;
                    models.reading.remove(&path);
                    models.insert(path, read);
                    this.model_file_read(cx);
                });
            })
            .detach();
        }
    }

    fn model_file_read(&mut self, cx: &mut Context<Self>) {
        self.ask_for_edge(cx);
        cx.notify();
    }

    /// Asks for an IBIS file for a pin of the route.
    pub(in crate::simulate) fn choose_model_file(&mut self, pin: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.simulation.lines.models.asked_for = Some(pin);
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            let _ = this.update_in(cx, |this, _, cx| match answer {
                Ok(paths) => {
                    if let Some(path) = paths.and_then(|paths| paths.into_iter().next()) {
                        this.use_ibis_file(path, cx);
                    }
                }
                Err(why) => this.flash(format!("Couldn't open the file dialogue: {why}"), cx),
            });
        })
        .detach();
    }

    /// Puts a model of a file on the pin the dialogue was for. A file that can't be read is said so, and nothing
    /// changes.
    pub(crate) fn use_ibis_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(pin) = self.simulation.lines.models.asked_for.take() else {
            return;
        };
        let read = cx.background_spawn({
            let path = path.clone();
            async move { read_file(&path) }
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| this.model_file_chosen(pin, path, read, cx));
        })
        .detach();
    }

    fn model_file_chosen(
        &mut self,
        pin: usize,
        path: PathBuf,
        read: Result<Arc<Ibis>, String>,
        cx: &mut Context<Self>,
    ) {
        let name = path
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let ibis = match &read {
            Ok(ibis) => ibis.clone(),
            Err(why) => return self.flash(format!("Couldn't read {name}: {why}"), cx),
        };
        let file = self.saved_model_file(&path);
        let path = self.model_path(&file);
        self.simulation.lines.models.insert(path, read);
        let Some(attached) = self.model_for(pin, &file, &ibis, None) else {
            return self.flash(format!("No model in {name} drives or receives."), cx);
        };
        if attached.ibis_pin.is_empty() {
            let said = format!(
                "No pin {} in {name}. Took its model {}.",
                attached.pin.pad, attached.model
            );
            self.flash(said, cx);
        }
        self.change_drive(cx, |drive| drive.set_model(&attached.pin, Some(attached.clone())));
    }

    /// A model of a file for a pin of the route: the one named, or that of the pin with the pad's number, or else
    /// the file's first that drives or receives as the pin does. A pin of another part has no package.
    fn model_for(&self, pin: usize, file: &str, ibis: &Ibis, named: Option<&str>) -> Option<Attached> {
        let saved = self.route()?.pins.get(pin).map(|pin| self.saved_pin(pin))?;
        let is_driver = self.driver().is_some_and(|(driver, _)| driver == pin);
        let fits = |model: &&Model| {
            if is_driver {
                model.kind.drives()
            } else {
                model.kind.receives()
            }
        };
        let own = ibis.components.iter().find_map(|c| Some((c, c.pin(&saved.pad)?)));
        let component = own.map_or_else(|| ibis.components.first(), |(c, _)| Some(c))?;
        let ibis_pin = own.map_or(String::new(), |(_, p)| p.number.clone());
        let model = match (named, own) {
            (Some(named), _) => ibis.model(named),
            (None, Some((_, own))) => {
                let models = ibis.models_of(own);
                models.iter().find(|m| fits(m)).or(models.first()).copied()
            }
            (None, None) => ibis.models.iter().find(|m| fits(m)),
        }?;
        Some(Attached {
            pin: saved,
            file: file.to_owned(),
            component: component.name.clone(),
            ibis_pin,
            model: model.name.clone(),
        })
    }

    /// Where a file is saved from: the project's folder if it is in there, or the whole path.
    fn saved_model_file(&self, path: &Path) -> String {
        let folder = self
            .design
            .file
            .as_ref()
            .and_then(|f| f.path.parent().map(Path::to_owned));
        let inside = folder.and_then(|folder| path.strip_prefix(folder).ok().map(Path::to_owned));
        inside.unwrap_or_else(|| path.to_owned()).to_string_lossy().into_owned()
    }

    /// Takes the model off a pin, or puts a model of a file that is read on it.
    pub(in crate::simulate) fn set_pin_model(
        &mut self,
        pin: usize,
        model: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let Some(saved) = self
            .route()
            .and_then(|route| route.pins.get(pin))
            .map(|pin| self.saved_pin(pin))
        else {
            return;
        };
        let attached = model.and_then(|(file, model)| {
            let Some(Ok(ibis)) = self.model_file(&file) else {
                return None;
            };
            self.model_for(pin, &file, &ibis.clone(), Some(&model))
        });
        self.change_drive(cx, |drive| drive.set_model(&saved, attached));
    }

    pub(in crate::simulate) fn set_corner(&mut self, corner: Corner, cx: &mut Context<Self>) {
        let corner = (corner != Corner::Typical).then_some(corner);
        self.change_drive(cx, |drive| drive.corner = corner);
    }

    pub(in crate::simulate) fn set_falling(&mut self, falling: bool, cx: &mut Context<Self>) {
        self.change_drive(cx, |drive| drive.falling = falling);
    }
}

/// An IBIS file, or why it can't be used: its first error, by line.
fn read_file(path: &Path) -> Result<Arc<Ibis>, String> {
    let bytes = std::fs::read(path).map_err(|why| why.to_string())?;
    match ecad_sim::ibis::read(&bytes) {
        Ok((ibis, _)) => Ok(Arc::new(ibis)),
        Err(notes) => {
            let first = notes.iter().find(|note| note.is_error);
            Err(first.map_or("not an IBIS file.".into(), |note| {
                format!("line {}: {}", note.line, note.text)
            }))
        }
    }
}
