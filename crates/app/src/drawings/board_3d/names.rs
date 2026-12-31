//! The names of parts in 3D, which float over them and face the viewer.
//!
//! The same parts show their names as in the flat drawing. A name is left out where it would be larger than its part,
//! run into another one, or lie behind a part that stands in front.

use std::{collections::BTreeSet, sync::Arc};

use ecad_model::{Footprint, LayerId, Side};
use ecad_render::{
    Item, LayerMode,
    three::{Camera, GpuScene, Volume},
};
use gpui::{IntoElement, Styled, canvas, point, px};

use crate::{
    drawings::board_3d::{Board3dDraw, draw::Look3d, eye::Eye3d},
    widgets::write,
    workspace::Workspace,
};

/// The largest and smallest letters, in interface pixels.
const LETTERS: [f64; 2] = [14., 8.5];
/// How wide a letter is as a share of its size, taken a little large.
const WIDE: f64 = 0.56;
/// The capitals of a printed name can be read from this many interface pixels on.
const READ: f64 = 7.;
/// Parts that touch do not hide each other's names, in nanometres.
const TOUCHES: f64 = 2e4;

/// A part that can have its name over it.
pub(super) struct Named {
    pub name: Arc<str>,
    pub uuid: Arc<str>,
    pub side: Side,
    /// It is not marked "Do not place".
    pub placed: bool,
    /// The room it takes up, which is flat on the board without a model.
    pub room: Volume,
    /// Where its name is printed on the board, and how high in nanometres.
    pub printed: Option<(LayerId, f64)>,
}

/// A name to write, with its middle in interface pixels from the canvas's corner.
#[derive(Debug)]
pub(super) struct NameAt {
    pub name: Arc<str>,
    pub middle: [f64; 2],
    pub size: f64,
}

/// The parts of a board that have a name, largest first. All models have to be there.
pub(super) fn names_of(solid: &GpuScene) -> Vec<Named> {
    let board = &solid.scene.flat.board;
    let rooms = solid.boxes().into_iter();
    let parts = board.footprints.iter().zip(rooms).enumerate();
    let mut out: Vec<Named> = parts
        .filter(|(_, (part, _))| !part.pads.is_empty() && !part.reference().is_empty())
        .filter_map(|(i, (part, room))| {
            let flat = || {
                let area = Item::Footprint(i as u32).bounds(board);
                let z = solid.scene.faces()[usize::from(part.side == Side::Bottom)];
                (!area.is_empty()).then_some(Volume {
                    min: [area.min.x as f64, area.min.y as f64, z],
                    max: [area.max.x as f64, area.max.y as f64, z],
                })
            };
            Some(Named {
                name: part.reference().into(),
                uuid: part.uuid.clone(),
                side: part.side,
                placed: !part.flags.do_not_fit,
                room: room.or_else(flat)?,
                printed: printed(part),
            })
        })
        .collect();
    let area = |r: &Volume| (r.max[0] - r.min[0]) * (r.max[1] - r.min[1]);
    out.sort_by(|a, b| area(&b.room).total_cmp(&area(&a.room)));
    out
}

fn printed(part: &Footprint) -> Option<(LayerId, f64)> {
    let field = part.properties.iter().find(|p| &*p.name == "Reference")?;
    let text = field.text.as_ref().filter(|t| t.visible)?;
    Some((text.layer, text.style.size.1 as f64))
}

/// Which names show from here, and where.
pub(super) fn names_in_view(names: &[Named], unnamed: &BTreeSet<Arc<str>>, look: &Look3d, eye: &Eye3d) -> Vec<NameAt> {
    // Parts do not show with one layer alone.
    if look.mode == LayerMode::Only {
        return vec![];
    }
    let camera = &eye.camera;
    let upright = camera.axes()[2][2];
    let near = if upright < 0. { Side::Bottom } else { Side::Top };
    let stands = |n: &Named| look.parts && (n.placed || look.not_placed);
    let cut_off = |p: [f64; 3]| {
        look.cut
            .is_some_and(|c| camera.nearer(c.axis) * (p[c.axis as usize] - c.at as f64) > 0.)
    };
    let mut out: Vec<NameAt> = vec![];
    for (i, n) in names.iter().enumerate() {
        if n.side != near || unnamed.contains(&n.uuid) {
            continue;
        }
        let place = over(n, stands(n), eye);
        if cut_off(place) {
            continue;
        }
        let read = |(layer, high): (LayerId, f64)| {
            let high = high * camera.scale_at(place, eye.size) * upright.abs() / eye.ratio;
            look.visible.contains(layer) && high > READ
        };
        if n.printed.is_some_and(read) {
            continue;
        }
        let Some(at) = written(n, place, eye).filter(|at| out.iter().all(|o| !meet(o, at))) else {
            continue;
        };
        // Parts that are not placed can be seen through.
        let mut others = names.iter().enumerate();
        if !others.any(|(k, o)| k != i && look.parts && o.placed && hides(&lifted(o, eye), place, camera, eye.size)) {
            out.push(at);
        }
    }
    out
}

/// The middle of the top of a part, or of its place on the board while its body does not show.
fn over(n: &Named, stands: bool, eye: &Eye3d) -> [f64; 3] {
    let room = lifted(n, eye);
    let middle = [0, 1].map(|i| (room.min[i] + room.max[i]) / 2.);
    let z = match (stands, n.side) {
        (true, Side::Bottom) => room.min[2],
        (true, _) => room.max[2],
        (false, Side::Bottom) => eye.faces[1] - eye.reach,
        (false, _) => eye.faces[0] + eye.reach,
    };
    [middle[0], middle[1], z]
}

/// The room a part takes up, which goes along with the outer layer when the layers are apart.
fn lifted(n: &Named, eye: &Eye3d) -> Volume {
    let by = if n.side == Side::Bottom { -eye.reach } else { eye.reach };
    let mut room = n.room;
    (room.min[2], room.max[2]) = (room.min[2] + by, room.max[2] + by);
    room
}

/// A name in letters that fit its part, if they can be read and are in the picture.
fn written(n: &Named, place: [f64; 3], eye: &Eye3d) -> Option<NameAt> {
    let pixel = |p| Some(eye.camera.to_pixel(p, eye.size)?.map(|v| v / eye.ratio));
    let middle = pixel(place)?;
    let [mut low, mut high] = [middle; 2];
    for corner in n.room.corners() {
        let p = pixel([corner[0], corner[1], place[2]])?;
        low = [0, 1].map(|i| low[i].min(p[i]));
        high = [0, 1].map(|i| high[i].max(p[i]));
    }
    let long = (high[0] - low[0]).max(high[1] - low[1]);
    let size = (long / (WIDE * n.name.chars().count() as f64)).min(LETTERS[0]);
    let inside = (0..2).all(|i| (0. ..f64::from(eye.size[i]) / eye.ratio).contains(&middle[i]));
    (size >= LETTERS[1] && inside).then(|| NameAt {
        name: n.name.clone(),
        middle,
        size,
    })
}

/// Whether two names run into each other.
fn meet(a: &NameAt, b: &NameAt) -> bool {
    let half = |n: &NameAt| [WIDE * n.name.chars().count() as f64 * n.size / 2. + 1., n.size / 2.];
    let (one, other) = (half(a), half(b));
    (0..2).all(|i| (a.middle[i] - b.middle[i]).abs() < one[i] + other[i])
}

/// Whether a box is between a place and the viewer.
fn hides(room: &Volume, place: [f64; 3], camera: &Camera, size: [u32; 2]) -> bool {
    let Some(pixel) = camera.to_pixel(place, size) else {
        return false;
    };
    let (from, way) = camera.ray(pixel, size);
    let far: f64 = (0..3).map(|i| (place[i] - from[i]) * way[i]).sum();
    let (mut enters, mut leaves) = (0_f64, far - TOUCHES);
    for i in 0..3 {
        if way[i].abs() < 1e-12 {
            if !(room.min[i]..=room.max[i]).contains(&from[i]) {
                return false;
            }
            continue;
        }
        let ends = [room.min[i], room.max[i]].map(|v| (v - from[i]) / way[i]);
        enters = enters.max(ends[0].min(ends[1]));
        leaves = leaves.min(ends[0].max(ends[1]));
    }
    enters < leaves
}

impl Board3dDraw {
    fn names(&self, unnamed: &BTreeSet<Arc<str>>) -> Vec<NameAt> {
        let names = self.loaded.here().map_or(&[][..], |made| &made.names);
        names_in_view(names, unnamed, &self.look, &self.eye)
    }
}

impl Workspace {
    /// The names of parts over the board in 3D, if the board shows them.
    pub(super) fn board_3d_names(&self) -> Option<impl IntoElement + use<>> {
        if !self.board_shows.extras.contains("refs") {
            return None;
        }
        let (solid, unnamed) = (self.board_3d.canvas.clone(), self.part_names.unnamed());
        let names = canvas(
            |_, _, _| {},
            move |area, _, window, cx| {
                // Read here, as the drawing under it has just moved on.
                let drawer = solid.read(cx).drawer();
                let names = drawer.names(&unnamed);
                // Beside a lit net or results the parts fade, and their names with them.
                let faded = drawer.light.is_some() || drawer.painting.is_some() || drawer.veils.is_some();
                let strength = if faded { 0.45 } else { 1. };
                let (ink, edge) = (gpui::white().opacity(strength), gpui::black().opacity(0.75 * strength));
                for n in names {
                    let middle = area.origin + point(px(n.middle[0] as f32), px(n.middle[1] as f32));
                    // White on a dark edge can be read on any part and any mask.
                    for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                        write(&n.name, middle + point(px(x), px(y)), n.size as f32, edge, window, cx);
                    }
                    write(&n.name, middle, n.size as f32, ink, window, cx);
                }
            },
        );
        Some(names.absolute().inset_0())
    }
}
