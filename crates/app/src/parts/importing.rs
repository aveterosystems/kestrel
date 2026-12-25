//! Parts out of the zips of part sites. They are looked at in the browser like any other, and then go to the user's
//! own library.

use std::{path::PathBuf, sync::Arc};

use ecad_model::SymbolDef;
use ecad_parts::{Listing, NewPart, NotAdded, OwnLibrary, Supplied};
use ecad_render::three::Library;
use gpui::{Context, PathPromptOptions, Window};

use crate::{
    parts::{chosen::Part, finding::Shelf, reading::in_background},
    workspace::Workspace,
};

/// A part out of a zip that is on show and not in any library yet.
pub(super) struct Import {
    /// The name of the zip.
    pub file: String,
    pub supplied: Arc<Supplied>,
    pub choice: Choice,
    /// The part of that choice, as it would be added.
    part: NewPart,
    /// What has the same name in the user's own library, once it is known.
    pub taken: Vec<String>,
}

/// What of the zip is on show: the places of a symbol and a footprint, and by how many quarters the model is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Choice {
    pub symbol: usize,
    footprint: Option<usize>,
    turn: u8,
}

const FAULT: &str = "This zip could not be read.";

impl Workspace {
    /// Asks for a zip.
    pub(super) fn ask_for_zip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(answer) = asked.await else { return };
            // The window may be gone by now.
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(paths) => {
                    if let Some(path) = paths.and_then(|paths| paths.into_iter().next()) {
                        this.import_zip(path, window, cx);
                    }
                }
                Err(why) => this.flash(format!("Could not ask for a file: {why}"), cx),
            });
        })
        .detach();
    }

    /// Reads a zip and puts the part in it on show, in the browser, which is opened for it if it has to be.
    pub(crate) fn import_zip(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.parts_on_show() {
            self.open_parts(self.sheet_active(), window, cx);
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let made = in_background(cx, move || {
            let supplied = Supplied::read(&path)?;
            let choice = Choice {
                footprint: supplied.footprint_for(0),
                ..Choice::default()
            };
            let (part, shown) = put_together(&supplied, choice)?;
            Ok::<_, String>((supplied, choice, part, shown))
        });
        self.parts.importing = Some(cx.spawn(async move |this, cx| {
            let read = made.await.unwrap_or_else(|| Err(FAULT.into()));
            let _ = this.update(cx, |this, cx| match read {
                Ok((supplied, choice, part, shown)) => {
                    this.parts.import = Some(Import {
                        file,
                        supplied: Arc::new(supplied),
                        choice,
                        part,
                        taken: vec![],
                    });
                    this.parts.asks_kicad = false;
                    this.put_on_show(shown, cx);
                }
                Err(why) => this.flash(why, cx),
            });
        }));
    }

    /// Shows another symbol or footprint of the zip, or the model turned.
    fn change_import(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let Some(import) = &self.parts.import else { return };
        let supplied = import.supplied.clone();
        let made = in_background(cx, move || put_together(&supplied, choice));
        self.parts.choosing = None;
        self.parts.loading = Some(cx.spawn(async move |this, cx| {
            let made = made.await.unwrap_or_else(|| Err(FAULT.into()));
            let _ = this.update(cx, |this, cx| match made {
                Ok((part, shown)) => {
                    if let Some(import) = &mut this.parts.import {
                        (import.choice, import.part) = (choice, part);
                        import.taken.clear();
                        this.put_on_show(shown, cx);
                    }
                }
                Err(why) => this.flash(why, cx),
            });
        }));
        cx.notify();
    }

    pub(super) fn choose_import_symbol(&mut self, symbol: usize, cx: &mut Context<Self>) {
        let Some(import) = &self.parts.import else { return };
        let footprint = import.supplied.footprint_for(symbol);
        let choice = Choice {
            symbol,
            footprint,
            turn: 0,
        };
        self.change_import(choice, cx);
    }

    /// Takes another footprint of the zip, by its name in the user's own library.
    pub(super) fn choose_import_footprint(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(import) = &self.parts.import else { return };
        let mut footprints = import.supplied.footprints.iter();
        let choice = Choice {
            footprint: footprints.position(|footprint| own_id(&footprint.name) == id),
            turn: 0,
            ..import.choice
        };
        self.change_import(choice, cx);
    }

    /// Turns the model by so many quarters more.
    pub(super) fn turn_import(&mut self, by: u8, cx: &mut Context<Self>) {
        let Some(import) = &self.parts.import else { return };
        let choice = Choice {
            turn: (import.choice.turn + by) % 4,
            ..import.choice
        };
        self.change_import(choice, cx);
    }

    /// Goes back to the part that was on show before.
    pub(super) fn leave_import(&mut self, cx: &mut Context<Self>) {
        self.parts.import = None;
        self.parts.choosing = None;
        self.load_part(cx);
        cx.notify();
    }

    /// Adds the part to the user's own library. If that would replace something, it asks first.
    pub(super) fn keep_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = &self.parts.import else { return };
        let Some(own) = self.parts.places.own.clone() else {
            return self.flash("There is no folder for your parts on this computer.", cx);
        };
        let (part, replaces) = (import.part.clone(), !import.taken.is_empty());
        let folders = self.parts.places.folders.clone();
        let id = part.symbol.id.to_string();
        let made = in_background(cx, move || {
            own.add(&part, replaces)?;
            Ok::<_, NotAdded>(own.listing(&folders))
        });
        self.parts.loading = Some(cx.spawn_in(window, async move |this, cx| {
            let failed = || Err(NotAdded::Failed("The part could not be added.".into()));
            let added = made.await.unwrap_or_else(failed);
            let _ = this.update_in(cx, |this, window, cx| match added {
                Ok(listing) => this.import_kept(id, listing, window, cx),
                Err(NotAdded::Failed(why)) => this.flash(why, cx),
                Err(NotAdded::Taken(what)) => {
                    if let Some(import) = &mut this.parts.import {
                        import.taken = what;
                    }
                    cx.notify();
                }
            });
        }));
    }

    /// Shows the part where it is now.
    fn import_kept(&mut self, id: String, listing: Listing, window: &mut Window, cx: &mut Context<Self>) {
        let name = id.split_once(':').map_or(&*id, |(_, name)| name);
        self.flash(format!("Added {name} to my parts."), cx);
        self.parts.import = None;
        self.parts.asks_kicad = listing == Listing::Missing;
        self.parts.shelf = Shelf::Mine;
        self.parts.footprints.remove(&id);
        self.parts.wanted = Some(id);
        let input = self.inputs.parts.clone();
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.read_libraries(cx);
    }

    /// Adds the user's own library to KiCad's lists, or leaves them as they are.
    pub(super) fn answer_for_kicad(&mut self, says_yes: bool, cx: &mut Context<Self>) {
        self.parts.asks_kicad = false;
        cx.notify();
        let Some(own) = self.parts.places.own.clone().filter(|_| says_yes) else {
            return;
        };
        let folders = self.parts.places.folders.clone();
        let made = in_background(cx, move || own.list_in_kicad(&folders));
        cx.spawn(async move |this, cx| {
            let failed = || Err("KiCad’s list could not be changed.".into());
            let done = made.await.unwrap_or_else(failed);
            let _ = this.update(cx, |this, cx| match done {
                Ok(_) => this.flash("KiCad has your parts from its next start on.", cx),
                Err(why) => this.flash(why, cx),
            });
        })
        .detach();
    }

    /// Where the 3D models of the part on show are looked for. Those of a zip are still in it.
    pub(super) fn parts_library(&self) -> Library {
        let mut library = self.design.library.clone();
        if let Some(import) = &self.parts.import {
            let models = import.supplied.models.iter();
            let models = models.map(|model| (Arc::from(&*model.name), model.data.clone()));
            library.inside = models.collect();
        }
        library
    }
}

/// The part of a choice, as it would be added and as it is shown.
fn put_together(supplied: &Supplied, choice: Choice) -> Result<(NewPart, Part), String> {
    let new = supplied.part(choice.symbol, choice.footprint, choice.turn)?;
    let footprint = new.footprint.as_ref().map(|footprint| footprint.footprint.clone());
    let mut shown = Part::new(new.symbol.id.to_string(), new.symbol.clone(), footprint);
    shown.description = said(&new.symbol, &["Description", "ki_description"]);
    shown.datasheet = said(&new.symbol, &["Datasheet"]);
    shown.footprints = supplied.footprints.iter().map(|one| own_id(&one.name)).collect();
    shown.footprint = new.footprint.as_ref().map(|footprint| own_id(&footprint.name));
    Ok((new, shown))
}

fn said(symbol: &SymbolDef, names: &[&str]) -> Box<str> {
    let mut all = symbol.properties.iter();
    let found = all.find(|property| names.contains(&&*property.name));
    found.map_or_else(Box::default, |property| (*property.text.text).into())
}

fn own_id(footprint: &str) -> String {
    format!("{}:{footprint}", OwnLibrary::NAME)
}
