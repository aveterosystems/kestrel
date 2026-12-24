//! A window with canvases where they are hard to show.

use ecad_canvas::Canvas;
use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels, Render, Size, Styled as _, Window,
    div, px, rgb, rgba, size,
};

use crate::pattern::Pattern;

pub const BACKGROUND: u32 = 0x204060;

/// Three canvases: one rounded and half under a panel, one clipped by its parent and one see-through.
pub struct Page {
    pub covered: Entity<Canvas<Pattern>>,
    clipped: Entity<Canvas<Pattern>>,
    faint: Entity<Canvas<Pattern>>,
    pub covered_size: Size<Pixels>,
}

impl Page {
    pub fn new(cx: &mut App) -> Self {
        Self {
            covered: cx.new(|_| Canvas::new(Pattern::new(10)).rounded(px(16.))),
            clipped: cx.new(|_| Canvas::new(Pattern::new(20))),
            faint: cx.new(|_| Canvas::new(Pattern::new(30))),
            covered_size: size(px(120.), px(80.)),
        }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let at = |x: f32, y: f32| div().absolute().left(px(x)).top(px(y));
        div()
            .relative()
            .size_full()
            .bg(rgb(BACKGROUND))
            .child(
                at(10., 10.)
                    .w(self.covered_size.width)
                    .h(self.covered_size.height)
                    .child(self.covered.clone()),
            )
            .child(at(60., 40.).w(px(100.)).h(px(60.)).bg(rgba(0xffffff80)))
            .child(
                at(170., 10.)
                    .w(px(60.))
                    .h(px(40.))
                    .overflow_hidden()
                    .child(at(0., 0.).w(px(120.)).h(px(80.)).child(self.clipped.clone())),
            )
            .child(
                at(10., 110.)
                    .w(px(80.))
                    .h(px(60.))
                    .opacity(0.5)
                    .child(self.faint.clone()),
            )
    }
}
