//! Which pads take the heat of a part down into the board.

use ecad_model::{Footprint, Pad, PadKind, PadUse, Rect};

/// Whether a pad is the one under a part that takes its heat away: marked as that, or inside the ring of the others
/// and larger than each of them, as the inner balls of a grid aren't.
pub fn is_under_part(part: &Footprint, pad: &Pad) -> bool {
    if !is_surface(pad) {
        return false;
    }
    if pad.used_as == PadUse::Heatsink {
        return true;
    }
    let area = |pad: &Pad| i128::from(pad.size.0) * i128::from(pad.size.1);
    let others = || part.pads.iter().filter(|o| is_surface(o) && o.number != pad.number);
    let ring = Rect::around(others().map(|other| other.at));
    let is_inside = pad.at.x > ring.min.x && pad.at.x < ring.max.x && pad.at.y > ring.min.y && pad.at.y < ring.max.y;
    is_inside && others().count() > 2 && others().all(|other| area(pad) > area(other))
}

fn is_surface(pad: &Pad) -> bool {
    pad.kind == PadKind::Smd && !pad.number.is_empty() && pad.size.0 > 0 && pad.size.1 > 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::{Point, mm};

    fn part(pads: &[(&str, (f64, f64), f64)]) -> Footprint {
        let pad = |&(number, (x, y), size): &(&str, (f64, f64), f64)| Pad {
            number: number.into(),
            kind: PadKind::Smd,
            at: Point::mm(x, y),
            size: (mm(size), mm(size)),
            ..Pad::default()
        };
        Footprint {
            pads: pads.iter().map(pad).collect(),
            ..Footprint::default()
        }
    }

    #[test]
    fn it_is_the_large_pad_inside_the_others() {
        let ring = [
            ("1", (-2., -2.), 0.4),
            ("2", (-2., 2.), 0.4),
            ("3", (2., 2.), 0.4),
            ("4", (2., -2.), 0.4),
        ];
        let chip = part(&[&ring[..], &[("5", (-0.5, 0.), 1.), ("5", (0.5, 0.), 1.)]].concat());
        let under: Vec<bool> = chip.pads.iter().map(|pad| is_under_part(&chip, pad)).collect();
        assert_eq!(under, [false, false, false, false, true, true]);
        let balls = part(&[&ring[..], &[("5", (0., 0.), 0.4)]].concat());
        assert!(!is_under_part(&balls, &balls.pads[4]));
        // The tab of a SOT-223 is beside its leads.
        let tab = part(&[
            ("1", (-2., -2.), 0.4),
            ("2", (-2., 0.), 0.4),
            ("3", (-2., 2.), 0.4),
            ("4", (2., 0.), 2.),
        ]);
        assert!(!is_under_part(&tab, &tab.pads[3]));
    }
}
