//! Adding sheets, and the files and pages of those there are.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Item;

use super::Error;
use super::fields::usual_style;
use crate::schematic::draft::{Draft, check_place};
use crate::schematic::item::SheetItem;
use crate::schematic::names::new_uuid;
use crate::schematic::uses::Below;

/// A child sheet to draw.
#[derive(Clone, Debug)]
pub struct NewSheet {
    /// The sheet it goes on.
    pub on: u32,
    pub at: Point,
    pub size: (Nm, Nm),
    pub name: Arc<str>,
    pub source: SheetSource,
}

/// What a child sheet stands for.
#[derive(Clone, Debug)]
pub enum SheetSource {
    /// An empty sheet in a new file, named relative to the project. Ask `new_sheet_path` of the file crate first.
    New(Arc<str>),
    /// A sheet of this schematic, which is then used once more.
    Known(u32),
    /// A file that was no part of the project, with the sheets below it, as `load_sheet` of the file crate reads it.
    Read(Schematic),
}

pub(super) fn add(draft: &mut Draft, new: &NewSheet) -> Result<(), Error> {
    check_place(new.at)?;
    if new.size.0 <= 0 || new.size.1 <= 0 {
        return Err(Error::Unfit("A sheet needs a size."));
    }
    let sheet = find(draft, &new.source)?;
    let work = draft.sheet(new.on)?;
    if new.name.trim().is_empty() || work.children.iter().any(|c| c.name == new.name) {
        return Err(Error::Unfit("A sheet needs a name that no other sheet beside it has."));
    }
    let uuid = new_uuid();
    let src = work.new_source();
    work.children.push(ChildSheet {
        uuid: uuid.clone(),
        name: new.name.clone(),
        file: "".into(),
        at: new.at,
        size: new.size,
        pins: Vec::new(),
        in_bom: true,
        on_board: true,
        do_not_fit: false,
        properties: fields(new),
        src,
    });
    stand_for(draft, new.on, &uuid, sheet)
}

/// The two fields of a sheet, above and below its box as KiCad puts them.
fn fields(new: &NewSheet) -> Vec<SchProperty> {
    let field = |name: &str, text: &str, at: Point, v: VAlign| SchProperty {
        name: name.into(),
        text: SchText {
            text: text.into(),
            at,
            angle: 0.0,
            style: TextStyle {
                h: HAlign::Left,
                v,
                ..usual_style()
            },
            visible: true,
            boxed: None,
            src: None,
        },
    };
    let above = new.at - Point::new(0, 711_600);
    let below = new.at + Point::new(0, new.size.1 + 584_600);
    vec![
        field("Sheetname", &new.name, above, VAlign::Bottom),
        field("Sheetfile", "", below, VAlign::Top),
    ]
}

pub(super) fn use_sheet(draft: &mut Draft, child: SheetItem, source: &SheetSource) -> Result<(), Error> {
    let Item::Sheet(n) = child.item else {
        return Err(Error::NoItem(child));
    };
    let uuid = draft
        .sheet(child.sheet)?
        .children
        .get(n as usize)
        .map(|c| c.uuid.clone());
    let uuid = uuid.ok_or(Error::NoItem(child))?;
    let sheet = find(draft, source)?;
    stand_for(draft, child.sheet, &uuid, sheet)
}

/// The number of the sheet that a source means, which is added if it is new.
fn find(draft: &mut Draft, source: &SheetSource) -> Result<u32, Error> {
    match source {
        SheetSource::Known(n) => draft.sheet(*n).map(|_| *n),
        SheetSource::New(file) => {
            check_file(draft, file)?;
            let paper: Arc<str> = "A4".into();
            Ok(draft.add_sheet(Sheet {
                uuid: new_uuid(),
                file: file.clone(),
                title: Title {
                    paper,
                    ..Title::default()
                },
                ..Sheet::default()
            }))
        }
        SheetSource::Read(read) => add_read(draft, read),
    }
}

/// Adds sheets that were read from files, except for those that are here already.
fn add_read(draft: &mut Draft, read: &Schematic) -> Result<u32, Error> {
    let known = |draft: &Draft, sheet: &Sheet| {
        let here = (0..draft.sheet_count()).find(|&n| draft.origin(n) == sheet.origin && sheet.origin.is_some());
        here.map(|n| n as u32)
    };
    let before = draft.sheet_count() as u32;
    let places: Vec<u32> = (read.sheets.iter())
        .map(|sheet| known(draft, sheet).unwrap_or_else(|| draft.add_sheet((**sheet).clone())))
        .collect();
    let below = Below::of(read);
    // Those that were here may have been edited since they were read.
    for (n, sheet) in read.sheets.iter().enumerate().filter(|(n, _)| places[*n] >= before) {
        for child in sheet.children.iter() {
            if let Some(m) = below.sheet(n as u32, &child.uuid) {
                draft.below.set(places[n], &child.uuid, places[m as usize]);
            }
        }
    }
    places
        .first()
        .copied()
        .ok_or(Error::Unfit("There is no sheet in that file."))
}

/// Makes a child sheet stand for a sheet, and gives every new use of it the next free page.
fn stand_for(draft: &mut Draft, on: u32, child: &Arc<str>, sheet: u32) -> Result<(), Error> {
    draft.below.set(on, child, sheet);
    draft.uses_change();
    name_files(draft, on)?;
    let uses = draft.uses()?;
    let mut last = uses
        .iter()
        .filter_map(|u| u.page.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    for one in uses.iter().filter(|u| u.page.is_empty()) {
        last += 1;
        draft.pages.insert(one.path.clone(), last.to_string().into());
    }
    Ok(())
}

pub(super) fn rename_file(draft: &mut Draft, sheet: u32, file: &Arc<str>) -> Result<(), Error> {
    if sheet == 0 {
        return Err(Error::Unfit("The top sheet has the name of the project."));
    }
    if draft.sheet(sheet)?.file == *file {
        return Ok(());
    }
    check_file(draft, file)?;
    draft.sheet(sheet)?.file = file.clone();
    draft.uses_change();
    (0..draft.sheet_count()).try_for_each(|n| name_files(draft, n as u32))
}

fn check_file(draft: &Draft, file: &str) -> Result<(), Error> {
    let name = file.rsplit('/').next().unwrap_or(file);
    let is_plain = name.len() > ".kicad_sch".len() && name.ends_with(".kicad_sch") && !file.contains(['\\', '$']);
    if !is_plain || file.starts_with('/') {
        return Err(Error::Unfit("A sheet needs a file name that ends in .kicad_sch."));
    }
    if draft.sheet_of_file(file).is_some() {
        return Err(Error::Unfit("Another sheet has that file already."));
    }
    Ok(())
}

/// Makes the child sheets on a sheet say which files they stand for, where that changed.
fn name_files(draft: &mut Draft, on: u32) -> Result<(), Error> {
    let from = draft.file(on);
    for n in 0..draft.children(on).len() {
        let child = &draft.children(on)[n];
        let Some(sheet) = draft.below.sheet(on, &child.uuid) else {
            continue;
        };
        let file = draft.file(sheet);
        if is_file(&from, &child.file, &file) {
            continue;
        }
        let file: Arc<str> = path_between(&from, &file).into();
        if let Some(child) = draft.sheet(on)?.children.get_mut(n) {
            child.file = file.clone();
            if let Some(field) = child.properties.iter_mut().find(|p| &*p.name == "Sheetfile") {
                field.text.text = file;
            }
        }
    }
    Ok(())
}

/// Whether what a child sheet says means a file already, looked for as KiCad does: beside the sheet it is on,
/// and then beside the top one.
fn is_file(from: &str, said: &str, file: &str) -> bool {
    let said = said.replace('\\', "/").replace("${KIPRJMOD}/", "");
    let folder = from
        .rsplit_once('/')
        .map_or(String::new(), |(folder, _)| format!("{folder}/"));
    !said.is_empty()
        && (plain_path(&format!("{folder}{said}")) == plain_path(file) || plain_path(&said) == plain_path(file))
}

/// A path without `.` and `..` where they can be left out.
fn plain_path(path: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    parts
}

/// The way from the folder of one file to another file. Both are relative to the project.
fn path_between(from: &str, to: &str) -> String {
    let (from, to) = (plain_path(from), plain_path(to));
    let folders = &from[..from.len() - 1];
    let shared = folders
        .iter()
        .zip(&to[..to.len() - 1])
        .take_while(|(a, b)| a == b)
        .count();
    let up = std::iter::repeat_n("..", folders.len() - shared);
    up.chain(to[shared..].iter().copied()).collect::<Vec<_>>().join("/")
}

pub(super) fn set_page(draft: &mut Draft, instance: usize, page: &Arc<str>) -> Result<(), Error> {
    let one = draft.before().instances.get(instance);
    let one = one.ok_or(Error::Unfit("The schematic has no such page."))?;
    draft.pages.insert(one.path.clone(), page.clone());
    draft.uses_change();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_named_from_the_sheet_they_are_used_on() {
        assert_eq!(path_between("top.kicad_sch", "a/b.kicad_sch"), "a/b.kicad_sch");
        assert_eq!(path_between("a/top.kicad_sch", "a/b.kicad_sch"), "b.kicad_sch");
        assert_eq!(path_between("a/c/top.kicad_sch", "a/b.kicad_sch"), "../b.kicad_sch");
        assert!(is_file("a/top.kicad_sch", "../b.kicad_sch", "b.kicad_sch"));
        assert!(is_file("a/top.kicad_sch", "b.kicad_sch", "b.kicad_sch"));
        assert!(!is_file("top.kicad_sch", "a/b.kicad_sch", "b.kicad_sch"));
    }
}
