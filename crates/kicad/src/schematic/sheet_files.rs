//! Finds and reads the file of every sheet, from the top one down.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use ecad_model::ChildSheet;

use super::reader::Reader;
use super::sheet::Part;
use super::{SheetFile, alternates};
use crate::notes::Note;
use crate::{Error, Tree};

/// Every file once, with what it holds and what was found wrong. The first is the top sheet.
pub(super) struct SheetFiles {
    pub files: Vec<SheetFile>,
    /// One for each file.
    pub parts: Vec<Part>,
    pub notes: Vec<Note>,
}

/// The files read so far, and where each one stands among them.
struct Files<'a> {
    /// Where the top sheet is.
    folder: &'a Path,
    read: Vec<SheetFile>,
    places: HashMap<PathBuf, usize>,
    copies: Copies,
}

/// The files that are read from a copy, and where that is.
struct Copies(HashMap<PathBuf, PathBuf>);

impl Copies {
    fn tree_of(&self, path: &Path) -> Result<Tree, Error> {
        sheet_tree(self.0.get(&true_path(path)).map_or(path, |copy| copy))
    }
}

pub(super) fn read_all(top: &Path, copies: &[(PathBuf, PathBuf)]) -> Result<SheetFiles, Error> {
    let copies = copies.iter().map(|(path, copy)| (true_path(path), copy.clone()));
    let copies = Copies(copies.collect());
    let mut files = Files {
        folder: top.parent().unwrap_or(Path::new("")),
        read: vec![SheetFile {
            path: top.to_owned(),
            tree: copies.tree_of(top)?,
        }],
        places: HashMap::from([(true_path(top), 0)]),
        copies,
    };
    let project = top.file_stem().unwrap_or_default().to_string_lossy();
    let (mut parts, mut notes) = (Vec::new(), Vec::new());
    while parts.len() < files.read.len() {
        let (part, found) = files.read_part(parts.len(), &project);
        parts.push(part);
        notes.extend(found);
    }
    Ok(SheetFiles {
        files: files.read,
        parts,
        notes,
    })
}

impl Files<'_> {
    /// What the file at `place` holds. The files of the sheets below it join the list.
    fn read_part(&mut self, place: usize, project: &str) -> (Part, Vec<Note>) {
        let mut found = Vec::new();
        let file = &self.read[place];
        let mut reader = Reader::new(&file.tree);
        reader.project = Cow::Borrowed(project);
        let mut part = reader.sheet(file.tree.root());
        alternates::apply(&file.tree, &mut part.sheet);
        part.sheet.origin = Some(place as u32);
        let shown = file.path.strip_prefix(self.folder).unwrap_or(&file.path);
        part.sheet.file = shown.to_string_lossy().replace('\\', "/").into();
        for (child, below) in part.sheet.children.iter().zip(&mut part.below) {
            let path = self.path_of(child, &file.path);
            let known = self.places.get(&true_path(&path)).copied();
            below.file = known.or_else(|| {
                let tree = self.copies.tree_of(&path).ok()?;
                let place = self.read.len() + found.len();
                self.places.insert(true_path(&path), place);
                found.push(SheetFile { path, tree });
                Some(place)
            });
            if below.file.is_none() {
                let node = child.src.and_then(|id| file.tree.node(id));
                let what = "a sheet whose file is missing or cannot be read";
                reader.notes.problem(what, node.unwrap_or(file.tree.root()));
            }
        }
        let notes = reader.notes.finish(&file.tree, place);
        self.read.extend(found);
        (part, notes)
    }

    /// The file of a sheet, looked for beside the file it stands in and then beside the top sheet.
    fn path_of(&self, child: &ChildSheet, parent: &Path) -> PathBuf {
        let name = child.file.replace('\\', "/");
        let name = name.replace("${KIPRJMOD}", &self.folder.to_string_lossy());
        let beside = parent.parent().unwrap_or(self.folder).join(&name);
        if beside.exists() || self.copies.0.contains_key(&true_path(&beside)) {
            beside
        } else {
            self.folder.join(&name)
        }
    }
}

fn sheet_tree(path: &Path) -> Result<Tree, Error> {
    let tree = Tree::read(path)?;
    match tree.root().head() {
        b"kicad_sch" => Ok(tree),
        _ => Err(Error::WrongKind {
            path: path.to_owned(),
            wanted: "schematic",
        }),
    }
}

/// One path for each file, however it was named. Two sheets for one file would write over each other.
pub(super) fn true_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| without_dots(path))
}

/// The path without `.` and `..`.
fn without_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}
