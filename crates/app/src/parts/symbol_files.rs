//! Where the symbol editor finds the library of a symbol of the libraries, and the symbol of the part on show.

use std::path::PathBuf;

use gpui::Context;

use crate::workspace::Workspace;

impl Workspace {
    /// The library file of a symbol of the libraries and its name there. `None` while the libraries are read, which
    /// this starts if they were not.
    pub(crate) fn symbol_library(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Option<Result<(PathBuf, String), String>> {
        let Some(search) = self.parts.search.as_ref().filter(|_| self.parts.reading.is_none()) else {
            self.need_libraries(cx);
            return None;
        };
        let index = &search.index;
        let found = index.find_symbol(id).and_then(|place| index.symbol(place));
        Some(
            found
                .map(|(library, entry)| (library.path.clone(), entry.name.to_string()))
                .ok_or_else(|| format!("None of your libraries has the symbol {id}.")),
        )
    }

    /// The symbol of the part on show in the part browser, if one is.
    pub(crate) fn symbol_in_browser(&self) -> Option<String> {
        Some(self.parts.part.as_ref()?.id.clone())
    }
}
