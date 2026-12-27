//! The parts of a project for work away from the window.

use std::sync::{Arc, LazyLock};

use ecad_model::{Layer, LibraryFootprints};

use crate::{MadeParts, Search};

/// Looks up footprints by library and name, for a board with these layers.
type FindFootprints = Box<dyn Fn(&Arc<Vec<Layer>>, &[Arc<str>]) -> LibraryFootprints + Send + Sync>;

/// All parts that a project can use, read when they are first asked for. By default there are none.
pub struct Libraries {
    search: LazyLock<Arc<Search>, Box<dyn FnOnce() -> Arc<Search> + Send>>,
    footprints: FindFootprints,
    made: MadeParts,
}

impl std::fmt::Debug for Libraries {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Libraries").finish_non_exhaustive()
    }
}

impl Libraries {
    pub fn new(
        read: impl FnOnce() -> Arc<Search> + Send + 'static,
        footprints: impl Fn(&Arc<Vec<Layer>>, &[Arc<str>]) -> LibraryFootprints + Send + Sync + 'static,
    ) -> Self {
        Self {
            search: LazyLock::new(Box::new(read)),
            footprints: Box::new(footprints),
            made: MadeParts::default(),
        }
    }

    /// The same with parts that are in no file yet, in place of those that it was given before.
    pub fn with(self: &Arc<Self>, made: MadeParts) -> Self {
        let (searched, found, parts) = (self.clone(), self.clone(), made.clone());
        let read = move || Arc::new(Search::new(Arc::new(parts.added_to(&searched.search().index))));
        let parts = made.clone();
        let footprints = move |layers: &Arc<Vec<Layer>>, names: &[Arc<str>]| {
            let mut all = found.footprints(layers, names);
            parts.add_footprints(&mut all, layers, names);
            all
        };
        Self {
            made,
            ..Self::new(read, footprints)
        }
    }

    /// The parts that are in no file yet.
    pub fn made(&self) -> &MadeParts {
        &self.made
    }

    pub fn search(&self) -> &Search {
        &self.search
    }

    /// Footprints as their libraries have them, for a board with these layers.
    pub fn footprints(&self, layers: &Arc<Vec<Layer>>, names: &[Arc<str>]) -> LibraryFootprints {
        (self.footprints)(layers, names)
    }
}

impl Default for Libraries {
    fn default() -> Self {
        Self::new(Arc::default, |_, _| LibraryFootprints::default())
    }
}
