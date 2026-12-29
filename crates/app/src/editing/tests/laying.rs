//! Laying tracks and vias with the pointer and the keys.

use ecad_model::{LayerId, NetId, TrackShape};
use ecad_route::{Corners, Mode};

use super::{
    refilling::{copper, right_copper, with_area},
    *,
};
use crate::drawings::Thing;

const TOP: LayerId = LayerId(0);
const BOTTOM: LayerId = LayerId(3);

fn hover(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    cx.run_until_parked();
}

fn right_click(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_down(at, MouseButton::Right, NONE);
    cx.simulate_mouse_up(at, MouseButton::Right, NONE);
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// How many tracks and vias there are.
fn count(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, usize) {
    view.read_with(cx, |this, _| {
        (this.design.board.tracks.len(), this.design.board.vias.len())
    })
}

fn is_under_way(view: &Entity<Workspace>, cx: &VisualTestContext) -> bool {
    view.read_with(cx, |this, _| this.routing.is_under_way())
}

/// The layer being worked on.
fn layer(view: &Entity<Workspace>, cx: &VisualTestContext) -> LayerId {
    view.read_with(cx, |this, _| this.design.facts.copper[this.board_shows.layer])
}

fn out(view: &Entity<Workspace>, cx: &VisualTestContext) -> NetId {
    view.read_with(cx, |this, _| this.design.board.net("OUT").unwrap())
}

/// Lays a track from the lone end of the net to the connector: on the top, through a via, and on the bottom.
fn lay_on_two_layers(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    press(cx, "p t");
    click(view, cx, 121., 110.);
    click(view, cx, 125., 108.);
    press(cx, "-");
    click(view, cx, 127., 104.);
    click(view, cx, 130., 100.);
}

#[gpui::test]
fn a_track_on_two_layers_is_one_step(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let (before, first) = (file.board(), copper(&view, cx));
    let net = out(&view, cx);
    press(cx, "p t");
    view.read_with(cx, |this, _| assert!(this.tool == "route" && this.lays_copper()));
    click(&view, cx, 121., 110.);
    view.read_with(cx, |this, _| {
        assert!(this.routing.is_under_way() && this.selection == Selection::Net(net));
        // What it is to go to is marked, and so is its end.
        assert_eq!(this.routing_marks().len(), 2);
    });
    click(&view, cx, 125., 108.);
    press(cx, "-");
    assert_eq!(layer(&view, cx), BOTTOM);
    click(&view, cx, 127., 104.);
    let laid = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            this.laying().map(|l| (l.tracks.len(), l.vias.len())).unwrap()
        })
    };
    assert_eq!(laid(cx).1, 1);
    // The last leg is taken back with its via, and laid again.
    press(cx, "backspace");
    assert_eq!((laid(cx).1, layer(&view, cx)), (0, TOP));
    press(cx, "-");
    click(&view, cx, 127., 104.);
    // Nothing is on the board before it has arrived.
    assert_eq!(count(&view, cx), (3, 2));
    assert_eq!(copper(&view, cx), first);
    click(&view, cx, 130., 100.);

    assert!(!is_under_way(&view, cx));
    assert_eq!(said(&view, cx), "Net complete.");
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        let board = &this.design.board;
        assert_eq!(this.command_title("undo"), "Undo route track");
        assert_eq!((board.vias.len(), this.selection.clone()), (3, Selection::Nothing));
        let new = &board.tracks[3..];
        assert!(new.iter().all(|track| track.net == net));
        assert!(
            [TOP, BOTTOM]
                .iter()
                .all(|&on| new.iter().any(|track| track.layer == on))
        );
        assert_eq!(this.connections.as_ref().unwrap().missing_on(net), 0);
        assert_eq!(board.zones[0].fills, right_copper(board));
        assert_ne!(board.zones[0].fills, first);
    });

    press(cx, "ctrl-z");
    all_has_caught_up(&view, cx);
    view.read_with(cx, |this, _| {
        assert!(this.toast.is_none(), "it is not joined any more");
        assert!(!this.has_changes());
        assert_eq!(this.design.board.tracks, before.tracks);
        assert_eq!(this.design.board.zones[0].fills, first);
    });
    press(cx, "ctrl-y");
    press(cx, "ctrl-s");
    let saved = file.board();
    view.read_with(cx, |this, _| {
        assert!(!this.has_changes());
        let board = &this.design.board;
        let shapes = |board: &Board| {
            board
                .tracks
                .iter()
                .map(|t| (t.shape, t.layer, t.width, t.net))
                .collect::<Vec<_>>()
        };
        assert_eq!(shapes(&saved), shapes(board));
        let places = |board: &Board| {
            board
                .vias
                .iter()
                .map(|v| (v.at, v.size, v.drill, v.net))
                .collect::<Vec<_>>()
        };
        assert_eq!(places(&saved), places(board));
        assert_eq!(saved.zones[0].fills, board.zones[0].fills);
    });
}

#[gpui::test]
fn escape_and_the_right_button_step_out(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let tool = |cx: &VisualTestContext| view.read_with(cx, |this, _| this.tool);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 125., 108.);
    press(cx, "escape");
    // Nothing was fixed, so nothing is laid, and the tool stays for the next one.
    assert_eq!(
        (count(&view, cx), is_under_way(&view, cx), tool(cx)),
        ((3, 2), false, "route")
    );
    click(&view, cx, 121., 110.);
    click(&view, cx, 125., 110.);
    hover(&view, cx, 128., 108.);
    right_click(&view, cx, 128., 108.);
    // What a click has fixed stays.
    assert_eq!(
        (count(&view, cx), is_under_way(&view, cx), tool(cx)),
        ((4, 2), false, "route")
    );
    right_click(&view, cx, 128., 108.);
    assert_eq!(tool(cx), "select");
    view.read_with(cx, |this, _| assert!(this.overlay.is_none()));

    // Taking back the first click ends it as well.
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    click(&view, cx, 121., 113.);
    press(cx, "ctrl-z");
    assert!(is_under_way(&view, cx));
    press(cx, "ctrl-z");
    assert!(!is_under_way(&view, cx));
    assert_eq!(count(&view, cx), (4, 2));
    press(cx, "ctrl-z");
    assert_eq!(count(&view, cx), (3, 2));
}

/// How many tracks the next click lays with those before it, and how many stay on the pointer.
fn laid_and_ahead(view: &Entity<Workspace>, cx: &VisualTestContext) -> (usize, usize) {
    view.read_with(cx, |this, _| {
        let laying = this.laying().unwrap();
        (laying.tracks.len() + laying.coming.len(), laying.ahead.len())
    })
}

#[gpui::test]
fn the_last_leg_stays_on_the_pointer(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 127., 112.);
    assert_eq!(laid_and_ahead(&view, cx), (1, 1));
    click(&view, cx, 127., 112.);
    // Only the first leg is laid, and the other can still go elsewhere.
    hover(&view, cx, 121., 110.);
    press(cx, "escape");
    assert_eq!((count(&view, cx), is_under_way(&view, cx)), ((4, 2), false));
    press(cx, "ctrl-z");

    // A second click at the same place lays the rest, and so does Enter.
    for last in ["click", "enter"] {
        click(&view, cx, 121., 110.);
        click(&view, cx, 127., 112.);
        assert_eq!(
            laid_and_ahead(&view, cx),
            (2, 0),
            "a lone leg is laid by the next click"
        );
        if last == "click" {
            click(&view, cx, 127., 112.);
            press(cx, "escape");
        } else {
            press(cx, "enter");
        }
        assert_eq!((count(&view, cx), is_under_way(&view, cx)), ((5, 2), false), "{last}");
        press(cx, "ctrl-z");
    }
}

#[gpui::test]
fn a_click_lays_all_of_it_when_that_is_chosen(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    view.update(cx, |this, cx| {
        this.choose_routing(cx, |choices| choices.lay_last_leg = true)
    });
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 127., 112.);
    assert_eq!(laid_and_ahead(&view, cx), (2, 0));
    click(&view, cx, 127., 112.);
    press(cx, "escape");
    assert_eq!(count(&view, cx), (5, 2));
}

#[gpui::test]
fn enter_and_a_double_click_end_a_track(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 125., 110.);
    press(cx, "enter");
    assert_eq!((count(&view, cx), is_under_way(&view, cx)), ((4, 2), false));
    click(&view, cx, 125., 110.);
    click(&view, cx, 125., 114.);
    let at = spot(&view, cx, 125., 114.);
    cx.simulate_event(gpui::MouseDownEvent {
        button: LEFT,
        position: at,
        modifiers: NONE,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at, LEFT, NONE);
    cx.run_until_parked();
    assert_eq!((count(&view, cx), is_under_way(&view, cx)), ((5, 2), false));
    view.read_with(cx, |this, _| assert_eq!(this.tool, "route"));
}

#[gpui::test]
fn keys_change_the_track_on_its_way(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 121., 110.);
    hover(&view, cx, 127., 112.);
    let tracks = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let laying = this.laying().unwrap();
            [&laying.tracks[..], &laying.coming, &laying.ahead].concat()
        })
    };
    let first = tracks(cx);
    assert_eq!(first.len(), 2);
    press(cx, "space");
    let turned = tracks(cx);
    assert!(turned.len() == 2 && turned != first);
    press(cx, "shift-space");
    view.read_with(cx, |this, _| {
        assert_eq!(this.settings.routing.corners, Corners::Rounded)
    });
    assert!(tracks(cx).iter().any(|track| matches!(track.shape, TrackShape::Arc(_))));
    press(cx, "shift-r");
    view.read_with(cx, |this, _| {
        assert_eq!(this.settings.routing.mode, Mode::Push);
        assert!(this.is_ticked("push") && !this.is_ticked("walk"));
    });
    // A key that means something else at other times: the view stays as it is.
    press(cx, "3");
    view.read_with(cx, |this, _| assert!(!this.split_in_3d));
    // The next layer and back again leaves out the via.
    press(cx, "*");
    assert_eq!(layer(&view, cx), LayerId(1));
    press(cx, "-");
    assert_eq!(layer(&view, cx), TOP);

    press(cx, "tab");
    cx.simulate_input("0.8");
    press(cx, "enter");
    assert_eq!(tracks(cx)[0].width, mm(0.8));
    press(cx, "escape");
    press(cx, "3");
    view.update(cx, |this, cx| {
        this.put_back(cx);
        assert!(this.split_in_3d || this.view == View::Board);
    });
}

#[gpui::test]
fn a_pin_that_nothing_joins_is_called_by_its_part(cx: &mut TestAppContext) {
    let file = with_area();
    let text = file
        .text()
        .replace(r#"(net "GND")"#, r#"(net "unconnected-(R1-Pad1)")"#);
    std::fs::write(file.path(), text).unwrap();
    let (view, cx) = window(&file, cx);
    view.read_with(cx, |this, _| {
        let names = |net: &str| {
            let parts = this.design.board.footprints.iter().enumerate();
            let pads = parts.flat_map(|(f, part)| part.pads.iter().enumerate().map(move |(k, pad)| (f, k, pad.net)));
            let net = this.design.board.net(net).unwrap();
            let on_net = pads.filter(move |pad| pad.2 == net);
            on_net
                .map(|(f, k, _)| this.name_in_the_way(Some(ecad_rules::ItemId::Pad(f as u32, k as u32))))
                .collect::<Vec<_>>()
        };
        assert_eq!(names("unconnected-(R1-Pad1)"), ["pad 1 of R1"]);
        assert_eq!(names("OUT"), ["OUT", "OUT"]);
    });
}

#[gpui::test]
fn a_track_is_offered_copper_and_not_the_part_it_is_on(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    hover(&view, cx, 130., 100.);
    view.read_with(cx, |this, _| {
        assert!(
            matches!(this.pointer.over, Some(Thing::Board(ecad_render::Item::Pad(..)))),
            "{:?}",
            this.pointer.over
        )
    });
}

#[gpui::test]
fn a_track_starts_from_a_connection_and_finds_its_way(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    let net = out(&view, cx);
    press(cx, "p t");
    // Between the two ends of the connection that is still to route, where there is nothing else on the top.
    let middle = view.read_with(cx, |this, _| {
        let line = this
            .connections
            .as_ref()
            .unwrap()
            .state
            .lines()
            .find(|line| line.net == net)
            .unwrap();
        let share = |a: i64, b: i64| (a + (b - a) / 3) as f64 / 1e6;
        (share(line.from.at.x, line.to.at.x), share(line.from.at.y, line.to.at.y))
    });
    click(&view, cx, middle.0, middle.1);
    view.read_with(cx, |this, _| assert_eq!(this.selection, Selection::Net(net)));
    press(cx, "ctrl-enter");
    assert!(!is_under_way(&view, cx));
    assert_eq!(said(&view, cx), "Net complete.");
    all_has_caught_up(&view, cx);
    // There is nothing left to go to.
    click(&view, cx, 130., 100.);
    press(cx, "ctrl-enter");
    assert_eq!(said(&view, cx), "This net is already fully connected.");
    assert!(is_under_way(&view, cx));
}

#[gpui::test]
fn a_track_starts_on_copper_and_stays_on_the_board(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p t");
    click(&view, cx, 99.2, 90.);
    assert_eq!(said(&view, cx), "Start on a pad, via or track.");
    assert!(!is_under_way(&view, cx));
    click(&view, cx, 105., 110.);
    click(&view, cx, 99.2, 110.);
    press(cx, "enter");
    view.read_with(cx, |this, _| {
        let is_inside = |track: &ecad_model::Track| match track.shape {
            TrackShape::Line { start, end } => start.x > mm(100.) && end.x > mm(100.),
            TrackShape::Arc(_) => true,
        };
        assert!(this.design.board.tracks.iter().all(is_inside));
    });
    // What the project asks for cannot be read, so nobody knows what is allowed.
    view.update(cx, |this, _| {
        let mut design = (*this.design).clone();
        std::sync::Arc::make_mut(&mut design.demands).board = Err("Couldn't read the rules.".into());
        this.design = design.into();
        assert_eq!(this.why_not("route").as_deref(), Some("Couldn't read the rules."));
    });
}

#[gpui::test]
fn vias_are_placed_one_after_the_other(cx: &mut TestAppContext) {
    let file = with_area();
    let (view, cx) = window(&file, cx);
    press(cx, "p v");
    click(&view, cx, 121.2, 106.1);
    // On the middle line of the track, and of its net.
    let last = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let via = this.design.board.vias.last().unwrap();
            (via.at.x, this.design.board.nets[via.net.0 as usize].name.to_string())
        })
    };
    assert_eq!((count(&view, cx).1, last(cx)), (3, (mm(121.), "OUT".into())));
    view.read_with(cx, |this, _| assert_eq!(this.command_title("undo"), "Undo place via"));
    // The next one takes the same net where there is none, and goes on the grid.
    view.update(cx, |this, _| this.board_shows.seen[3] = false);
    all_has_caught_up(&view, cx);
    press(cx, "ctrl-z ctrl-y");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "via"));
    press(cx, "escape");
    view.read_with(cx, |this, _| assert_eq!(this.tool, "select"));
}

/// KiCad finds nothing wrong with what was laid that it did not find before.
#[gpui::test]
#[ignore = "needs kicad-cli, whose place $KICAD_CLI can give"]
fn kicad_has_nothing_against_what_was_laid(cx: &mut TestAppContext) {
    let file = with_area();
    // This word is there to see that it is kept, and KiCad opens no file with it.
    let known = file
        .text()
        .replace(r#"(future_word "KiCad 11 may know this" 1.50)"#, "");
    std::fs::write(file.path(), known).unwrap();
    let before = kicad_checks(&file.path());
    let (view, cx) = window(&file, cx);
    lay_on_two_layers(&view, cx);
    press(cx, "p v");
    click(&view, cx, 121., 106.);
    press(cx, "escape");
    drag(&view, cx, &[(127., 104.), (127., 105.), (126., 106.)], NONE);
    let_go(cx);
    press(cx, "ctrl-s");
    assert!(!cx.has_pending_prompt());
    let after = kicad_checks(&file.path());
    println!("KiCad found {before:?} before and {after:?} after");
    for (kind, found) in after {
        // The via that was placed alone is on a track of one layer only.
        let new = usize::from(kind == "via_dangling");
        assert!(
            found <= before.get(&kind).copied().unwrap_or(0) + new,
            "{found} of {kind}"
        );
    }
}

/// How often KiCad finds each kind of fault.
pub(super) fn kicad_checks(path: &Path) -> std::collections::BTreeMap<String, usize> {
    let program = std::env::var_os("KICAD_CLI").unwrap_or("kicad-cli".into());
    let report = path.with_extension("drc.json");
    let run = std::process::Command::new(program)
        .args([
            "pcb",
            "drc",
            "--format",
            "json",
            "--severity-all",
            "--refill-zones",
            "--output",
        ])
        .args([&report, path])
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let read: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    let mut found = std::collections::BTreeMap::new();
    for list in ["violations", "unconnected_items"] {
        for one in read[list].as_array().unwrap() {
            *found.entry(one["type"].as_str().unwrap().to_owned()).or_insert(0) += 1;
        }
    }
    found
}
