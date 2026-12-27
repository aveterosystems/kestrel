//! Telling a project about a library it cannot find yet, by a line in its own `sym-lib-table` or `fp-lib-table`.
//!
//! The project's table is the project's own file, so unlike KiCad's settings it is written without asking. A table
//! that is not there is made; every line already in one stays as it is written.

use std::path::Path;

use ecad_kicad::{KicadFolders, LibraryKind, Tree, listed_libraries, quote, save};

/// Adds the library at `library` to the table of the project in `project`, unless the project finds it already.
/// Gives the name it is listed by, or `None` when nothing had to be added.
pub fn list_in_project(
    project: &Path,
    kind: LibraryKind,
    library: &Path,
    folders: &KicadFolders,
) -> Result<Option<String>, String> {
    let listed = listed_libraries(project, folders, kind);
    let real = library.canonicalize().ok();
    let same = |path: &Path| path == library || real.is_some() && path.canonicalize().ok() == real;
    if listed.iter().any(|known| same(&known.path)) {
        return Ok(None);
    }
    let file = project.join(kind.table());
    let head = kind.table().replace('-', "_");
    let mut tree = match std::fs::read(&file) {
        Ok(text) => Tree::parse(text),
        // The table a project starts with when it has none.
        Err(_) => Tree::parse(format!("({head}\n\t(version 7)\n)\n").into()),
    }
    .map_err(|why| why.to_string())?;
    let root = tree.root();
    if !tree.repairs().is_empty() || root.head() != head.as_bytes() {
        return Err("The project’s library table is damaged. Open it in KiCad first.".into());
    }
    let stem = library.file_stem().unwrap_or_default().to_string_lossy();
    let name = free_name(&stem, |name| listed.iter().any(|known| &*known.name == name));
    let line = format!(
        "(lib (name {})(type \"KiCad\")(uri {})(options \"\")(descr \"\"))",
        quote(&name),
        quote(&uri(project, library))
    );
    let root = root.id();
    tree.insert(root, None, &line).map_err(|why| why.to_string())?;
    save(&tree, &file).map_err(|why| why.to_string())?;
    Ok(Some(name))
}

/// The name of the file, or with a number after it when a library of that name is known, as one of the project's
/// would hide one of the user's.
fn free_name(stem: &str, taken: impl Fn(&str) -> bool) -> String {
    let stem = if stem.is_empty() { "Symbols" } else { stem };
    (1..)
        .map(|n| if n == 1 { stem.to_owned() } else { format!("{stem}_{n}") })
        .find(|name| !taken(name))
        .unwrap_or_default()
}

/// A library inside the project is found from it, so the project can be moved with it.
fn uri(project: &Path, library: &Path) -> String {
    // The same folder can be reached through a link, as /tmp is on macOS.
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let inside = library.strip_prefix(project).map(Path::to_owned);
    let inside = inside.or_else(|_| real(library).strip_prefix(real(project)).map(Path::to_owned));
    let path = match inside {
        Ok(inside) => format!("${{KIPRJMOD}}/{}", inside.to_string_lossy()),
        Err(_) => library.to_string_lossy().into_owned(),
    };
    path.replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_a_number() {
        assert_eq!(free_name("Mine", |_| false), "Mine");
        assert_eq!(free_name("Mine", |n| n == "Mine" || n == "Mine_2"), "Mine_3");
        assert_eq!(free_name("", |_| false), "Symbols");
    }

    #[test]
    fn a_library_in_the_project_is_found_from_it() {
        let project = Path::new("/p");
        assert_eq!(
            uri(project, Path::new("/p/libs/Mine.kicad_sym")),
            "${KIPRJMOD}/libs/Mine.kicad_sym"
        );
        assert_eq!(uri(project, Path::new("/q/Mine.kicad_sym")), "/q/Mine.kicad_sym");
    }

    #[test]
    fn a_new_table_is_made_and_an_old_one_keeps_its_lines() {
        let project = std::env::temp_dir().join(format!("ecad-project-library-{}", std::process::id()));
        std::fs::create_dir_all(&project).unwrap();
        let nowhere = project.join("no-kicad");
        let folders = KicadFolders {
            settings: nowhere.clone(),
            shared: nowhere,
        };
        let table = project.join("sym-lib-table");
        let _ = std::fs::remove_file(&table);
        let mine = project.join("Mine.kicad_sym");
        assert_eq!(
            list_in_project(&project, LibraryKind::Symbols, &mine, &folders),
            Ok(Some("Mine".into()))
        );
        assert_eq!(
            list_in_project(&project, LibraryKind::Symbols, &mine, &folders),
            Ok(None)
        );
        // Reached through a link to the project's folder, it is still inside it.
        #[cfg(unix)]
        {
            let link = project.with_extension("link");
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&project, &link).unwrap();
            std::fs::write(project.join("Linked.kicad_sym"), "").unwrap();
            assert_eq!(
                uri(&project, &link.join("Linked.kicad_sym")),
                "${KIPRJMOD}/Linked.kicad_sym"
            );
            std::fs::remove_file(&link).unwrap();
        }
        let other = project.join("sub").join("Mine.kicad_sym");
        assert_eq!(
            list_in_project(&project, LibraryKind::Symbols, &other, &folders),
            Ok(Some("Mine_2".into()))
        );
        let text = std::fs::read_to_string(&table).unwrap();
        assert!(text.contains("(uri \"${KIPRJMOD}/Mine.kicad_sym\")"), "{text}");
        assert!(text.contains("(uri \"${KIPRJMOD}/sub/Mine.kicad_sym\")"), "{text}");
        let listed = listed_libraries(&project, &folders, LibraryKind::Symbols);
        assert_eq!(listed.len(), 2);
    }
}
