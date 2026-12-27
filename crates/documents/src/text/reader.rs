//! The letters of a page with their places. A page that asks for too much work is left here, before it is ever drawn.

use std::{
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use hayro::{
    hayro_interpret::{
        BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache,
        InterpreterSettings, SoftMask, TransformExt,
        font::{Glyph, GlyphRun, PositionedGlyph},
        hayro_cmap::BfString,
        interpret_page,
    },
    hayro_syntax::page::Page as PdfPage,
    kurbo::{Affine, BezPath, Point, Rect},
};

use super::{Letter, plain};

/// The longest that one page may take.
const MOST_TIME: Duration = Duration::from_secs(5);
/// The most letters and corners of lines on a page. The largest seen on real pages is below a tenth of it.
const MOST_WORK: usize = 5_000_000;
/// The most letters that are kept, which take more memory than those that are only passed.
const MOST_LETTERS: usize = 200_000;
/// The height of a letter in the units its place is given in.
const EM: f64 = 1000.0;

/// What a page holds.
#[derive(Debug, Default)]
pub(crate) struct Page {
    /// By the direction they are read in: to the right, up, to the left and down. Each is turned to read to the right.
    pub letters: [Vec<Letter>; 4],
    /// How many letters it has.
    pub count: usize,
    pub images: usize,
    /// Letters that no reader can name, as their font doesn't say what they are.
    pub nameless: usize,
}

/// Why a page wasn't read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gone {
    TooMuch,
    Stopped,
    Failed,
}

/// Reads one page.
pub(crate) fn read<'a>(page: &PdfPage<'a>, cache: &InterpreterCache<'a>, stop: &AtomicBool) -> Result<Page, Gone> {
    let (width, height) = page.render_dimensions();
    let area = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
    let settings = InterpreterSettings::default();
    let start = page.initial_transform(true).to_kurbo();
    let mut context = Context::new(start, area, cache, page.xref(), settings);
    let mut reader = Reader {
        area,
        shown: Page::default(),
        hidden: Page::default(),
        work: 0,
        end: Instant::now() + MOST_TIME,
        stop,
    };
    let read = catch_unwind(AssertUnwindSafe(|| interpret_page(page, &mut context, &mut reader)));
    match read {
        Ok(()) => Ok(reader.page()),
        Err(why) => Err(why.downcast_ref::<Gone>().copied().unwrap_or(Gone::Failed)),
    }
}

struct Reader<'s> {
    area: Rect,
    shown: Page,
    /// Letters that are there but not drawn. A scanned page has them where a program has recognised its words.
    hidden: Page,
    work: usize,
    end: Instant,
    stop: &'s AtomicBool,
}

impl Reader<'_> {
    fn page(self) -> Page {
        let is_blank = self.shown.letters.iter().all(Vec::is_empty);
        let images = self.shown.images;
        let page = if is_blank { self.hidden } else { self.shown };
        Page { images, ..page }
    }

    /// Counts work, and leaves the page when it is too much. The interpreter has no other way out, and this one
    /// doesn't count as a fault of the program.
    fn count(&mut self, work: usize) {
        self.work += work;
        if self.work > MOST_WORK || Instant::now() > self.end {
            resume_unwind(Box::new(Gone::TooMuch));
        }
        if self.stop.load(Ordering::Relaxed) {
            resume_unwind(Box::new(Gone::Stopped));
        }
    }

    fn take(&mut self, glyph: &PositionedGlyph<'_>, props: &DrawProps<'_>, is_hidden: bool) {
        let place = props.transform * glyph.transform();
        let page = if is_hidden { &mut self.hidden } else { &mut self.shown };
        let mut text = String::new();
        match glyph.as_unicode() {
            Some(BfString::Char(c)) => plain(c, &mut text),
            Some(BfString::String(all)) => all.chars().for_each(|c| plain(c, &mut text)),
            None => {
                page.nameless += 1;
                text.push('�');
            }
        }
        if text.is_empty() || !self.area.contains(place * Point::ZERO) {
            return;
        }
        let advance = match &**glyph {
            Glyph::Outline(outline) => outline.advance_width(),
            Glyph::Type3(drawn) => drawn.advance_width(),
        };
        page.count += 1;
        if page.count > MOST_LETTERS {
            resume_unwind(Box::new(Gone::TooMuch));
        }
        if let Some((direction, letter)) = turned(place, f64::from(advance.unwrap_or(500.0)), text) {
            page.letters[direction].push(letter);
        }
    }
}

/// A letter turned so that it reads to the right, with the direction it had.
fn turned(place: Affine, advance: f64, text: String) -> Option<(usize, Letter)> {
    let start = place * Point::ZERO;
    let end = place * Point::new(advance, 0.0);
    let along = place * Point::new(EM, 0.0) - start;
    let size = (place * Point::new(0.0, EM) - start).hypot();
    if !(size.is_finite() && size > 0.1 && end.is_finite()) {
        return None;
    }
    let direction = match along {
        a if a.x.abs() >= a.y.abs() && a.x >= 0.0 => 0,
        a if a.x.abs() >= a.y.abs() => 2,
        // Down is positive, so this one reads upwards.
        a if a.y < 0.0 => 1,
        _ => 3,
    };
    let turn = |p: Point| match direction {
        0 => (p.x, p.y),
        1 => (-p.y, p.x),
        2 => (-p.x, -p.y),
        _ => (p.y, -p.x),
    };
    let ((left, base), (right, _)) = (turn(start), turn(end));
    let right = right.max(left);
    let letter = Letter {
        text,
        left,
        right,
        base,
        size,
    };
    Some((direction, letter))
}

impl<'a> Device<'a> for Reader<'_> {
    fn draw_path(&mut self, path: &BezPath, _: DrawProps<'a>, _: &DrawMode) {
        self.count(path.elements().len());
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        self.count(clip.path.elements().len());
    }

    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {
        self.count(1);
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, how: &DrawMode) {
        self.count(run.glyphs().len());
        let is_hidden = matches!(how, DrawMode::Invisible);
        for glyph in run.glyphs() {
            self.take(glyph, &props, is_hidden);
        }
    }

    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {
        self.count(1);
        self.shown.images += 1;
    }

    fn pop_clip(&mut self) {
        self.count(1);
    }

    fn pop_transparency_group(&mut self) {}
}
