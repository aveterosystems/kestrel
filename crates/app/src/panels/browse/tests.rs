//! The panel in a window, and its groups on real boards.

use std::{path::PathBuf, time::Instant};

use ecad_model::{NetId, Schematic};
use ecad_needs::Circuit;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    design::{Design, open::open_design},
    example,
    layout::TableTab,
    panels::browse::{
        BrowseTab, Kept,
        groups::{Group, Row, TO_ROUTE, matches},
        nets::{Known, net_groups},
        parts::part_groups,
    },
    workspace::{Selection, Workspace, tests::open},
};

fn shown(design: Design, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(design, cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_resize(size(px(1480.), px(872.)));
    cx.run_until_parked();
    (view, cx)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

/// What each row says first.
fn names(this: &Workspace) -> Vec<String> {
    let groups = &this.browser.groups[this.browser.tab as usize];
    let name = |row: &Row| match *row {
        Row::Group { at, count } => format!("{} {count}", groups[at].name),
        Row::Line { at, line, count } => format!("- {} {count}", groups[at].lines[line].name),
        Row::Entry { .. } => this.browse_entry(*row).unwrap().name.clone(),
    };
    this.browser.rows.iter().map(name).collect()
}

fn part(this: &Workspace, reference: &str) -> usize {
    this.design.facts.part_of[reference]
}

fn every_id(groups: &[Group]) -> Vec<u32> {
    let lines = |group: &Group| {
        group
            .lines
            .iter()
            .flat_map(|line| line.entries.clone())
            .collect::<Vec<_>>()
    };
    let all = groups
        .iter()
        .flat_map(|group| group.entries.iter().cloned().chain(lines(group)));
    let mut ids: Vec<u32> = all.map(|entry| entry.id).collect();
    ids.sort_unstable();
    ids
}

fn grouped_nets(design: &Design) -> Vec<Group> {
    let pairs = ecad_rules::pairs(&design.board);
    let signals = ecad_connect::signals(&design.board, |_| false);
    let known = Known {
        supplies: Circuit::read(&design.board, &design.schematic).supply_nets(design.facts.net_list.iter().copied()),
        pairs: &pairs,
        signals: &signals,
    };
    net_groups(design, &known)
}

fn all_nets(design: &Design) -> Vec<u32> {
    let mut nets: Vec<u32> = design.facts.net_list.iter().map(|net| net.0).collect();
    nets.sort_unstable();
    nets
}

fn all_parts(design: &Design) -> Vec<u32> {
    let mut parts: Vec<u32> = design.facts.part_list.iter().map(|&part| part as u32).collect();
    parts.sort_unstable();
    parts
}

#[test]
fn every_part_and_net_is_in_one_group() {
    let full = example::design();
    let only_board = Design::new(full.board.clone(), Schematic::default());
    for design in [&full, &only_board] {
        assert_eq!(every_id(&part_groups(design)), all_parts(design));
        assert_eq!(every_id(&grouped_nets(design)), all_nets(design));
    }
    let sheets = part_groups(&full);
    assert_eq!(sheets.len(), full.facts.sheet_list.len());
    assert_eq!(sheets.last().unwrap().name, "Top sheet");
    let kinds: Vec<_> = part_groups(&only_board).into_iter().map(|group| group.name).collect();
    assert!(kinds.contains(&"Capacitors".to_owned()), "{kinds:?}");
}

#[test]
fn a_voltage_in_its_name_does_not_make_a_net_a_supply() {
    let mut design = example::design();
    let vdd = design.board.net("VDD").unwrap();
    let sense = design.board.net("I2C.SDA").unwrap();
    std::sync::Arc::make_mut(&mut design.board.nets)[sense.0 as usize].name = "SDA_1V8".into();
    let found = Circuit::read(&design.board, &design.schematic).supply_nets([vdd, sense]);
    assert!(found.contains(&vdd) && found.contains(&design.board.net("GND").unwrap()));
    assert!(!found.contains(&sense));
}

#[gpui::test]
fn what_is_chosen_on_the_board_unfolds_its_group_unless_it_was_folded_on_purpose(cx: &mut TestAppContext) {
    let (view, cx) = shown(example::design(), cx);
    let choose = |cx: &mut VisualTestContext, reference: &str| {
        view.update(cx, |this, cx| {
            let part = part(this, reference);
            this.select(Selection::Parts(vec![part]), false, cx);
        });
        cx.run_until_parked();
    };
    let chosen = |cx: &mut VisualTestContext| {
        view.read_with(cx, |this, _| {
            let row = this.selected_browse_row().expect("it has a row");
            names(this)[row].clone()
        })
    };
    let folded = view.read_with(cx, |this, _| this.browser.rows.len());
    choose(cx, "U1");
    assert_eq!(chosen(cx), "U1");
    assert!(view.read_with(cx, |this, _| this.browser.rows.len()) > folded);
    // The next one folds it again. A capacitor is in a line of its own within its sheet.
    choose(cx, "C1");
    assert_eq!(chosen(cx), "C1");

    view.update(cx, |this, cx| this.turn_all_groups(false, cx));
    choose(cx, "U1");
    let heading = chosen(cx);
    assert!(
        heading.ends_with(|c: char| c.is_ascii_digit()) && heading != "U1",
        "{heading}"
    );
    assert_eq!(view.read_with(cx, |this, _| this.browser.rows.len()), folded);
}

#[gpui::test]
fn typing_filters_the_tab_and_counts_the_other(cx: &mut TestAppContext) {
    let (view, cx) = shown(example::design(), cx);
    assert!(cx.debug_bounds("elsewhere").is_none());
    click(cx, "browse search");
    cx.simulate_input("usb");
    cx.run_until_parked();
    let (rows, elsewhere) = view.read_with(cx, |this, _| (names(this), this.browser.elsewhere));
    assert!(!rows.is_empty() && elsewhere > 0, "{rows:?}, {elsewhere}");
    click(cx, "elsewhere");
    view.read_with(cx, |this, _| {
        assert_eq!(this.browser.tab, BrowseTab::Nets);
        let found = this.browser.rows.iter().filter(|row| matches!(row, Row::Entry { .. }));
        assert_eq!(found.count(), elsewhere);
    });
    // The first that is found is chosen without the mouse.
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(view.read_with(cx, |this, _| this.selected_net().is_some()));

    click(cx, "browse search");
    view.read_with(cx, |this, _| {
        assert!(!this.browser.searching && this.browser.elsewhere == 0)
    });
    click(cx, "browse search");
    cx.simulate_input("nothing like it");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |this, cx| {
        assert!(!this.browser.searching && this.browse_ask(cx).is_empty() && !this.browser.rows.is_empty());
    });
}

#[gpui::test]
fn shift_adds_a_part_and_takes_it_out_again(cx: &mut TestAppContext) {
    let (view, cx) = shown(example::design(), cx);
    let row_at = |cx: &mut VisualTestContext, reference: &str| {
        view.update(cx, |this, cx| {
            this.turn_all_groups(true, cx);
            let row = names(this).iter().position(|name| name == reference).unwrap();
            let list = this.browser.scroll.0.borrow().base_handle.bounds();
            point(list.center().x, list.top() + px(this.row_height() * (row as f32 + 0.5)))
        })
    };
    let chosen = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.selected_parts());
    let entries = view.read_with(cx, |this, _| this.browser.groups[0][0].entries.clone());
    let (first, second) = (&entries[0], &entries[1]);
    let (at_first, at_second) = (row_at(cx, &first.name), row_at(cx, &second.name));
    cx.run_until_parked();
    cx.simulate_click(at_first, Modifiers::default());
    cx.simulate_click(at_second, Modifiers::shift());
    assert_eq!(chosen(cx), [first.id as usize, second.id as usize]);
    cx.simulate_click(at_first, Modifiers::shift());
    assert_eq!(chosen(cx), [second.id as usize]);
}

#[gpui::test]
fn a_group_of_nets_filters_the_table_until_its_chip_is_pressed(cx: &mut TestAppContext) {
    let (view, cx) = shown(example::design(), cx);
    click(cx, "Nets");
    click(cx, "heading Power");
    let count = view.read_with(cx, |this, _| {
        assert_eq!(this.settings.layout.dock, Some(TableTab::Nets));
        let power = &this.browser.groups[1]
            .iter()
            .find(|group| group.key == "power")
            .unwrap();
        assert_eq!(this.tables.rows.len(), power.entries.len());
        this.design.facts.net_list.len()
    });
    click(cx, "only");
    view.read_with(cx, |this, _| {
        assert!(this.tables.only.is_none());
        assert_eq!(this.tables.rows.len(), count);
    });
}

#[gpui::test]
fn a_sheet_is_opened_by_its_name_and_marked(cx: &mut TestAppContext) {
    let (view, cx) = shown(example::design(), cx);
    click(cx, "heading Top sheet");
    view.read_with(cx, |this, _| {
        assert_eq!((this.sheet, this.view), (0, crate::workspace::View::Schematic));
    });
}

#[gpui::test]
fn keys_step_through_headings_and_fold_them(cx: &mut TestAppContext) {
    let (view, cx) = shown(example::design(), cx);
    view.update_in(cx, |this, window, cx| {
        this.show_browse_tab(BrowseTab::Nets, cx);
        this.browser.focus.focus(window, cx);
    });
    cx.run_until_parked();
    let rows = |cx: &mut VisualTestContext| view.read_with(cx, |this, _| this.browser.rows.len());
    let folded = rows(cx);
    cx.simulate_keystrokes("down right");
    assert!(rows(cx) > folded);
    cx.simulate_keystrokes("down");
    assert!(view.read_with(cx, |this, _| this.selected_net().is_some()));
    cx.simulate_keystrokes("left left");
    assert_eq!(rows(cx), folded);
}

#[gpui::test]
fn folds_and_the_tab_come_back_with_the_project(cx: &mut TestAppContext) {
    let (view, cx) = shown(example::design(), cx);
    let file = PathBuf::from("/a/board.kicad_pro");
    view.update(cx, |this, cx| {
        this.settings.opened(&file);
        this.settings.browse.insert("/gone.kicad_pro".into(), Kept::default());
        this.set_design(example::design(), Some(file.clone()), cx);
        this.show_browse_tab(BrowseTab::Nets, cx);
        this.turn_group("power".into(), true, cx);
        let rows = this.browser.rows.clone();
        this.set_design(example::design(), None, cx);
        assert_eq!(this.browser.tab, BrowseTab::Parts);
        this.set_design(example::design(), Some(file.clone()), cx);
        assert_eq!((this.browser.tab, &this.browser.rows), (BrowseTab::Nets, &rows));
        assert_eq!(this.settings.browse.len(), 1);
    });
}

#[gpui::test]
fn what_is_to_route_comes_first_and_goes_once_it_is_routed(cx: &mut TestAppContext) {
    let mut design = example::design();
    let net = design.board.net("USB.D+").unwrap();
    let tracks = design.board.tracks.clone();
    std::sync::Arc::make_mut(&mut design.board.tracks).retain(|track| track.net != net);
    let (view, cx) = shown(design, cx);
    view.update_in(cx, |this, window, cx| {
        let first = &this.browser.groups[1][0];
        assert_eq!((&*first.key, first.name.as_str()), (TO_ROUTE, "To route"));
        assert!(first.entries.iter().any(|entry| entry.id == net.0));
        // It is lit where it always is, not where it stands for now.
        this.show_browse_tab(BrowseTab::Nets, cx);
        this.select(Selection::Net(net), false, cx);
        let row = this.browser.rows[this.selected_browse_row().unwrap()];
        assert!(matches!(row, Row::Entry { at, .. } if at > 0), "{row:?}");
        this.run("toroute", window, cx);
        assert_eq!(this.tables.only.as_ref().unwrap().key, TO_ROUTE);
        let mut whole = example::design();
        whole.board.tracks = tracks;
        this.set_design(whole, None, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |this, _| {
        let missing = this.connections.as_ref().unwrap().missing;
        assert_eq!(this.browser.groups[1][0].key == TO_ROUTE, missing > 0);
    });
}

fn demo(path: &str) -> Design {
    let home = std::env::var("HOME").unwrap();
    let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    open_design(&PathBuf::from(root).join("kicad/demos").join(path)).unwrap()
}

#[test]
#[ignore = "needs scripts/corpus.sh"]
fn real_boards_fall_into_groups_that_mean_something() {
    for path in [
        "video/video.kicad_pcb",
        "complex_hierarchy/complex_hierarchy.kicad_pcb",
        "vme-wren/vme-wren.kicad_pcb",
        "multichannel/multichannel_mixer.kicad_pcb",
    ] {
        let design = demo(path);
        let (parts, nets) = (part_groups(&design), grouped_nets(&design));
        assert_eq!(every_id(&parts), all_parts(&design), "{path}");
        assert_eq!(every_id(&nets), all_nets(&design), "{path}");
        for groups in [&parts, &nets] {
            let mut keys: Vec<&str> = groups.iter().map(|group| &*group.key).collect();
            println!("{path}: {}", names_of(groups));
            keys.sort_unstable();
            let count = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), count, "{path}: two groups fold together");
        }
    }
}

fn names_of(groups: &[Group]) -> String {
    let one = |group: &Group| format!("{} {}", group.name, every_id(std::slice::from_ref(group)).len());
    groups.iter().map(one).collect::<Vec<_>>().join(", ")
}

#[gpui::test]
#[ignore = "a timing, needs scripts/corpus.sh, run with --release --nocapture"]
fn how_long_a_big_design_takes(cx: &mut TestAppContext) {
    for (name, design) in [
        ("20 000 nets", example::big(20_000)),
        (
            "Jetson",
            demo("jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_pcb"),
        ),
        ("VME", demo("vme-wren/vme-wren.kicad_pcb")),
    ] {
        let (view, cx) = shown(design, cx);
        let timed = |what: &str, start: Instant| println!("  {what}: {:.1?}", start.elapsed());
        view.update(cx, |this, cx| {
            let facts = &this.design.facts;
            println!("{name}: {} nets, {} parts", facts.net_list.len(), facts.part_list.len());
            let start = Instant::now();
            this.fill_browser(cx);
            timed("groups", start);
            this.show_browse_tab(BrowseTab::Nets, cx);
            let start = Instant::now();
            this.turn_all_groups(true, cx);
            timed("unfold all", start);
            let last = NetId(this.browser.groups[1].last().unwrap().entries.last().unwrap().id);
            let start = Instant::now();
            this.select(Selection::Net(last), false, cx);
            timed("select", start);
            let start = Instant::now();
            assert!(this.selected_browse_row().is_some());
            timed("find the row", start);
            let start = Instant::now();
            let found = matches(&this.browser.groups[1], "a");
            timed(&format!("filter, {found} found"), start);
        });
    }
}

/// Also the one behind a resistor, which would be among those through series parts otherwise.
#[test]
fn all_nets_without_a_name_are_in_one_group() {
    let mut design = example::design();
    let through = grouped_nets(&design)
        .into_iter()
        .find(|group| group.name == "Through series parts")
        .expect("some are through series parts");
    let net = through.entries[0].id;
    std::sync::Arc::make_mut(&mut design.board.nets)[net as usize].name = "Net-(U1-Pad3)".into();
    let groups = grouped_nets(&design);
    let nameless = groups.iter().find(|group| group.name == "Without a name").unwrap();
    assert!(nameless.entries.iter().any(|entry| entry.id == net));
    assert_eq!(every_id(&groups), all_nets(&design));
}
