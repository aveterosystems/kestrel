//! A board at rest by itself, for the opening screen: on a canvas, where it turns a little with the pointer, or as a
//! picture taken out of sight.

use std::{
    sync::{Arc, mpsc::channel},
    time::{Duration, Instant},
};

use ecad_canvas::wgpu;
use ecad_model::Board;
use ecad_render::{
    GpuScene, Scene, Theme,
    three::{self, Library, View as View3},
};

use crate::drawings::{
    board::SharedBoardOnCard,
    board_3d::{
        Board3dDraw,
        eye::{Eye3d, corner},
        picture::{Shot, png, shoot},
    },
    card::Card,
};

pub(crate) use crate::drawings::board_3d::draw::Made;

/// The size of a picture in device pixels. A board on a canvas of the same shape looks the same.
pub(crate) const SIZE: [u32; 2] = [1270, 700];

/// Room left on each side, as a share of the width. It is enough for the board to turn in.
const ROOM: f64 = 0.063;

/// How far it turns to each side, in radians, and how long it takes to follow the pointer, in seconds.
const SWAY: f64 = 0.25;
const FOLLOW: f64 = 0.5;

/// Models that take longer than this are left out of a picture.
const PATIENCE: Duration = Duration::from_secs(60);

impl Board3dDraw {
    /// A board that is only looked at.
    pub(crate) fn at_rest(scene: Arc<Scene>, library: Library, shared: SharedBoardOnCard) -> Self {
        let mut draw = Self::new(scene.clone(), Library::default(), shared);
        draw.show_alone(scene, library);
        draw.eye.room = Some(ROOM);
        draw
    }

    /// Whether all of its models are on show or have failed, or it cannot be drawn at all.
    pub(crate) fn is_settled(&self) -> bool {
        self.failed().is_some() || self.loaded.here().is_some_and(Made::is_whole)
    }

    pub(crate) fn board(&self) -> &Board {
        &self.scene.board
    }

    /// Takes a picture of it, in the colours of `theme`. `None` until the graphics card is ready to draw in 3D.
    pub(crate) fn portrait(&mut self, made: &Made, theme: &Theme) -> Option<Portrait> {
        let on = |ground| Theme {
            ground,
            ..theme.clone()
        };
        Some(Portrait {
            on_black: self.shot(made, on([0., 0., 0., 1.]))?,
            on_white: self.shot(made, on([1.; 4]))?,
        })
    }

    fn shot(&mut self, made: &Made, theme: Theme) -> Option<Shot> {
        self.dress(theme, None, true);
        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        let (device, renderer) = shared.solid.as_mut()?;
        renderer.poll();
        let Card::Here(renderer) = renderer else { return None };
        (self.eye.volume, self.eye.faces) = (made.solid.scene.volume(), made.solid.scene.faces());
        (self.eye.size, self.eye.ratio) = (SIZE, 2.);
        self.arrive(None);
        let view = View3 {
            blocks: true,
            ..self.view()
        };
        Some(shoot(device, renderer, &made.solid, &view, SIZE))
    }
}

/// A picture of a board on black and on white, which tell together how much of the ground shows through.
pub(crate) struct Portrait {
    on_black: Shot,
    on_white: Shot,
}

impl Portrait {
    /// Reads it back as a PNG with nothing round the board, so that it fits on any ground. That waits for the
    /// graphics card.
    pub(crate) fn png(self) -> Result<Vec<u8>, String> {
        let (black, white) = (self.on_black.pixels()?, self.on_white.pixels()?);
        let both = black.as_chunks::<4>().0.iter().zip(white.as_chunks::<4>().0);
        let pixels: Vec<u8> = both.flat_map(|(black, white)| cut_out(black, white)).collect();
        png(SIZE, &pixels)
    }
}

/// A pixel by itself, from what it is on black and on white. Light adds up as it is, and not as it is written.
pub(super) fn cut_out(black: &[u8], white: &[u8]) -> [u8; 4] {
    let [black, white] = [black, white].map(|c| [0, 1, 2].map(|i| light(c[i])));
    let through = (0..3).map(|i| white[i] - black[i]).sum::<f32>() / 3.;
    let cover = (1. - through).clamp(0., 1.);
    if cover < 0.5 / 255. {
        return [0; 4];
    }
    let [r, g, b] = black.map(|c| written(c / cover));
    [r, g, b, (cover * 255.).round() as u8]
}

/// How bright a colour in sRGB is, from 0 to 1, and back.
fn light(c: u8) -> f32 {
    let c = f32::from(c) / 255.;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn written(c: f32) -> u8 {
    let c = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (c.clamp(0., 1.) * 255.).round() as u8
}

impl Eye3d {
    /// Turns a little to one side, from -1 to 1, about the middle of the board.
    pub(crate) fn sway(&mut self, side: f64) {
        let [azimuth, tilt] = corner(false);
        let mut to = self.goal();
        let middle = [0, 1, 2].map(|i| (self.volume.min[i] + self.volume.max[i]) / 2.);
        to.look(azimuth + side.clamp(-1., 1.) * SWAY, tilt, middle);
        self.fly(to, FOLLOW, false);
    }
}

/// Puts a board with all its models on the graphics card. It takes seconds for a large one, so this belongs on a
/// background thread.
pub(crate) fn load_whole(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: Arc<Scene>,
    library: Library,
) -> Result<Made, String> {
    let flat = GpuScene::new(device, queue, scene.clone()).map_err(|e| e.to_string())?;
    let mut solid = three::GpuScene::new(device, Arc::new(three::Scene::build(scene)), Arc::new(flat));
    let (came, coming) = channel();
    solid.load(device, library, move || _ = came.send(()));
    let mut made = Made::new(solid);
    let until = Instant::now() + PATIENCE;
    while !made.poll() {
        let left = until.saturating_duration_since(Instant::now());
        if coming.recv_timeout(left).is_err() {
            break;
        }
    }
    Ok(made)
}
