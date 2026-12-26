//! What KiCad keeps of a tuning pattern beside its tracks, so that it can tune them again, in its own words: the
//! properties that `PCB_TUNING_PATTERN` in KiCad's `pcbnew/generators/pcb_tuning_pattern.cpp` reads.

use ecad_model::Point;

use super::base::Base;
use super::{TuneOptions, Tuned, Tuning};
use crate::world::World;

/// The properties, as they go between the name of a `generated` group and its members.
pub(super) fn text(world: &World, base: &Base, options: &TuneOptions, tuning: &Tuning) -> String {
    let first = &base.lines[0].track;
    let layer = world
        .board()
        .layers
        .get(first.layer.0 as usize)
        .map_or("F.Cu", |l| &*l.name);
    let mode = match options.what {
        Tuned::Length => "single",
        Tuned::Pair => "diff_pair",
        Tuned::Skew => "diff_pair_skew",
    };
    let gauge = &tuning.gauge;
    let status = match gauge.left() {
        _ if gauge.is_met() => "tuned",
        Some(left) if left < 0.0 => "too_long",
        _ => "too_short",
    };
    let target = gauge
        .target
        .map(|t| (t.least.unwrap_or(t.aim), t.aim, t.most.unwrap_or(t.aim)));
    let (least, aim, most) = target.unwrap_or_default();
    let netname = world
        .rules()
        .board()
        .nets
        .get(first.net.0 as usize)
        .map_or("", |n| &n.name);
    let mut words = vec![
        "(type tuning_pattern)".to_owned(),
        format!("(layer \"{layer}\")"),
        format!("(base_line (pts (xy {}) (xy {})))", xy(base.origin), xy(tuning.end)),
        "(corner_radius_percent 0)".to_owned(),
        format!("(end (xy {}))", xy(tuning.end)),
        "(initial_side \"left\")".to_owned(),
        format!("(last_netname \"{}\")", netname.replace('"', "\\\"")),
        format!("(last_status \"{status}\")"),
        format!("(last_track_width {})", mm(first.width as f64)),
        format!("(max_amplitude {})", mm(tuning.amplitude as f64)),
        format!("(min_amplitude {})", mm(first.width as f64)),
        format!("(min_spacing {})", mm(tuning.spacing as f64)),
        format!("(origin (xy {}))", xy(base.origin)),
        "(override_custom_rules no)".to_owned(),
        "(rounded no)".to_owned(),
        "(single_sided yes)".to_owned(),
    ];
    // KiCad keeps times as picoseconds where it keeps lengths as millimetres, both a millionth of what is kept here.
    let kind = match (options.what, gauge.in_time) {
        (Tuned::Skew, _) => "skew",
        (_, true) => "delay",
        (_, false) => "length",
    };
    let (least, aim, most) = match options.what {
        Tuned::Skew => (least - aim, 0.0, most - aim),
        _ => (least, aim, most),
    };
    words.push(format!(
        "(target_{kind} {}) (target_{kind}_max {}) (target_{kind}_min {})",
        mm(aim),
        mm(most),
        mm(least)
    ));
    if base.lines.len() > 1 {
        let gap = base.lines.iter().map(|line| line.offset.abs()).sum::<f64>() - first.width as f64;
        words.push(format!("(last_diff_pair_gap {})", mm(gap)));
    }
    words.push(format!("(tuning_mode \"{mode}\")"));
    words.join(" ")
}

fn xy(p: Point) -> String {
    format!("{} {}", mm(p.x as f64), mm(p.y as f64))
}

/// Millimetres, with no more figures than a nanometre needs.
fn mm(nanometres: f64) -> String {
    let text = format!("{:.6}", nanometres / 1e6);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}
