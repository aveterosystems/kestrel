//! The heads-up display: what is on its way in one place, in a corner of the board, so that the note at the pointer
//! only has to say what needs attention there.

use ecad_model::{LayerId, NetId, Nm, Point, TrackShape};
use ecad_route::{Gauge, Laid, Preview, gauge_with};
use gpui::{Div, FontWeight, InteractiveElement, ParentElement, Styled, div, px};

use super::{MODES, UnderWay, name, tune::measure};
use crate::{
    drawings::DrawingId,
    widgets::{marked, swatch},
    workspace::Workspace,
};

/// As wide as the longest line usually is, so that it stays still as the figures change.
const WIDE: f32 = 248.;
/// How far down the drawing it reaches at most, with a gauge in it.
const REACH: f32 = 230.;
/// How near the pointer comes before it steps aside.
const NEAR: f32 = 24.;

/// What is on its way, whichever tool lays it.
struct Laying<'a> {
    preview: &'a Preview,
    nets: Vec<NetId>,
    layer: LayerId,
    /// `None` when each track has the width of its own net.
    width: Option<Nm>,
    /// Between the tracks, when there are several.
    gap: Option<Nm>,
    clearance: Option<Nm>,
}

impl Workspace {
    /// Whether it is shown now, which leaves the note at the pointer with less to say.
    pub(super) fn is_heads_up(&self) -> bool {
        !self.settings.routing.hide_heads_up && self.laying_now().is_some()
    }

    pub(crate) fn heads_up(&self) -> Option<Div> {
        let laying = self.laying_now().filter(|_| self.is_heads_up())?;
        let theme = &self.theme;
        let corner = if self.is_heads_up_in_the_way() {
            div().bottom(px(12.))
        } else {
            // Beneath the bar of the drawing.
            div().top(px(46.))
        };
        Some(
            corner
                .absolute()
                .left(px(12.))
                .w(px(WIDE))
                .flex()
                .flex_col()
                .gap(px(3.))
                .px(px(11.))
                .py(px(9.))
                .rounded(px(12.))
                .bg(theme.float.opacity(0.92))
                .shadow(theme.edge())
                .text_size(px(12.))
                .text_color(theme.ink2)
                .child(self.net_and_layer(&laying))
                .children(
                    self.figures_of(&laying)
                        .into_iter()
                        .map(|line| div().truncate().child(line)),
                )
                .child(self.length_so_far(&laying))
                .debug_selector(|| "heads-up display".into()),
        )
    }

    /// Whether the pointer is at work in the top corner, which sends it to the bottom one.
    fn is_heads_up_in_the_way(&self) -> bool {
        let [x, y] = self.canvas_position(DrawingId::Board, self.pointer.position);
        (0. ..12. + WIDE + NEAR).contains(&(x as f32)) && (0. ..REACH + NEAR).contains(&(y as f32))
    }

    fn laying_now(&self) -> Option<Laying<'_>> {
        Some(match self.routing.now.as_ref()? {
            UnderWay::Track(track) => Laying {
                preview: &track.preview,
                nets: vec![track.route.net()],
                layer: track.route.layer(),
                width: Some(track.route.width()),
                gap: None,
                clearance: Some(track.route.clearance()),
            },
            UnderWay::Pair(pair) => Laying {
                preview: &pair.preview,
                nets: pair.route.nets().to_vec(),
                layer: pair.route.layer(),
                width: Some(pair.route.sizes().0),
                gap: Some(pair.route.sizes().1),
                clearance: None,
            },
            UnderWay::Bus(bus) => Laying {
                preview: &bus.preview,
                nets: bus.route.nets().to_vec(),
                layer: bus.route.layer(),
                width: bus.route.width(),
                gap: Some(bus.route.gap()),
                clearance: None,
            },
            _ => return None,
        })
    }

    fn net_and_layer(&self, laying: &Laying) -> Div {
        let title = match laying.nets[..] {
            [net] => self.design.net_marked(net),
            [one, other] => format!("{}, {}", self.design.net_marked(one), self.design.net_marked(other)),
            _ => format!("{} nets", laying.nets.len()),
        };
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.theme.ink)
            .child(swatch(self.colour_of(laying.layer)))
            .child(div().min_w_0().truncate().child(marked(title)))
    }

    /// Where it ends, how far that is from the last click, and what it is laid with.
    fn figures_of(&self, laying: &Laying) -> Vec<String> {
        let unit = self.unit();
        let pair = |p: Point| format!("{}, {}", unit.show(p.x as f64, 2), unit.show(p.y as f64, 2));
        let end = laying.preview.end;
        let place = format!(
            "{}   Δ {}",
            pair(end - self.measured_from()),
            pair(end - last_click(laying.preview))
        );
        let sizes = [("", laying.width), ("gap ", laying.gap)];
        let sizes = sizes
            .iter()
            .filter_map(|(what, size)| Some(format!("{what}{}", unit.full((*size)? as f64, 3))));
        let with = [self.design.layer_name(laying.layer).to_owned()]
            .into_iter()
            .chain(sizes);
        let mut class = format!("{} class", self.design.class_name(laying.nets[0]));
        if let Some(clearance) = laying.clearance {
            class.push_str(&format!(", clearance {}", unit.full(clearance as f64, 3)));
        }
        vec![
            place,
            with.collect::<Vec<_>>().join(", "),
            name(&MODES, self.settings.routing.mode).to_owned(),
            class,
        ]
    }

    /// The gauge where a rule asks for a length, and otherwise the length alone.
    fn length_so_far(&self, laying: &Laying) -> Div {
        let gauge = self.gauge_of(laying).filter(|_| !self.settings.routing.hide_gauge);
        if let Some(gauge) = gauge {
            return self.gauge_view(&gauge);
        }
        let long = laying.preview.fixed.length() + laying.preview.head.length();
        let (what, long) = match laying.nets.len() {
            1 => ("Length", long),
            count => ("Average length", long / count as f64),
        };
        div().child(format!("{what} {}", self.unit().full(long, 2)))
    }

    /// Of the net, or of the first of a pair. Several nets have a rule each.
    fn gauge_of(&self, laying: &Laying) -> Option<Gauge> {
        if laying.nets.len() > 2 {
            return None;
        }
        let (_, world) = self.routing.world.as_ref()?;
        let connections = self.connections.as_ref()?;
        let of_first = |laid: &Laid| Laid {
            tracks: laid
                .tracks
                .iter()
                .filter(|t| t.net == laying.nets[0])
                .copied()
                .collect(),
            vias: laid.vias.iter().filter(|v| v.net == laying.nets[0]).cloned().collect(),
        };
        let (fixed, head) = (of_first(&laying.preview.fixed), of_first(&laying.preview.head));
        gauge_with(world, &[&fixed, &head], &|net| measure(world, connections, net))
    }
}

/// Where the head starts.
fn last_click(preview: &Preview) -> Point {
    match preview.head.tracks.first().map(|track| track.shape) {
        Some(TrackShape::Line { start, .. }) => start,
        Some(TrackShape::Arc(arc)) => arc.start,
        None => preview.end,
    }
}
