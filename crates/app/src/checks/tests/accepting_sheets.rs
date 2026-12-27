use std::time::Duration;

use ecad_edit::schematic::{Command, SheetItem, Wires};
use ecad_model::Point;
use ecad_nets::Item;
use ecad_rules::ItemId;
use gpui::Modifiers;

use super::*;
use crate::editing::recovery::Recovery;

const LOOSE: Kind = Kind::Schematic(erc::Kind::PinNotConnected);

/// A resistor whose two pins join nothing, with the uuids KiCad gives them.
const RESISTOR: &str = r##"(kicad_sch (version 20250114) (generator "eeschema")
    (uuid "aaaaaaaa-0000-4000-8000-000000000000") (paper "A4") (lib_symbols
    (symbol "R" (property "Reference" "R") (symbol "R_1_1"
        (pin passive line (at -2.54 0 0) (length 1.27) (name "~") (number "1"))
        (pin passive line (at 2.54 0 180) (length 1.27) (name "~") (number "2")))))
    (symbol (lib_id "R") (at 50.8 50.8 0) (unit 1) (on_board yes) (uuid "bbbbbbbb-0000-4000-8000-000000000000")
        (property "Reference" "R1" (at 50.8 45 0)) (property "Value" "10k" (at 50.8 55 0))
        (pin "2" (uuid "22222222-0000-4000-8000-000000000000"))
        (pin "1" (uuid "11111111-0000-4000-8000-000000000000"))
        (instances (project "loose" (path "/aaaaaaaa-0000-4000-8000-000000000000" (reference "R1") (unit 1))))))"##;

fn loose(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-loose-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("loose.kicad_sch");
    std::fs::write(&file, RESISTOR).unwrap();
    std::fs::write(file.with_extension("kicad_pro"), "{\"kept\": [1,  2]}").unwrap();
    file
}

fn ready<'a>(file: &Path, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(opened(file), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    cx.run_until_parked();
    cx.update(|window, _| window.activate_window());
    view.update(cx, |this, cx| this.run_checks(Set::Schematic, cx));
    cx.run_until_parked();
    (view, cx)
}

/// How many of the pins count, and how many are accepted.
fn pins(view: &Entity<Workspace>, cx: &VisualTestContext) -> [usize; 2] {
    view.read_with(cx, |this, _| {
        let found = found(this, Set::Schematic);
        [false, true].map(|accepted| {
            found
                .all
                .iter()
                .filter(|f| f.kind == LOOSE && f.is_accepted() == accepted)
                .count()
        })
    })
}

fn choose(view: &Entity<Workspace>, cx: &mut VisualTestContext, accepted: bool) {
    view.update(cx, |this, cx| {
        let found = found(this, Set::Schematic);
        let mut all = found.all.iter();
        let at = all
            .position(|f| f.kind == LOOSE && f.is_accepted() == accepted)
            .unwrap();
        this.choose_finding(Set::Schematic, at, cx);
    });
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, name: &'static str) {
    // Panels open by the clock on the wall.
    std::thread::sleep(Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

fn run(view: &Entity<Workspace>, cx: &mut VisualTestContext, id: &'static str) {
    view.update_in(cx, |this, window, cx| this.run(id, window, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_finding_on_a_sheet_is_accepted_and_the_project_keeps_it(cx: &mut TestAppContext) {
    let file = loose("accepting");
    let project = file.with_extension("kicad_pro");
    let (view, cx) = ready(&file, cx);
    assert_eq!(pins(&view, cx), [2, 0]);
    choose(&view, cx, false);
    press(cx, "Accept");
    assert_eq!(pins(&view, cx), [1, 1]);
    view.read_with(cx, |this, _| {
        assert!(this.chosen_finding().is_some_and(|(_, finding)| finding.is_accepted()));
        assert_eq!(this.command_title("undo"), "Undo accept violation");
    });
    press(cx, "box reason");
    cx.simulate_input("Test pad");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    run(&view, cx, "save");
    let text = std::fs::read_to_string(&project).unwrap();
    let top = "/aaaaaaaa-0000-4000-8000-000000000000";
    let said = format!(
        "pin_not_connected|482600|508000|11111111-0000-4000-8000-000000000000|{}|{top}|{top}|",
        nobody()
    );
    assert!(
        text.contains(&said) && text.contains("Test pad") && text.contains("[1,  2]"),
        "{text}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        RESISTOR,
        "the sheet is as it was"
    );
    let again = opened(&file).schematic.check_settings.clone();
    assert_eq!((again.exclusions.len(), &*again.exclusions[0].comment), (1, "Test pad"));

    // It is about the pin, wherever that goes.
    view.update(cx, |this, cx| {
        let items = vec![SheetItem {
            sheet: 0,
            item: Item::Symbol(0),
        }];
        this.draft(
            &Command::Move {
                items,
                by: Point::mm(2.54, 0.),
                wires: Wires::Leave,
            },
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(pins(&view, cx), [1, 1]);
    choose(&view, cx, true);
    press(cx, "Reopen");
    assert_eq!(pins(&view, cx), [2, 0]);
    run(&view, cx, "undo");
    assert_eq!(pins(&view, cx), [1, 1]);
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

fn nobody() -> &'static str {
    "00000000-0000-0000-0000-000000000000"
}

#[gpui::test]
fn the_page_has_the_kinds_of_the_schematic_and_takes_its_steps_back(cx: &mut TestAppContext) {
    let file = loose("severity");
    let (view, cx) = ready(&file, cx);
    view.update_in(cx, |this, window, cx| {
        this.open_setup(Some(SetupPage::Severity), window, cx)
    });
    cx.run_until_parked();
    // The choices of a line are side by side: error, warning, off.
    let at = cx.debug_bounds("pin_not_connected").expect("the line is on show");
    let off = gpui::point(at.left() + at.size.width * 0.9, at.center().y);
    cx.simulate_click(off, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(pins(&view, cx), [0, 0]);
    run(&view, cx, "undo");
    assert_eq!(pins(&view, cx), [2, 0]);
    run(&view, cx, "redo");
    assert_eq!(pins(&view, cx), [0, 0]);
    run(&view, cx, "save");
    let text = std::fs::read_to_string(file.with_extension("kicad_pro")).unwrap();
    assert!(text.contains("\"pin_not_connected\": \"ignore\""), "{text}");
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[gpui::test]
fn what_has_no_uuid_in_its_file_is_not_accepted(cx: &mut TestAppContext) {
    let file = loose("unnamed");
    let pins = RESISTOR.lines().filter(|line| line.trim_start().starts_with("(pin \""));
    let old = pins.fold(RESISTOR.to_owned(), |text, line| text.replace(line, ""));
    std::fs::write(&file, old).unwrap();
    let (view, cx) = ready(&file, cx);
    choose(&view, cx, false);
    assert!(cx.debug_bounds("Accept").is_none());
    let accept_all = |this: &mut Workspace, cx: &mut gpui::Context<Workspace>| {
        this.accept(Set::Schematic, &[0, 1], cx);
    };
    view.update(cx, accept_all);
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        assert!(this.design.schematic.check_settings.exclusions.is_empty() && !this.has_changes())
    });
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();

    // The pad of the board has none, and its tracks do.
    let file = faulty_file("unnamed", false);
    let design = opened(&file);
    let can = |item| design.file.as_ref().unwrap().can_accept(&design.board, &[item]);
    assert!(can(ItemId::Track(0)) && !can(ItemId::Pad(0, 0)));
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

/// Opens a file in a new window, as a new start of the program does.
fn started<'a>(file: &Path, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(crate::example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.editing.recovery = Recovery::new(Some(file.with_file_name("recovery")));
        this.open_file(file.to_owned(), window, cx);
    });
    cx.run_until_parked();
    (view, cx)
}

#[gpui::test]
fn what_was_accepted_on_both_comes_back_after_the_program_stopped(cx: &mut TestAppContext) {
    let file = faulty_file("recovering", true);
    let accepted = |view: &Entity<Workspace>, cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            Set::ALL.map(|set| this.check_settings(set).exclusions.len())
        })
    };
    for sets in [&[Set::Schematic][..], &[Set::Board, Set::Schematic]] {
        let (before, after) = {
            let (view, cx) = started(&file, cx);
            let before = accepted(&view, cx);
            for set in sets {
                view.update(cx, |this, cx| {
                    let open = found(this, *set).all.iter().position(|f| !f.is_accepted());
                    this.accept(*set, &[open.unwrap()], cx)
                });
            }
            let after = accepted(&view, cx);
            let more = Set::ALL.map(|set| usize::from(sets.contains(&set)));
            assert_eq!(after, [before[0] + more[0], before[1] + more[1]]);
            cx.executor().advance_clock(Duration::from_secs(3));
            cx.run_until_parked();
            view.update_in(cx, |_, window, _| window.remove_window());
            (before, after)
        };
        cx.run_until_parked();

        let (view, cx) = started(&file, cx);
        assert_eq!(accepted(&view, cx), before);
        cx.simulate_prompt_answer("Restore");
        cx.run_until_parked();
        assert_eq!(accepted(&view, cx), after);
        run(&view, cx, "save");
        let again = opened(&file);
        let saved = [again.check_settings(), again.schematic.check_settings.clone()];
        assert_eq!(saved.map(|settings| settings.exclusions.len()), after);
        view.update_in(cx, |_, window, _| window.remove_window());
    }
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}
