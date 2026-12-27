//! Writing the symbol into its library, and asking before its changes are lost.
//!
//! The library is written from the text it was opened with, so the other symbols in it stay byte for byte. A library
//! KiCad comes with is never written over, as KiCad puts it back with each update: the symbol is saved into another.

use std::path::{Path, PathBuf};

use ecad_kicad::{LibraryKind, new_symbol_library, write_library_symbol};
use ecad_parts::list_in_project;
use gpui::{AppContext, Context, Window};

use crate::{
    library_editor::{Keeping, Then, is_kicads_own},
    settings::home::home,
    symbol_editor::opening::read_library,
    workspace::Workspace,
};

impl Workspace {
    /// Saves the symbol into its library, or asks for one if it has none that may be written.
    pub(crate) fn save_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_symbol_then(None, window, cx);
    }

    /// Asks for a library, new or not, and saves the symbol into it.
    pub(crate) fn save_symbol_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_where_symbol_goes(None, window, cx);
    }

    /// Does `then` once the symbol's changes are saved or the user does not want them. Nothing is done if they
    /// cancel.
    pub(crate) fn save_symbol_first(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.symbol.open.as_deref().filter(|e| e.has_changes()) else {
            return then(self, window, cx);
        };
        let keeping = Keeping {
            what: "symbol",
            name: editor.name(),
            save: Self::save_symbol_then,
            forget: |this| this.symbol.open = None,
        };
        self.ask_to_save(keeping, Box::new(then), window, cx);
    }

    fn save_symbol_then(&mut self, then: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.symbol.open.as_deref() else {
            return;
        };
        let kicad = &self.parts.places.folders.shared;
        match editor.file.clone().filter(|file| !is_kicads_own(file, kicad)) {
            Some(file) => self.write_symbol_file(file, None, then, window, cx),
            None => self.ask_where_symbol_goes(then, window, cx),
        }
    }

    fn ask_where_symbol_goes(&mut self, then: Option<Then>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.symbol.open.as_deref() else {
            return;
        };
        let kicad = &self.parts.places.folders.shared;
        let own = self.parts.places.own.as_ref().map(|own| own.symbols.clone());
        let beside = editor.file.clone().filter(|f| !is_kicads_own(f, kicad));
        let file = beside.or(own);
        let folder = file.as_deref().and_then(Path::parent).map_or_else(home, Path::to_owned);
        let name = file.as_deref().and_then(Path::file_name);
        let name = name.map_or_else(
            || "New_library.kicad_sym".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let asked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let path = path.with_extension("kicad_sym");
            let _ = this.update_in(cx, |this, window, cx| {
                let same = this
                    .symbol
                    .open
                    .as_deref()
                    .is_some_and(|e| e.file.as_ref() == Some(&path));
                let into = (!same).then(|| std::fs::read_to_string(&path).unwrap_or_else(|_| new_symbol_library()));
                this.write_symbol_file(path, into, then, window, cx);
            });
        })
        .detach();
    }

    /// Writes the symbol into the library at `path`: the one it was opened from, or with `into` another library's
    /// text, which it is added to.
    pub(crate) fn write_symbol_file(
        &mut self,
        path: PathBuf,
        into: Option<String>,
        then: Option<Then>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.symbol.open.as_deref() else {
            return;
        };
        let elsewhere = into.is_some();
        let (text, old) = match into {
            Some(text) => (text, None),
            None => (editor.text.to_string(), editor.old_name.clone()),
        };
        let (symbol, base) = (editor.history.symbol().clone(), editor.base.clone());
        let (version, name) = (editor.history.version(), editor.name());
        let at = path.clone();
        let (project, folders) = (self.design.library.project.clone(), self.parts.places.folders.clone());
        let write = cx.background_spawn(async move {
            let written = write_library_symbol(&text, old.as_deref(), &symbol, base.as_deref());
            let written = written.map_err(|e| e.to_string())?;
            std::fs::write(&at, &written).map_err(|e| e.to_string())?;
            // So the project can place what was saved, wherever the library is.
            let listed = match project.as_os_str().is_empty() {
                true => Ok(None),
                false => list_in_project(&project, LibraryKind::Symbols, &at, &folders),
            };
            Ok::<_, String>((written, listed))
        });
        cx.spawn_in(window, async move |this, cx| {
            let written = write.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let (written, listed) = match written {
                    Ok(done) => done,
                    Err(why) => return this.flash(format!("Couldn't save {file}: {why}"), cx),
                };
                this.flash(saved_note(&name, &file, listed), cx);
                // So the parts library finds the symbol as it is now, to place it.
                this.read_libraries(cx);
                if elsewhere {
                    this.symbol_moved(path, written, &name, cx);
                } else if let Some(editor) = this.symbol.open.as_deref_mut() {
                    editor.saved = version;
                }
                if let Some(then) = then {
                    then(this, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The symbol is in another library now, so it is opened from there: what saving starts from is that text.
    // shortcut: undo starts again after saving into another library, as the history is of the first library's text;
    // keep it once the writer can match a symbol's drawings without the numbers of the text they came from.
    fn symbol_moved(&mut self, path: PathBuf, written: String, name: &str, cx: &mut Context<Self>) {
        let Ok(opened) = read_library(Some(path), written.into(), Some(name)) else {
            return;
        };
        let Some(editor) = self.symbol.open.as_deref_mut() else {
            return;
        };
        (editor.file, editor.text, editor.old_name) = (opened.file, opened.text, opened.old_name);
        (editor.base, editor.names) = (opened.base, opened.names);
        editor.history = ecad_edit::symbol::History::new(opened.symbol);
        (editor.saved, editor.selection) = (editor.history.version(), vec![]);
        self.symbol_changed(cx);
    }
}

/// What saving did, with the name the project now finds the library by if it had to be added.
fn saved_note(name: &str, file: &str, listed: Result<Option<String>, String>) -> String {
    match listed {
        Ok(None) => format!("Saved {name} in {file}."),
        Ok(Some(library)) => format!("Saved {name} in {file}, added to the project as {library}."),
        Err(why) => format!("Saved {name} in {file}, but couldn't add it to the project: {why}"),
    }
}
