//! The schematic, one sheet at a time.
//!
//! - `look`: what is drawn, in which colours, and what is lit
//! - `sheets`: going from sheet to sheet, and bringing things into view
//! - `pointer`: what a click, a box or the pointer means here
//! - `describe`: what is said of a thing on a sheet

mod describe;
mod look;
mod pointer;
mod sheets;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use ecad_model::{Nm, Point, Rect};
use ecad_nets::Item;
use ecad_render::{Flags, GpuSheet, Grid, Mark, SheetLight, SheetRenderer, SheetScene, SheetTheme, SheetView};
use gpui::{App, AppContext, Entity};

pub(crate) use describe::thing_name;

use crate::drawings::{
    card::{Card, Loaded, clear},
    eye::Eye,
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
    flags: Arc<Flags>,
    marks: Vec<Mark>,
}

/// Draws one use of a sheet on a canvas.
pub(crate) struct SheetDraw {
    scene: Option<Arc<SheetScene>>,
    look: SheetLook,
    light: Option<Arc<SheetLight>>,
    pub eye: Eye,
    renderer: Option<SheetRenderer>,
    loaded: Loaded<SheetScene, GpuSheet>,
}

impl SheetDraw {
    fn view(&self) -> SheetView {
        let look = &self.look;
        SheetView {
            camera: self.eye.camera(),
            pixel_ratio: self.eye.ratio() as f32,
            theme: look.theme.clone(),
            grid: Some(Grid {
                step: GRID,
                origin: Point::ZERO,
                lines: false,
            }),
            light: self.light.clone(),
            selected: look.selected.clone(),
            hovered: look.hovered,
            flags: look.flags.clone(),
            marks: look.marks.clone(),
            time: self.eye.time(),
        }
    }
}

impl Draw for SheetDraw {
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.renderer = Some(SheetRenderer::new(device, queue, FORMAT));
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let size = [frame.width, frame.height];
        let flying = self.eye.next(size, frame.scale.into());
        let view = self.view();
        let (Some(renderer), Some(scene)) = (&mut self.renderer, &self.scene) else {
            clear(frame, view.theme.ground);
            return false;
        };
        let card = self.loaded.get(frame.device, scene, |device, scene| {
            GpuSheet::new(device, scene).map_err(|e| e.to_string())
        });
        let sheet = match card {
            Card::Here(sheet) => sheet,
            other => {
                clear(frame, view.theme.ground);
                return matches!(other, Card::Waiting(_));
            }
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
        busy || flying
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
                flags: Arc::default(),
                marks: vec![],
            },
            light: None,
            renderer: None,
            loaded: Loaded::default(),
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
