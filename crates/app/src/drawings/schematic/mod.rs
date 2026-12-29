//! The schematic, one sheet at a time.
//!
//! - `look`: what is drawn, in which colours, and what is lit
//! - `filming`: a sheet being drawn, in place of the sheet
//! - `style`: the letters and the symbols that the user wants on every sheet
//! - `signs`: what the sheets show of their nets
//! - `sheets`: going from sheet to sheet, and bringing things into view
//! - `pointer`: what a click, a box or the pointer means here
//! - `describe`: what is said of a thing on a sheet
//! - `alone`: a symbol by itself, for the part browser
//! - `edited`: a symbol in the symbol editor, changed step by step

mod alone;
mod describe;
mod edited;
mod filming;
mod look;
mod pointer;
mod sheets;
mod signs;
mod style;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ecad_canvas::{Canvas, Draw, FORMAT, Fade, Frame, wgpu};
use ecad_model::{Nm, Point, Rect};
use ecad_nets::{Item, Net};
use ecad_render::{
    Flags, GpuSheet, Grid, Mark, SheetFault, SheetLight, SheetRenderer, SheetScene, SheetTheme, SheetView,
};
use gpui::{App, AppContext, Entity};

pub(crate) use describe::thing_name;
pub(crate) use edited::EditedSheetLook;
pub(crate) use signs::{Signs, follow_board};
pub(crate) use style::STYLES;

use crate::drawings::{
    card::{Card, Loaded, clear},
    eye::Eye,
    film::{Film, SheetReel},
};

/// The grid schematics are drawn on: 50 mil.
pub(crate) const GRID: Nm = 1_270_000;

/// The most interface pixels a millimetre takes when something is brought into view.
pub(crate) const CLOSE: f64 = 9.;

/// Everything on show that does not move by itself.
#[derive(Clone, PartialEq)]
struct SheetLook {
    pub(super) theme: Arc<SheetTheme>,
    pub(super) selected: Arc<Vec<Item>>,
    pub(super) hovered: Option<Item>,
    /// The net under the pointer, when all of it is to stand out.
    traced: Option<Net>,
    flags: Arc<Flags>,
    faults: Arc<Vec<SheetFault>>,
    marks: Vec<Mark>,
}

/// Draws one use of a sheet on a canvas.
pub(crate) struct SheetDraw {
    scene: Option<Arc<SheetScene>>,
    look: SheetLook,
    pub(crate) light: Option<Arc<SheetLight>>,
    pub eye: Eye,
    /// The sheet being drawn, while that is shown in place of the sheet.
    pub film: Film<SheetReel>,
    /// The step of the dots behind it, which the symbol editor may change.
    grid: Nm,
    renderer: Option<SheetRenderer>,
    /// The sheet as it was last drawn as a whole.
    loaded: Loaded<SheetScene, GpuSheet>,
    /// The sheet with what has changed since. It stays on show until a new whole one has got there.
    on_card: Option<GpuSheet>,
}

impl SheetDraw {
    #[cfg(test)]
    pub fn scene(&self) -> Option<&Arc<SheetScene>> {
        self.scene.as_ref()
    }

    fn view(&self) -> SheetView {
        let look = &self.look;
        SheetView {
            camera: self.eye.camera(),
            pixel_ratio: self.eye.ratio() as f32,
            theme: look.theme.clone(),
            grid: Some(Grid {
                step: self.grid,
                origin: Point::ZERO,
                lines: false,
            }),
            light: self.light.clone(),
            selected: look.selected.clone(),
            hovered: look.hovered,
            traced: look.traced,
            flags: look.flags.clone(),
            faults: look.faults.clone(),
            marks: look.marks.clone(),
            time: self.eye.time(),
        }
    }
}

impl SheetDraw {
    /// Brings what is on the graphics card up to date. An edit gets there at once, and a new sheet a few frames later.
    /// True while something is on its way.
    fn settle(&mut self, device: &wgpu::Device) -> bool {
        let Some(scene) = &self.scene else {
            self.on_card = None;
            return false;
        };
        let on = self.on_card.as_ref();
        if on.is_some_and(|on| Arc::ptr_eq(&on.scene, scene)) {
            return false;
        }
        if let Some(on) = on.and_then(|on| on.followed(device, scene)) {
            self.on_card = Some(on);
            return false;
        }
        let card = self.loaded.get(device, scene.whole(), |device, scene| {
            GpuSheet::new(device, scene).map_err(|e| e.to_string())
        });
        if let Card::Here(whole) = card {
            self.on_card = whole.followed(device, scene);
            return false;
        }
        let same = |on: &GpuSheet| on.scene.sheet().uuid == scene.sheet().uuid && on.scene.instance == scene.instance;
        self.on_card = self.on_card.take().filter(same);
        matches!(card, Card::Waiting(_))
    }
}

impl Draw for SheetDraw {
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.on_card = None;
        self.renderer = Some(SheetRenderer::new(device, queue, FORMAT));
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let size = [frame.width, frame.height];
        let flying = self.eye.next(size, frame.scale.into());
        let filming = self.film_goes_on(frame);
        let coming = filming || self.settle(frame.device);
        if self.film.hand_over(!coming && self.is_whole()) {
            frame.fade = Fade::Begin;
        }
        let reel = self.film.reel();
        let view = if reel.is_some() {
            self.view_of_film()
        } else {
            self.view()
        };
        let sheet = reel.map(SheetReel::sheet).or(self.on_card.as_ref());
        let (Some(renderer), Some(sheet)) = (&mut self.renderer, sheet) else {
            clear(frame, view.theme.ground);
            return coming;
        };
        let busy = renderer.draw(
            frame.device,
            frame.queue,
            frame.encoder,
            frame.target,
            size,
            sheet,
            &view,
        );
        busy || flying || coming
    }
}

pub(crate) fn canvas(scene: Option<Arc<SheetScene>>, cx: &mut App) -> Entity<Canvas<SheetDraw>> {
    cx.new(|_| {
        Canvas::new(SheetDraw {
            eye: Eye::new(whole(scene.as_deref())),
            scene,
            look: SheetLook {
                theme: Arc::new(SheetTheme::dark()),
                selected: Arc::default(),
                hovered: None,
                traced: None,
                flags: Arc::default(),
                faults: Arc::default(),
                marks: vec![],
            },
            light: None,
            film: Film::default(),
            grid: GRID,
            renderer: None,
            loaded: Loaded::default(),
            on_card: None,
        })
    })
}

/// What fitting shows: what is on the sheet, or the whole page once that fills most of it.
fn whole(scene: Option<&SheetScene>) -> Rect {
    let Some(s) = scene else { return Rect::EMPTY };
    let (is, page) = (s.bounds.max - s.bounds.min, s.page.max - s.page.min);
    if is.x * 3 > page.x * 2 || is.y * 3 > page.y * 2 {
        s.bounds.union(s.page)
    } else {
        s.bounds
    }
}
