//! A page, or a part of it, as a PNG.
//!
//! Models since Claude 4.7 see up to 2576 dots along the longer side and 4784 patches of 28 × 28 dots, older ones 1568
//! of both. What is larger is shrunk
//! (<https://platform.claude.com/docs/en/build-with-claude/vision>, read on 2026-12-27). A page at 2000 dots costs
//! about 3700 tokens, and its smallest print can be read. For more, there are parts of a page.

use hayro::{
    RenderCache, RenderSettings,
    hayro_interpret::{InterpreterSettings, TransformExt},
    hayro_syntax::page::Page,
    kurbo::Affine,
    render_into,
    vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit, color::palette::css::WHITE},
};

/// The most dots along the longer side.
pub(crate) const LONGEST: u16 = 2000;
const PATCH: f64 = 28.0;
const MOST_PATCHES: f64 = 4784.0;
/// Bedrock takes 5 MB in Base64, which makes three bytes into four.
const MOST_BYTES: usize = 3_700_000;
/// The smallest part of a page that can be asked for, in parts of its width and height.
const SMALLEST: f32 = 0.02;

/// A part of a page, in parts of its width and height from the upper left corner: the lower half is
/// `{ left: 0.0, top: 0.5, right: 1.0, bottom: 1.0 }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// A picture as a PNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Part {
    const WHOLE: Self = Self {
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
    };

    fn check(self) -> Result<Self, String> {
        let is_side = |from: f32, to: f32| from >= 0.0 && to <= 1.0 && to - from >= SMALLEST;
        if is_side(self.left, self.right) && is_side(self.top, self.bottom) {
            return Ok(self);
        }
        Err(
            "There's no such part of a page. Give left, top, right and bottom from 0 to 1, as parts of its width and \
             height."
                .to_owned(),
        )
    }
}

/// Draws a page with so many dots along its longer side, or fewer. The caller has read it before, so it is known not to be endless.
pub(crate) fn draw<'a>(page: &'a Page<'a>, part: Option<Part>, longest: u16) -> Result<Picture, String> {
    let part = part.unwrap_or(Part::WHOLE).check()?;
    let (page_width, page_height) = page.render_dimensions();
    let width = f64::from((part.right - part.left) * page_width);
    let height = f64::from((part.bottom - part.top) * page_height);
    let corner = (f64::from(part.left * page_width), f64::from(part.top * page_height));
    let cache = RenderCache::new();
    let mut scale = scale(width, height, longest.min(LONGEST).into());
    loop {
        let size = (dots(width * scale), dots(height * scale));
        let place = Affine::scale(scale) * Affine::translate((-corner.0, -corner.1));
        let picture = png(&drawn(
            page,
            &cache,
            size,
            place * page.initial_transform(true).to_kurbo(),
        ))?;
        // Only photographs are ever this large.
        if picture.len() <= MOST_BYTES || size.0.max(size.1) < 500 {
            return Ok(Picture {
                png: picture,
                width: size.0.into(),
                height: size.1.into(),
            });
        }
        scale *= 0.75;
    }
}

/// As large as a model still sees without shrinking it.
fn scale(width: f64, height: f64, longest: f64) -> f64 {
    let by_side = longest / width.max(height);
    let by_patches = PATCH * (MOST_PATCHES / (width * height)).sqrt();
    // Patches that are only partly filled count as well.
    let fits = |scale: &f64| (width * scale / PATCH).ceil() * (height * scale / PATCH).ceil() <= MOST_PATCHES;
    let steps = (0..100).map(|step| by_side.min(by_patches) * (1.0 - f64::from(step) / 100.0));
    steps.into_iter().find(fits).unwrap_or(by_side.min(by_patches))
}

fn dots(length: f64) -> u16 {
    length.round().clamp(1.0, LONGEST.into()) as u16
}

fn drawn<'a>(page: &'a Page<'a>, cache: &RenderCache<'a>, (width, height): (u16, u16), place: Affine) -> Pixmap {
    let mut context = RenderContext::new(width, height);
    // Letters keep their own shapes. Fitting them to dots makes some of them touch.
    let look = RenderSettings {
        hinting: false,
        ..RenderSettings::default()
    };
    render_into(page, cache, &InterpreterSettings::default(), &look, &mut context, place);
    context.flush();
    let mut dots = Pixmap::new(width, height);
    let on_white = RasterizerSettings {
        target_init: TargetInit::Clear(WHITE),
        ..RasterizerSettings::default()
    };
    context.render_with(&mut dots, &mut Resources::default(), on_white);
    dots
}

/// In grey if there is no colour in it, which makes most pages a third of the size.
fn png(dots: &Pixmap) -> Result<Vec<u8>, String> {
    let all = dots.data();
    let is_grey = all.iter().all(|dot| dot.r == dot.g && dot.g == dot.b);
    let bytes: Vec<u8> = if is_grey {
        all.iter().map(|dot| dot.r).collect()
    } else {
        all.iter().flat_map(|dot| [dot.r, dot.g, dot.b]).collect()
    };
    let mut to = Vec::new();
    let mut encoder = png::Encoder::new(&mut to, dots.width().into(), dots.height().into());
    encoder.set_color(if is_grey {
        png::ColorType::Grayscale
    } else {
        png::ColorType::Rgb
    });
    encoder.set_compression(png::Compression::Balanced);
    let written = encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&bytes));
    written.map_err(|e| format!("Couldn't write the picture: {e}"))?;
    Ok(to)
}
