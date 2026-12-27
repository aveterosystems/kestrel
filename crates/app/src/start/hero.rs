//! The board of the project opened last, in 3D. Its picture is there at once, and the board itself takes the place of
//! that once it is loaded.

use std::{path::PathBuf, time::Instant};

use ecad_canvas::Canvas;
use gpui::{AppContext, Context, Entity, Window};

use crate::{
    design::open::board_alone,
    drawings::board_3d::Board3dDraw,
    start::portrait::{careful, take_missing},
    widgets::ms,
    workspace::Workspace,
};

/// Nothing is loaded for someone who opens a project at once.
const REST: u64 = 300;

/// How often a board that is loading is asked whether it is there.
const AGAIN: u64 = 100;

/// The board on show.
pub(super) struct Hero {
    pub canvas: Entity<Canvas<Board3dDraw>>,
    /// Since when all of it is there.
    pub ready: Option<Instant>,
}

impl Workspace {
    /// Loads the board of the first project on the list, and then takes the pictures that others are without.
    pub(super) fn load_hero(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start.hero = None;
        let with_board = self.start.listed.iter().filter(|listed| listed.has_board);
        let boards: Vec<PathBuf> = with_board.map(|listed| listed.path.clone()).collect();
        let first = self.start.listed.first().filter(|listed| listed.has_board);
        let first = first.map(|listed| listed.path.clone());
        self.start.loading = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(ms(REST)).await;
            if let Some(path) = first {
                let read = cx.background_spawn(async move { careful(|| board_alone(&path)) });
                // One that cannot be read keeps its picture. Why it fails is said when it is opened.
                if let Ok((scene, library)) = read.await {
                    let _ = this.update(cx, |this, cx| {
                        let draw = Board3dDraw::at_rest(scene, library, this.on_card.clone());
                        let canvas = cx.new(|_| Canvas::new(draw));
                        this.start.hero = Some(Hero { canvas, ready: None });
                        cx.notify();
                    });
                }
            }
            while !this.update(cx, |this, cx| this.is_hero_ready(cx)).unwrap_or(true) {
                cx.background_executor().timer(ms(AGAIN)).await;
            }
            take_missing(&this, boards, cx).await;
        }));
    }

    /// Whether nothing is left to wait for. The first time that is so, the board begins to show.
    fn is_hero_ready(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(hero) = &mut self.start.hero else { return true };
        let is_ready = hero.canvas.read(cx).drawer().is_settled();
        if is_ready && hero.ready.is_none() {
            hero.ready = Some(Instant::now());
            cx.notify();
        }
        is_ready
    }

    /// Turns the board to where the pointer is, from -1 at its left to 1 at its right.
    pub(super) fn sway_hero(&self, side: f64, cx: &mut Context<Self>) {
        if let Some(hero) = self.start.hero.as_ref().filter(|_| !cx.reduce_motion()) {
            hero.canvas.update(cx, |canvas, cx| canvas.change(cx).eye.sway(side));
        }
    }

    /// Gives the board the colours of the window.
    pub(super) fn dress_hero(&self, cx: &mut Context<Self>) {
        let Some(hero) = &self.start.hero else { return };
        let board = hero.canvas.read(cx).drawer().board();
        let copper: Vec<_> = board.copper().collect();
        let (theme, still) = (self.theme_of_board(board, &copper), cx.reduce_motion());
        hero.canvas.update(cx, |canvas, cx| {
            if !canvas.drawer().is_dressed(&theme, None, still) {
                canvas.change(cx).dress(theme, None, still);
            }
        });
    }
}
