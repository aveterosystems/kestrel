//! Every place a sheet is used, from the top down.

use std::path::Path;
use std::sync::Arc;

use ecad_model::SheetInstance;

use super::sheet::Part;
use crate::notes::{Note, NoteKind};

/// Sheets that hold each other many times over could fill the memory from a small file.
const MOST_SHEETS: usize = 10_000;

pub(super) fn find(parts: &[Part], top: &Path, notes: &mut Vec<Note>) -> Vec<SheetInstance> {
    let mut uses = vec![top_use(&parts[0], top)];
    let mut at = 0;
    while at < uses.len() {
        let part = &parts[uses[at].sheet];
        for (child, below) in part.sheet.children.iter().zip(&part.below) {
            let Some(file) = below.file else { continue };
            let mut above = std::iter::successors(Some(at), |&n| uses[n].parent);
            if above.any(|n| uses[n].sheet == file) {
                notes.push(problem("a sheet that contains itself", uses[at].sheet));
                continue;
            }
            if uses.len() == MOST_SHEETS {
                notes.push(problem("sheets beyond the first 10,000", uses[at].sheet));
                return uses;
            }
            let parent = &uses[at].path;
            let path: Arc<str> = format!("{parent}/{}", child.uuid).into();
            let page = below.pages.iter().find(|(on, _)| on == parent);
            let page = page.map(|(_, page)| page.clone());
            uses.push(SheetInstance {
                sheet: file,
                parent: Some(at),
                name: child.name.clone(),
                page: page.or_else(|| old_page(&parts[0], &path)).unwrap_or_default(),
                path,
            });
        }
        at += 1;
    }
    uses
}

fn top_use(part: &Part, file: &Path) -> SheetInstance {
    let path: Arc<str> = format!("/{}", part.sheet.uuid).into();
    let page = old_page(part, &path).or_else(|| old_page(part, "/"));
    SheetInstance {
        sheet: 0,
        parent: None,
        name: file.file_stem().unwrap_or_default().to_string_lossy().into(),
        page: page.unwrap_or_else(|| "1".into()),
        path,
    }
}

/// The page number that the top sheet gives for a path, as KiCad 6 has it.
fn old_page(top: &Part, path: &str) -> Option<Arc<str>> {
    let mut pages = top.old_pages.iter();
    pages.find(|(p, _)| **p == *path).map(|(_, page)| page.clone())
}

fn problem(what: &str, file: usize) -> Note {
    Note {
        kind: NoteKind::Problem,
        what: what.into(),
        count: 1,
        line: 0,
        file,
    }
}
