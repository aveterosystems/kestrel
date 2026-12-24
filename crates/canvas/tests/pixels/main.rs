//! Draws a picture whose every pixel is known with wgpu, lets GPUI put it in a window, and reads the window back.
//!
//! `pattern` is the picture and `page` the window around it. `headless` runs GPUI without a screen,
//! and `shot` checks what it drew.

mod headless;
mod log_lines;
mod page;
mod pattern;
mod shot;

use std::rc::Rc;
use std::time::Duration;

use ecad_canvas::Canvas;
use gpui::{AnyWindowHandle, AppContext as _, Entity, HeadlessAppContext, Pixels, Size, px, size};

use page::Page;
use pattern::{Counts, Pattern};
use shot::Shot;

/// One window for the whole test, as only one thread may run GPUI. Each step starts from what the last one left.
#[test]
fn canvases_land_in_the_window() {
    log_lines::print_log();
    let mut bench = Bench::new();
    let shot = bench.shoot();
    shot.check_covered(10, NORMAL);
    shot.check_others();
    bench.an_idle_canvas_is_not_drawn();
    bench.every_change_is_drawn_once();
    bench.new_sizes_are_never_stretched_or_late();
    bench.a_pane_without_a_size_draws_nothing_and_comes_back();
    bench.every_scale_is_sharp();
    bench.a_second_window_shares_the_gpu();
    bench.a_mistake_in_a_drawer_keeps_the_last_picture();
    bench.a_slow_canvas_shows_its_last_finished_picture();
    bench.a_slow_canvas_with_a_new_size_is_waited_for();
    // On Linux the device is GPUI's own, and GPUI looks after it.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    bench.a_lost_device_is_replaced();
}

const NORMAL: Size<Pixels> = size(px(120.), px(80.));

struct Bench {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    page: Entity<Page>,
    covered: Entity<Canvas<Pattern>>,
    /// What the covered canvas was asked for.
    counts: Rc<Counts>,
}

fn open(cx: &mut HeadlessAppContext) -> (AnyWindowHandle, Entity<Page>) {
    let window = cx
        .open_window(size(px(300.), px(200.)), |_, cx| cx.new(|cx| Page::new(cx)))
        .unwrap();
    let page = cx.update(|cx| window.entity(cx)).unwrap();
    cx.run_until_parked();
    (window.into(), page)
}

fn shoot(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Shot {
    let image = cx.capture_screenshot(window).unwrap();
    let scale = cx.update_window(window, |_, window, _| window.scale_factor()).unwrap();
    Shot { image, scale }
}

impl Bench {
    fn new() -> Self {
        let mut cx = headless::context();
        let (window, page) = open(&mut cx);
        let covered = cx.update(|cx| page.read(cx).covered.clone());
        let counts = cx.update(|cx| covered.read(cx).drawer().counts.clone());
        Self {
            cx,
            window,
            page,
            covered,
            counts,
        }
    }

    fn shoot(&mut self) -> Shot {
        shoot(&mut self.cx, self.window)
    }

    /// Changes the covered canvas, which asks for a new picture.
    fn change(&mut self, change: impl FnOnce(&mut Pattern)) {
        let covered = &self.covered;
        self.cx
            .update(|cx| covered.update(cx, |canvas, cx| change(canvas.change(cx))));
    }

    fn resize(&mut self, size: Size<Pixels>) {
        let page = &self.page;
        self.cx.update(|cx| {
            page.update(cx, |page, cx| {
                page.covered_size = size;
                cx.notify();
            })
        });
    }

    fn settle(&mut self) {
        self.cx.run_until_parked();
    }

    fn gpu_time(&mut self) -> Duration {
        let covered = &self.covered;
        self.cx.update(|cx| covered.read(cx).gpu_time())
    }

    fn repaint(&mut self) {
        self.cx
            .update_window(self.window, |_, window, _| window.refresh())
            .unwrap();
        self.settle();
    }

    /// Nothing changed, so nothing is drawn, even when the window paints itself again.
    fn an_idle_canvas_is_not_drawn(&mut self) {
        let drawn = self.counts.drawn.get();
        self.repaint();
        self.shoot().check_covered(10, NORMAL);
        assert_eq!(self.counts.drawn.get(), drawn, "an idle canvas was drawn");
    }

    /// And shown at once unless the GPU was slow just before.
    fn every_change_is_drawn_once(&mut self) {
        let drawn = self.counts.drawn.get();
        for seed in 11..40 {
            let quick = self.gpu_time() < Duration::from_millis(8);
            self.change(|drawer| drawer.seed = seed);
            if quick {
                self.shoot().check_covered(seed, NORMAL);
            }
            self.settle();
            self.shoot().check_covered(seed, NORMAL);
        }
        assert_eq!(self.counts.drawn.get(), drawn + 29);
    }

    /// Some of the sizes are between pixels.
    fn new_sizes_are_never_stretched_or_late(&mut self) {
        for step in 0..20 {
            let size = size(px(120. - step as f32 * 1.3), px(80. + step as f32 * 0.45));
            self.resize(size);
            let shot = self.shoot();
            // GPUI's layout decides which way a pixel that is only half covered goes.
            let (width, height, scale) = self.counts.target.get();
            let drawn = gpui::size(px(width as f32 / scale), px(height as f32 / scale));
            let off = (drawn.width - size.width).abs().max((drawn.height - size.height).abs());
            assert!(off <= px(1. / scale), "asked for {size:?}, drew {drawn:?}");
            shot.check_covered(39, drawn);
        }
        self.settle();
    }

    fn a_pane_without_a_size_draws_nothing_and_comes_back(&mut self) {
        let drawn = self.counts.drawn.get();
        for (width, draws) in [(0., 0), (120., 1)] {
            self.resize(size(px(width), px(80.)));
            self.settle();
            assert_eq!(self.counts.drawn.get(), drawn + draws);
        }
        self.shoot().check_covered(39, NORMAL);
    }

    fn every_scale_is_sharp(&mut self) {
        for scale in [1., 1.5, 3., 2.] {
            self.cx.simulate_window_scale_factor_change(self.window, scale);
            self.settle();
            let shot = self.shoot();
            assert_eq!(shot.scale, scale);
            shot.check_covered(39, NORMAL);
            shot.check_others();
        }
    }

    fn a_second_window_shares_the_gpu(&mut self) {
        let (second, _) = open(&mut self.cx);
        for _ in 0..3 {
            shoot(&mut self.cx, second).check_covered(10, NORMAL);
            self.shoot().check_covered(39, NORMAL);
        }
    }

    fn a_mistake_in_a_drawer_keeps_the_last_picture(&mut self) {
        self.change(|drawer| (drawer.broken, drawer.seed) = (true, 40));
        self.settle();
        self.shoot().check_covered(39, NORMAL);
        self.change(|drawer| drawer.broken = false);
        self.settle();
        self.shoot().check_covered(40, NORMAL);
    }

    /// Until the next one is ready. Leaves the canvas slow.
    fn a_slow_canvas_shows_its_last_finished_picture(&mut self) {
        let mut work = 1000;
        while self.gpu_time() < Duration::from_millis(20) {
            work *= 2;
            assert!(work < 1 << 28, "no work is slow enough");
            self.change(|drawer| drawer.work = work);
            self.settle();
        }
        self.change(|drawer| drawer.seed = 41);
        self.shoot().check_covered(40, NORMAL);
        self.settle();
        self.shoot().check_covered(41, NORMAL);
    }

    /// It has no finished picture that fits, so the window waits for it on the GPU.
    fn a_slow_canvas_with_a_new_size_is_waited_for(&mut self) {
        for width in [100., 120.] {
            let size = size(px(width), px(80.));
            self.resize(size);
            self.shoot().check_covered(41, size);
            self.settle();
        }
        self.change(|drawer| drawer.work = 0);
        self.settle();
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn a_lost_device_is_replaced(&mut self) {
        let prepared = self.counts.prepared.get();
        let covered = &self.covered;
        self.cx
            .update(|cx| covered.read(cx).drawer().gpu.as_ref().unwrap().0.destroy());
        self.change(|drawer| drawer.seed = 42);
        self.settle();
        let shot = self.shoot();
        assert_eq!(self.counts.prepared.get(), prepared + 1);
        shot.check_covered(42, NORMAL);
        self.repaint();
        self.shoot().check_others();
    }
}
