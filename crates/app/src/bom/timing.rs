//! How long large boards take, which is only measured on demand.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_model::{Board, Property, Schematic};
use gpui::{Context, Entity, TestAppContext, VisualTestContext, px, size};

use crate::{
    design::{Design, open::open_design},
    layout::TableTab,
    workspace::{Workspace, tests::open},
};

/// A board of so many parts, with a hundred or so of each kind.
fn made_up(count: usize) -> Design {
    let example = crate::example::design().board;
    let part = |i: usize| {
        let mut part = (*example.footprints[i % example.footprints.len()]).clone();
        for property in &mut part.properties {
            match &*property.name {
                "Reference" => property.value = format!("R{i}").into(),
                "Value" => property.value = format!("{}k", i % (count / 100)).into(),
                _ => {}
            }
        }
        part.properties.push(Property {
            name: "MPN".into(),
            value: format!("RC-{}", i % (count / 90)).into(),
            text: None,
        });
        Arc::new(part)
    };
    let board = Board {
        footprints: Arc::new((0..count).map(part).collect()),
        ..example.clone()
    };
    Design::new(board, Schematic::default())
}

fn real(name: &str) -> Option<Design> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let folder = std::env::var_os("ECAD_CORPUS").map_or(home.join(".cache/ecad-corpus"), PathBuf::from);
    open_design(&folder.join("kicad").join(name)).ok()
}

const REAL: [&str; 2] = [
    "demos/vme-wren/vme-wren.kicad_pcb",
    "demos/jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_pcb",
];

type Change<'a> = &'a mut dyn FnMut(&mut Workspace, &mut Context<Workspace>);

fn time(view: &Entity<Workspace>, cx: &mut VisualTestContext, what: &str, change: Change) {
    let took: Duration = view.update(cx, |this, cx| {
        let start = Instant::now();
        change(this, cx);
        start.elapsed()
    });
    let start = Instant::now();
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    println!("  {what}: {took:.1?}, and {:.1?} until it is drawn", start.elapsed());
}

#[gpui::test]
#[ignore = "a timing, needs the corpus, run with --release --nocapture"]
fn large_boards(cx: &mut TestAppContext) {
    let (view, cx) = open(crate::example::design(), cx);
    cx.simulate_resize(size(px(1480.), px(900.)));
    let real = REAL.iter().filter_map(|name| Some((name.to_string(), real(name)?)));
    let made_up = [5_000, 20_000].map(|count| (format!("{count} made up"), made_up(count)));
    for (name, design) in real.chain(made_up) {
        println!("{name}: {} parts", design.board.footprints.len());
        view.update_in(cx, |this, window, cx| {
            this.set_design(design, None, cx);
            this.run("bom", window, cx);
        });
        cx.run_until_parked();
        time(&view, cx, "sort", &mut |this, cx| {
            this.change_columns(cx, |set| set.sort_by(&ecad_fab::Column::Value));
            this.list_parts();
        });
        time(&view, cx, "filter", &mut |this, _| {
            let table = this.table(&this.design, TableTab::Parts);
            assert!(table.order(None, "10").len() <= table.len());
        });
        view.update_in(cx, |this, window, cx| this.run("assemble", window, cx));
        cx.run_until_parked();
        time(&view, cx, "next line", &mut |this, cx| this.step_line(true, cx));
        time(&view, cx, "tick the line", &mut |this, cx| this.tick_selected(cx));
        view.update_in(cx, |this, window, cx| this.run("assemble", window, cx));
    }
}
