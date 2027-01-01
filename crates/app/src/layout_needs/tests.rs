use ecad_actions::needs::Sort;
use ecad_check::finish::Fault;
use ecad_model::{Board, Point, Schematic, mm, to_mm};
use ecad_needs::{Ask, Corrections, Document, Measured, Origin, Spot};
use gpui::{Entity, TestAppContext, VisualTestContext};

use crate::{
    layout::TableTab,
    workspace::{Selection, View, Workspace, tests::open},
};

/// The window with the table open and its list worked out.
fn window(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(crate::example::design(), cx);
    run(&view, "needs", cx);
    (view, cx)
}

fn run(view: &Entity<Workspace>, id: &'static str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.run(id, window, cx));
    cx.run_until_parked();
}

/// The row, the name of the part and that of the pin of the first need of a whole part to be close to one.
fn first_near(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, String, String) {
    view.read_with(cx, |this, _| {
        let list = this.layout_needs.list.as_ref().unwrap();
        let board = &this.design.board;
        let name = |id: &str| {
            let at = ecad_needs::part_with(board, id).unwrap();
            board.footprints[at].reference().to_owned()
        };
        let near = list.iter().enumerate().find_map(|(row, one)| match &one.need.ask {
            Ask::Near {
                what: Spot::Part(part),
                to,
                ..
            } if !one.is_wrong => Some((row, name(part), format!("{}.{}", name(&to.part), to.number))),
            _ => None,
        });
        near.expect("the example has a capacitor at a pin")
    })
}

fn type_need(view: &Entity<Workspace>, words: [&str; 3], cx: &mut VisualTestContext) {
    run(view, "addneed", cx);
    view.update_in(cx, |this, window, cx| {
        let adding = this.layout_needs.adding.as_ref().unwrap();
        let boxes = adding.typed.clone();
        for (input, words) in boxes.into_iter().zip(words) {
            input.update(cx, |input, cx| input.set_value(words.to_owned(), window, cx));
        }
        this.add_layout_need(window, cx);
    });
    cx.run_until_parked();
}

fn refused(view: &Entity<Workspace>, cx: &VisualTestContext) -> Option<String> {
    view.read_with(cx, |this, _| this.layout_needs.adding.as_ref()?.refused.clone())
}

#[gpui::test]
fn a_need_is_looked_at_and_marked_as_not_needed(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let (row, part, _) = first_near(&view, cx);
    run(&view, "vsch", cx);
    run(&view, "needs", cx);
    view.update(cx, |this, cx| this.choose_need(row, cx));
    view.read_with(cx, |this, _| {
        assert!(this.is_chosen_need(row) && this.view == View::Board);
        assert_eq!(this.settings.layout.dock, Some(TableTab::Needs), "the table stays open");
        let Selection::Parts(parts) = &this.selection else {
            panic!("{:?}", this.selection)
        };
        let names: Vec<_> = parts
            .iter()
            .map(|&p| this.design.board.footprints[p].reference())
            .collect();
        assert!(names.len() == 2 && names.contains(&&*part), "{names:?}");
    });
    let say = |cx: &mut VisualTestContext| {
        view.update(cx, |this, cx| {
            let chosen = this.chosen_need().unwrap();
            let (word, key) = (super::choosing::Word::on(chosen), chosen.need.ask.key().unwrap());
            this.say_of_need(word, key, cx);
        });
        cx.run_until_parked();
    };
    let is_wrong = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.chosen_need().unwrap().is_wrong);
    say(cx);
    assert!(is_wrong(cx), "it stays on the list, and stays chosen");
    run(&view, "undo", cx);
    assert!(!is_wrong(cx));
    run(&view, "redo", cx);
    assert!(is_wrong(cx));
    say(cx);
    assert!(!is_wrong(cx));
    view.update(cx, |this, cx| this.select(Selection::Nothing, false, cx));
    view.read_with(cx, |this, _| assert!(this.chosen_need().is_none()));
}

#[gpui::test]
fn a_part_the_wrong_way_round_is_listed_until_it_is_turned(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    run(&view, "layoutfinish", cx);
    let listed = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let list = this.layout_needs.unfinished.as_ref().unwrap();
            let table = this.table(&this.design, TableTab::Finish);
            assert_eq!(table.len(), list.len());
            let row = |row| [0, 1, 2].map(|column| table.cell(row, column).text);
            (0..list.len()).map(row).collect::<Vec<_>>()
        })
    };
    let before = listed(cx);
    // Half a turn puts a small part between two others the wrong way round.
    let small = ["C", "R"].map(|kind| kind.to_owned());
    let turned = view.update(cx, |this, _| {
        let board = this.design.board.clone();
        (0..board.footprints.len()).find(|&n| {
            let part = &board.footprints[n];
            let is_small = part.pads.len() == 2 && small.iter().any(|kind| part.reference().starts_with(&**kind));
            let mut other = Board::clone(&board);
            std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut other.footprints)[n])
                .place
                .angle += 180.;
            is_small
                && ecad_actions::finish::unfinished(&other, &this.design.schematic)
                    .iter()
                    .any(|one| matches!(one.what, Fault::Turned { part, .. } if part == n))
        })
    });
    let turned = turned.expect("a part that is the right way round");
    view.update(cx, |this, cx| this.select(Selection::Parts(vec![turned]), false, cx));
    for _ in 0..2 {
        run(&view, "rotate", cx);
    }
    run(&view, "layoutfinish", cx);
    let after = listed(cx);
    let name = view.read_with(cx, |this, _| {
        this.design.board.footprints[turned].reference().to_owned()
    });
    let row = [&*name, "The wrong way round", "Turn by 180°"].map(str::to_owned);
    assert!(!before.contains(&row) && after.contains(&row), "{after:?}");

    let at = after.iter().position(|other| *other == row).unwrap();
    run(&view, "vsch", cx);
    run(&view, "layoutfinish", cx);
    view.update(cx, |this, cx| this.choose_unfinished(at, cx));
    view.read_with(cx, |this, _| {
        assert_eq!(this.selection, Selection::Parts(vec![turned]));
        assert_eq!(this.settings.layout.dock, Some(TableTab::Finish));
        assert!(this.view == View::Board);
    });
    for _ in 0..2 {
        run(&view, "undo", cx);
    }
    assert_eq!(listed(cx), before);
}

#[gpui::test]
fn a_part_is_asked_to_be_close_to_a_pin(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let (_, part, pin) = first_near(&view, cx);
    let said = |cx: &VisualTestContext| view.read_with(cx, |this, _| Corrections::on(&this.design.board).needs);
    for words in [
        ["", &*pin, ""],
        ["X99", &*pin, ""],
        [&*part, &*part, ""],
        [&*part, &*pin, "0"],
        [&*part, &*pin, "-1"],
        [&*part, &*pin, "far"],
    ] {
        type_need(&view, words, cx);
        assert!(refused(&view, cx).is_some(), "{words:?}");
        assert!(said(cx).is_empty());
    }
    type_need(&view, [&part, &pin, "4"], cx);
    let needs = said(cx);
    assert_eq!(needs.len(), 1);
    assert_eq!(needs[0].origin, Origin::User);
    assert!(matches!(needs[0].ask, Ask::Near { limit: Some(limit), .. } if limit == mm(4.)));
    view.read_with(cx, |this, _| {
        let of_user = this.layout_needs.list.as_ref().unwrap().iter();
        assert_eq!(of_user.filter(|one| one.need.origin == Origin::User).count(), 1);
    });
    run(&view, "undo", cx);
    assert!(said(cx).is_empty());
}

#[gpui::test]
fn every_sort_of_need_can_be_added(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let (_, part, pin) = first_near(&view, cx);
    let chip = pin.split('.').next().unwrap().to_owned();
    let both = format!("{part} {chip}");
    let said = |cx: &VisualTestContext| view.read_with(cx, |this, _| Corrections::on(&this.design.board).needs);
    let cases = [
        (Sort::Together, [&*both, "", "", ""]),
        (Sort::SameSide, [&*both, "", "", "Heatsink"]),
        (Sort::Edge, [&*part, "", "", ""]),
        (Sort::Apart, [&*part, &*chip, "3", ""]),
        (Sort::Within, [&*both, "10 10, 40 40", "", "Supply"]),
    ];
    for (n, (sort, words)) in cases.into_iter().enumerate() {
        let add = |words: [&str; 4], cx: &mut VisualTestContext| {
            run(&view, "addneed", cx);
            view.update_in(cx, |this, window, cx| {
                this.choose_need_sort(sort, words.map(str::to_owned), window, cx);
                this.add_layout_need(window, cx);
            });
            cx.run_until_parked();
        };
        add(["X99", "", "3", ""], cx);
        assert!(refused(&view, cx).is_some(), "{sort:?}");
        add(words, cx);
        let needs = said(cx);
        assert_eq!(needs.len(), n + 1, "{sort:?}");
        assert_eq!(needs[n].reason, words[3]);
    }
}

#[gpui::test]
fn the_parts_of_a_room_may_be_let_out(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let (_, part, _) = first_near(&view, cx);
    let add = |corners: &str, cx: &mut VisualTestContext| {
        run(&view, "addneed", cx);
        view.update_in(cx, |this, window, cx| {
            let words = [&part, corners, "", "Supply"].map(str::to_owned);
            this.choose_need_sort(Sort::Within, words, window, cx);
            this.add_layout_need(window, cx);
        });
        cx.run_until_parked();
    };
    for corners in ["", "10 10 40", "10 10 10 40", "a b c d"] {
        add(corners, cx);
        assert!(refused(&view, cx).is_some(), "{corners}");
    }
    let (from, to) = view.read_with(cx, |this, _| {
        let part = this.design.board.footprints.iter().find(|one| one.reference() == part);
        let at = part.unwrap().place.at - this.measured_from();
        (at - Point::mm(5., 5.), at + Point::mm(5., 5.))
    });
    let corners = [from.x, from.y, to.x, to.y].map(|at| to_mm(at).to_string());
    add(&corners.join(" "), cx);
    let firm = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| match &Corrections::on(&this.design.board).needs[..] {
            [need] => matches!(need.ask, Ask::Within { firm: true, .. }) && need.reason == "Supply",
            all => panic!("{all:?}"),
        })
    };
    assert!(firm(cx));
    view.update(cx, |this, cx| {
        let list = this.layout_needs.list.clone().unwrap();
        let room = list.iter().find(|one| one.name.starts_with("Room of")).unwrap();
        this.change_room(room, cx);
    });
    cx.run_until_parked();
    assert!(!firm(cx));
    run(&view, "undo", cx);
    assert!(firm(cx));
}

#[gpui::test]
fn another_design_starts_with_a_list_of_its_own(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let nothing = crate::design::Design::new(Board::default(), Schematic::default());
    view.update(cx, |this, cx| this.set_design(nothing, None, cx));
    cx.run_until_parked();
    view.read_with(cx, |this, _| assert!(this.layout_needs.list.is_none()));
}

#[test]
fn a_title_keeps_its_own_spelling() {
    let titled = |title: &str| {
        super::said_by(&Origin::Document(Document {
            title: title.to_owned(),
            page: "19".to_owned(),
            ..Document::default()
        }))
    };
    assert_eq!(titled("dsPIC33 data sheet"), "dsPIC33 data sheet, page 19");
    assert_eq!(super::said_by(&Origin::User), "Added by hand");
    assert_eq!(super::said_by(&Origin::Found(None)), "Rule of thumb");
}

#[gpui::test]
fn parts_without_a_limit_are_listed_with_the_furthest_first(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    view.read_with(cx, |this, _| {
        let list = this.layout_needs.list.as_ref().unwrap();
        let open = list.iter().filter(|one| !one.is_wrong && one.judged.met.is_none());
        let gaps: Vec<f64> = open
            .filter_map(|one| match one.judged.measured {
                Measured::Gap(gap) => Some(gap),
                _ => None,
            })
            .collect();
        assert!(gaps.len() > 2 && gaps.is_sorted_by(|a, b| a >= b), "{gaps:?}");
    });
}
