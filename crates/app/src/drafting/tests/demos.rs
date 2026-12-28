//! Working on copies of KiCad's demos: nothing that is done to them changes what is joined, so KiCad has to find the
//! same nets in them afterwards, and so do we. They come from `scripts/corpus.sh`.

use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    time::{Duration, Instant},
};

use ecad_render::SymbolStyle;

use super::{kicad::nets_by_kicad, *};
use crate::design::Design;

type Joined = BTreeSet<BTreeSet<String>>;

/// The pins that are joined, whatever the nets are called. Pins alone on a net do not count.
fn by_kicad(top: &Path) -> Joined {
    nets_by_kicad(top).into_values().filter(|pins| pins.len() > 1).collect()
}

fn by_us(design: &Design) -> Joined {
    let pin = |&(part, pad): &(usize, usize)| {
        let part = &design.board.footprints[part];
        format!("{}.{}", part.reference(), part.pads[pad].number)
    };
    let nets = design.facts.net_list.iter();
    let joined = nets.map(|net| design.net(*net).pins.iter().map(pin).collect::<BTreeSet<_>>());
    joined.filter(|pins| pins.len() > 1).collect()
}

/// A copy of a demo without its board, so that all that is known of the nets is from the sheets.
fn copy_of(demo: &str) -> Project {
    let home = std::env::var("HOME").unwrap();
    let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
    let project = Project::empty();
    copy(&Path::new(&root).join("kicad/demos").join(demo), &project.0);
    project
}

fn copy(from: &Path, to: &Path) {
    for file in fs::read_dir(from).unwrap().map(|file| file.unwrap().path()) {
        let to = to.join(file.file_name().unwrap());
        if file.is_dir() {
            fs::create_dir_all(&to).unwrap();
            copy(&file, &to);
        } else if file.extension().is_none_or(|kind| kind != "kicad_pcb") {
            fs::copy(&file, to).unwrap();
        }
    }
}

/// Shows the use of the sheet with the most on it.
fn show_the_fullest(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    view.update(cx, |this, cx| {
        let schematic = &this.design.schematic;
        let much = |at: &usize| {
            let sheet = &schematic.sheets[schematic.instances[*at].sheet];
            sheet.symbols.len() + sheet.wires.len()
        };
        let fullest = (0..schematic.instances.len()).max_by_key(much).unwrap();
        this.set_sheet(fullest, cx);
    });
    cx.run_until_parked();
    settle(view, cx);
}

/// The middle time of many, and the longest.
fn times(mut all: Vec<Duration>) -> String {
    all.sort();
    let ms = |time: Duration| time.as_secs_f64() * 1000.;
    format!(
        "{:.2} ms, at most {:.2} ms",
        ms(all[all.len() / 2]),
        ms(all[all.len() - 1])
    )
}

/// Drags parts and lets go of them where they were, turns them, and moves them with the wires attached. What lands on
/// something else is joined to it, as it should be, and is undone.
fn work(view: &Entity<Workspace>, nets: &Joined, cx: &mut VisualTestContext) {
    // The keys go to the drawing once it has been clicked.
    click(view, cx, (1., 1.));
    let parts = symbols(view, cx);
    let step = parts.len() / 12 + 1;
    let (mut drags, mut edits, mut kept, mut done) = (vec![], vec![], 0, 0);
    for (n, (_, at, _)) in parts.iter().step_by(step).enumerate() {
        press(cx, "escape");
        view.update(cx, |this, cx| {
            let one = (this.sheet as u32, Item::Symbol((n * step) as u32));
            this.select(Selection::on_sheets(vec![one]), false, cx);
        });
        view.update_in(cx, |this, window, cx| this.run("move", window, cx));
        for by in [2.54, 5.08, 3.81, 1.27] {
            let to = spot(view, cx, (at.0 + by, at.1 + by));
            let since = Instant::now();
            cx.simulate_mouse_move(to, None, NONE);
            drags.push(since.elapsed());
        }
        press(cx, "escape");
        for id in ["rotate", "mirror", "right"] {
            let before = steps(view, cx);
            if id == "right" {
                press(cx, id);
            } else {
                let since = Instant::now();
                view.update_in(cx, |this, window, cx| this.run(id, window, cx));
                edits.push(since.elapsed());
                cx.run_until_parked();
            }
            settle(view, cx);
            assert_eq!(steps(view, cx), before + 1, "{id}: {}", said(view, cx));
            done += 1;
            if view.read_with(cx, |this, _| by_us(&this.design) != *nets) {
                run(view, cx, "undo");
                settle(view, cx);
                assert_eq!(view.read_with(cx, |this, _| by_us(&this.design)), *nets);
            } else {
                kept += 1;
            }
        }
    }
    println!(
        "a step of a drag takes {}; an edit {}; {kept} of {done} edits kept",
        times(drags),
        times(edits)
    );
}

#[gpui::test]
#[ignore = "needs the corpus and KiCad"]
fn work_on_kicads_demos_changes_no_nets(cx: &mut TestAppContext) {
    work_on_demos(SymbolStyle::AsDrawn, cx);
}

#[gpui::test]
#[ignore = "needs the corpus and KiCad"]
fn nor_does_it_with_symbols_in_another_style(cx: &mut TestAppContext) {
    work_on_demos(SymbolStyle::American, cx);
}

fn work_on_demos(style: SymbolStyle, cx: &mut TestAppContext) {
    for (demo, name) in [
        ("royalblue54L_feather", "RoyalBlue54L-Feather"),
        ("video", "video"),
        ("vme-wren", "vme-wren"),
        ("jetson-agx-thor-baseboard", "jetson-agx-thor-baseboard"),
    ] {
        let project = copy_of(demo);
        let top = project.0.join(format!("{name}.kicad_sch"));
        let before = by_kicad(&top);
        let (view, wcx) = window_on(&project, top.clone(), cx);
        view.update(wcx, |this, cx| this.set_symbol_style(style, cx));
        wcx.run_until_parked();
        let ours = view.read_with(wcx, |this, _| by_us(&this.design));
        show_the_fullest(&view, wcx);
        print!("{demo}, {style:?}: ");
        work(&view, &ours, wcx);
        wcx.executor().advance_clock(Duration::from_secs(2));
        wcx.run_until_parked();
        run(&view, wcx, "save");
        view.read_with(wcx, |this, _| {
            assert!(!this.has_changes(), "{:?}", this.toast.as_ref().map(|t| t.text.clone()));
            compare(&ours, &by_us(&this.design), demo);
        });
        compare(&before, &by_kicad(&top), demo);
        // KiCad 10.0.0 loses some buses between sheets, so the two do not agree on every demo.
        println!(
            "  {} nets, {} of them the same for KiCad",
            ours.len(),
            ours.intersection(&before).count()
        );
    }
}

fn compare(before: &Joined, after: &Joined, demo: &str) {
    let only = |a: &Joined, b: &Joined| a.difference(b).take(5).cloned().collect::<Vec<_>>();
    assert_eq!(
        (only(before, after), only(after, before)),
        (vec![], vec![]),
        "{demo}: only before, and only after"
    );
}
