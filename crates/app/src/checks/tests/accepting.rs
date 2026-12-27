use gpui::{Modifiers, MouseButton};

use super::*;

const CROSSING: Kind = Kind::Board(drc::Kind::TracksCrossing);

/// The first finding of a kind that is or is not accepted.
fn first(this: &Workspace, kind: Kind, accepted: bool) -> Option<usize> {
    let found = found(this, Set::Board);
    found
        .all
        .iter()
        .position(|f| f.kind == kind && f.is_accepted() == accepted)
}

fn counts(view: &Entity<Workspace>, cx: &VisualTestContext) -> [usize; 3] {
    view.read_with(cx, |this, _| {
        let found = found(this, Set::Board);
        [found.errors, found.warnings, found.accepted]
    })
}

fn press(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

fn run(view: &Entity<Workspace>, cx: &mut VisualTestContext, id: &'static str) {
    view.update_in(cx, |this, window, cx| this.run(id, window, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_finding_is_accepted_with_a_reason_and_the_project_keeps_it(cx: &mut TestAppContext) {
    let file = faulty_file("accepting", true);
    let project = file.with_extension("kicad_pro");
    let (view, cx) = open(opened(&file), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    cx.run_until_parked();
    // Only the window that is used says that a box was left.
    cx.update(|window, _| window.activate_window());
    let before = counts(&view, cx);
    view.update(cx, |this, cx| {
        let at = first(this, CROSSING, false).unwrap();
        this.choose_finding(Set::Board, at, cx);
    });
    cx.run_until_parked();
    press(cx, "Accept");
    assert_eq!(counts(&view, cx), [before[0] - 1, before[1], before[2] + 1]);
    view.read_with(cx, |this, _| {
        let (_, finding) = this.chosen_finding().expect("it is still looked at");
        assert!(finding.kind == CROSSING && finding.accepted.is_some());
        assert_eq!(this.command_title("undo"), "Undo accept violation");
    });

    press(cx, "box reason");
    cx.simulate_input("A bridge");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let reason = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let found = found(this, Set::Board);
            let accepted = first(this, CROSSING, true).and_then(|at| found.all[at].accepted.clone());
            accepted.map(|exclusion| exclusion.comment.to_string())
        })
    };
    assert_eq!(reason(&view, cx).as_deref(), Some("A bridge"));
    run(&view, cx, "undo");
    assert_eq!(reason(&view, cx).as_deref(), Some(""));
    run(&view, cx, "redo");

    // A reason that is still being typed is for the one it was typed for.
    press(cx, "box reason");
    cx.simulate_input(" of C");
    view.update_in(cx, |this, window, cx| {
        let other = first(this, CLOSE, true).unwrap();
        // As a click on its row does.
        this.tables_focus.focus(window, cx);
        this.choose_finding(Set::Board, other, cx);
    });
    cx.run_until_parked();
    assert_eq!(reason(&view, cx).as_deref(), Some("A bridge of C"));
    let others = view.read_with(cx, |this, _| {
        this.design.check_settings().exclusions[0].comment.to_string()
    });
    assert_eq!(others, "");
    run(&view, cx, "undo");
    view.update(cx, |this, cx| {
        let at = first(this, CROSSING, true).unwrap();
        this.choose_finding(Set::Board, at, cx);
    });
    cx.run_until_parked();

    assert_eq!(std::fs::read_to_string(&project).unwrap(), PROJECT, "not saved yet");
    run(&view, cx, "save");
    let text = std::fs::read_to_string(&project).unwrap();
    assert!(
        text.contains("tracks_crossing|") && text.contains("A bridge") && text.contains("|ok-b|ok-a"),
        "{text}"
    );
    let again = opened(&file).check_settings();
    assert!(
        again
            .exclusions
            .iter()
            .any(|e| &*e.comment == "A bridge" && e.items.len() == 2),
        "{again:?}"
    );

    press(cx, "Reopen");
    assert_eq!(counts(&view, cx), before);
    run(&view, cx, "save");
    assert!(!std::fs::read_to_string(&project).unwrap().contains("tracks_crossing"));
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[gpui::test]
fn after_accepting_one_the_next_is_the_one_that_followed_it(cx: &mut TestAppContext) {
    let (view, cx) = shown("beside", true, cx);
    let what = |this: &Workspace| {
        let finding = this.chosen_finding().unwrap().1;
        (finding.kind, finding.between.clone(), finding.is_accepted())
    };
    let (at, before, after) = view.update(cx, |this, cx| {
        let (list, all) = (this.findings_in_order(Set::Board), found(this, Set::Board));
        let on_board = |at: usize| matches!(all.all[at].place, Place::Board { .. });
        let place = (1..list.len() - 1).find(|place| on_board(list[*place])).unwrap();
        let beside = [place - 1, place + 1].map(|place| {
            this.choose_finding(Set::Board, list[place], cx);
            what(this)
        });
        let [before, after] = beside;
        (list[place], before, after)
    });
    for (way, then) in [("nextfound", after), ("prevfound", before)] {
        view.update(cx, |this, cx| this.choose_finding(Set::Board, at, cx));
        cx.run_until_parked();
        press(cx, "Accept");
        run(&view, cx, way);
        assert_eq!(view.read_with(cx, |this, _| what(this)), then);
        // One of them is on a sheet, which has steps of its own.
        view.update(cx, |this, cx| this.set_view(View::Board, cx));
        run(&view, cx, "undo");
    }
}

#[gpui::test]
fn the_page_sets_how_bad_a_kind_is(cx: &mut TestAppContext) {
    let (view, cx) = shown("severity", true, cx);
    view.update_in(cx, |this, window, cx| {
        this.open_setup(Some(SetupPage::Severity), window, cx)
    });
    cx.run_until_parked();
    let severity = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let found = found(this, Set::Board);
            first(this, CLOSE, false).map(|at| found.all[at].severity)
        })
    };
    assert_eq!(severity(&view, cx), Some(Severity::Error));
    // The choices of a line are side by side: error, warning, off.
    let choose = |cx: &mut VisualTestContext, part: f32| {
        let at = cx.debug_bounds("clearance").expect("the line is on show");
        let x = at.left() + at.size.width * part;
        cx.simulate_mouse_down(gpui::point(x, at.center().y), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(gpui::point(x, at.center().y), MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    };
    choose(cx, 0.5);
    assert_eq!(severity(&view, cx), Some(Severity::Warning));
    choose(cx, 0.9);
    assert_eq!(severity(&view, cx), None);
    run(&view, cx, "undo");
    run(&view, cx, "undo");
    assert_eq!(severity(&view, cx), Some(Severity::Error));
    assert!(view.read_with(cx, |this, _| this.design.check_settings().severities.len()) == 1);
}

/// What KiCad calls the kinds of what it finds on a board, each with whether the project accepts it.
fn as_kicad_says(file: &Path) -> Vec<(String, bool)> {
    let report = file.with_extension("json");
    let kicad = std::env::var("KICAD_CLI").unwrap_or("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into());
    let mut ask = std::process::Command::new(kicad);
    ask.args([
        "pcb",
        "drc",
        "--format",
        "json",
        "--severity-all",
        "--severity-exclusions",
        "-o",
    ]);
    assert!(ask.arg(&report).arg(file).output().unwrap().status.success());
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
    let lists = ["violations", "unconnected_items"].map(|list| json[list].as_array().unwrap().clone());
    let said = |v: &serde_json::Value| (v["type"].as_str().unwrap().to_owned(), v["excluded"] == true);
    lists.iter().flatten().map(said).collect()
}

/// Everything is accepted here and saved, and KiCad is asked how much of it that is for its own checks.
#[gpui::test]
#[ignore = "needs the corpus and KiCad, run with --release --nocapture"]
fn kicad_takes_what_is_accepted_here(cx: &mut TestAppContext) {
    let home = std::env::var("HOME").unwrap_or_default();
    let corpus = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    for name in [
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "video/video",
        "vme-wren/vme-wren",
    ] {
        let from = PathBuf::from(format!("{corpus}/kicad/demos/{name}.kicad_pcb"));
        let folder = std::env::temp_dir().join(format!("ecad-accepted-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(from.file_name().unwrap());
        for end in ["kicad_pcb", "kicad_pro", "kicad_dru"] {
            let _ = std::fs::copy(from.with_extension(end), file.with_extension(end));
        }
        let before = as_kicad_says(&file);
        let (view, cx) = open(open_design(&file).unwrap(), cx);
        cx.run_until_parked();
        view.update(cx, |this, cx| {
            let all: Vec<usize> = (0..found(this, Set::Board).all.len()).collect();
            this.accept(Set::Board, &all, cx);
        });
        cx.run_until_parked();
        run(&view, cx, "save");
        println!("{name}: {:?} here", counts(&view, cx));
        let after = as_kicad_says(&file);
        let mut kinds: Vec<&String> = before.iter().map(|(kind, _)| kind).collect();
        kinds.sort();
        kinds.dedup();
        for kind in kinds {
            let accepted = |all: &[(String, bool)]| all.iter().filter(|(k, is)| k == kind && *is).count();
            let all = before.iter().filter(|(k, _)| k == kind).count();
            println!(
                "  {kind}: {all}, accepted {} and then {}",
                accepted(&before),
                accepted(&after)
            );
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
