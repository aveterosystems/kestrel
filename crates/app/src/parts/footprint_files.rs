//! Where the footprint editor finds the file of a footprint of the libraries, and the footprint of the part on show.

use std::path::PathBuf;

use gpui::Context;

use crate::workspace::Workspace;

impl Workspace {
    /// The file of a footprint of the libraries, by its library and name. `None` while the libraries are read, which
    /// this starts if they were not.
    pub(crate) fn footprint_file(&mut self, name: &str, cx: &mut Context<Self>) -> Option<Result<PathBuf, String>> {
        let Some(search) = self.parts.search.as_ref().filter(|_| self.parts.reading.is_none()) else {
            self.need_libraries(cx);
            return None;
        };
        let found = search.index.find_footprint(name);
        Some(
            found
                .map(|(library, entry)| library.file(entry))
                .ok_or_else(|| format!("None of your libraries has the footprint {name}.")),
        )
    }

    /// The footprint of the part on show in the part browser, if it has one.
    pub(crate) fn footprint_in_browser(&self) -> Option<String> {
        self.parts.part.as_ref()?.footprint.clone()
    }
}
