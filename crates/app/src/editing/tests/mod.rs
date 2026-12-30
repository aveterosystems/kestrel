//! Whole tasks in the window, with real keys and a real pointer, checked against the file they end up in.
//!
//! This file holds the window and the hand that works in it.
//!
//! - `moving`: dragging, and giving it up; `changing`: figures in the panel, copying and deleting
//! - `grouping`: groups that go as one, and going inside them
//! - `several`: values of several parts at once, and where a typed place leads
//! - `typing`: shortcuts pressed in a box
//! - `relayering`: more and fewer copper layers
//! - `undoing`: quick nudges, and the list of steps
//! - `keeping`: saving, and asking before anything is lost; `recovery`: what is kept when the program stops
//! - `refilling`: the copper of areas, which follows every edit
//! - `laying`: tracks and vias; `last_leg`: the leg that isn't laid yet; `router_drags`: dragging them with the router
//! - `clearances`: the clearance that is shaded while a track is laid
//! - `tracks_along`: parts that take their tracks along
//! - `placing`: parts selected on the schematic, placed one after the other or gathered
//! - `repeating`: parts laid out as the selected ones are
//! - `outlining`: areas and outlines drawn by clicks, and their corners
//! - `changing_layer`: vias on the way, and every way of asking for one
//! - `pairs_and_tuning`: both tracks of a pair, and bends that add length
//! - `several_nets`: tracks of several nets laid side by side
//! - `net_settings`: what single nets ask for
//! - `versions`: saving versions in git, what each did, and bringing one back
//! - `autoplacing`: parts placed by what the circuit needs
//! - `autorouting`: whole nets routed at once
//! - `proposing`: changes of the assistant, looked at, accepted and rejected
//! - `loads`: supplies and loads, typed or proposed, as steps that are saved with the board
//! - `test_points`: placing test points
//! - `track_shapes`: breaking tracks, rounding corners and the radius of arcs
//! - `menus`: what a right click offers
//! - `naming`: names of parts placed on the silkscreen
//! - `copper_jobs`: teardrops, stitching, shielding and tidying

mod autoplacing;
mod autorouting;
mod changing;
mod changing_layer;
mod clearances;
mod copper_jobs;
mod dimensions;
mod drawing;
mod grouping;
mod heads_up;
mod hints;
mod keeping;
mod last_leg;
mod laying;
mod laying_sizes;
mod loads;
mod marking;
mod menus;
mod moving;
mod naming;
mod net_settings;
mod origins;
mod outlining;
mod pairs_and_tuning;
mod placing;
mod proposing;
mod recovery;
mod refilling;
mod relayering;
mod repeating;
mod rooms;
mod router_drags;
mod routing_choices;
mod several;
mod several_nets;
mod signal_checks;
mod sizes;
mod smoothing;
mod test_points;
mod title_block;
mod track_shapes;
mod tracks_along;
mod typing;
mod undoing;
mod versions;
mod via_spans;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use ecad_connect::Connectivity;
use ecad_edit::Item;
use ecad_model::{Board, Point, Side, mm};
use ecad_render::Ratsnest;
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};

use crate::{
    design::{facts::Facts, open::open_design},
    drawings::DrawingId,
    editing::{boxes::Figure, recovery::Recovery},
    settings::Unit,
    workspace::{Selection, View, Workspace, tests::open},
};

const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};
const LEFT: MouseButton = MouseButton::Left;

/// A copy of the small board in a folder of its own, which goes away with the test.
struct Copy(PathBuf);

impl Copy {
    /// Without the group that R1 is in, so that everything is by itself.
    fn new() -> Self {
        let copy = Self::with_group();
        let text = copy.text();
        let (start, end) = (text.find("\t(group").unwrap(), text.rfind("\t(embedded").unwrap());
        fs::write(copy.path(), text[..start].to_owned() + &text[end..]).unwrap();
        copy
    }

    fn with_group() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-editing-{}-{number}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/small.kicad_pcb");
        fs::copy(from, folder.join("small.kicad_pcb")).unwrap();
        Self(folder)
    }

    fn path(&self) -> PathBuf {
        self.0.join("small.kicad_pcb")
    }

    /// Where the window keeps recovery copies.
    fn recovery(&self) -> PathBuf {
        self.0.join("recovery")
    }

    fn text(&self) -> String {
        fs::read_to_string(self.path()).unwrap()
    }

    /// What the file holds now.
    fn board(&self) -> Board {
        ecad_kicad::load_board(&self.path()).unwrap().board
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const DEMOS: [&str; 3] = [
    "royalblue54L_feather/RoyalBlue54L-Feather",
    "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
    "vme-wren/vme-wren",
];

/// A copy of one of KiCad's demo projects, and where its board is.
fn demo(name: &str) -> (Copy, PathBuf) {
    let home = std::env::var("HOME").unwrap();
    let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    let from = Path::new(&root).join("kicad/demos").join(name);
    let copy = Copy::new();
    for entry in fs::read_dir(from.parent().unwrap()).unwrap().map(|e| e.unwrap().path()) {
        let kinds = ["kicad_sch", "kicad_pcb", "kicad_pro", "kicad_dru"];
        if entry.extension().is_some_and(|e| kinds.iter().any(|kind| e == *kind)) {
            fs::copy(&entry, copy.0.join(entry.file_name().unwrap())).unwrap();
        }
    }
    let path = copy.0.join(from.with_extension("kicad_pcb").file_name().unwrap());
    (copy, path)
}

/// Opens a board and moves a part by a step of the grid. It is the one with the most drilled pads that is not locked, as
/// those go through the copper areas of every layer.
fn nudge_a_part_of(path: &Path, view: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    view.update_in(cx, |this, window, cx| this.open_file(path.into(), window, cx));
    cx.run_until_parked();
    let part = view.update(cx, |this, cx| {
        assert_eq!(this.file.as_deref(), Some(path));
        let parts = this.design.board.footprints.iter().enumerate();
        let free = parts.filter(|(_, part)| !part.locked);
        let part = free
            .max_by_key(|(_, part)| part.pads.iter().filter(|pad| pad.drill.is_some()).count())
            .unwrap()
            .0;
        this.select(Selection::Parts(vec![part]), false, cx);
        this.nudge_key("Right", cx);
        part
    });
    cx.run_until_parked();
    all_has_caught_up(view, cx);
    part
}

type Window<'a> = (Entity<Workspace>, &'a mut VisualTestContext);

/// A window with the board of a file and nothing else in it.
fn window<'a>(file: &Copy, cx: &'a mut TestAppContext) -> Window<'a> {
    let (view, cx) = open(open_design(&file.path()).unwrap(), cx);
    cx.simulate_resize(size(px(1480.), px(872.)));
    view.update(cx, |this, cx| {
        this.file = Some(file.path());
        this.editing.recovery = Recovery::new(Some(file.recovery()));
        this.board_shows.filter = [true; 5];
        this.set_grid_for_test(ecad_model::MM);
        // Not by its command, as the drawings would still be sliding when they are clicked.
        this.view = View::Board;
        cx.notify();
    });
    cx.run_until_parked();
    // There is no graphics card in a test, so the canvas is told its size.
    view.update(cx, |this, cx| {
        let r = this.frame.panes[1];
        this.sliding.drawn.panes[1] = r;
        this.move_view(DrawingId::Board, cx, |e| {
            e.next([r.w as u32, r.h as u32], 1.);
        });
    });
    (view, cx)
}

/// Where a place on the board is in the window.
fn spot(view: &Entity<Workspace>, cx: &VisualTestContext, x: f64, y: f64) -> gpui::Point<gpui::Pixels> {
    view.read_with(cx, |this, cx| {
        let on = this
            .board_canvas
            .read(cx)
            .drawer()
            .eye
            .on_canvas(Point::new(mm(x), mm(y)));
        let r = this.sliding.drawn.panes[1];
        point(px(r.x + on[0] as f32), px(r.y + on[1] as f32))
    })
}

fn click(view: &Entity<Workspace>, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(view, cx, x, y);
    cx.simulate_mouse_move(at, None, NONE);
    cx.simulate_mouse_down(at, LEFT, NONE);
    cx.simulate_mouse_up(at, LEFT, NONE);
    cx.run_until_parked();
}

/// Presses at the first place and moves to the last by way of the others, without letting go.
fn drag(view: &Entity<Workspace>, cx: &mut VisualTestContext, way: &[(f64, f64)], held: Modifiers) {
    let mut way = way
        .iter()
        .map(|&(x, y)| spot(view, cx, x, y))
        .collect::<Vec<_>>()
        .into_iter();
    let from = way.next().unwrap();
    cx.simulate_mouse_move(from, None, NONE);
    cx.simulate_mouse_down(from, LEFT, NONE);
    for to in way {
        cx.simulate_mouse_move(to, LEFT, held);
        cx.run_until_parked();
    }
}

fn let_go(cx: &mut VisualTestContext) {
    cx.simulate_mouse_up(point(px(700.), px(400.)), LEFT, NONE);
    cx.run_until_parked();
}

/// Where a part is on the board of the window, in millimetres, and its angle.
fn part(view: &Entity<Workspace>, cx: &VisualTestContext, name: &str) -> (f64, f64, f64) {
    view.read_with(cx, |this, _| place(&this.design.board, name))
}

fn place(board: &Board, name: &str) -> (f64, f64, f64) {
    let part = board.footprints.iter().find(|f| f.reference() == name).unwrap();
    let at = part.place.at;
    (at.x as f64 / 1e6, at.y as f64 / 1e6, part.place.angle)
}

fn said(view: &Entity<Workspace>, cx: &VisualTestContext) -> String {
    view.read_with(cx, |this, _| {
        this.toast.as_ref().map_or(String::new(), |t| t.text.to_string())
    })
}

fn run(view: &Entity<Workspace>, cx: &mut VisualTestContext, id: &'static str) {
    view.update_in(cx, |this, window, cx| this.run(id, window, cx));
    cx.run_until_parked();
}

/// Whatever has been worked out from the board step by step has to be what comes of the board as a whole.
fn all_has_caught_up(view: &Entity<Workspace>, cx: &VisualTestContext) {
    view.read_with(cx, |this, _| {
        let design = &this.design;
        assert!(!this.editing.is_behind());
        let connections = this.connections.as_ref().unwrap();
        let whole = Connectivity::new(&design.board);
        let ends = |state: &Connectivity| state.lines().map(|l| (l.net, l.from.at, l.to.at)).collect::<Vec<_>>();
        assert_eq!(
            (connections.missing, ends(&connections.state)),
            (whole.missing(), ends(&whole))
        );
        assert_eq!(*connections.ratsnest, Ratsnest::new(ends(&whole)));
        let facts = Facts::new(&design.board, &design.schematic, &design.nets);
        assert_eq!(design.facts.part_list, facts.part_list);
        assert_eq!(design.facts.net_list, facts.net_list);
        let pins = |f: &Facts| f.nets.iter().map(|n| n.pins.clone()).collect::<Vec<_>>();
        assert_eq!(pins(&design.facts), pins(&facts));
        assert_eq!(design.scene.board.footprints.len(), design.board.footprints.len());
    });
}
