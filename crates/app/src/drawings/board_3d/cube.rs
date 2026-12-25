//! The cube in the corner that shows which way the board faces, and turns it when clicked.

use std::f64::consts::PI;

use ecad_render::three::{Camera, Face};
use gpui::{
    Bounds, Context, Hsla, IntoElement, MouseButton, ParentElement, Path, PathBuilder, Pixels, Role, Styled, Window,
    canvas, div, point, prelude::*, px,
};

use crate::{theme::Theme as Colours, workspace::Workspace};

/// The cube's side in interface pixels, and the room round it for when it stands on a corner.
const CUBE: f32 = 58.;
const ROOM: f32 = 24.;

/// One side of the cube, as it is drawn now.
pub(crate) struct CubeSide {
    pub(super) face: Face,
    pub(super) edge: Vec<gpui::Point<Pixels>>,
    /// The outlines of its name.
    pub(super) name: Vec<Path>,
}

pub(super) const FACES: [(Face, &str); 6] = [
    (Face::Top, "Top"),
    (Face::Bottom, "Bottom"),
    (Face::Front, "Front"),
    (Face::Back, "Back"),
    (Face::Left, "Left"),
    (Face::Right, "Right"),
];

impl Workspace {
    /// A cube that turns with the board. A click on a side turns the board to it.
    pub(super) fn board_3d_cube(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, t) = (cx.entity(), self.theme.clone());
        let solid = self.board_3d.canvas.clone();
        div()
            .id("cube")
            .role(Role::Group)
            .aria_label("Turn the board")
            .absolute()
            // Below the bar of the drawing.
            .top(px(66. - ROOM))
            .right(px(26. - ROOM))
            .size(px(CUBE + 2. * ROOM))
            .child(
                canvas(
                    |b, window, _| window.insert_hitbox(b, gpui::HitboxBehavior::Normal),
                    move |b, hit, window, cx| {
                        // Read here, as the drawing under it has just moved on.
                        let sides = cube(&solid.read(cx).drawer().eye.camera, b);
                        let over = |p| sides.iter().rev().find(|s| inside(&s.edge, p)).map(|s| s.face);
                        let on = over(window.mouse_position()).filter(|_| hit.is_hovered(window));
                        if on.is_some() {
                            window.set_cursor_style(gpui::CursorStyle::PointingHand, &hit);
                        }
                        for s in &sides {
                            paint_side(s, on == Some(s.face), &t, window);
                        }
                        let at = sides.into_iter().map(|s| (s.face, s.edge)).collect::<Vec<_>>();
                        window.on_mouse_event(move |e: &gpui::MouseDownEvent, phase, window, cx| {
                            if !phase.bubble() || e.button != MouseButton::Left || !hit.is_hovered(window) {
                                return;
                            }
                            if let Some((face, _)) = at.iter().rev().find(|s| inside(&s.1, e.position)) {
                                view.update(cx, |this, cx| this.update_board_3d(cx, |s| s.eye.face_on(*face)));
                                cx.stop_propagation();
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

/// The sides of the cube that can be seen.
pub(crate) fn cube(camera: &Camera, area: Bounds<Pixels>) -> Vec<CubeSide> {
    let eye = camera.axes();
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let half = f64::from(CUBE) / 2.;
    /// How far the viewer is, in the same pixels.
    const AWAY: f64 = 420.;
    let list = FACES.iter().filter_map(|&(face, name)| {
        let mut to = *camera;
        let [azimuth, tilt] = face.angles();
        to.look(azimuth, tilt, [0.; 3]);
        let [right, up, out] = to.axes();
        // A side is seen when the viewer is in front of it.
        if dot(out, eye[2]) * AWAY <= half {
            return None;
        }
        let place = |x: f64, y: f64| {
            let p = [0, 1, 2].map(|i| right[i] * x + up[i] * y + out[i] * half);
            let k = AWAY / (AWAY - dot(p, eye[2]));
            area.center() + point(px((dot(p, eye[0]) * k) as f32), px((-dot(p, eye[1]) * k) as f32))
        };
        let (r, flat) = (9., half - 9.);
        let edge = (0..24).map(|i| {
            let (corner, step) = (i / 6, i % 6);
            let a = PI / 2. * (corner as f64 + step as f64 / 5.);
            let [cx, cy] = [[1., 1.], [-1., 1.], [-1., -1.], [1., -1.]][corner];
            place(cx * flat + r * a.cos(), cy * flat + r * a.sin())
        });
        Some(CubeSide {
            face,
            edge: edge.collect(),
            name: letters(name, place),
        })
    });
    list.collect()
}

pub(crate) fn inside(edge: &[gpui::Point<Pixels>], p: gpui::Point<Pixels>) -> bool {
    let last = edge.iter().cycle().skip(edge.len().saturating_sub(1));
    last.zip(edge)
        .filter(|(a, b)| (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * ((p.y - a.y) / (b.y - a.y)))
        .count()
        % 2
        == 1
}

fn paint_side(s: &CubeSide, over: bool, t: &Colours, window: &mut Window) {
    let outline = |mut path: PathBuilder| {
        path.add_polygon(&s.edge, true);
        path.build().ok()
    };
    let fill: Hsla = if over { t.raised } else { t.float.opacity(0.9) };
    if let Some(p) = outline(PathBuilder::fill()) {
        window.paint_path(p, fill);
    }
    if let Some(p) = outline(PathBuilder::stroke(px(1.))) {
        window.paint_path(p, t.line);
    }
    for p in &s.name {
        window.paint_path(p.clone(), if over { t.ink } else { t.ink2 });
    }
}

/// The outlines of a word in the middle of a side, as text on screen cannot be tilted.
fn letters(word: &str, place: impl Fn(f64, f64) -> gpui::Point<Pixels>) -> Vec<Path> {
    const SIZE: f64 = 11.5;
    let Ok(font) = ttf_parser::Face::parse(crate::fonts::MEDIUM, 0) else {
        return vec![];
    };
    let scale = SIZE / f64::from(font.units_per_em());
    let ids: Vec<_> = word.chars().filter_map(|c| font.glyph_index(c)).collect();
    let wide = |g: &ttf_parser::GlyphId| f64::from(font.glyph_hor_advance(*g).unwrap_or(0)) * scale;
    let mut x = -ids.iter().map(wide).sum::<f64>() / 2.;
    // Small letters stand a little below the middle, so that the word looks centred.
    let y = -f64::from(font.capital_height().unwrap_or(0)) * scale / 2.;
    let mut out = vec![];
    for g in &ids {
        let mut pen = Pen {
            path: PathBuilder::fill(),
            place: |u: f32, v: f32| place(x + f64::from(u) * scale, y + f64::from(v) * scale),
        };
        font.outline_glyph(*g, &mut pen);
        out.extend(pen.path.build().ok());
        x += wide(g);
    }
    out
}

/// Takes the outline of a letter from the font and lays it on a side of the cube.
struct Pen<F> {
    path: PathBuilder,
    place: F,
}

impl<F: Fn(f32, f32) -> gpui::Point<Pixels>> ttf_parser::OutlineBuilder for Pen<F> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to((self.place)(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to((self.place)(x, y));
    }

    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path.curve_to((self.place)(x, y), (self.place)(a, b));
    }

    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path
            .cubic_bezier_to((self.place)(x, y), (self.place)(a, b), (self.place)(c, d));
    }

    fn close(&mut self) {
        self.path.close();
    }
}
