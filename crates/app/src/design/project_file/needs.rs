//! What documents and the user say of the needs of the circuit, as the project's own file has it. What an entry is made
//! of is up to `ecad_needs`, and the board keeps the text of all of them.

use std::sync::Arc;

use ecad_needs::Corrections;
use serde_json::{Map, Value};

/// Where it is in the file.
pub(super) const KEY: &str = "layout_needs";

/// The text for the board, and `Err` with what to tell the user when some of it can't be read. That stays in the file.
pub(super) fn read(value: Option<&Value>) -> (Option<Arc<str>>, Result<(), String>) {
    let Some(value) = value else {
        return (None, Ok(()));
    };
    let Some(part) = value.as_object() else {
        return (
            None,
            Err("The layout needs in the project file couldn't be read.".into()),
        );
    };
    let told = match Corrections::read(part).1 {
        0 => Ok(()),
        1 => Err("Skipped a layout need that couldn't be read.".into()),
        skipped => Err(format!("Skipped {skipped} layout needs that couldn't be read.")),
    };
    ((!part.is_empty()).then(|| value.to_string().into()), told)
}

/// Puts the text that a board has into the file.
pub(super) fn put(text: Option<&str>, all: &mut Map<String, Value>) -> Result<(), String> {
    match text {
        Some(text) => {
            let value = serde_json::from_str(text).map_err(|e| e.to_string())?;
            all.insert(KEY.into(), value);
        }
        None => {
            all.remove(KEY);
        }
    }
    Ok(())
}
