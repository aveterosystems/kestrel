//! Opening a symbol of the libraries or of a library file, a new symbol, or that of a placed symbol, and closing it.

use std::{path::PathBuf, sync::Arc};

use ecad_edit::symbol::{History, new_symbol};
use ecad_kicad::{new_symbol_library, parse_symbols};
use ecad_model::SymbolDef;
use gpui::{AppContext, Context, Window};

use crate::{
    drawings::schematic,
    drawings::schematic::GRID,
    library_editor::Pointing,
    symbol_editor::{SymbolEditor, picture::extent},
    workspace::{View, Workspace},
};

/// The name a new symbol has until it is renamed.
const NEW_NAME: &str = "New_symbol";

/// A library that was read, and the symbol of it to open.
pub(crate) struct Opened {
    pub file: Option<PathBuf>,
    pub text: Arc<str>,
    pub symbol: SymbolDef,
    /// What it is called in the text, if it is in it.
    pub old_name: Option<String>,
    pub base: Option<Arc<str>>,
    /// The names of every symbol of the library, to go to another.
    pub names: Vec<String>,
}

impl Workspace {
    /// Opens a symbol of the libraries by its library and name, such as `Amplifier_Operational:LM358`, once the
    /// libraries are read.
    pub(crate) fn edit_symbol(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.open_from_libraries(id, Self::symbol_library, Self::open_library_symbol, window, cx);
        self.symbol.waiting = waiting;
    }

    /// Asks for a symbol library and opens its first symbol.
    pub(crate) fn ask_for_symbol_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_for_library_file(
            "Edit symbol",
            |this, path, window, cx| this.open_symbol_file(path, None, window, cx),
            window,
            cx,
        );
    }

    fn open_library_symbol(&mut self, (path, name): (PathBuf, String), window: &mut Window, cx: &mut Context<Self>) {
        self.open_symbol_file(path, Some(name), window, cx);
    }

    /// Reads a symbol library in the background and opens the symbol called `name`, or its first.
    pub(crate) fn open_symbol_file(
        &mut self,
        path: PathBuf,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = path.clone();
        let read = cx.background_spawn(async move {
            let text = std::fs::read_to_string(&at).map_err(|e| e.to_string())?;
            read_library(Some(at), text.into(), name.as_deref())
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(opened) => this.start_symbol(opened, window, cx),
                Err(why) => this.flash(format!("Couldn't open the symbol: {why}"), cx),
            });
        })
        .detach();
    }

    /// Opens a new symbol with only its mandatory fields, in a library of its own until it is saved.
    pub(crate) fn new_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opened = Opened {
            file: None,
            text: new_symbol_library().into(),
            symbol: new_symbol(&format!("New_library:{NEW_NAME}")),
            old_name: None,
            base: None,
            names: vec![],
        };
        self.start_symbol(opened, window, cx);
    }

    /// Opens the symbol in the editor, once the one that is open there is safe.
    pub(crate) fn start_symbol(&mut self, opened: Opened, window: &mut Window, cx: &mut Context<Self>) {
        if self.symbol.open.as_ref().is_some_and(|e| e.has_changes()) {
            let then = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.symbol.open = None;
                this.start_symbol(opened, window, cx);
            };
            return self.save_symbol_first(then, window, cx);
        }
        let area = extent(&opened.symbol);
        let canvas = schematic::canvas(None, cx);
        canvas.update(cx, |canvas, cx| canvas.change(cx).show_area(area));
        let history = History::new(opened.symbol);
        self.symbol.open = Some(Box::new(SymbolEditor {
            // One that was made is lost if it isn't saved, while an empty one is not worth asking about.
            saved: match opened.file.is_none() && history.symbol().units.iter().any(|unit| !unit.pins.is_empty()) {
                true => u64::MAX,
                false => history.version(),
            },
            file: opened.file,
            text: opened.text,
            old_name: opened.old_name,
            base: opened.base,
            names: opened.names,
            history,
            selection: vec![],
            pointing: Pointing::default(),
            canvas,
            drawn: u64::MAX,
            drawing: None,
            findings: vec![],
            checked: None,
            checking: None,
            unit: 1,
            body: 1,
            grid: GRID,
            show_hidden: true,
            points: vec![],
            boxes: Default::default(),
            pin: Default::default(),
            rows: Default::default(),
        }));
        self.symbol_changed(cx);
        self.show_editor(View::Symbol, window, cx);
    }

    /// Goes to another symbol of the same library, once the changes to this one are safe.
    pub(super) fn go_to_symbol(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.symbol.open.as_deref().and_then(|e| e.file.clone()) else {
            return;
        };
        self.open_symbol_file(file, Some(name), window, cx);
    }

    /// Closes the symbol editor, once its changes are safe, and goes back to the schematic.
    pub(crate) fn close_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let then = |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            this.symbol.open = None;
            if this.view == View::Symbol {
                this.set_view(View::Schematic, cx);
            }
            this.list_rows(cx);
            cx.notify();
        };
        self.save_symbol_first(then, window, cx);
    }
}

/// The symbol called `name` in the text of a library, or its first, with what saving it needs.
pub(super) fn read_library(file: Option<PathBuf>, text: Arc<str>, name: Option<&str>) -> Result<Opened, String> {
    let path = file.clone().unwrap_or_else(|| "New_library.kicad_sym".into());
    let read = parse_symbols(text.as_bytes().to_vec(), &path).map_err(|e| e.to_string())?;
    let short = |s: &SymbolDef| s.id.split_once(':').map_or(&*s.id, |(_, n)| n).to_owned();
    let names: Vec<String> = read.symbols.iter().map(short).collect();
    let at = match name {
        Some(name) => names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| format!("The library has no symbol {name}."))?,
        None if names.is_empty() => return Err("The library has no symbols.".into()),
        None => 0,
    };
    let symbol = read.symbols.into_iter().nth(at).ok_or("The library has no symbols.")?;
    let old_name = names[at].clone();
    let node = read
        .tree
        .root()
        .all("symbol")
        .find(|s| s.arg(0).is_some_and(|n| n.text() == old_name));
    let base = node.and_then(|s| s.get("extends")?.arg(0)).map(|n| n.text().into());
    Ok(Opened {
        file,
        text,
        symbol,
        old_name: Some(old_name),
        base,
        names,
    })
}
