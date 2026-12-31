//! Numbers of pads, and the names of their nets.

use ecad_model::*;

use super::{
    Labels, PadName,
    letters::Word,
    writer::{HALO, Hand, Writer},
};
use crate::{
    board::{Scene, View, scene::Owner},
    flat::palette::Palette,
};

/// A pad in the picture: its middle, its shorter and longer side in pixels, and which way it is written on.
struct Room {
    at: [f32; 2],
    short: f32,
    long: f32,
    up: bool,
    /// The smallest and the largest height letters may have.
    least: f32,
    most: f32,
    /// Pixels round the letters, on copper of several colours.
    halo: f32,
}

impl Room {
    fn hand(&self, high: f32, colour: Palette) -> Hand {
        Hand {
            turn: if self.up { [0.0, -1.0] } else { [1.0, 0.0] },
            high,
            colour,
            halo: self.halo,
        }
    }

    /// A place below the middle, or to the right of it when the writing runs up.
    fn below(&self, by: f32) -> [f32; 2] {
        if self.up {
            [self.at[0] + by, self.at[1]]
        } else {
            [self.at[0], self.at[1] + by]
        }
    }
}

impl Labels {
    pub(super) fn write_pads(&self, scene: &Scene, view: &View, shown: &impl Fn(Owner) -> bool, writer: &mut Writer) {
        let copper: LayerSet = scene.board.copper().collect();
        let on_top = copper.contains(view.active) && view.shows(&scene.board, view.active);
        if !view.names || view.strengths.pads <= 0.0 || !on_top {
            return;
        }
        let theme = &view.theme;
        let own = theme.layers.get(view.active.0 as usize).copied().unwrap_or(theme.faint);
        let [letters_on_layer, letters_on_ring, letters_on_lit] =
            [own, theme.ring, theme.gold].map(|colour| theme.letters_on(colour));
        let via = theme.via_on(view.active, &scene.board);
        for p in &self.pads {
            let short = p.size[0].min(p.size[1]) * writer.scale;
            let least = 5.5 * writer.ratio;
            if short * 0.62 < least {
                break;
            }
            let at = writer.to_pixel(p.at);
            if !p.layers.contains(view.active) || !writer.sees(at, short) || !shown(p.of) {
                continue;
            }
            let room = Room {
                at,
                short,
                long: p.size[0].max(p.size[1]) * writer.scale,
                up: p.size[1] > p.size[0] * 1.15,
                least,
                most: 15.0 * writer.ratio,
                halo: 0.0,
            };
            let on = p.layers.0 & copper.0;
            // On several copper layers a pad has the colour of rings.
            let ring = p.hole > 0.0 || on & on.wrapping_sub(1) != 0;
            let (colour, has_halo) = match &view.light {
                Some(l) if !l.nets.contains(&NetId(p.net)) && !l.parts.contains(&p.of) => (Palette::Aside, false),
                Some(_) if ring => view.letters_on_net(p.net, letters_on_lit),
                _ if ring => view.letters_on_net(p.net, letters_on_ring),
                _ => view.letters_on_net(p.net, letters_on_layer),
            };
            // Those that can be read on the rings of vias need no halo there.
            let (colour, has_halo) = if p.has_vias && !has_halo && !theme.reads(colour, via) {
                (Palette::Ink, true)
            } else {
                (colour, has_halo)
            };
            let room = Room {
                halo: if has_halo { HALO * writer.ratio } else { 0.0 },
                ..room
            };
            if p.hole > 0.0 {
                self.write_drilled(p, &room, colour, writer);
            } else {
                self.write_flat(p, &room, colour, writer);
            }
        }
    }

    /// The number goes in the hole, and the name of the net on the ring below it.
    fn write_drilled(&self, p: &PadName, room: &Room, colour: Palette, writer: &mut Writer) {
        let (number, name) = (&self.words[p.number as usize], &self.words[p.net as usize]);
        let hole = p.hole * writer.scale;
        let high = (hole * 0.62).min(room.most).min(hole * 0.9 / number.width);
        if high >= room.least {
            writer.write(number, room.at, room.hand(high, Palette::Name));
        }
        let ring = (room.short - hole) / 2.0;
        let high = (ring * 0.62).min(room.long * 0.9 / name.width.max(1.0)).min(room.most);
        if p.net != 0 && !name.letters.is_empty() && high >= room.least {
            let at = room.below(room.short / 2.0 - ring / 2.0);
            writer.write(name, at, room.hand(high, colour));
        }
    }

    /// The number and the name of the net, on one line or on two, whichever is easier to read. The number alone where
    /// there is no room for both.
    fn write_flat(&self, p: &PadName, room: &Room, colour: Palette, writer: &mut Writer) {
        let (number, name) = (&self.words[p.number as usize], &self.words[p.net as usize]);
        let fits = |word: &Word, share: f32| {
            let wide = room.long * 0.88 / word.width.max(0.1);
            (room.short * share).min(room.most).min(wide)
        };
        let has_name = p.net != 0 && !name.letters.is_empty();
        let one = has_name.then(|| number.clone().then(&self.words[self.colon as usize]).then(name));
        let (along, below) = (one.as_ref().map_or(0.0, |one| fits(one, 0.62)), fits(name, 0.3));
        match one {
            Some(one) if along >= room.least && along >= below => {
                writer.write(&one, room.at, room.hand(along, colour));
            }
            Some(_) if below >= room.least => {
                let off = room.short * 0.2;
                // The name of a part can stand on its middle pad, and three lines there are hard to read.
                let is_free = writer.is_free(room.at, room.hand(below, colour));
                if is_free && writer.write(number, room.below(-off), room.hand(fits(number, 0.34), colour)) {
                    writer.write(name, room.below(off), room.hand(below, colour));
                }
            }
            _ => {
                let high = fits(number, 0.62);
                if high >= room.least {
                    writer.write(number, room.at, room.hand(high, colour));
                }
            }
        }
    }
}
