//! Title blocks and pages of sheets, saved and read again.

use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_edit::{PageSetting, TitleLine};
use ecad_kicad::load_schematic;
use ecad_model::*;
use ecad_nets::Paper;

use super::common::Folder;
use super::saved::saved;
use super::sheet_files::add;

/// One goes on two sheets at once: the top one, which has a title block, and one that has no file yet.
#[test]
fn a_title_block_is_saved_on_old_and_new_sheets() {
    let folder = Folder::new("titles");
    let top = folder.0.join("top.kicad_sch");
    let text = "(kicad_sch\n\t(version 20250114)\n\t(generator \"eeschema\")\n\t(uuid \
                \"11111111-1111-1111-1111-111111111111\")\n\t(paper \"A4\")\n\t(title_block\n\t\t(title \
                \"Top\")\n\t\t(comment 1 \"${REVISION}\")\n\t)\n\t(lib_symbols)\n\t(sheet_instances\n\t\t(path \
                \"/\"\n\t\t\t(page \"1\")\n\t\t)\n\t)\n)\n";
    std::fs::write(&top, text).unwrap();
    let loaded = load_schematic(&top).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    history
        .apply(&add("one", 0, SheetSource::New("one.kicad_sch".into())))
        .unwrap();
    let page = |sheets, to| Command::Page { sheets, to };
    let both = page(vec![0, 1], PageSetting::Line(TitleLine::Revision, "B".into()));
    let change = history.apply(&both).unwrap().change;
    assert_eq!(change.touched, [0, 1]);
    assert!(history.apply(&both).unwrap().change.is_empty(), "they say so already");
    let second = [
        PageSetting::Paper(Paper::read("A3 portrait")),
        PageSetting::Line(TitleLine::Title, "One".into()),
    ];
    for to in second {
        history.apply(&page(vec![1], to)).unwrap();
    }
    assert!(
        history
            .apply(&page(vec![7], PageSetting::Paper(Paper::read("A3"))))
            .is_err()
    );
    let last = history.schematic().clone();
    history.undo().unwrap();
    assert_eq!(TitleLine::Title.of(&history.schematic().sheets[1].title), "");
    history.redo().unwrap();
    let titles = |sheets: &[Arc<Sheet>]| sheets.iter().map(|sheet| sheet.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(&history.schematic().sheets), titles(&last.sheets));
    let (_folder, copy) = saved(&top, &loaded, history.schematic()).unwrap();
    let again = load_schematic(&copy).unwrap().schematic;
    let title = |title: &str, paper: &str, comments: &[&str]| Title {
        title: title.into(),
        revision: "B".into(),
        paper: paper.into(),
        comments: comments.iter().map(|&line| line.into()).collect(),
        ..Title::default()
    };
    assert_eq!(again.sheets[0].title, title("Top", "A4", &["${REVISION}"]));
    assert_eq!(again.sheets[1].title, title("One", "A3 portrait", &[]));
}
