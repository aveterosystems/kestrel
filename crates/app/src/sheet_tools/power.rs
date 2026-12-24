//! The menu of power symbols: those the design uses, and the usual ones.

use std::{path::Path, sync::Arc};

use ecad_kicad::KicadFolders;
use ecad_model::SymbolDef;
use gpui::{AppContext, Context, Window};

use crate::{
    layout::Rect,
    overlays::MenuLine,
    sheet_tools::usual_power::{USUAL, drawn},
    workspace::Workspace,
};

impl Workspace {
    /// Offers the power symbols, under the button that was pressed, at the pointer, or on the sheet if that is
    /// elsewhere.
    pub(crate) fn open_power_menu(&mut self, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        let used = self.used_power();
        let mut list: Vec<Option<MenuLine>> = vec![];
        for def in &used {
            let def = def.clone();
            list.push(Some(MenuLine::new(name_of(&def), move |this, window, cx| {
                this.place_symbol(def.clone(), window, cx)
            })));
        }
        if !used.is_empty() {
            list.push(None);
        }
        for name in USUAL
            .into_iter()
            .filter(|name| !used.iter().any(|def| name_of(def) == *name))
        {
            list.push(Some(MenuLine::new(name, move |this, window, cx| {
                this.place_usual_power(name, window, cx)
            })));
        }
        let at = at.unwrap_or_else(|| {
            let (pane, pointer) = (self.sliding.drawn.panes[0], self.pointer.position);
            let (x, y) = match self.pointer_on_sheet() {
                Some(_) => (pointer.x.into(), pointer.y.into()),
                None => (pane.x + pane.w / 2., pane.y + pane.h / 4.),
            };
            Rect::new(x, y, 0., 0.)
        });
        self.open_menu_at(list, at.x, at.bottom() + 8., window, cx);
    }

    /// The power symbols that the design uses, those that are there most often first.
    fn used_power(&self) -> Vec<Arc<SymbolDef>> {
        let mut used: Vec<(usize, Arc<SymbolDef>)> = vec![];
        for sheet in self.design.schematic.sheets.iter() {
            for symbol in sheet.symbols.iter() {
                let def = symbol.def.and_then(|def| sheet.library.get(def));
                let Some(def) = def.filter(|def| def.power) else {
                    continue;
                };
                match used.iter_mut().find(|(_, known)| known.id == def.id) {
                    Some((count, _)) => *count += 1,
                    None => used.push((1, def.clone())),
                }
            }
        }
        used.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.id.cmp(&y.id)));
        used.into_iter().map(|(_, def)| def).collect()
    }

    /// Takes the symbol from KiCad's library if there is one, so that KiCad finds it to be the same.
    fn place_usual_power(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let edition = self.edition;
        let found = cx.background_spawn(async move { from_kicad(name).or_else(|| drawn(name)) });
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |this, window, cx| match found {
                Some(def) if this.edition == edition => this.place_symbol(Arc::new(def), window, cx),
                Some(_) => {}
                None => this.flash(format!("The symbol {name} could not be read."), cx),
            });
        })
        .detach();
    }
}

fn from_kicad(name: &str) -> Option<SymbolDef> {
    let folders = KicadFolders::installed()?;
    ecad_kicad::load_symbol(Path::new(""), &folders, &format!("power:{name}")).ok()
}

/// The name of a symbol without that of its library.
fn name_of(def: &SymbolDef) -> String {
    def.id.rsplit(':').next().unwrap_or_default().to_owned()
}
