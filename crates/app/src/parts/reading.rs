//! Reading the libraries in the background.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_parts::{Search, read_index};
use gpui::{App, AppContext, Context, Task};

use crate::{parts::thumbs::Thumbs, workspace::Workspace};

/// Works something out in the background. `None` when it hit a fault, which must not take down the board that is open.
pub(super) fn in_background<T: Send + 'static>(cx: &App, work: impl FnOnce() -> T + Send + 'static) -> Task<Option<T>> {
    cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)).ok() })
}

impl Workspace {
    /// Reads the libraries unless that was done for this project.
    pub(super) fn need_libraries(&mut self, cx: &mut Context<Self>) {
        if self.parts.read_for.as_ref() != Some(&self.design.library.project) {
            self.read_libraries(cx);
        }
    }

    /// Reads the libraries, also when they are known already. What has not changed takes no time.
    pub(crate) fn read_libraries(&mut self, cx: &mut Context<Self>) {
        let project = self.design.library.project.clone();
        self.parts.read_for = Some(project.clone());
        let places = self.parts.places.clone();
        let work = move || {
            let own = places.own.map(|own| own.listed()).into_iter().flatten();
            let index = read_index(&project, &places.folders, &own.collect::<Vec<_>>(), &places.index);
            Search::new(Arc::new(index))
        };
        let made = in_background(cx, work);
        self.parts.reading = Some(cx.spawn(async move |this, cx| {
            let found = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                this.parts.reading = None;
                match found {
                    Some(search) => this.libraries_read(search, cx),
                    None => this.flash("The libraries could not be read.", cx),
                }
            });
        }));
        cx.notify();
    }

    /// Takes in what was read. The places of parts mean nothing in another index, so the chosen one is found by name.
    fn libraries_read(&mut self, search: Search, cx: &mut Context<Self>) {
        let parts = &mut self.parts;
        let old = parts.search.as_ref().zip(parts.at);
        let id = old.and_then(|(search, at)| search.index.symbol(at).map(|(library, symbol)| library.id(symbol)));
        let id = parts.wanted.take().or(id);
        parts.at = id.and_then(|id| search.index.find_symbol(&id));
        let old = parts.search.replace(Arc::new(search));
        // Freeing tens of thousands of parts takes a while.
        cx.background_spawn(async move { drop(old) }).detach();
        parts.thumbs = Thumbs::default();
        self.find_parts(cx);
        // It may have changed. A part out of a zip stays on show.
        if self.parts.import.is_none() {
            self.load_part(cx);
        }
    }
}
