//! The small footprints in the list. They are read in the background once their rows are in sight.

use std::{collections::HashMap, sync::Arc};

use ecad_model::Footprint;
use ecad_parts::{Index, SymbolPlace, footprints_for, package};
use gpui::{Context, SharedString, Task};

use crate::{
    parts::{chosen::read_footprint, reading::in_background},
    workspace::Workspace,
};

/// More than are ever in sight. Each takes some tens of kilobytes.
const MOST: usize = 400;

#[derive(Default)]
pub(super) struct Thumbs {
    known: HashMap<SymbolPlace, Thumb>,
    /// Footprints that were asked for by library and name. `None` while one is read, or when it cannot be.
    named: HashMap<String, Option<Arc<Footprint>>>,
    reading: Option<Task<()>>,
}

/// What the list shows of the footprint of a part.
#[derive(Clone, Default)]
pub(super) struct Thumb {
    /// A short name for it.
    pub name: SharedString,
    pub footprint: Option<Arc<Footprint>>,
}

impl Thumbs {
    pub fn of(&self, at: SymbolPlace) -> Option<&Thumb> {
        self.known.get(&at)
    }

    pub fn forget(&mut self, at: SymbolPlace) {
        self.known.remove(&at);
    }
}

impl Workspace {
    /// Reads the footprints of the parts that are in sight, unless that is under way.
    pub(super) fn need_thumbs(&mut self, in_sight: &[SymbolPlace], cx: &mut Context<Self>) {
        let parts = &mut self.parts;
        let Some(search) = parts.search.clone().filter(|_| parts.thumbs.reading.is_none()) else {
            return;
        };
        let missing = in_sight.iter().filter(|at| !parts.thumbs.known.contains_key(at));
        let missing: Vec<_> = missing
            .filter_map(|&at| {
                let (library, entry) = search.index.symbol(at)?;
                let id = library.id(entry);
                Some((at, parts.footprints.get(&id).cloned(), parts.used.footprints(&id)))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let made = in_background(cx, move || {
            let thumbs = missing.into_iter();
            let thumbs = thumbs.map(|(at, wanted, used)| (at, thumb(&search.index, at, wanted, &used)));
            thumbs.collect::<Vec<_>>()
        });
        parts.thumbs.reading = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                let thumbs = &mut this.parts.thumbs;
                if thumbs.known.len() > MOST {
                    thumbs.known.clear();
                }
                // Without them it is tried again, as nobody may ever see why a row stays empty.
                thumbs.known.extend(made.into_iter().flatten());
                thumbs.reading = None;
                cx.notify();
            });
        }));
    }
}

impl Workspace {
    /// A footprint of the libraries, which is read in the background the first time it is asked for.
    pub(crate) fn library_footprint(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Arc<Footprint>> {
        self.need_libraries(cx);
        if let Some(known) = self.parts.thumbs.named.get(id) {
            return known.clone();
        }
        let search = self.parts.search.clone()?;
        let id = id.to_owned();
        self.parts.thumbs.named.insert(id.clone(), None);
        let wanted = id.clone();
        let read = in_background(cx, move || read_footprint(&search.index, &wanted).ok());
        cx.spawn(async move |this, cx| {
            let read = read.await.flatten();
            let _ = this.update(cx, |this, cx| {
                this.parts.thumbs.named.insert(id, read);
                cx.notify();
            });
        })
        .detach();
        None
    }
}

fn thumb(index: &Index, at: SymbolPlace, wanted: Option<String>, used: &[String]) -> Thumb {
    let usual = || {
        let (_, entry) = index.symbol(at).filter(|(_, entry)| !entry.is_power)?;
        let used: Vec<_> = used.iter().map(|id| &**id).collect();
        footprints_for(index, entry, &used).into_iter().next()
    };
    let Some(id) = wanted.or_else(usual) else {
        return Thumb::default();
    };
    Thumb {
        name: package(&id).0.into(),
        footprint: read_footprint(index, &id).ok(),
    }
}
