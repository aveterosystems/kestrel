use std::{
    fs,
    path::{Path, PathBuf},
};

use ecad_model::ViaKind;
use gpui::{Entity, TestAppContext, VisualTestContext, point, px, size};

use super::{example::unpacked_in, figures::figures, glance::Standing, listing::day, view::Sizes};
use crate::{
    design::Design,
    layout::Rect,
    workspace::{Workspace, tests::open},
};

/// A project of its own for one test, which goes when that ends.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-start-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad/tests/files");
        for ending in ["kicad_pcb", "kicad_pro"] {
            let name = format!("new.{ending}");
            fs::copy(from.join(&name), folder.join(name)).unwrap();
        }
        Self(folder)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open_project<'a>(file: &Path, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(Design::nothing(), cx);
    // Reading a file takes real threads.
    cx.executor().allow_parking();
    view.update_in(cx, |this, window, cx| this.open_file(file.to_owned(), window, cx));
    cx.run_until_parked();
    view.update(cx, |this, _| {
        assert!(this.design.has_board, "{:?}", this.toast.as_ref().map(|t| &t.text))
    });
    (view, cx)
}

#[test]
fn days_name_another_year() {
    assert_eq!(day("2026-12-04 14:32", 2026), "4 Dec");
    assert_eq!(day("2025-01-30 09:00", 2026), "30 Jan 2025");
    assert_eq!(day("2026-13-04 14:32", 2026), "2026-13-04 14:32");
}

#[test]
fn checks_are_named_by_what_was_checked() {
    let words = |standing: Standing| -> Vec<String> {
        let rows = figures(&standing).into_iter();
        rows.map(|(name, words, command)| format!("{name}: {words}, {command}"))
            .collect()
    };
    let standing = |board, schematic| Standing {
        board,
        schematic,
        ..Standing::default()
    };
    assert!(words(Standing::default()).is_empty());
    assert_eq!(words(standing(Some([0, 0]), None)), ["DRC: No errors, drc"]);
    assert_eq!(words(standing(None, Some([0, 1]))), ["ERC: 1 warning, erc"]);
    assert_eq!(
        words(standing(Some([1, 2]), Some([1, 3]))),
        ["Checks: 2 errors, 5 warnings, drc"]
    );
    assert_eq!(
        words(standing(Some([0, 2]), Some([1, 0]))),
        ["Checks: 1 error, 2 warnings, erc"]
    );
    let routed = Standing {
        to_route: Some(0),
        heat: Some("45 °C near U1".into()),
        ..Standing::default()
    };
    assert_eq!(
        words(routed),
        ["To route: Nothing, toroute", "Heat: 45 °C near U1, simheat"]
    );
}

#[test]
fn the_page_fits_every_window() {
    for (wide, high) in [
        (900., 560.),
        (1200., 700.),
        (1480., 873.),
        (2560., 1400.),
        (900., 1400.),
    ] {
        let s = Sizes::of(Rect::new(6., 42., wide - 12., high - 48.));
        assert!(s.page <= wide - 12.);
        assert!(s.hero[0] + s.between + s.figures <= s.page + 0.1, "{s:?}");
        assert!(s.hero[0] > 400. && s.tile[0] > 150., "{s:?}");
    }
}

/// The figures of a project are those it was left with, for as long as its files are the same.
#[gpui::test]
fn what_is_known_of_a_project_goes_by_its_files(cx: &mut TestAppContext) {
    let project = Project::new("glance");
    let file = project.file("new.kicad_pro");
    let (view, cx) = open_project(&file, cx);
    let left = |cx: &mut VisualTestContext| {
        view.update(cx, |this, _| {
            this.keep_glance();
            this.settings.glances[&file].standing.clone().unwrap()
        })
    };
    let first = left(cx);
    assert!(first.to_route.is_some() && first.is_current());

    // What was found once is kept while nobody works it out again.
    view.update(cx, |this, _| {
        this.settings
            .glances
            .get_mut(&file)
            .unwrap()
            .standing
            .as_mut()
            .unwrap()
            .heat = Some("45 °C".into());
    });
    assert_eq!(left(cx).heat.as_deref(), Some("45 °C"));

    // Another program writes one of the files.
    fs::write(&file, "{ }").unwrap();
    assert!(!first.is_current());
    assert_eq!(left(cx).heat, None);
}

#[gpui::test]
fn the_last_project_opens_from_its_board_and_its_figures(cx: &mut TestAppContext) {
    let project = Project::new("open");
    let file = project.file("new.kicad_pro");
    let (view, cx) = open_project(&file, cx);
    view.update(cx, |this, cx| {
        this.keep_glance();
        this.set_design(Design::nothing(), None, cx);
    });
    cx.simulate_resize(size(px(1480.), px(873.)));
    cx.run_until_parked();
    let link = cx.debug_bounds("last toroute").expect("what is left to route");
    cx.simulate_click(link.center(), Default::default());
    cx.run_until_parked();
    view.update(cx, |this, cx| {
        assert_eq!(this.file.as_ref(), Some(&file));
        assert!(!this.shows_start() && this.tables.only.is_some());
        // Its list came up with it, and the board is fitted beside that, not left where the opening screen had it.
        assert!(this.sliding.moving.is_none());
        this.set_design(Design::nothing(), None, cx);
    });
    cx.run_until_parked();
    let board = cx.debug_bounds("hero").unwrap();
    cx.simulate_click(board.center(), Default::default());
    cx.run_until_parked();
    view.update(cx, |this, _| assert!(!this.shows_start() && this.tables.only.is_none()));
}

#[gpui::test]
fn the_example_opens_as_a_copy_that_keeps_its_changes(cx: &mut TestAppContext) {
    let folder = Project::new("example");
    let file = unpacked_in(&folder.0).unwrap();
    let readme = file.with_file_name("README.md");
    assert!(readme.exists());
    fs::write(&readme, "Changed").unwrap();
    assert_eq!(unpacked_in(&folder.0).unwrap(), file);
    assert_eq!(fs::read_to_string(&readme).unwrap(), "Changed");

    let (view, cx) = open_project(&file, cx);
    view.update(cx, |this, _| {
        assert!(!this.design.sheets.is_empty());
        assert!(!this.simulation.setup.parts.is_empty(), "no power to simulate");
        // KiCad's copy of it has holes of 10 nm, which fail every check of a hole.
        let vias = &this.design.board.vias;
        assert!(
            vias.len() == 183
                && vias
                    .iter()
                    .all(|via| via.kind == ViaKind::Through && via.drill >= 250_000)
        );
    });
}

#[gpui::test]
fn the_example_is_offered_until_a_project_was_opened(cx: &mut TestAppContext) {
    let (view, cx) = open(Design::nothing(), cx);
    cx.simulate_resize(size(px(1480.), px(873.)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("open example").is_some());
    let board = cx.debug_bounds("example board").unwrap();
    let quarter = board.origin + point(board.size.width / 4., board.size.height / 2.);
    cx.simulate_mouse_move(quarter, None, Default::default());
    let split = view.update(cx, |this, _| this.start.split.unwrap());
    assert!((split - 0.25).abs() < 0.01, "{split}");
}
