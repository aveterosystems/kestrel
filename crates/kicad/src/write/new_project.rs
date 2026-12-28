//! An empty project, as KiCad makes one: its settings, one empty sheet and an empty board.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use ecad_model::WireHops;

use super::uuid::Uuids;
use crate::project::wire_hops_text;
use crate::{BOARD_VERSION, Error, SCHEMATIC_VERSION};

/// The layers of a new board, with the numbers and names KiCad gives them.
const LAYERS: &str = r#"
		(0 "F.Cu" signal)
		(2 "B.Cu" signal)
		(9 "F.Adhes" user "F.Adhesive")
		(11 "B.Adhes" user "B.Adhesive")
		(13 "F.Paste" user)
		(15 "B.Paste" user)
		(5 "F.SilkS" user "F.Silkscreen")
		(7 "B.SilkS" user "B.Silkscreen")
		(1 "F.Mask" user)
		(3 "B.Mask" user)
		(17 "Dwgs.User" user "User.Drawings")
		(19 "Cmts.User" user "User.Comments")
		(21 "Eco1.User" user "User.Eco1")
		(23 "Eco2.User" user "User.Eco2")
		(25 "Edge.Cuts" user)
		(27 "Margin" user)
		(31 "F.CrtYd" user "F.Courtyard")
		(29 "B.CrtYd" user "B.Courtyard")
		(35 "F.Fab" user)
		(33 "B.Fab" user)"#;

/// What a new board is made of, as KiCad fills it in for two layers. Without it nothing electrical can be worked out.
const STACKUP: &str = r#"
		(stackup
			(layer "F.SilkS"
				(type "Top Silk Screen")
			)
			(layer "F.Paste"
				(type "Top Solder Paste")
			)
			(layer "F.Mask"
				(type "Top Solder Mask")
				(thickness 0.01)
			)
			(layer "F.Cu"
				(type "copper")
				(thickness 0.035)
			)
			(layer "dielectric 1"
				(type "core")
				(thickness 1.51)
				(material "FR4")
				(epsilon_r 4.5)
				(loss_tangent 0.02)
			)
			(layer "B.Cu"
				(type "copper")
				(thickness 0.035)
			)
			(layer "B.Mask"
				(type "Bottom Solder Mask")
				(thickness 0.01)
			)
			(layer "B.Paste"
				(type "Bottom Solder Paste")
			)
			(layer "B.SilkS"
				(type "Bottom Silk Screen")
			)
			(copper_finish "None")
			(dielectric_constraints no)
		)"#;

/// Makes a new folder that holds an empty project of the same name, and gives back its project file. It never writes
/// over anything, and leaves nothing behind when it fails.
pub fn new_project(folder: &Path) -> Result<PathBuf, Error> {
    let fail = |e| Error::file(folder, e);
    let name = folder.file_name().and_then(|name| name.to_str());
    let name = name.ok_or_else(|| fail(io::ErrorKind::InvalidFilename.into()))?;
    fs::create_dir(folder).map_err(fail)?;
    let place = |kind: &str| folder.join(format!("{name}.{kind}"));
    let files = [
        ("kicad_sch", sheet()),
        ("kicad_pcb", board()),
        ("kicad_pro", new_settings(&place("kicad_pro"), name)?),
    ];
    for (kind, text) in files {
        let written = File::create_new(place(kind)).and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        });
        if let Err(e) = written {
            let _ = fs::remove_dir_all(folder);
            return Err(Error::file(&place(kind), e));
        }
    }
    Ok(place("kicad_pro"))
}

fn sheet() -> String {
    let uuid = Uuids::random().make(0, 0);
    format!(
        "(kicad_sch\n\t(version {SCHEMATIC_VERSION})\n\t(generator \"eeschema\")\n\t(generator_version \"10.0\")\n\t(uuid \
         \"{uuid}\")\n\t(paper \"A4\")\n\t(lib_symbols)\n\t(sheet_instances\n\t\t(path \"/\"\n\t\t\t(page \
         \"1\")\n\t\t)\n\t)\n\t(embedded_fonts no)\n)\n"
    )
}

fn board() -> String {
    format!(
        "(kicad_pcb\n\t(version {BOARD_VERSION})\n\t(generator \"pcbnew\")\n\t(generator_version \
         \"10.0\")\n\t(general\n\t\t(thickness 1.6)\n\t\t(legacy_teardrops no)\n\t)\n\t(paper \"A4\")\n\t(layers{LAYERS}\n\t)\n\t(setup{STACKUP}\n\t\t(pad_to_mask_clearance \
         0)\n\t)\n\t(embedded_fonts no)\n)\n"
    )
}

/// Wires hop over each other from the start, as one that crosses is easily read as one that joins.
fn new_settings(path: &Path, name: &str) -> Result<String, Error> {
    wire_hops_text(path, Some(settings(name)), WireHops::Medium)
}

/// What is left out has the values KiCad starts with.
pub(crate) fn settings(name: &str) -> String {
    let settings = serde_json::json!({
        "board": { "design_settings": { "defaults": {}, "rules": {} } },
        "boards": [],
        "meta": { "filename": format!("{name}.kicad_pro"), "version": 1 },
        "net_settings": { "classes": [], "meta": { "version": 5 } },
        "sheets": [],
        "text_variables": {},
    });
    format!("{settings:#}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_project_opens_and_is_never_written_over_another() {
        // Quotes have to be written with care, and Windows allows none in a name.
        let name = if cfg!(windows) { "one" } else { "\"one\"" };
        let folder = std::env::temp_dir().join(format!("ecad new {name} {}", std::process::id()));
        let project = new_project(&folder).unwrap();
        let sheets = crate::load_schematic(&project.with_extension("kicad_sch")).unwrap();
        assert_eq!(
            (sheets.schematic.sheets.len(), sheets.schematic.instances.len()),
            (1, 1)
        );
        assert_eq!(sheets.schematic.wire_hops, WireHops::Medium);
        let board = crate::load_board(&project.with_extension("kicad_pcb")).unwrap();
        assert_eq!(board.board.layers.len(), 20);
        let layers = board.board.stackup.iter().filter(|layer| layer.thickness > 10_000);
        let copper: Vec<_> = layers.map(|layer| (&*layer.name, layer.thickness)).collect();
        assert_eq!(
            copper,
            [("F.Cu", 35_000), ("dielectric 1", 1_510_000), ("B.Cu", 35_000)]
        );
        let settings: serde_json::Value = serde_json::from_slice(&fs::read(&project).unwrap()).unwrap();
        assert_eq!(
            settings["meta"]["filename"],
            *project.file_name().unwrap().to_string_lossy()
        );

        fs::write(project.with_extension("kicad_sch"), "mine").unwrap();
        assert!(new_project(&folder).is_err());
        assert_eq!(fs::read(project.with_extension("kicad_sch")).unwrap(), b"mine");
        fs::remove_dir_all(&folder).unwrap();
    }
}
