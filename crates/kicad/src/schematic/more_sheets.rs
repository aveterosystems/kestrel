//! Reads a file for a sheet that is to use it, when the project it goes into is open already.

use std::path::Path;
use std::sync::Arc;

use ecad_model::{Schematic, WireHops};

use super::sheet_files::true_path;
use super::{LoadedSchematic, with_sheets_below};
use crate::{Error, SheetFile};

/// Reads a sheet that need not be part of the project yet, and every sheet below it.
///
/// The files join those of `loaded`, so that [`crate::write_schematic`] can write them. What comes back is a
/// schematic of its own. Its sheets say by their `origin` which of the files they are from, and one that the
/// project has already says so too.
pub fn load_sheet(loaded: &mut LoadedSchematic, path: &Path) -> Result<Schematic, Error> {
    let read = with_sheets_below(path, None, &[])?;
    let mut places: Vec<_> = loaded.files.iter().map(|file| true_path(&file.path)).collect();
    let folder = places.first().and_then(|top| top.parent()).map(Path::to_owned);
    let folder = folder.unwrap_or_default();
    let mut sheets = Vec::new();
    for (file, sheet) in read.files.into_iter().zip(read.schematic.sheets.iter()) {
        let path = true_path(&file.path);
        let known = places.iter().position(|place| *place == path);
        let place = known.unwrap_or(places.len());
        if known.is_none() {
            let mut sheet = (**sheet).clone();
            sheet.origin = Some(place as u32);
            // What the file says about its uses elsewhere is not ours to change.
            Arc::make_mut(&mut sheet.symbols)
                .iter_mut()
                .for_each(|s| s.instances.clear());
            let shown = path.strip_prefix(&folder).unwrap_or(&path);
            sheet.file = shown.to_string_lossy().replace('\\', "/").into();
            places.push(path.clone());
            loaded.files.push(SheetFile { path, tree: file.tree });
            Arc::make_mut(&mut loaded.schematic.sheets).push(Arc::new(sheet));
        }
        sheets.push(loaded.schematic.sheets[place].clone());
    }
    Ok(Schematic {
        sheets: Arc::new(sheets),
        instances: read.schematic.instances,
        variables: read.schematic.variables,
        check_settings: Arc::default(),
        wire_hops: WireHops::default(),
    })
}
