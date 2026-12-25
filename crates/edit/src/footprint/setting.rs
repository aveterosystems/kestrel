//! One property of what is selected in a footprint: of pads, drawings or texts.

use std::sync::Arc;

use ecad_model::*;

use super::Item;
use super::command::check;
use crate::Error;

/// A property to give everything selected that has it.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// Where a pad or text is, or where a drawing starts.
    X(Nm),
    Y(Nm),
    Angle(f64),
    /// Of the strokes of drawings.
    Width(Nm),
    /// Of drawings and texts.
    Layer(LayerId),
    /// What a text says, or the value of a property.
    Text(Arc<str>),
    /// The height and width of the letters, with strokes as thick as KiCad makes them for that.
    TextSize(Nm),
    Pad(PadSetting),
}

/// What a pad is.
#[derive(Clone, Debug, PartialEq)]
pub enum PadSetting {
    Number(Arc<str>),
    /// Takes the layers and the hole that kind has, as KiCad does.
    Kind(PadKind),
    Shape(PadShape),
    Width(Nm),
    Height(Nm),
    /// Of a round hole.
    Drill(Nm),
    Layers(LayerSet),
}

impl Setting {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::X(_) | Self::Y(_) => "Move",
            Self::Angle(_) => "Rotate",
            Self::Width(_) => "Change width",
            Self::Layer(_) => "Change layer",
            Self::Text(_) => "Change text",
            Self::TextSize(_) => "Change text size",
            Self::Pad(PadSetting::Number(_)) => "Renumber pad",
            Self::Pad(PadSetting::Kind(_)) => "Change pad kind",
            Self::Pad(PadSetting::Shape(_)) => "Change pad shape",
            Self::Pad(PadSetting::Width(_) | PadSetting::Height(_)) => "Change pad size",
            Self::Pad(PadSetting::Drill(_)) => "Change hole",
            Self::Pad(PadSetting::Layers(_)) => "Change pad layers",
        }
    }
}

/// The layers KiCad gives a new pad of each kind, out of `layers`.
pub fn pad_layers(kind: PadKind, layers: &[Layer]) -> LayerSet {
    let named = |names: &[&str]| -> LayerSet {
        let ids = (0u8..).map(LayerId).zip(layers);
        ids.filter(|(_, l)| names.contains(&&*l.name))
            .map(|(id, _)| id)
            .collect()
    };
    let copper = || {
        (0u8..)
            .map(LayerId)
            .zip(layers)
            .filter(|(_, l)| matches!(l.kind, LayerKind::Copper(_)))
    };
    match kind {
        PadKind::Smd => named(&["F.Cu", "F.Mask", "F.Paste"]),
        PadKind::Edge => named(&["F.Cu", "F.Mask"]),
        PadKind::Through | PadKind::Unplated => copper()
            .map(|(id, _)| id)
            .chain(named(&["F.Mask", "B.Mask"]).iter())
            .collect(),
    }
}

pub(super) fn set(f: &mut Footprint, items: &[Item], to: &Setting, layers: &[Layer]) -> Result<(), Error> {
    check(f, items)?;
    if let Setting::Width(w) | Setting::TextSize(w) = to
        && *w < 0
    {
        return Err(Error::Unfit("A size cannot be below zero."));
    }
    for &item in items {
        match item {
            Item::Pad(n) => set_pad(&mut f.pads[n as usize], to, layers)?,
            Item::Shape(n) => set_shape(&mut f.shapes[n as usize], to),
            Item::Text(n) => set_text(&mut f.texts[n as usize], to)?,
            Item::Property(n) => {
                let property = &mut f.properties[n as usize];
                if let Some(text) = &mut property.text {
                    set_text(text, to)?;
                    property.value = text.text.clone();
                }
            }
        }
    }
    Ok(())
}

/// Refuses a pad that KiCad would not make.
pub(super) fn check_pad(pad: &Pad) -> Result<(), Error> {
    let (w, h) = pad.size;
    if w <= 0 || h <= 0 {
        return Err(Error::Unfit("A pad has to be larger than nothing."));
    }
    let needs_hole = matches!(pad.kind, PadKind::Through | PadKind::Unplated);
    match pad.drill {
        None if needs_hole => Err(Error::Unfit("A pad through the board needs a hole.")),
        Some((dw, dh)) if dw <= 0 || dh <= 0 => Err(Error::Unfit("A hole has to be larger than nothing.")),
        Some((dw, dh)) if pad.kind == PadKind::Through && (dw > w || dh > h) => {
            Err(Error::Unfit("The hole is larger than the pad."))
        }
        _ => Ok(()),
    }
}

fn set_pad(pad: &mut Pad, to: &Setting, layers: &[Layer]) -> Result<(), Error> {
    match to {
        Setting::X(x) => pad.at.x = *x,
        Setting::Y(y) => pad.at.y = *y,
        Setting::Angle(a) => pad.angle = *a,
        Setting::Pad(setting) => set_pad_itself(pad, setting, layers),
        _ => return Ok(()),
    }
    check_pad(pad)
}

fn set_pad_itself(pad: &mut Pad, to: &PadSetting, layers: &[Layer]) {
    match to {
        PadSetting::Number(n) => pad.number = n.trim().into(),
        PadSetting::Kind(kind) => {
            pad.kind = *kind;
            pad.layers = pad_layers(*kind, layers);
            let has_hole = matches!(kind, PadKind::Through | PadKind::Unplated);
            pad.drill = match pad.drill {
                Some(hole) if has_hole => Some(hole),
                None if has_hole => {
                    let half = pad.size.0.min(pad.size.1) / 2;
                    Some((half, half))
                }
                _ => None,
            };
            if !has_hole {
                pad.offset = Point::ZERO;
            }
        }
        PadSetting::Shape(shape) => {
            pad.shape = shape.clone();
            if *shape == PadShape::Circle {
                pad.size.1 = pad.size.0;
            }
        }
        PadSetting::Width(w) => {
            pad.size.0 = *w;
            if pad.shape == PadShape::Circle {
                pad.size.1 = *w;
            }
        }
        PadSetting::Height(h) => {
            pad.size.1 = *h;
            if pad.shape == PadShape::Circle {
                pad.size.0 = *h;
            }
        }
        PadSetting::Drill(d) => pad.drill = Some((*d, *d)),
        PadSetting::Layers(set) => pad.layers = *set,
    }
}

fn set_shape(shape: &mut Shape, to: &Setting) {
    match to {
        Setting::Width(w) => shape.width = *w,
        Setting::Layer(l) => shape.layer = *l,
        Setting::X(_) | Setting::Y(_) => {
            let start = first_point(&shape.kind);
            let by = match to {
                Setting::X(x) => Point::new(x - start.x, 0),
                Setting::Y(y) => Point::new(0, y - start.y),
                _ => Point::ZERO,
            };
            shape.kind.each_point(|p| *p = *p + by);
        }
        _ => {}
    }
}

fn set_text(text: &mut Text, to: &Setting) -> Result<(), Error> {
    match to {
        Setting::X(x) => text.at.x = *x,
        Setting::Y(y) => text.at.y = *y,
        Setting::Angle(a) => text.angle = *a,
        Setting::Layer(l) => text.layer = *l,
        Setting::Text(words) if words.trim().is_empty() => return Err(Error::Unfit("A text needs something to say.")),
        Setting::Text(words) => text.text = words.clone(),
        Setting::TextSize(size) => {
            text.style.size = (*size, *size);
            // As thick as in KiCad's own libraries, which draw letters 1 mm high with 0.15 mm strokes.
            text.style.thickness = Some(size * 15 / 100);
        }
        _ => {}
    }
    Ok(())
}

/// Where a drawing starts, which its place in the panel goes by.
pub fn first_point(kind: &ShapeKind) -> Point {
    let mut first = None;
    kind.clone().each_point(|p| {
        first.get_or_insert(*p);
    });
    first.unwrap_or(Point::ZERO)
}
