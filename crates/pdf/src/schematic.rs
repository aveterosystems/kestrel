//! A schematic as a PDF: every use of a sheet on a page of its own paper, in the order of their page numbers, with a
//! bookmark for each and links from child sheets to their pages.

use std::sync::Arc;

use rayon::prelude::*;

use ecad_fab::Progress;
use ecad_model::{Point, Schematic};
use ecad_nets::Nets;
use ecad_render::{Colour, Printed, SheetPrint, SheetStyle, SheetTheme};
use krilla::{
    Document,
    annotation::{Annotation, LinkAnnotation, Target},
    destination::{Destination, XyzDestination},
    geom::{self, Rect},
    outline::{Outline, OutlineNode},
    page::{Page, PageSettings},
    surface::Surface,
};

use crate::{
    About,
    ink::{draw, fill},
    letters::{self, Fonts},
    pictures,
    shapes::{Place, rectangle, solid},
};

/// How the sheets look on paper.
#[derive(Clone, Debug)]
pub struct SheetLook {
    pub style: SheetStyle,
    /// The colours of a theme with its ground, or `None` for black on white.
    pub theme: Option<SheetTheme>,
}

/// The PDF of a whole schematic, taking a step of `progress` for each use of a sheet. `None` when it was stopped.
pub fn schematic(
    schematic: &Schematic,
    nets: &Arc<Nets>,
    look: &SheetLook,
    about: &About,
    progress: &Progress,
) -> Option<Result<Vec<u8>, String>> {
    let mut style = look.style.clone();
    if look.theme.is_none() {
        // In black and white they would only be grey bars.
        style.net_colours = None;
    }
    let made = page_order(schematic).into_par_iter().map(|instance| {
        let print = (!progress.is_stopped()).then(|| SheetPrint::new(schematic, instance, nets, style.clone()));
        progress.step();
        (instance, print.flatten())
    });
    let prints: Vec<_> = made.collect();
    if progress.is_stopped() {
        return None;
    }
    let prints: Vec<(usize, SheetPrint, PageSettings)> = prints
        .into_iter()
        .filter_map(|(instance, print)| {
            let print = print?;
            let settings = paper(print.paper)?;
            Some((instance, print, settings))
        })
        .collect();
    let order: Vec<usize> = prints.iter().map(|(instance, ..)| *instance).collect();
    let mut document = Document::new();
    let fonts = Fonts::new();
    for (_, print, settings) in prints {
        let mut page = document.start_page_with(settings);
        draw_page(&mut page, &print, look, &fonts);
        for (area, to) in &print.links {
            if let Some(link) = link(*area, order.iter().position(|i| i == to)) {
                page.add_annotation(link);
            }
        }
        page.finish();
    }
    document.set_outline(outline(schematic, &order));
    document.set_metadata(about.metadata());
    Some(
        document
            .finish()
            .map_err(|error| format!("Couldn't create the PDF: {error:?}.")),
    )
}

/// The paper of a page, in points. `None` for paper of no size.
pub(crate) fn paper((w, h): (ecad_model::Nm, ecad_model::Nm)) -> Option<PageSettings> {
    let (w, h) = Place::SAME.at(w as f64, h as f64);
    PageSettings::from_wh(w, h)
}

fn draw_page(page: &mut Page, print: &SheetPrint, look: &SheetLook, fonts: &Fonts) {
    let mut surface = page.surface();
    let place = Place::SAME;
    let (w, h) = print.paper;
    if let Some(theme) = &look.theme
        && let Some(path) = rectangle(Point::ZERO, Point::new(w, h), &place)
    {
        surface.set_stroke(None);
        surface.set_fill(Some(fill(theme.ground)));
        surface.draw_path(&path);
    }
    draw_marks(&mut surface, &print.marks, look.theme.as_ref(), fonts);
    surface.finish();
}

/// Draws what is on a sheet in the colours of a theme, or in black and white without one.
pub(crate) fn draw_marks(surface: &mut Surface, marks: &[Printed], theme: Option<&SheetTheme>, fonts: &Fonts) {
    let paint = |colour: u32| -> Option<Colour> {
        match theme {
            Some(theme) => Some(theme.paint(colour)),
            None => SheetTheme::in_black(colour),
        }
    };
    for mark in marks {
        match mark {
            Printed::Solid { solid: shape, colour } => {
                if let (Some(colour), Some(shape)) = (paint(*colour), solid(shape, &Place::SAME)) {
                    draw(surface, &shape, colour);
                }
            }
            Printed::Picture(picture) => pictures::draw(surface, picture, theme.is_none()),
            Printed::Text(text) => {
                // Hidden letters lie over strokes, so they need a colour even where the strokes have none.
                let colour = paint(text.colour).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                letters::write(surface, text, colour, fonts);
            }
        }
    }
}

/// A link from the box of a child sheet to the page of that sheet.
fn link(area: ecad_model::Rect, page: Option<usize>) -> Option<Annotation> {
    let place = Place::SAME;
    let (left, top) = place.at(area.min.x as f64, area.min.y as f64);
    let (right, bottom) = place.at(area.max.x as f64, area.max.y as f64);
    let rect = Rect::from_ltrb(left, top, right, bottom)?;
    let to = XyzDestination::new(page?, geom::Point::from_xy(0.0, 0.0));
    let target = Target::Destination(Destination::Xyz(to));
    Some(Annotation::new_link(LinkAnnotation::new(rect, target), None))
}

/// The uses of sheets by their page numbers, as KiCad prints them. Numbers count as numbers, so 10 comes after 9.
pub fn page_order(schematic: &Schematic) -> Vec<usize> {
    let mut order: Vec<usize> = (0..schematic.instances.len()).collect();
    let number = |i: usize| {
        let page = &schematic.instances[i].page;
        (page.parse::<u64>().unwrap_or(u64::MAX), page.clone())
    };
    order.sort_by_key(|&i| number(i));
    order
}

/// A bookmark for each use, under that of the sheet it is on.
fn outline(schematic: &Schematic, order: &[usize]) -> Outline {
    fn node(schematic: &Schematic, order: &[usize], instance: usize) -> Option<OutlineNode> {
        let page = order.iter().position(|&i| i == instance)?;
        let name = schematic.instances[instance].name.to_string();
        let mut bookmark = OutlineNode::new(name, XyzDestination::new(page, geom::Point::from_xy(0.0, 0.0)));
        let children = order
            .iter()
            .filter(|&&i| schematic.instances[i].parent == Some(instance));
        children
            .filter_map(|&child| node(schematic, order, child))
            .for_each(|child| bookmark.push_child(child));
        Some(bookmark.with_open(true))
    }
    let mut outline = Outline::new();
    let tops = order.iter().filter(|&&i| schematic.instances[i].parent.is_none());
    tops.filter_map(|&top| node(schematic, order, top))
        .for_each(|n| outline.push_child(n));
    outline
}

#[cfg(test)]
mod tests {
    use ecad_model::SheetInstance;

    use super::*;

    #[test]
    fn pages_go_by_their_numbers() {
        let one = |page: &str| SheetInstance {
            sheet: 0,
            parent: None,
            name: "".into(),
            path: "".into(),
            page: page.into(),
        };
        let schematic = Schematic {
            instances: Arc::new(vec![one("1"), one("10"), one("9"), one("A"), one("2")]),
            ..Default::default()
        };
        assert_eq!(page_order(&schematic), [0, 4, 2, 1, 3]);
    }
}
