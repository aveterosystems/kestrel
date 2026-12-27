//! Reading the part that is chosen, and checking it.

use std::sync::Arc;

use ecad_kicad::load_footprint;
use ecad_model::{Footprint, Nm, SymbolDef};
use ecad_parts::{
    Bench, Check, Index, SymbolPlace, Weight, body_size, check_model, check_pins, footprints_for, plain_layers,
    read_symbol,
};
use ecad_render::{Scene, SheetScene, three::triangles};
use gpui::Context;

use crate::{parts::reading::in_background, workspace::Workspace};

/// A part that has been read, ready to show.
pub(super) struct Part {
    /// Library and name of the symbol.
    pub id: String,
    pub description: Box<str>,
    /// Empty when there is none.
    pub datasheet: Box<str>,
    pub symbol: SymbolDef,
    /// The footprints it can have, and the one it has. It may be one that no library has.
    pub footprints: Vec<String>,
    pub footprint: Option<String>,
    /// That one as its library has it, on the layers of a plain board.
    pub body: Option<Arc<Footprint>>,
    pub size: (Nm, Nm),
    pub bench: Bench,
    pub sheet: Option<Arc<SheetScene>>,
    pub board: Arc<Scene>,
    pub checks: Vec<Check>,
}

impl Part {
    /// The symbol's own name.
    pub fn name(&self) -> &str {
        self.id.split_once(':').map_or(&*self.id, |(_, name)| name)
    }

    /// What its library is called.
    pub fn library(&self) -> &str {
        self.id.split_once(':').map_or("", |(library, _)| library)
    }

    /// Puts together what has been read.
    pub fn new(id: String, symbol: SymbolDef, footprint: Option<Arc<Footprint>>) -> Self {
        let bench = Bench::new(Some(&symbol), footprint.as_deref());
        Self {
            description: Box::default(),
            datasheet: Box::default(),
            footprints: vec![],
            footprint: None,
            size: footprint.as_deref().map(body_size).unwrap_or_default(),
            sheet: SheetScene::without_frame(&bench.schematic, 0, &bench.nets).map(Arc::new),
            board: Arc::new(Scene::build(&bench.board)),
            checks: footprint
                .as_deref()
                .map(|footprint| check_pins(&symbol, footprint))
                .unwrap_or_default(),
            body: footprint,
            id,
            symbol,
            bench,
        }
    }
}

/// Reads a part from its libraries, with the footprint that is `wanted` or else the likeliest one.
fn read(index: &Index, at: SymbolPlace, wanted: Option<String>, used: &[String]) -> Result<Part, String> {
    let (library, entry) = index.symbol(at).ok_or("That part no longer exists.")?;
    let symbol = read_symbol(library, entry).map_err(|why| format!("Couldn't read {}: {why}", library.id(entry)))?;
    let used: Vec<_> = used.iter().map(|id| &**id).collect();
    // What names a supply is no part, and has no footprint.
    let footprints = if entry.is_power {
        vec![]
    } else {
        footprints_for(index, entry, &used)
    };
    let name = wanted.or_else(|| footprints.first().cloned());
    let (body, problem) = match &name {
        Some(name) => read_footprint(index, name).map_or_else(|why| (None, Some(why)), |read| (Some(read), None)),
        None if entry.is_power => (None, None),
        None => (None, Some("No footprint in your libraries matches its pins.".into())),
    };
    let mut part = Part::new(library.id(entry), symbol, body);
    part.description = entry.description.clone();
    part.datasheet = entry.datasheet.clone();
    (part.footprints, part.footprint) = (footprints, name);
    part.checks.extend(problem.map(|text| Check {
        weight: Weight::Note,
        text,
        turn: None,
    }));
    Ok(part)
}

/// A footprint of the libraries on the layers of a plain board.
pub(super) fn read_footprint(index: &Index, id: &str) -> Result<Arc<Footprint>, String> {
    let (library, entry) = index
        .find_footprint(id)
        .ok_or_else(|| format!("Footprint {id} isn't in your libraries."))?;
    let read = load_footprint(&library.file(entry), &plain_layers());
    let read = read.map_err(|why| format!("Couldn't read footprint {id}: {why}"))?;
    Ok(Arc::new(read.footprint))
}

impl Workspace {
    /// Goes over to another part in the list.
    pub(super) fn choose_part(&mut self, at: Option<SymbolPlace>, cx: &mut Context<Self>) {
        self.parts.at = at;
        (self.parts.choosing, self.parts.import) = (None, None);
        self.load_part(cx);
        cx.notify();
    }

    /// Gives the part on show another footprint.
    pub(super) fn choose_footprint(&mut self, footprint: String, cx: &mut Context<Self>) {
        if self.parts.import.is_some() {
            return self.choose_import_footprint(&footprint, cx);
        }
        if let Some(part) = &self.parts.part {
            self.parts.footprints.insert(part.id.clone(), footprint);
        }
        if let Some(at) = self.parts.at {
            self.parts.thumbs.forget(at);
        }
        self.parts.choosing = None;
        self.load_part(cx);
        cx.notify();
    }

    /// Reads the chosen part in the background. The one before stays on show until it is there.
    pub(super) fn load_part(&mut self, cx: &mut Context<Self>) {
        let parts = &mut self.parts;
        let known = parts.search.clone().zip(parts.at);
        let Some((search, at)) = known.filter(|(search, at)| search.index.symbol(*at).is_some()) else {
            (parts.part, parts.loading, parts.lit) = (None, None, None);
            return;
        };
        let id = search
            .index
            .symbol(at)
            .map(|(library, entry)| library.id(entry))
            .unwrap_or_default();
        let wanted = parts.footprints.get(&id).cloned();
        let used = parts.used.footprints(&id);
        let made = in_background(cx, move || read(&search.index, at, wanted, &used));
        parts.loading = Some(cx.spawn(async move |this, cx| {
            let read = made.await.unwrap_or_else(|| Err("Couldn't read this part.".into()));
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| match read {
                Ok(part) => this.put_on_show(part, cx),
                Err(why) => {
                    (this.parts.part, this.parts.lit) = (None, None);
                    this.flash(why, cx);
                }
            });
        }));
    }

    /// Puts a part on show, and looks at its 3D model after that, which can take seconds the first time.
    pub(super) fn put_on_show(&mut self, part: Part, cx: &mut Context<Self>) {
        self.parts.lit = None;
        let library = self.parts_library();
        self.parts
            .stage
            .show(part.sheet.clone(), part.board.clone(), &library, cx);
        let body = part.body.clone();
        self.parts.part = Some(part);
        self.parts.loading = None;
        cx.notify();
        let Some(body) = body else { return };
        let made = in_background(cx, move || {
            let model = triangles(&body, &library);
            check_model(&body, model.as_deref().map_err(|why| &**why))
        });
        self.parts.loading = Some(cx.spawn(async move |this, cx| {
            let check = made.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(part) = &mut this.parts.part {
                    part.checks.extend(check.flatten());
                }
                cx.notify();
            });
        }));
    }
}
