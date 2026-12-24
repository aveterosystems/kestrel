//! The cut across a line: a drawing in its true proportions, with the figures beside it.

use std::sync::Arc;

use ecad_model::{LayerId, NetId, Nm, StackKind, StackLayer};
use ecad_sim::impedance::{Return, Section, Strip};
use gpui::{
    AnyElement, App, Bounds, Context, Hsla, IntoElement, ParentElement, Pixels, Styled, Window, canvas, div, fill,
    point, px, size,
};

use crate::{
    design::names::net_short,
    panels::properties::rows::{pairs, row},
    simulate::{
        drawn_text::{write, write_from},
        panel::remark,
        signals::{Look, ohms},
    },
    theme::Theme,
    workspace::Workspace,
};

/// Interface pixels the drawing may take.
const HIGHEST: f32 = 132.;
const ROOM: f32 = 12.;

/// What is drawn, in nanometres. Heights are from the top of the board down.
struct Picture {
    sheets: Vec<Sheet>,
    /// From the top to the bottom of what is in view.
    view: [f64; 2],
    /// Copper with its colour, and a name if it is a track.
    copper: Vec<(Strip, [f64; 2], Hsla, Option<String>)>,
    /// Names of the planes.
    planes: Vec<([f64; 2], String)>,
    /// The left and right end that have to be in view.
    ends: [f64; 2],
}

struct Sheet {
    top: f64,
    bottom: f64,
    kind: StackKind,
}

impl Workspace {
    pub(super) fn cross_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let look = self.simulation.lines.look.as_ref()?;
        let theme = self.theme.clone();
        let mut body = vec![];
        match &look.cross {
            Some(cross) => {
                let picture = self.picture_of(look, &cross.section);
                body.push(drawn(picture, &theme));
                body.push(pairs(&theme, self.cut_figures(look, &cross.section, cross.has_partner)));
            }
            None => {
                let why = match look.piece.path {
                    Return::Inside => "Here the track runs inside a copper area of its own net, so it is no line.",
                    _ => "No copper brings the current back here, so there is no impedance to give.",
                };
                body.push(remark(why, &theme));
            }
        }
        body.push(remark(
            "Cut at A on the board. Click the line to cut it somewhere else.",
            &theme,
        ));
        Some(self.section("Cross-section", "", body, window, cx))
    }

    fn cut_figures(&self, look: &Look, section: &Section, has_partner: bool) -> Vec<(gpui::SharedString, AnyElement)> {
        let (unit, piece) = (self.unit(), &look.piece);
        let pair = self.simulation.lines.chosen.is_some_and(|s| s.partner.is_some());
        let here = ohms(piece, pair).map_or("–".to_owned(), |z| format!("{z:.1} Ω"));
        // With the pad or via that the track runs through here.
        let width = section.tracks.first().map_or(piece.width, |t| t.right - t.left);
        let mut rows = vec![
            row("Here", here),
            row("Layer", self.design.layer_name(piece.layer).to_owned()),
            row("Width", unit.full(width as f64, 3)),
        ];
        if let ([own, mate, ..], true) = (&section.tracks[..], has_partner) {
            let gap = (mate.left - own.right).max(own.left - mate.right);
            rows.push(row("Gap", unit.full(gap as f64, 3)));
        }
        if piece.apart {
            rows.push(row("Other track", "Not beside it here"));
        }
        let planes = piece.planes.iter().zip(["above", "below"]);
        for (plane, way) in planes.filter_map(|(p, way)| Some(((*p)?, way))) {
            let away = away(&self.design.board.stackup, piece.layer, plane);
            let away = away.map_or(String::new(), |d| format!(", {} {way}", unit.full(d, 3)));
            rows.push(row("Reference", format!("{}{away}", self.design.layer_name(plane))));
        }
        let path = match piece.path {
            Return::Whole => return rows,
            Return::Partial => "Covers a part of the width only",
            Return::Beside => "Only copper beside it, on its own layer",
            Return::AtHole => "Open around the line's own hole",
            Return::Missing | Return::Inside => "None",
        };
        rows.push(row("Return path", path));
        rows
    }

    fn picture_of(&self, look: &Look, section: &Section) -> Picture {
        let sheets = sheets(&self.design.board.stackup);
        let span = |layer: LayerId| {
            let sheet = sheets.iter().find(|s| s.kind == StackKind::Copper(layer));
            sheet.map_or([0.; 2], |s| [s.top, s.bottom])
        };
        let colour = |layer| self.layer_colour(self.design.copper_at(layer).unwrap_or(0));
        let own = 1 + usize::from(look.cross.as_ref().is_some_and(|c| c.has_partner));
        let partner = self
            .simulation
            .lines
            .chosen
            .and_then(|s| s.nets().find(|n| *n != look.net));
        let name = |net: NetId| short(&net_short(&self.full_net_name(net)));
        let mut copper: Vec<_> = section
            .returns
            .iter()
            .map(|s| (*s, span(s.layer), colour(s.layer).opacity(0.5), None))
            .collect();
        for (i, strip) in section.tracks.iter().enumerate() {
            let (ink, name) = match i {
                0 => (colour(strip.layer), Some(name(look.net))),
                1 if own == 2 => (colour(strip.layer), partner.map(name)),
                _ => (self.theme.ink3, None),
            };
            copper.push((*strip, span(strip.layer), ink, name));
        }
        let [top, bottom] = span(look.piece.layer);
        // From the plane above to the plane below, or into the air where there is none.
        let mut layers: Vec<LayerId> = section.returns.iter().map(|s| s.layer).collect();
        layers.dedup();
        let view = layers
            .iter()
            .map(|l| span(*l))
            .fold([top, bottom], |all, s| [all[0].min(s[0]), all[1].max(s[1])]);
        let deep = (view[1] - view[0]).max(1.);
        let mask = |s: &&Sheet| s.kind == StackKind::Finish && (s.bottom - view[0]).abs() < 1.;
        let over = sheets.iter().find(mask).map_or(0., |s| s.bottom - s.top);
        let view = [view[0] - over - deep * 0.12, view[1] + deep * 0.05];
        let tracks = &section.tracks[..own.min(section.tracks.len())];
        let left = tracks.iter().map(|t| t.left).min().unwrap_or(0) as f64;
        let right = tracks.iter().map(|t| t.right).max().unwrap_or(0) as f64;
        let planes = layers.iter().filter(|l| **l != look.piece.layer);
        // The names of the planes stand beside the tracks.
        let aside = (deep * 0.8).max((right - left) * 0.28);
        Picture {
            planes: planes
                .map(|l| (span(*l), self.design.layer_name(*l).to_owned()))
                .collect(),
            sheets,
            view,
            copper,
            ends: [left - aside, right + aside],
        }
    }
}

/// The last part of a net's name, which tells the two tracks of a pair apart.
fn short(name: &str) -> String {
    name.rsplit(['.', '/']).next().unwrap_or(name).to_owned()
}

fn sheets(stackup: &Arc<Vec<StackLayer>>) -> Vec<Sheet> {
    let mut at = 0.;
    let sheets = stackup.iter().map(|s| {
        let top = at;
        at += s.thickness as f64;
        Sheet {
            top,
            bottom: at,
            kind: s.kind,
        }
    });
    sheets.collect()
}

/// Nanometres of insulation between two copper layers.
fn away(stackup: &Arc<Vec<StackLayer>>, from: LayerId, to: LayerId) -> Option<f64> {
    let sheets = sheets(stackup);
    let find = |layer| sheets.iter().find(|s| s.kind == StackKind::Copper(layer));
    let (a, b) = (find(from)?, find(to)?);
    Some((b.top - a.bottom).max(a.top - b.bottom))
}

fn drawn(picture: Picture, theme: &Theme) -> AnyElement {
    let [wide, high] = [picture.ends[1] - picture.ends[0], picture.view[1] - picture.view[0]];
    let theme = theme.clone();
    // As high as it comes out in a panel of the usual width, so that nothing is squashed.
    let height = (250. * high / wide.max(1.)).clamp(56., f64::from(HIGHEST)) as f32;
    div()
        .mb(px(8.))
        .h(px(height))
        .rounded(px(10.))
        .overflow_hidden()
        .bg(theme.ground)
        .child(
            canvas(
                |_, _, _| {},
                move |b, (), window, cx| draw(&picture, b, &theme, window, cx),
            )
            .size_full(),
        )
        .into_any_element()
}

fn draw(picture: &Picture, b: Bounds<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
    let room = [b.size.width, b.size.height].map(|v| f64::from(f32::from(v)));
    let [left, right] = picture.ends;
    let [top, bottom] = picture.view;
    let scale = (room[0] / (right - left)).min(room[1] / (bottom - top));
    let middle = (left + right) / 2.;
    let x = |v: f64| ((v - middle) * scale + room[0] / 2.).clamp(0., room[0]) as f32;
    let lift = (room[1] - (bottom - top) * scale) / 2.;
    let y = |v: f64| ((v - top) * scale + lift).clamp(0., room[1]) as f32;
    let area = |l: f32, t: f32, r: f32, d: f32| {
        Bounds::new(
            b.origin + point(px(l), px(t)),
            size(px((r - l).max(0.)), px((d - t).max(0.8))),
        )
    };
    for sheet in &picture.sheets {
        let ink = match sheet.kind {
            StackKind::Finish => theme.ok.opacity(0.28),
            StackKind::Core => theme.gold.opacity(0.16),
            StackKind::Prepreg | StackKind::Copper(_) => theme.gold.opacity(0.1),
        };
        let (t, d) = (y(sheet.top), y(sheet.bottom));
        if d > t {
            window.paint_quad(fill(area(0., t, room[0] as f32, d), ink));
        }
    }
    let far = |v: Nm| x(v as f64);
    for (strip, [t, d], ink, name) in &picture.copper {
        let (l, r) = (far(strip.left), far(strip.right));
        if r - l < 0.3 {
            continue;
        }
        let strip = area(l, y(*t), r, y(*d));
        window.paint_quad(fill(strip, *ink).corner_radii(px(1.)));
        if let Some(name) = name {
            let above = y(*t) - 9.;
            let at = b.origin + point(px((l + r) / 2.), px(if above > 6. { above } else { y(*d) + 9. }));
            write(name, at, 11., theme.ink, window, cx);
        }
    }
    for ([t, d], name) in &picture.planes {
        // On the side of the plane where the tracks are.
        let below = f64::from(y(*t)) > room[1] / 2.;
        let mark = if below { y(*t) - 8. } else { y(*d) + 8. };
        let at = b.origin + point(px(ROOM / 2. + 2.), px(mark));
        write_from(name, at, false, 11., theme.ink2, window, cx);
    }
}
