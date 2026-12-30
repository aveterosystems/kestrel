//! The numbers a picture of a board is drawn with.

use ecad_model::*;

use super::{Renderer, frame::Frame, shading::numbers};
use crate::{
    board::{
        LayerMode, RAMP, Scene, View,
        layers::{copper_mask, is_copper},
    },
    colour::{Colour, quieter, towards, weaker},
    flat::{
        globals::Globals,
        net_colours::pattern,
        palette::{BOARD, LAYERS, LIT, PALETTE, Palette, THROUGH, VIAS},
    },
};

/// How much is left of the marks of findings while something else is lit or selected.
const BESIDE_CHOSEN: f32 = 0.14;

/// How strongly lit areas show on layers other than the active one.
const LIT_AREAS: f32 = 0.16;

/// How much of their colour dimmed layers keep.
const FAR_COLOUR: f32 = 0.55;

/// How much of their width printed lines keep from afar.
const PRINTED: f32 = 0.65;

/// How strongly the drawing of a part shows that is not placed.
const UNPLACED: f32 = 0.35;

impl Renderer {
    /// For everything that is neither lit nor painted.
    pub(super) fn globals(&self, scene: &Scene, view: &View, size: [u32; 2], frame: &Frame) -> Globals {
        let s = &view.strengths;
        let seen = Globals::seen(&view.camera, scene.origin, size, view.pixel_ratio);
        let mut layers = [[0.0; 4]; LAYERS];
        let shares = frame
            .base_shares
            .iter()
            .map(|s| frame.base[s.places.clone()].iter().enumerate());
        for (i, (l, _)) in shares.flatten() {
            let least = match scene.board.layers.get(*l).map(|layer| layer.kind) {
                Some(LayerKind::Edge) => 0.75 * view.pixel_ratio,
                Some(LayerKind::Silk) if !view.exact => -PRINTED,
                _ => 0.0,
            };
            layers[*l] = [(i % 4) as f32, self.levels[*l][0], self.levels[*l][1], least];
        }
        let mut palette = self.stepped_back(&scene.board, view, frame.front);
        for (place, colour) in self.ratsnest_colours(view, frame.front) {
            palette[place as usize] = colour;
        }
        for (place, side) in [(Palette::CrossTop, Side::Top), (Palette::CrossBottom, Side::Bottom)] {
            let beside = 1.0 - 0.8 * self.back(view, frame.front);
            palette[place as usize] = weaker(view.theme.ink, self.strength_of(&scene.board, side) * beside);
        }
        let t = &view.theme;
        let beside = 1.0 - (1.0 - BESIDE_CHOSEN) * self.chosen_by;
        let colours = [t.ground, t.error, t.warning];
        let flags = self
            .flagged
            .colours(colours, &scene.outline, &view.camera, view.pixel_ratio, beside);
        for (place, colour) in flags {
            palette[place as usize] = colour;
        }
        Globals {
            flip: seen.flip * view.width,
            // Rounded places can be a few nanometres off a straight edge.
            inset: 0.5 + 24.0 * seen.scale,
            shown: frame.shown,
            active_mask: copper_mask(&scene.board, [view.active].into_iter().collect()),
            others: view.others(),
            halo: 1.2 * view.pixel_ratio,
            classes: [
                s.tracks,
                s.pads,
                s.vias,
                1.0,
                1.0,
                s.outlines,
                openings(&scene.board, view),
                UNPLACED,
            ],
            layers,
            palette,
            shade: numbers(view),
            look: [f32::from(u8::from(!view.exact)), 0.0, 0.0, 0.0],
            pattern: view
                .on_copper()
                .map_or([0.0; 4], |own| pattern(own, &view.camera, view.pixel_ratio)),
            ramp: view.painting.as_ref().map_or(RAMP, |p| p.ramp),
            ..seen
        }
    }

    /// The colours of a view, with all copper and printing nearer to the bare board while something is picked out.
    fn stepped_back(&self, board: &Board, view: &View, front: f32) -> [Colour; PALETTE] {
        let mut palette = palette(board, view);
        for far in board.copper().filter(|&l| l != view.active) {
            let own = &mut palette[far.0 as usize];
            *own = match view.mode {
                LayerMode::Dim(_) => quieter(*own, FAR_COLOUR + (1.0 - FAR_COLOUR) * view.nearer()),
                LayerMode::Grey(_) => quieter(*own, 0.0),
                LayerMode::Mono(_) => view.theme.tone,
                LayerMode::All | LayerMode::Only => *own,
            };
        }
        let (by, kept) = (self.back(view, front), 1.0 - self.greyed(view, front));
        let printed = (0..THROUGH).chain([
            THROUGH,
            VIAS,
            Palette::Faint as usize,
            Palette::ViaRim as usize,
            Palette::ViaHole as usize,
        ]);
        for place in printed {
            palette[place] = towards(quieter(palette[place], kept), view.theme.board, by);
        }
        palette[Palette::Name as usize] = weaker(view.theme.ink, 1.0 - 0.8 * by);
        palette
    }

    /// How strongly the layers of one side show at most, but for those that are of the whole board.
    fn strength_of(&self, board: &Board, side: Side) -> f32 {
        let layers = board.layers.iter().zip(&self.levels);
        let whole = |kind| matches!(kind, LayerKind::Edge | LayerKind::Margin | LayerKind::User);
        let own = layers.filter(|(layer, _)| layer.side == side && !whole(layer.kind));
        own.map(|(_, level)| level[0]).fold(0.0, f32::max)
    }

    /// The same for something whose own middle is elsewhere.
    pub(super) fn moved(&self, base: &Globals, view: &View, origin: Point, size: [u32; 2]) -> Globals {
        let seen = Globals::seen(&view.camera, origin, size, view.pixel_ratio);
        Globals {
            centre: seen.centre,
            part: seen.part,
            ..*base
        }
    }

    /// For the lit copper and for marks in progress, which keep their colours.
    pub(super) fn lit_globals(&self, base: &Globals, board: &Board, view: &View, frame: &Frame) -> Globals {
        let mut g = *base;
        g.front = frame.front;
        g.palette = palette(board, view);
        g.classes = [1.0; 8];
        g.layers = [[0.0; 4]; LAYERS];
        let field = self.light.as_ref().and_then(|l| l.light.field.as_ref());
        let place = |l: usize| field.and_then(|f| f.layers.iter().position(|k| k.0 as usize == l));
        let active = view.active.0 as usize;
        let others = field.map_or(0, |f| f.layers.iter().filter(|l| l.0 as usize != active).count());
        // Planes of one net lie over each other, and together they would bury its tracks.
        let beside = LIT_AREAS / (others.max(1) as f32).sqrt();
        let places = frame
            .lit_shares
            .iter()
            .flat_map(|s| s.places.clone().map(|i| i - s.places.start));
        // The first place is that of the glow.
        for (i, &l) in places.skip(1).zip(&frame.lit) {
            let area = if l == active { 0.42 } else { beside };
            g.layers[l] = [(i % 4) as f32, 1.0, area, place(l).unwrap_or(0) as f32];
        }
        if let Some(f) = field {
            let square = f.square as f64;
            let from = |centre: f64, min: Nm| ((centre - min as f64) / square) as f32;
            g.field_scale = (1.0 / (view.camera.scale * square)) as f32;
            g.field_from = [
                from(view.camera.centre[0], f.min.x),
                from(view.camera.centre[1], f.min.y),
            ];
        }
        g
    }
}

/// How strongly openings in the mask show inside their edge, unless their layer is the active one.
fn openings(board: &Board, view: &View) -> f32 {
    let active = board.layers.get(view.active.0 as usize);
    if active.is_some_and(|l| l.kind == LayerKind::Mask) {
        1.0
    } else {
        0.16
    }
}

/// The colours of a view, by their place in the palette.
pub(super) fn palette(board: &Board, view: &View) -> [Colour; PALETTE] {
    let t = &view.theme;
    let in_front = t.layers.get(view.active.0 as usize).copied();
    let own = in_front.filter(|_| is_copper(board, view.active));
    let mut out = [t.faint; PALETTE];
    for (to, from) in out.iter_mut().zip(t.layers.iter().take(THROUGH)) {
        *to = *from;
    }
    for (place, colour) in [
        (THROUGH, t.ring),
        (VIAS, own.unwrap_or(t.via)),
        (BOARD, t.board),
        (LIT, t.gold),
        (Palette::Hole as usize, t.hole),
        (Palette::ViaRim as usize, t.via_rim),
        (Palette::ViaHole as usize, t.via_hole),
        (Palette::ViaName as usize, t.via_name),
        (Palette::Ink as usize, t.ink),
        (Palette::Ground as usize, t.ground),
        (Palette::Gold as usize, t.gold),
        (Palette::Error as usize, t.error),
        (Palette::Added as usize, t.added),
        (Palette::Changed as usize, t.warning),
        (Palette::Action as usize, t.action),
        (Palette::ActionFaint as usize, weaker(t.action, 0.1)),
        (Palette::DarkLetters as usize, t.letters[0]),
        (Palette::LightLetters as usize, t.letters[1]),
        (Palette::Name as usize, t.ink),
        (Palette::Aside as usize, weaker(t.ink, 0.4)),
        (Palette::Halo as usize, t.ground),
        (Palette::FlagGlow as usize, weaker(t.error, 0.25)),
    ] {
        out[place] = colour;
    }
    out
}
