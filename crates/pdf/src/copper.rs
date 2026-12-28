//! The copper of one layer in the colours of its nets, with the names of nets, pins and parts on it, what isn't joined
//! yet, and a grid with its millimetres. It is for the assistant, which has to read places and nets off a picture.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use ecad_fab::{Copper, CopperKind, Drawn, Options, copper as copper_of, drawing, holes};
use ecad_model::{Board, Footprint, HAlign, LayerId, LayerKind, MM, Nm, Point, Rect, TextStyle, VAlign};
use ecad_nets::net_short;
use ecad_render::Colour;
use krilla::{
    Document,
    paint::{Fill, FillRule},
    surface::Surface,
};

use crate::{
    About,
    ink::{draw, fill},
    schematic::paper,
    shapes::{Place, Shape, drawn},
};

const BLACK: Colour = [0.0, 0.0, 0.0, 1.0];
const PAPER: Colour = [1.0, 1.0, 1.0, 1.0];
const EDGE: Colour = [0.85, 0.1, 0.1, 1.0];
const BODIES: Colour = [0.35, 0.35, 0.4, 0.7];
const GRID: Colour = [0.0, 0.0, 0.0, 0.16];
const OPEN: Colour = [0.9, 0.0, 0.75, 1.0];
/// The smallest letters that are drawn, in parts of the longer side of the picture, of which there are 2000 dots.
const SMALLEST: f64 = 11.0 / 2000.0;
/// The room at the left and the top for the figures of the grid, in the same parts.
const RULER: f64 = 56.0 / 2000.0;
/// About as many lines of the grid along the longer side.
const LINES: Nm = 16;

/// How copper is drawn.
pub struct CopperLook<'a> {
    pub layer: LayerId,
    /// The piece of the board that is shown.
    pub piece: Rect,
    /// The colours of nets by their whole names.
    pub colours: &'a HashMap<String, Colour>,
    /// That of all other nets.
    pub others: Colour,
    /// What still has to be joined, from one place to another.
    pub open: &'a [(Point, Point)],
    /// Boxes in colours over the copper, such as how warm it is. The nets lose theirs then.
    pub painted: &'a [(Colour, Vec<Rect>)],
    pub options: Options,
}

impl CopperLook<'_> {
    /// All of the picture: the piece with the ruler beside it.
    pub fn whole(&self) -> Rect {
        let ruler = (self.longer() * RULER) as Nm;
        Rect {
            min: Point::new(self.piece.min.x - ruler, self.piece.min.y - ruler),
            max: self.piece.max,
        }
    }

    /// From one line of the grid to the next.
    pub fn grid(&self) -> Nm {
        let steps = [1, 2, 5, 10, 20, 50].map(|step| step * MM);
        let fits = |step: &Nm| self.longer() as Nm / step <= LINES;
        steps.into_iter().find(fits).unwrap_or(100 * MM)
    }

    fn longer(&self) -> f64 {
        let Rect { min, max } = self.piece;
        (max.x - min.x).max(max.y - min.y) as f64
    }

    fn colour(&self, net: &str) -> Colour {
        self.colours.get(net).copied().unwrap_or(self.others)
    }
}

/// The PDF of one layer of copper, on a page of just the size of the picture.
pub fn copper(board: &Board, look: &CopperLook) -> Result<Vec<u8>, String> {
    let whole = look.whole();
    let size = (whole.max.x - whole.min.x, whole.max.y - whole.min.y);
    let settings = paper(size).ok_or("There's nothing to see there.")?;
    let mut document = Document::new();
    let mut page = document.start_page_with(settings);
    let artist = Artist {
        surface: page.surface(),
        place: Place {
            shift: [-whole.min.x as f64, -whole.min.y as f64],
            ..Place::SAME
        },
        smallest: look.longer() * SMALLEST,
    };
    artist.draw(board, look);
    page.finish();
    document.set_metadata(About::default().metadata());
    let made = document.finish();
    made.map_err(|error| format!("Couldn't draw the board: {error:?}."))
}

struct Artist<'a> {
    surface: Surface<'a>,
    place: Place,
    /// The height of the smallest letters.
    smallest: f64,
}

impl Artist<'_> {
    fn draw(mut self, board: &Board, look: &CopperLook) {
        let all = copper_of(board, look.layer, &look.options);
        // Areas are paler, so that the tracks and pads in them can be told.
        for (area, share) in [(true, 0.45), (false, 1.0)] {
            for one in all.iter().filter(|one| (one.kind == CopperKind::Area) == area) {
                let colour = mixed(look.colour(one.net), share);
                one.drawn.iter().for_each(|mark| self.mark(mark, colour));
            }
        }
        for (colour, boxes) in look.painted {
            let rings = boxes.iter().map(|part| ring(part.min, part.max)).collect();
            if let Some(Shape::Fill(path)) = drawn(&Drawn::Area(rings), &self.place) {
                // The boxes may lie over each other a little, which must not leave holes.
                let fill = Fill {
                    rule: FillRule::NonZero,
                    ..fill(*colour)
                };
                self.surface.set_stroke(None);
                self.surface.set_fill(Some(fill));
                self.surface.draw_path(&path);
            }
        }
        holes(board).iter().for_each(|hole| self.mark(hole, PAPER));
        self.layers(board, look);
        for &(start, end) in look.open {
            let width = (self.smallest / 4.0) as Nm;
            self.mark(&Drawn::Line { start, end, width }, OPEN);
        }
        self.names(&all);
        self.grid(look);
        self.surface.finish();
    }

    /// The bodies of the parts on the same side, and the edge of the board.
    fn layers(&mut self, board: &Board, look: &CopperLook) {
        let side = board.layers.get(look.layer.0 as usize).map(|layer| layer.side);
        let bodies = without_texts(board);
        for (at, layer) in board.layers.iter().enumerate().take(128) {
            let colour = match layer.kind {
                LayerKind::Edge => EDGE,
                LayerKind::Fab if Some(layer.side) == side => BODIES,
                _ => continue,
            };
            let marks = drawing(&bodies, LayerId(at as u8), &look.options);
            marks.iter().for_each(|(mark, _)| self.mark(mark, colour));
        }
    }

    /// The pin and net on each pad that has room for them, and the parts in the middle of their pads.
    fn names(&mut self, all: &[Copper]) {
        let mut parts: BTreeMap<&str, Rect> = BTreeMap::new();
        let mut pins: BTreeMap<(&str, &str), (Rect, &str)> = BTreeMap::new();
        for one in all {
            let CopperKind::Pad { part, number } = one.kind else {
                continue;
            };
            let pad = extent(&one.drawn);
            let round = parts.entry(part).or_insert(pad);
            *round = round.union(pad);
            // A pin with several pads has its name on the largest.
            let largest = pins.entry((part, number)).or_insert((pad, one.net));
            if size(pad) > size(largest.0) {
                *largest = (pad, one.net);
            }
        }
        for ((_, number), (pad, net)) in pins {
            let both = format!("{number} {}", net_short(net));
            let _ = self.on_pad(both.trim(), pad) || self.on_pad(number, pad);
        }
        for (part, pads) in parts {
            let size = (self.smallest * 1.7).min(1.6 * MM as f64);
            self.write(part, middle(pads), size, false, true);
        }
    }

    /// Writes in a pad along its longer side, if letters fit there that can still be read.
    fn on_pad(&mut self, words: &str, pad: Rect) -> bool {
        let (wide, high) = ((pad.max.x - pad.min.x) as f64, (pad.max.y - pad.min.y) as f64);
        let (long, short) = (wide.max(high), wide.min(high));
        let of_one = ecad_text::width(words, &style(1_000_000.0)) / 1e6;
        let size = (short * 0.6).min(long * 0.9 / of_one.max(0.1)).min(self.smallest * 1.6);
        let fits = size >= self.smallest && !words.is_empty();
        if fits {
            self.write(words, middle(pad), size, high > wide, false);
        }
        fits
    }

    /// Writes with the middle of the words at a place, with a white rim if it lies over other things.
    fn write(&mut self, words: &str, at: Point, size: f64, upright: bool, has_rim: bool) {
        let strokes = ecad_text::strokes(words, &style(size));
        let turned = |[x, y]: [f64; 2]| match upright {
            true => Point::new(at.x + y as Nm, at.y - x as Nm),
            false => Point::new(at.x + x as Nm, at.y + y as Nm),
        };
        for (width, colour) in [(size * 0.5, PAPER), (size * 0.13, BLACK)] {
            if colour == PAPER && !has_rim {
                continue;
            }
            for (from, to) in ecad_text::segments(&strokes) {
                let line = Drawn::Line {
                    start: turned(from),
                    end: turned(to),
                    width: width as Nm,
                };
                self.mark(&line, colour);
            }
        }
    }

    fn grid(&mut self, look: &CopperLook) {
        let (piece, whole, step) = (look.piece, look.whole(), look.grid());
        // What hangs over the piece must not run into the figures.
        let corner = |x, y| Point::new(x, y);
        for (min, max) in [
            (whole.min, corner(whole.max.x, piece.min.y)),
            (whole.min, corner(piece.min.x, whole.max.y)),
        ] {
            self.mark(&Drawn::Area(vec![ring(min, max)]), PAPER);
        }
        let width = (self.smallest / 9.0) as Nm;
        let on = |from: Nm, to: Nm| (from.div_euclid(step) + 1..=to.div_euclid(step)).map(move |n| n * step);
        let figure = |at: Nm| (at / MM).to_string();
        for x in on(piece.min.x, piece.max.x) {
            let (start, end) = (corner(x, piece.min.y), corner(x, piece.max.y));
            self.mark(&Drawn::Line { start, end, width }, GRID);
            let at = corner(x, (piece.min.y + whole.min.y) / 2);
            self.write(&figure(x), at, self.smallest * 1.3, false, false);
        }
        for y in on(piece.min.y, piece.max.y) {
            let (start, end) = (corner(piece.min.x, y), corner(piece.max.x, y));
            self.mark(&Drawn::Line { start, end, width }, GRID);
            let at = corner((piece.min.x + whole.min.x) / 2, y);
            self.write(&figure(y), at, self.smallest * 1.3, false, false);
        }
    }

    fn mark(&mut self, mark: &Drawn, colour: Colour) {
        if let Some(shape) = drawn(mark, &self.place) {
            draw(&mut self.surface, &shape, colour);
        }
    }
}

/// A colour with white mixed in, of which `share` stays.
fn mixed([r, g, b, a]: Colour, share: f32) -> Colour {
    let mix = |c: f32| 1.0 - (1.0 - c) * share;
    [mix(r), mix(g), mix(b), a]
}

fn ring(min: Point, max: Point) -> Vec<Point> {
    vec![min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)]
}

fn middle(of: Rect) -> Point {
    Point::new((of.min.x + of.max.x) / 2, (of.min.y + of.max.y) / 2)
}

fn size(of: Rect) -> f64 {
    (of.max.x - of.min.x) as f64 * (of.max.y - of.min.y) as f64
}

/// The board with nothing written by its parts, whose names are drawn larger.
fn without_texts(board: &Board) -> Board {
    let part = |part: &Arc<Footprint>| {
        let mut part = Footprint::clone(part);
        part.texts.clear();
        part.properties.iter_mut().for_each(|property| property.text = None);
        Arc::new(part)
    };
    Board {
        footprints: Arc::new(board.footprints.iter().map(part).collect()),
        texts: Default::default(),
        ..board.clone()
    }
}

fn extent(marks: &[Drawn]) -> Rect {
    let points = marks.iter().flat_map(|mark| match mark {
        Drawn::Line { start, end, .. } => vec![*start, *end],
        Drawn::Arc { arc, .. } => vec![arc.start, arc.mid, arc.end],
        Drawn::Area(rings) => rings.concat(),
    });
    Rect::around(points)
}

fn style(size: f64) -> TextStyle {
    TextStyle {
        size: (size as Nm, size as Nm),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Centre,
        v: VAlign::Middle,
        face: None,
    }
}
