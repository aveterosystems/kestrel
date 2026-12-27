//! The parts of a project for work away from the window.

use std::sync::{Arc, LazyLock};

use ecad_model::{Layer, LibraryFootprints};

use crate::Search;

/// Looks up footprints by library and name, for a board with these layers.
type FindFootprints = Box<dyn Fn(&Arc<Vec<Layer>>, &[Arc<str>]) -> LibraryFootprints + Send + Sync>;

/// All parts that a project can use, read when they are first asked for. By default there are none.
pub struct Libraries {
    search: LazyLock<Arc<Search>, Box<dyn FnOnce() -> Arc<Search> + Send>>,
    footprints: FindFootprints,
}

impl Libraries {
    pub fn new(
        read: impl FnOnce() -> Arc<Search> + Send + 'static,
        footprints: impl Fn(&Arc<Vec<Layer>>, &[Arc<str>]) -> LibraryFootprints + Send + Sync + 'static,
    ) -> Self {
        Self {
            search: LazyLock::new(Box::new(read)),
            footprints: Box::new(footprints),
        }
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
