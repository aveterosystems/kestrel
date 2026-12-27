//! What documents and the user say of the needs of the circuit, as the project's own file has it. What an entry is made
//! of is up to `ecad_needs`.

use std::path::Path;

use ecad_needs::Corrections;

use super::{change_part, part};

/// Where it is in the file.
const KEY: &str = "layout_needs";

/// Reads the corrections, with how many entries could not be read. Those stay in the file.
pub(crate) fn read(file: &Path) -> Result<(Corrections, usize), String> {
    let part = part(file, KEY)?;
    Ok(part.as_ref().map(Corrections::read).unwrap_or_default())
}

pub(crate) fn write(file: &Path, corrections: &Corrections) -> Result<(), String> {
    let mut written = Ok(());
    change_part(file, KEY, |part| written = corrections.write(part))?;
    written
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ecad_needs::{Ask, Key, Kind, Need, Origin, Spot, Sure};

    use super::*;

    #[test]
    fn an_older_file_still_opens_and_keeps_the_rest() {
        let folder = std::env::temp_dir().join(format!("needs-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("older.kestrel");
        assert_eq!(read(&file), Ok(Default::default()));
        // As written before there were needs in it.
        let older = r#"{"version": 1, "net_routing": {"CLK": {"priority": 5}}, "later": [1]}"#;
        fs::write(&file, older).unwrap();
        assert_eq!(read(&file), Ok(Default::default()));
        let corrections = Corrections {
            wrong: vec![Key::Near(Spot::Part("/c5".into()))],
            needs: vec![Need {
                kind: Kind::Edge,
                ask: Ask::Edge { part: "/j1".into() },
                reason: "The case has its hole there.".into(),
                sure: Sure::Certain,
                origin: Origin::User,
            }],
        };
        write(&file, &corrections).unwrap();
        assert_eq!(read(&file), Ok((corrections, 0)));
        write(&file, &Corrections::default()).unwrap();
        let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
        assert_eq!(json(&fs::read_to_string(&file).unwrap()), json(older));
        fs::remove_dir_all(&folder).unwrap();
    }
}
