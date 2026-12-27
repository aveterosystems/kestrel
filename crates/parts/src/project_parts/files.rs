//! Writing made parts into the project's folder: `Project_parts.kicad_sym`, `Project_parts.pretty`, their 3D models in
//! `Project_parts.3dshapes`, and a line for each library in the project's own tables, so that KiCad finds them too.
//!
//! What was in each of these files before is kept, so that all of it can be taken back together.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use ecad_kicad::{
    KicadFolders, LibraryKind, Tree, listed_libraries, new_symbol_library, parse_symbols, save, write_library_symbol,
};

use super::{MadeBody, MadeParts};
use crate::list_in_project;

/// What writing did to the files of a project.
#[derive(Clone, Debug)]
pub struct Written {
    files: Vec<Changed>,
    /// The folders of the footprints and of their models, if they weren't there.
    folders: Vec<PathBuf>,
}

/// A file with what it held before, if it was there, and what it holds now.
#[derive(Clone, Debug)]
struct Changed {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

impl MadeParts {
    /// Puts them into the library of the project in this folder. What is there stays, but for a footprint that
    /// [replaces](super::MadePart::replaces) its own. An error says what is in the way, and leaves every file as it was.
    pub fn write(&self, project: &Path, folders: &KicadFolders) -> Result<Written, String> {
        let library = |end: &str| project.join(format!("{}.{end}", Self::LIBRARY));
        let (symbols, footprints, models) = (library("kicad_sym"), library("pretty"), library("3dshapes"));
        for (kind, path) in [(LibraryKind::Symbols, &symbols), (LibraryKind::Footprints, &footprints)] {
            let listed = listed_libraries(project, folders, kind);
            let other = listed.iter().find(|known| &*known.name == Self::LIBRARY);
            if other.is_some_and(|other| !path.exists() || !is_same(&other.path, path)) {
                return Err(format!("Another library is called {}. Rename it first.", Self::LIBRARY));
            }
        }
        let mut paths = vec![];
        if self.0.iter().any(super::MadePart::is_symbol) {
            paths.extend([symbols.clone(), project.join(LibraryKind::Symbols.table())]);
        }
        for part in self.0.iter().filter(|part| !part.is_symbol()) {
            let file = footprints.join(format!("{}.kicad_mod", part.name));
            let model = part.model.as_ref().map(|_| models.join(format!("{}.step", part.name)));
            if file.exists() && !part.replaces {
                return Err(format!("{} has a footprint {} already.", Self::LIBRARY, part.name));
            }
            if model.as_ref().is_some_and(|model| model.exists() && !part.replaces) {
                return Err(format!("{}.3dshapes has a model {} already.", Self::LIBRARY, part.name));
            }
            paths.push(file);
            paths.extend(model);
        }
        if self.0.iter().any(|part| !part.is_symbol()) {
            paths.push(project.join(LibraryKind::Footprints.table()));
        }
        let mut before = vec![];
        for path in paths {
            let held = read(&path).map_err(|why| format!("Couldn't read {}: {why}", path.display()))?;
            before.push((path, held));
        }
        let new = [&footprints, &models].into_iter().filter(|folder| !folder.exists());
        let new: Vec<PathBuf> = new.cloned().collect();
        let written = self.write_all(project, folders, &symbols, &footprints).and_then(|()| {
            let after = |(path, before): &(PathBuf, Option<Vec<u8>>)| {
                let after = fs::read(path).map_err(|why| format!("Couldn't write {}: {why}", path.display()))?;
                Ok(Changed {
                    path: path.clone(),
                    before: before.clone(),
                    after,
                })
            };
            before.iter().map(after).collect::<Result<Vec<_>, String>>()
        });
        match written {
            Ok(files) => Ok(Written { files, folders: new }),
            Err(why) => {
                // Whatever can't be put back now was in the way of writing it too.
                let _ = before.iter().try_for_each(|(path, held)| put(path, held.as_deref()));
                new.iter().for_each(|folder| drop(fs::remove_dir(folder)));
                Err(why)
            }
        }
    }

    fn write_all(
        &self,
        project: &Path,
        folders: &KicadFolders,
        symbols: &Path,
        footprints: &Path,
    ) -> Result<(), String> {
        let failed = |why: ecad_kicad::Error| format!("Couldn't write the library: {why}");
        let mut library = None;
        for part in &self.0 {
            match &part.body {
                MadeBody::Symbol(symbol, _) => {
                    let text = match library.take() {
                        Some(text) => text,
                        None => symbols_in(symbols)?,
                    };
                    let known = parse_symbols(text.clone().into_bytes(), symbols).map_err(failed)?;
                    let is_it = |id: &str| id.rsplit(':').next() == Some(&*part.name);
                    if known.symbols.iter().any(|known| is_it(&known.id)) {
                        return Err(format!("{} has a symbol {} already.", Self::LIBRARY, part.name));
                    }
                    library = Some(write_library_symbol(&text, None, symbol, None).map_err(failed)?);
                }
                MadeBody::Footprint(read, _) => {
                    fs::create_dir_all(footprints).map_err(|why| format!("Couldn't write the library: {why}"))?;
                    let tree = Tree::parse(read.text.as_bytes().to_vec()).map_err(failed)?;
                    save(&tree, &footprints.join(format!("{}.kicad_mod", part.name))).map_err(failed)?;
                    list_in_project(project, LibraryKind::Footprints, footprints, folders)?;
                    if let Some(model) = &part.model {
                        let file = footprints
                            .with_extension("3dshapes")
                            .join(format!("{}.step", part.name));
                        let folder = file.parent().unwrap_or(project);
                        let written = fs::create_dir_all(folder).and_then(|()| put(&file, Some(&model.file)));
                        written.map_err(|why| format!("Couldn't write the 3D model: {why}"))?;
                    }
                }
            }
        }
        if let Some(text) = library {
            save(&Tree::parse(text.into()).map_err(failed)?, symbols).map_err(failed)?;
            list_in_project(project, LibraryKind::Symbols, symbols, folders)?;
        }
        Ok(())
    }
}

impl Written {
    /// Leaves the files as they were before. An error says which has changed since, and then all stay as they are.
    pub fn take_back(&self) -> Result<(), String> {
        self.go(|file| Some(&file.after), |file| file.before.as_deref())?;
        for folder in &self.folders {
            // Something else in it keeps it.
            let _ = fs::remove_dir(folder);
        }
        Ok(())
    }

    /// Writes them again after that.
    pub fn put_again(&self) -> Result<(), String> {
        for folder in &self.folders {
            fs::create_dir_all(folder).map_err(|why| format!("Couldn't write {}: {why}", folder.display()))?;
        }
        self.go(|file| file.before.as_deref(), |file| Some(&file.after))
    }

    fn go<'a>(
        &'a self,
        from: impl Fn(&'a Changed) -> Option<&'a [u8]>,
        to: impl Fn(&'a Changed) -> Option<&'a [u8]>,
    ) -> Result<(), String> {
        for file in &self.files {
            let name = file.path.file_name().unwrap_or_default().to_string_lossy();
            let held = read(&file.path).map_err(|why| format!("Couldn't read {name}: {why}"))?;
            if held.as_deref() != from(file) {
                return Err(format!("{name} has changed since."));
            }
        }
        for file in &self.files {
            put(&file.path, to(file)).map_err(|why| format!("Couldn't write {}: {why}", file.path.display()))?;
        }
        Ok(())
    }
}

/// The text of the library that is there, or of an empty one.
fn symbols_in(file: &Path) -> Result<String, String> {
    if !file.exists() {
        return Ok(new_symbol_library());
    }
    let tree = Tree::read(file).map_err(|why| format!("Couldn't read the library: {why}"))?;
    if tree.root().head() != b"kicad_symbol_lib" || !tree.repairs().is_empty() {
        return Err(format!("{} is damaged. Open it in KiCad first.", MadeParts::LIBRARY));
    }
    String::from_utf8(tree.to_bytes().into_owned()).map_err(|_| "The library isn't text.".into())
}

fn is_same(one: &Path, other: &Path) -> bool {
    one == other || matches!((one.canonicalize(), other.canonicalize()), (Ok(one), Ok(other)) if one == other)
}

/// What a file holds, and `None` if it isn't there.
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(held) => Ok(Some(held)),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

/// Writes a file aside and then renames it, so that there is never half of one. Without anything to hold it goes.
fn put(path: &Path, held: Option<&[u8]>) -> io::Result<()> {
    let Some(held) = held else {
        return match fs::remove_file(path) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        };
    };
    let draft = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&draft, held)
        .and_then(|()| fs::rename(&draft, path))
        .inspect_err(|_| drop(fs::remove_file(&draft)))
}
