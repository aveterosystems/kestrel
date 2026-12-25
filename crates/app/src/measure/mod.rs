//! A run that drives the window by itself and prints how long its frames take: `--measure`.
//!
//! - `laying`: tracks that are laid and dragged

mod laying;

use std::{cell::RefCell, rc::Rc, time::Instant};

use ecad_model::Point;
use gpui::{Entity, Modifiers, Window, point, px};

use crate::{
    checks::Set,
    drawings::DrawingId,
    layout::{Gap, Side, TableTab},
    refilling::Wanted,
    widgets::ms,
    workspace::{Selection, Workspace},
};

const FRAMES: usize = 300;

/// What to change on a frame, given the time through the run.
type Each = Rc<dyn Fn(&mut Workspace, f32, &mut gpui::Context<Workspace>)>;

fn report(what: &str, mut list: Vec<f64>) {
    list.sort_by(f64::total_cmp);
    if let Some(last) = list.last() {
        let at = |p: f64| list[((list.len() - 1) as f64 * p) as usize];
        println!(
            "{what}: median {:.2} ms, 95th {:.2} ms, 99th {:.2} ms, worst {last:.2} ms, {} frames",
            at(0.5),
            at(0.95),
            at(0.99),
            list.len()
        );
    }
}

/// Calls `each` with the time through the run on every frame, then prints both how long the work of
/// a frame took and how far apart the frames came.
async fn frames(
    what: &str,
    view: &Entity<Workspace>,
    cx: &mut gpui::AsyncWindowContext,
    each: impl Fn(&mut Workspace, f32, &mut gpui::Context<Workspace>) + 'static,
) {
    let work = Rc::new(RefCell::new(vec![]));
    let ends = Rc::new(RefCell::new(vec![]));
    let (w, e) = (work.clone(), ends.clone());
    let begun = Instant::now();
    let each: Each = Rc::new(each);
    let _ = view.update_in(cx, |this, window, cx| {
        this.probe = Some(Rc::new(move |began| {
            w.borrow_mut().push(began.elapsed().as_secs_f64() * 1000.);
            e.borrow_mut().push(Instant::now());
        }));
        step(each, begun, window, cx);
    });
    while ends.borrow().len() < FRAMES && begun.elapsed().as_secs() < 20 {
        cx.background_executor().timer(ms(50)).await;
    }
    let _ = view.update_in(cx, |this, _, _| this.probe = None);
    // The first few frames hold the change of table or layout itself.
    report(
        &format!("{what}, work in a frame"),
        work.borrow()[5.min(work.borrow().len())..].to_vec(),
    );
    let ends = ends.borrow();
    let apart = ends.windows(2).skip(5).map(|p| (p[1] - p[0]).as_secs_f64() * 1000.);
    report(&format!("{what}, between frames"), apart.collect());
}

fn step(each: Each, begun: Instant, window: &mut Window, cx: &mut gpui::Context<Workspace>) {
    cx.on_next_frame(window, move |this, window, cx| {
        if this.probe.is_some() {
            each(this, begun.elapsed().as_secs_f32(), cx);
            cx.notify();
            step(each, begun, window, cx);
        }
    });
}

fn wander(this: &mut Workspace, t: f32, cx: &mut gpui::Context<Workspace>) {
    this.move_view(DrawingId::Board, cx, |b| {
        b.pan([8. * f64::from((t * 2.).cos()), 5. * f64::from((t * 3.).cos())]);
        b.zoom_at([500., 300.], 1. + 0.03 * f64::from((t * 1.5).cos()));
    });
}

/// Drags the free part whose number of pads is the closest to `pads`, drops it and undoes that.
async fn drag_part(what: &str, pads: usize, view: &Entity<Workspace>, cx: &mut gpui::AsyncWindowContext) {
    let begun = view.update_in(cx, |this, window, cx| {
        let parts = this.design.board.footprints.iter().enumerate();
        let (part, found) = parts
            .filter(|(_, f)| !f.locked)
            .min_by_key(|(_, f)| f.pads.len().abs_diff(pads))?;
        println!("{} has {} pads", found.reference(), found.pads.len());
        let at = found.place.at;
        this.select(Selection::Parts(vec![part]), false, cx);
        this.run("move", window, cx);
        Some(at)
    });
    let Ok(Some(at)) = begun else { return };
    cx.background_executor().timer(ms(500)).await;
    let steps = Rc::new(RefCell::new(vec![]));
    let times = steps.clone();
    frames(&format!("Dragging {what}"), view, cx, move |this, t, cx| {
        let by = |v: f32| (v * 5e6) as i64;
        let from = Instant::now();
        let to = at + Point::new(by((t * 3.).sin()), by((t * 2.).sin()));
        this.carry_to(to, Modifiers::default(), cx);
        times.borrow_mut().push(from.elapsed().as_secs_f64() * 1000.);
    })
    .await;
    report(&format!("Dragging {what}, a step of the pointer"), steps.take());
    for (name, act) in [("Dropping", "land"), ("Undoing", "undo")] {
        let from = Instant::now();
        let _ = view.update_in(cx, |this, window, cx| match act {
            "land" => this.land(cx),
            _ => this.run("undo", window, cx),
        });
        let held = from.elapsed().as_secs_f64() * 1000.;
        while view.read_with(cx, |this, _| this.will_refill()) && from.elapsed().as_secs() < 20 {
            cx.background_executor().timer(ms(2)).await;
        }
        let filled = from.elapsed().as_secs_f64() * 1000.;
        println!("{name} {what}: the copper has followed after {filled:.0} ms");
        while view.read_with(cx, |this, _| this.editing.is_behind()) && from.elapsed().as_secs() < 20 {
            cx.background_executor().timer(ms(5)).await;
        }
        let all = from.elapsed().as_secs_f64() * 1000.;
        println!("{name} {what}: {held:.1} ms, and everything has caught up after {all:.0} ms");
        let is_checked =
            |this: &Workspace| !this.checks.of(Set::Board).is_running() && !this.is_out_of_date(Set::Board);
        while !view.read_with(cx, |this, _| is_checked(this)) && from.elapsed().as_secs() < 60 {
            cx.background_executor().timer(ms(5)).await;
        }
        let checked = from.elapsed().as_secs_f64() * 1000.;
        let count = view.read_with(cx, |this, _| {
            let found = this.checks.of(Set::Board).findings.as_ref();
            found.map_or(0, |found| found.all.len())
        });
        println!("{name} {what}: the checks have followed after {checked:.0} ms, with {count} findings");
    }
}

/// Says how long the checks take after a design has come on screen, and their tables after that. With a file it waits
/// for the design in it.
async fn checks(view: &Entity<Workspace>, has_file: bool, cx: &mut gpui::AsyncWindowContext) {
    let mut begun = Instant::now();
    let mut left = vec![Set::Board, Set::Schematic];
    let mut is_open = false;
    while !left.is_empty() && begun.elapsed().as_secs() < 120 {
        cx.background_executor().timer(ms(2)).await;
        view.update(cx, |this, _| {
            if !is_open && (this.edition > 0 || !has_file) {
                (is_open, begun) = (true, Instant::now());
            }
            left.retain(|set| {
                let findings = this.checks.of(*set).findings.as_ref().filter(|_| is_open);
                if let Some(found) = findings {
                    println!(
                        "{set:?} checks: {} findings after {:.1?}",
                        found.all.len(),
                        begun.elapsed()
                    );
                }
                findings.is_none()
            });
        });
    }
    for set in Set::ALL {
        let begun = Instant::now();
        let _ = view.update_in(cx, |this, window, cx| {
            this.tables.by_kind = false;
            this.show_table(set.tab(), window, cx);
        });
        while view.update(cx, |this, _| !this.tables.lists(set.tab())) && begun.elapsed().as_secs() < 5 {
            cx.background_executor().timer(ms(1)).await;
        }
        println!("{set:?} checks: the table shows after {:.1?}", begun.elapsed());
        frames("Scrolling the findings", view, cx, |this, t, _| {
            this.tables.scroll_to(point(px(0.), px(-3000. * t)));
        })
        .await;
    }
}

pub(crate) fn run(view: Entity<Workspace>, has_file: bool, window: &mut Window, cx: &mut gpui::App) {
    window
        .spawn(cx, async move |cx| {
            checks(&view, has_file, cx).await;
            cx.background_executor().timer(ms(1500)).await;
            let _ = view.update_in(cx, |this, window, cx| this.show_table(TableTab::Tracks, window, cx));
            cx.background_executor().timer(ms(1500)).await;
            let start = view.update_in(cx, |this, _, _| (this.settings.layout.clone(), this.frame.clone()));
            let Ok((layout, frame)) = start else { return };
            let back = layout.clone();
            frames("Dragging the left gap", &view, cx, move |this, t, _| {
                this.settings.layout = layout.resized(Gap::Side(Side::Left), &frame, 90. * (t * 3.).sin(), 0.);
            })
            .await;
            let _ = view.update_in(cx, |this, _, _| this.settings.layout = back);
            frames("Scrolling the table of tracks", &view, cx, |this, t, _| {
                this.tables.scroll_to(point(px(0.), px(-3000. * t)));
            })
            .await;
            let _ = view.update_in(cx, |this, window, cx| this.run("vboard", window, cx));
            cx.background_executor().timer(ms(1500)).await;
            let gpu = Rc::new(RefCell::new(vec![]));
            let times = gpu.clone();
            frames("Moving over the board", &view, cx, move |this, t, cx| {
                times
                    .borrow_mut()
                    .push(this.board_canvas.read(cx).gpu_time().as_secs_f64() * 1000.);
                wander(this, t, cx);
            })
            .await;
            report("Moving over the board, GPU for a picture", gpu.take());
            let fills = Rc::new(RefCell::new(vec![]));
            let (times, begun) = (fills.clone(), RefCell::new(Instant::now()));
            frames(
                "Moving over the board while all areas are filled",
                &view,
                cx,
                move |this, t, cx| {
                    if !this.will_refill() {
                        let last = begun.replace(Instant::now());
                        times.borrow_mut().push(last.elapsed().as_secs_f64() * 1000.);
                        this.refill(Wanted::All, cx);
                    }
                    wander(this, t, cx);
                },
            )
            .await;
            // The first of them only started it.
            report(
                "Filling all areas",
                fills.borrow().get(1..).unwrap_or_default().to_vec(),
            );
            // What is still on its way would become a step after the first drop.
            while view.read_with(cx, |this, _| this.will_refill()) {
                cx.background_executor().timer(ms(5)).await;
            }
            drag_part("a part with eight pads", 8, &view, cx).await;
            drag_part("the part with the most pads", usize::MAX, &view, cx).await;
            laying::laying(&view, cx).await;
            let _ = view.update_in(cx, |this, window, cx| this.run("d3", window, cx));
            cx.background_executor().timer(ms(2500)).await;
            let picks = Rc::new(RefCell::new(vec![]));
            let (times, pick) = (gpu.clone(), picks.clone());
            frames("Turning the board in 3D", &view, cx, move |this, t, cx| {
                times
                    .borrow_mut()
                    .push(this.board_3d.canvas.read(cx).gpu_time().as_secs_f64() * 1000.);
                let from = Instant::now();
                this.board_3d.canvas.read(cx).drawer().hit([500., 350.]);
                pick.borrow_mut().push(from.elapsed().as_secs_f64() * 1000.);
                this.update_board_3d(cx, |s| s.eye.turn([3., 2. * f64::from((t * 2.).cos())]));
            })
            .await;
            report("Turning the board in 3D, GPU for a picture", gpu.take());
            report("Finding what is under the pointer in 3D", picks.take());
            let _ = view.update_in(cx, |this, window, cx| {
                let sheets = this.design.facts.sheet_list.iter();
                if let Some(l) = sheets.max_by_key(|l| l.parts) {
                    this.set_sheet(l.at, cx);
                }
                this.run("vsch", window, cx);
            });
            cx.background_executor().timer(ms(1500)).await;
            let times = gpu.clone();
            frames("Moving over a sheet", &view, cx, move |this, t, cx| {
                times
                    .borrow_mut()
                    .push(this.sheet_canvas.read(cx).gpu_time().as_secs_f64() * 1000.);
                this.move_view(DrawingId::Sheet, cx, |b| {
                    b.pan([8. * f64::from((t * 2.).cos()), 5. * f64::from((t * 3.).cos())]);
                    b.zoom_at([500., 300.], 1. + 0.03 * f64::from((t * 1.5).cos()));
                });
            })
            .await;
            report("Moving over a sheet, GPU for a picture", gpu.take());
            let _ = view.update_in(cx, |_, _, cx| cx.quit());
        })
        .detach();
}
