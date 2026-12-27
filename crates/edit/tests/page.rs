//! The size of the page and the title block, as steps and in the files.

use std::sync::Arc;

use ecad_edit::schematic;
use ecad_edit::{Command, Error, History, Item, PageSetting, TitleLine};
use ecad_kicad::{load_board, write_board};
use ecad_model::*;
use ecad_nets::Paper;

fn line(line: TitleLine, text: &str) -> PageSetting {
    PageSetting::Line(line, text.into())
}

#[test]
fn a_title_block_is_changed_and_brought_back() {
    let mut history = History::new(Board::default());
    let mut set = |to: PageSetting| history.apply(&Command::Page(to)).map(|outcome| outcome.change);
    let change = set(line(TitleLine::Revision, "B")).unwrap();
    assert!(change.retitled && change.keeps_results());
    assert!(
        set(line(TitleLine::Revision, "B")).unwrap().is_empty(),
        "it says so already"
    );
    set(line(TitleLine::Comment(3), "third")).unwrap();
    set(line(TitleLine::Comment(1), "first")).unwrap();
    assert!(set(line(TitleLine::Comment(10), "tenth")).is_err());
    let comments = |history: &History| history.board().title.comments.clone();
    assert_eq!(comments(&history), ["first", "", "third"].map(Arc::from));
    history.apply(&Command::Page(line(TitleLine::Comment(3), ""))).unwrap();
    assert_eq!(comments(&history), ["first"].map(Arc::from), "empty ones at the end go");
    assert!(history.undo().is_some_and(|change| change.retitled));
    assert_eq!(TitleLine::Comment(3).of(&history.board().title), "third");
    assert_eq!(TitleLine::Revision.of(&history.board().title), "B");
}

#[test]
fn a_page_has_a_smallest_and_a_largest_size() {
    let page = |width, height| PageSetting::Paper(Paper::Custom { width, height });
    let on_board = |to| Command::Page(to).on(&Board::default());
    assert!(on_board(page(25_400_000, 1_219_200_000)).is_ok());
    for (width, height) in [(25_399_999, 100 * MM), (100 * MM, 1_219_200_001)] {
        assert!(matches!(on_board(page(width, height)), Err(Error::Unfit(_))));
    }
    // A sheet may be larger.
    let sheet = Schematic {
        sheets: Arc::new(vec![Arc::default()]),
        ..Schematic::default()
    };
    let on_sheet = |to| schematic::Command::Page { sheets: vec![0], to }.on(&sheet);
    assert!(on_sheet(page(3048 * MM, 1_219_200_001)).is_ok());
    assert!(on_sheet(page(3048 * MM + 1, 100 * MM)).is_err());
}

/// A text on the board that names the revision is drawn anew, and the copper beside it is worked out again.
#[test]
fn texts_that_say_the_title_change_with_it() {
    let text = |text: &str| Text {
        text: text.into(),
        at: Point::ZERO,
        angle: 0.0,
        style: TextStyle {
            size: (MM, MM),
            thickness: None,
            bold: false,
            italic: false,
            h: HAlign::Left,
            v: VAlign::Middle,
            mirrored: false,
            face: None,
        },
        room: None,
        layer: LayerId(0),
        knockout: false,
        outlines: None,
        visible: true,
        src: None,
    };
    let board = Board {
        texts: Arc::new(vec![text("plain"), text("rev ${REVISION}")]),
        ..Board::default()
    };
    let mut history = History::new(board);
    let to = Command::Page(line(TitleLine::Revision, "C"));
    let change = history.apply(&to).unwrap().change;
    assert_eq!(change.changed, [Item::Text(1)]);
    assert!(!change.keeps_results());
    assert!(history.apply(&to).unwrap().change.is_empty());
}

/// Every way a title block can be before and after, on files with and without one.
#[test]
fn title_blocks_are_written_as_kicad_does() {
    let folder = std::env::temp_dir().join(format!("ecad-page-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let blocks = [
        "",
        "\t(title_block\n\t\t(title \"Old\")\n\t)\n",
        "\t(title_block\n\t\t(date \"2026-01-01\")\n\t\t(comment 2 \"two\")\n\t)\n",
        "\t(title_block\n\t\t(title \"Old\")\n\t\t(date \"2026-01-01\")\n\t\t(rev \"A\")\n\t\t(company \"We\")\n\t\t(comment \
         1 \"one\")\n\t\t(comment 9 \"nine\")\n\t)\n",
        "\t(title_block (rev A) (comment 1 one))\n",
    ];
    let lines = [
        TitleLine::Title,
        TitleLine::Date,
        TitleLine::Revision,
        TitleLine::Company,
        TitleLine::Comment(1),
        TitleLine::Comment(2),
        TitleLine::Comment(9),
    ];
    let words = [
        "(title \"",
        "(date ",
        "(rev ",
        "(company ",
        "(comment 1 ",
        "(comment 2 ",
        "(comment 9 ",
    ];
    for (block, file) in blocks
        .iter()
        .flat_map(|b| ["(paper \"A4\")", "(page A4)", ""].map(|p| (b, p)))
    {
        let version = if file.starts_with("(page") { 20171130 } else { 20260206 };
        let text = format!(
            "(kicad_pcb\n\t(version {version})\n\t(general\n\t\t(thickness 1.6)\n\t)\n\t{file}\n{block}\t(layers\n\t\t(0 \
             \"F.Cu\" signal)\n\t\t(2 \"B.Cu\" signal)\n\t)\n)\n"
        );
        let path = folder.join("board.kicad_pcb");
        std::fs::write(&path, text).unwrap();
        let loaded = load_board(&path).unwrap();
        // Each line is left, emptied or given another text.
        for way in (0..3_usize.pow(lines.len() as u32)).step_by(5) {
            let mut history = History::new(loaded.board.clone());
            for (n, &one) in lines.iter().enumerate() {
                let to = ["left", "", "new \"words\""][way / 3_usize.pow(n as u32) % 3];
                if to != "left" {
                    history.apply(&Command::Page(line(one, to))).unwrap();
                }
            }
            if way % 2 == 1 {
                let to = PageSetting::Paper(Paper::read("A3 portrait"));
                history.apply(&Command::Page(to)).unwrap();
            }
            let title = history.board().title.clone();
            let bytes = write_board(&loaded, history.board()).unwrap().to_bytes().into_owned();
            let text = String::from_utf8_lossy(&bytes);
            let copy = folder.join("again.kicad_pcb");
            std::fs::write(&copy, &bytes).unwrap();
            let again = load_board(&copy).unwrap().board.title;
            assert_eq!(again, title, "{text}");
            let places: Vec<_> = words.iter().filter_map(|word| text.find(word)).collect();
            assert!(places.is_sorted(), "{text}");
            assert_eq!(
                text.contains("title_block"),
                title
                    != Title {
                        paper: title.paper.clone(),
                        ..Title::default()
                    }
            );
            assert!(!text.contains("(comment 1 \"\")"), "{text}");
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
