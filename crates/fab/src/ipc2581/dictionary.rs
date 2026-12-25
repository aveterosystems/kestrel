//! The shapes pads are flashed with and the widths lines are drawn with, each written once at the top of the file and
//! named everywhere else.

use std::collections::{BTreeMap, HashMap};

use ecad_model::{Nm, Point};

use super::xml::{Xml, mm, place};
use crate::image::{Aperture, Standard};

#[derive(Default)]
pub(super) struct Dictionary {
    shapes: Vec<Aperture>,
    shape_ids: HashMap<Aperture, usize>,
    widths: BTreeMap<Nm, usize>,
}

impl Dictionary {
    /// The name of a pad's shape, which is one closed area.
    pub(super) fn shape(&mut self, aperture: &Aperture) -> String {
        let next = self.shapes.len();
        let id = *self.shape_ids.entry(aperture.clone()).or_insert(next);
        if id == next {
            self.shapes.push(aperture.clone());
        }
        format!("SHAPE_{}", id + 1)
    }

    /// The name of a line's width.
    pub(super) fn line(&mut self, width: Nm) -> String {
        let next = self.widths.len() + 1;
        format!("LINE_{}", self.widths.entry(width).or_insert(next))
    }

    /// The dictionaries, in the order the file has them.
    pub(super) fn write(&self, xml: &mut Xml) {
        let units = [("units", "MILLIMETER".to_owned())];
        xml.open("DictionaryLineDesc", &units);
        let mut widths: Vec<_> = self.widths.iter().collect();
        widths.sort_by_key(|(_, id)| **id);
        for (width, id) in widths {
            xml.open("EntryLineDesc", &[("id", format!("LINE_{id}"))]);
            line_desc(xml, *width);
            xml.close();
        }
        xml.close();
        xml.open("DictionaryStandard", &units);
        for (i, shape) in self.shapes.iter().enumerate() {
            xml.open("EntryStandard", &[("id", format!("SHAPE_{}", i + 1))]);
            standard(xml, shape);
            xml.close();
        }
        xml.close();
    }
}

/// A line's width with round ends.
pub(super) fn line_desc(xml: &mut Xml, width: Nm) {
    xml.empty("LineDesc", &[("lineWidth", mm(width)), ("lineEnd", "ROUND".to_owned())]);
}

/// A closed ring of points as a polygon, relative to `origin`.
pub(super) fn polygon(xml: &mut Xml, tag: &'static str, ring: &[Point], origin: Point) {
    let Some(&first) = ring.first() else {
        return;
    };
    xml.open(tag, &[]);
    xml.empty("PolyBegin", &place(first, origin));
    for &point in ring[1..].iter().chain([&first]) {
        xml.empty("PolyStepSegment", &place(point, origin));
    }
    xml.close();
}

/// One shape as the file's own, where it has one, or else as its outline.
fn standard(xml: &mut Xml, shape: &Aperture) {
    let size = |w: Nm, h: Nm| [("width", mm(w)), ("height", mm(h))];
    match shape.standard() {
        Some(Standard::Circle(width)) => xml.empty("Circle", &[("diameter", mm(width))]),
        Some(Standard::Rect(w, h)) => xml.empty("RectCenter", &size(w, h)),
        Some(Standard::Oval(w, h)) => xml.empty("Oval", &size(w, h)),
        Some(Standard::Rounded(w, h, radius)) => {
            let mut attributes = size(w, h).to_vec();
            attributes.push(("radius", mm(radius)));
            for corner in ["upperRight", "upperLeft", "lowerRight", "lowerLeft"] {
                attributes.push((corner, "true".to_owned()));
            }
            xml.empty("RectRound", &attributes);
        }
        None => {
            let outline = shape.outline();
            let rings = outline.first().map_or(&[][..], Vec::as_slice);
            xml.open("Contour", &[]);
            polygon(xml, "Polygon", rings.first().map_or(&[], Vec::as_slice), Point::ZERO);
            for hole in rings.iter().skip(1) {
                polygon(xml, "Cutout", hole, Point::ZERO);
            }
            xml.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shape_and_width_is_named_once() {
        let mut dictionary = Dictionary::default();
        let a = dictionary.shape(&Aperture::circle(10));
        assert_ne!(a, dictionary.shape(&Aperture::circle(11)));
        assert_eq!(a, dictionary.shape(&Aperture::circle(10)));
        assert_eq!(dictionary.line(5), dictionary.line(5));
        assert_ne!(dictionary.line(5), dictionary.line(6));
    }
}
