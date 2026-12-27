//! The page of the opening screen: its head, the large board with what is known of it, and the other projects.

use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, IntoElement, ObjectFit, ParentElement, Styled, StyledImage, Window,
    div, img, prelude::*, px,
};
use gpui_base::Scrollbar;

use crate::{
    NAME,
    layout::{Rect, arrange::TITLE},
    start::listing::Listed,
    widgets::{button, follows, icon, icons, main_button, place, progress},
    workspace::Workspace,
};

/// How far the page is from the edges of the panel, and how wide it gets.
const EDGE: f32 = 28.;
const WIDEST: f32 = 1240.;

/// The shape of a board's picture, as height by width.
const SHAPE: f32 = 350. / 635.;

/// How long the board takes to come in over its picture, in milliseconds.
const COMING: u64 = 180;

/// How large things are in a window of some size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sizes {
    /// The page without its edges.
    pub page: f32,
    pub hero: [f32; 2],
    pub figures: f32,
    pub between: f32,
    /// The picture of each project below, of which there are four in a row.
    pub tile: [f32; 2],
}

impl Sizes {
    pub(super) fn of(panel: Rect) -> Self {
        let page = (panel.w - 2. * EDGE).min(WIDEST);
        let (figures, between) = if page > 1100. { (280., 48.) } else { (252., 28.) };
        // Low windows still show the first row of the others.
        let hero = (page - figures - between).min(panel.h * 0.54 / SHAPE).min(800.);
        let tile = (page + 2. * REACH - 3. * GAP) / 4. - 2. * REACH;
        Self {
            page,
            hero: [hero, hero * SHAPE],
            figures,
            between,
            tile: [tile, tile * SHAPE],
        }
    }
}

/// How far a project's ground reaches past its picture, and the gap between two.
pub(super) const REACH: f32 = 10.;
pub(super) const GAP: f32 = 8.;

impl Workspace {
    /// The opening screen, which is the one panel in the window.
    pub(crate) fn start_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.list_recent(window, cx);
        self.dress_hero(cx);
        let (size, gap) = (window.viewport_size(), self.settings.layout.gap());
        let (wide, high) = (f32::from(size.width), f32::from(size.height));
        let panel = Rect::new(gap, TITLE, wide - 2. * gap, high - TITLE - gap);
        let sizes = Sizes::of(panel);
        let left = panel.x + (panel.w - sizes.page) / 2.;
        let first = self.start.listed.first().cloned();
        let page = div()
            .w(px(sizes.page))
            .mx_auto()
            .pt(px(20.))
            .pb(px(EDGE))
            .child(self.start_head(first.is_none(), cx))
            .child(match first {
                Some(first) => self.hero_view(&first, sizes, left, window, cx),
                None => self.example_view(sizes, left, cx).into_any_element(),
            })
            .child(self.tiles(sizes, cx));
        let scroll = self.scroll("start");
        place(panel)
            .rounded(px(self.corner_radius()))
            .bg(self.theme.ground)
            .overflow_hidden()
            .child(follows(
                div().id("start").size_full().overflow_y_scroll(),
                &scroll,
                page,
            ))
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(self.corner_radius()))
                    .shadow(self.theme.edge()),
            )
            .into_any_element()
    }

    /// The name of the program, and the two ways into a project that is not on the page.
    fn start_head(&self, is_first_time: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let run = |id| cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| this.run(id, window, cx));
        let open = match is_first_time {
            true => main_button("openProject", "Open a project", theme),
            false => button("openProject", "Open a project", theme),
        };
        let lead = "Open a KiCad project, board or schematic, or drop one here.";
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().text_color(theme.act).child(icon(icons::MARK).size(px(26.))))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(18.))
                            .line_height(px(26.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(NAME),
                    )
                    .child(button("newProject", "New project", theme).on_click(run("new")))
                    .child(open.on_click(run("open"))),
            )
            .when(is_first_time, |s| {
                s.child(div().mt(px(4.)).text_color(theme.ink2).child(lead))
            })
    }

    /// The project opened last. `left` is where the page begins in the window.
    fn hero_view(
        &self,
        first: &Listed,
        sizes: Sizes,
        left: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let [wide, high] = sizes.hero;
        let left = left + (sizes.page - wide - sizes.between - sizes.figures) / 2.;
        let path = first.path.clone();
        div()
            .mt(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(sizes.between))
            .child(
                div()
                    .id("hero")
                    .debug_selector(|| "hero".into())
                    .relative()
                    .flex_none()
                    .w(px(wide))
                    .h(px(high))
                    .children(self.hero_canvas())
                    .children(self.hero_cover(first, window, cx))
                    .when(first.is_there, |s| {
                        s.cursor_pointer()
                            .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                                let share = (f32::from(e.position.x) - left) / wide;
                                this.sway_hero(f64::from(share) * 2. - 1., cx);
                            }))
                            .on_hover(cx.listener(|this, is_over: &bool, _, cx| {
                                if !is_over {
                                    this.sway_hero(0., cx);
                                }
                            }))
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.open_at(path.clone(), None, window, cx)),
                            )
                    }),
            )
            .child(self.figures_view(first, sizes.figures, cx))
            .into_any_element()
    }

    fn hero_canvas(&self) -> Option<impl IntoElement + use<>> {
        let hero = self.start.hero.as_ref()?;
        Some(div().absolute().inset_0().child(hero.canvas.clone()))
    }

    /// What lies over the board until all of it is there: its picture, on the ground of the page.
    fn hero_cover(&self, first: &Listed, window: &Window, cx: &gpui::App) -> Option<impl IntoElement + use<>> {
        let ready = self.start.hero.as_ref().and_then(|hero| hero.ready);
        let come = ready.map_or(0., |since| progress(since, COMING, window, cx));
        (come < 1.).then(|| {
            div()
                .absolute()
                .inset_0()
                .bg(self.theme.ground)
                .opacity(1. - come)
                .child(self.board_picture(first))
        })
    }

    /// The picture of a project's board, or why there is none.
    pub(super) fn board_picture(&self, of: &Listed) -> impl IntoElement + use<> {
        let is_blank = of.is_there && !of.has_board;
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(self.theme.ink3)
            .when(!of.is_there, |s| s.opacity(0.3))
            .when(is_blank, |s| s.child("No board yet"))
            .children(
                of.picture
                    .clone()
                    .filter(|_| !is_blank)
                    .map(|picture| img(picture).size_full().object_fit(ObjectFit::Contain)),
            )
    }
}
