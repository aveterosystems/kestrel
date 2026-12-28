//! Classes and colours given to nets in their properties, on a project of three nets whose project file has two classes
//! and a pattern.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use ecad_model::NetId;
use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use crate::{
    design::open::open_design,
    editing::Then,
    workspace::{Selection, Workspace, tests::open},
};

pub(crate) const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
    (net 0 "") (net 1 "VCC") (net 2 "GND") (net 3 "/DDR0")
    (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts") (uuid "e"))
    (segment (start 5 5) (end 30 5) (width 0.3) (layer "F.Cu") (net 1) (uuid "a"))
    (segment (start 5 15) (end 30 15) (width 0.3) (layer "F.Cu") (net 2) (uuid "b"))
    (segment (start 5 25) (end 30 25) (width 0.3) (layer "F.Cu") (net 3) (uuid "c")))"#;

const PROJECT: &str = r#"{
  "board": {"design_settings": {"rules": {"min_clearance": 0.1}}},
  "net_settings": {
    "classes": [
      {"name": "Default", "priority": 2147483647, "clearance": 0.2, "track_width": 0.25, "via_diameter": 0.6,
       "via_drill": 0.3, "diff_pair_width": 0.2, "diff_pair_gap": 0.25, "pcb_color": "rgba(0, 0, 0, 0.000)"},
      {"name": "Memory", "priority": 0, "clearance": 0.15, "pcb_color": "rgb(20, 160, 90)"},
      {"name": "Power", "priority": 1, "track_width": 0.5}
    ],
    "meta": {"version": 5},
    "net_colors": null,
    "netclass_assignments": {"GND": ["Power"]},
    "netclass_patterns": [{"netclass": "Memory", "pattern": "/DDR*"}]
  },
  "untouched": [1, 2.50]
}
"#;

/// The nets of the board, by their numbers.
pub(crate) const VCC: NetId = NetId(1);
pub(crate) const GND: NetId = NetId(2);
pub(crate) const DDR: NetId = NetId(3);

/// A project in a folder of its own, which goes away with the test.
pub(crate) struct Project(PathBuf);

impl Project {
    pub(crate) fn new() -> Self {
        Self::of(BOARD)
    }

    /// The same project with another board.
    pub(crate) fn of(board: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-net-classes-{}-{number}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("t.kicad_pro"), PROJECT).unwrap();
        fs::write(folder.join("t.kicad_pcb"), board).unwrap();
        Self(folder)
    }

    pub(crate) fn path(&self) -> PathBuf {
        self.0.join("t.kicad_pcb")
    }

    /// What one of its files says.
    pub(crate) fn file(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap_or_default()
    }

    pub(crate) fn saved(&self) -> String {
        fs::read_to_string(self.0.join("t.kicad_pro")).unwrap()
    }

    pub(crate) fn window<'a>(&self, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let file = self.path();
        let (view, cx) = open(open_design(&file).unwrap(), cx);
        cx.update(|_, cx| cx.set_reduce_motion(true));
        cx.simulate_resize(size(px(1480.), px(1300.)));
        view.update(cx, |this, _| this.file = Some(file));
        cx.run_until_parked();
        (view, cx)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn press(cx: &mut VisualTestContext, name: &'static str) {
    // What was opened last is only as high as it gets in the picture after the first.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is on show"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

pub(crate) fn run(view: &Entity<Workspace>, cx: &mut VisualTestContext, command: &'static str) {
    view.update_in(cx, |this, window, cx| this.run(command, window, cx));
    cx.run_until_parked();
}

pub(crate) fn select(view: &Entity<Workspace>, cx: &mut VisualTestContext, selection: Selection) {
    view.update(cx, |this, cx| this.select(selection, false, cx));
    cx.run_until_parked();
}

fn class(view: &Entity<Workspace>, cx: &VisualTestContext, net: NetId) -> String {
    view.read_with(cx, |this, _| this.design.class_name(net))
}

/// Chooses a line of the menu of classes, as a click on it does.
fn choose_class(view: &Entity<Workspace>, cx: &mut VisualTestContext, nets: &[NetId], class: &str) {
    view.update(cx, |this, cx| {
        let nets: Vec<_> = nets
            .iter()
            .map(|net| this.design.board.nets[net.0 as usize].name.clone())
            .collect();
        this.move_nets(&nets, &class.into(), cx);
    });
    cx.run_until_parked();
}

pub(crate) fn said(view: &Entity<Workspace>, cx: &VisualTestContext) -> String {
    view.read_with(cx, |this, _| {
        this.toast
            .as_ref()
            .map_or(String::new(), |toast| toast.text.to_string())
    })
}

#[gpui::test]
fn a_colour_is_chosen_mixed_cleared_and_undone(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    let colour = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| this.design.board.net_settings.colours.get("VCC").copied())
    };
    select(&view, cx, Selection::Net(VCC));
    assert!(cx.debug_bounds("Red").is_none(), "shut to begin with");
    press(cx, "netcolour");
    press(cx, "Red");
    let red = colour(cx);
    assert_eq!(red, Some(0xe5484d));
    let version = view.read_with(cx, |this, _| this.editing.version);
    // One slide of the hue is many colours and one step, and the drawing of the board still holds.
    let steps = view.read_with(cx, |this, _| this.editing.history().depth());
    let what = crate::colouring::Coloured::Nets(vec!["VCC".into()]);
    view.update(cx, |this, cx| {
        this.end_nudging();
        for colour in [0x112233, 0x223344, 0x334455] {
            this.give_colour(&what, Some(colour), cx);
        }
        assert_eq!(this.editing.history().depth(), steps + 1);
        assert_eq!(this.editing.version, version);
        assert!(this.has_changes());
    });
    assert_eq!(colour(cx), Some(0x334455));
    run(&view, cx, "undo");
    assert_eq!(colour(cx), red);
    press(cx, "netcolour");
    press(cx, "nocolour");
    assert_eq!(colour(cx), None);
    run(&view, cx, "undo");
    assert_eq!(colour(cx), red);
    // Saved as KiCad writes it, with everything else as it was.
    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    let saved = project.saved();
    assert!(saved.contains(r#""VCC": "rgb(229, 72, 77)""#), "{saved}");
    assert!(saved.contains(r#""untouched": [1, 2.50]"#), "{saved}");
}

#[gpui::test]
fn nets_go_to_another_class_and_a_pattern_or_label_that_stays_is_named(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    assert_eq!(
        [VCC, GND, DDR].map(|net| class(&view, cx, net)),
        ["Default", "Power", "Memory"]
    );
    choose_class(&view, cx, &[VCC], "Power");
    assert_eq!(
        (class(&view, cx, VCC), said(&view, cx)),
        ("Power".into(), String::new())
    );
    choose_class(&view, cx, &[DDR], "Power");
    assert_eq!(class(&view, cx, DDR), "Memory, Power");
    assert_eq!(
        said(&view, cx),
        "Pattern /DDR* puts it in Memory too, which comes first."
    );
    choose_class(&view, cx, &[GND], "Memory");
    assert_eq!(said(&view, cx), "A label on the schematic puts it in Power too.");
    run(&view, cx, "undo");
    run(&view, cx, "undo");
    assert_eq!([GND, DDR].map(|net| class(&view, cx, net)), ["Power", "Memory"]);
    choose_class(&view, cx, &[VCC, DDR], "Default");
    assert_eq!(said(&view, cx), "1 net is in another class too, by pattern or label.");
    assert_eq!([VCC, DDR].map(|net| class(&view, cx, net)), ["Default", "Memory"]);
}

#[gpui::test]
fn the_properties_of_several_nets_say_what_differs(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    select(&view, cx, Selection::Tracks(vec![0, 1]));
    assert!(cx.debug_bounds("netclass").is_some() && cx.debug_bounds("netcolour").is_some());
    press(cx, "netcolour");
    press(cx, "Blue");
    view.read_with(cx, |this, _| {
        let colours = &this.design.board.net_settings.colours;
        assert_eq!(colours.keys().map(|net| &**net).collect::<Vec<_>>(), ["GND", "VCC"]);
    });
    // The note stays in the properties for as long as something else has a say.
    view.read_with(cx, |this, _| {
        assert_eq!(this.what_else_puts("/DDR0").as_deref(), Some("Memory by pattern /DDR*"));
        assert_eq!(this.what_else_puts("VCC"), None);
    });
}

#[gpui::test]
fn the_list_of_nets_follows_colours_and_classes(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    let colours = |cx: &VisualTestContext| view.read_with(cx, |this, _| [VCC, DDR].map(|net| this.colour_of_net(net)));
    let green = Some(0x14a05a);
    assert_eq!(colours(cx), [None, green]);
    select(&view, cx, Selection::Net(VCC));
    press(cx, "netcolour");
    press(cx, "Red");
    assert_eq!(colours(cx), [Some(0xe5484d), green]);
    run(&view, cx, "undo");
    assert_eq!(colours(cx), [None, green]);

    // A class is only said where nets of a group differ in it.
    let said_of_ddr = |cx: &VisualTestContext| {
        view.read_with(cx, |this, _| {
            let mut entries = this.browser.groups[1].iter().flat_map(|group| &group.entries);
            entries.find(|entry| entry.id == DDR.0).unwrap().about.clone()
        })
    };
    assert_eq!(said_of_ddr(cx), "Memory");
    choose_class(&view, cx, &[VCC, DDR], "Power");
    assert_eq!(said_of_ddr(cx), "Memory, Power");
    run(&view, cx, "undo");
    assert_eq!(said_of_ddr(cx), "Memory");
}

const EMPTY: &str = r#"(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user)))"#;

const SHEET: &str = r#"(kicad_sch (version 20250114) (generator "eeschema") (generator_version "9.0")
    (uuid "5c1f0f2e-0000-4000-8000-000000000001") (paper "A4") (lib_symbols)
    (wire (pts (xy 50 50) (xy 70 50)) (stroke (width 0) (type default)) (uuid "5c1f0f2e-0000-4000-8000-000000000002"))
    (global_label "VCC" (shape input) (at 50 50 180) (effects (font (size 1.27 1.27)))
      (uuid "5c1f0f2e-0000-4000-8000-000000000003"))
    (sheet_instances (path "/" (page "1"))))"#;

/// A colour belongs to the net on the schematic, and the board takes it over once there is one.
#[gpui::test]
fn a_net_gets_its_colour_while_there_is_only_a_schematic(cx: &mut TestAppContext) {
    let project = Project::of(EMPTY);
    fs::write(project.0.join("t.kicad_sch"), SHEET).unwrap();
    let (view, cx) = project.window(cx);
    let vcc = view.read_with(cx, |this, _| {
        assert!(!this.design.has_board);
        let place = this.design.board.nets.iter().position(|net| &*net.name == "VCC");
        NetId(place.unwrap() as u32)
    });
    select(&view, cx, Selection::Net(vcc));
    press(cx, "netcolour");
    press(cx, "Red");
    view.read_with(cx, |this, _| {
        let settings = &this.design.board.net_settings;
        assert_eq!(settings.sheet_colour("VCC", "Default"), Some(0xe5484d));
        assert_eq!(settings.board_colour("VCC", "Default"), Some(0xe5484d));
        let Selection::Net(net) = this.selection else {
            panic!("The net stays selected.")
        };
        assert_eq!(&*this.design.board.nets[net.0 as usize].name, "VCC");
    });
    view.update_in(cx, |this, window, cx| this.save(Then::Nothing, window, cx));
    cx.run_until_parked();
    assert!(project.saved().contains(r#""VCC": "rgb(229, 72, 77)""#));
    let again = open_design(&project.path()).unwrap();
    assert_eq!(again.board.net_settings.sheet_colour("VCC", "Default"), Some(0xe5484d));
}
