//! How many bends, and how high, to add a length exactly and keep clear of everything.
//!
//! As KiCad's meander placer does in `pns_meander_placer_base.cpp`, the bends go as far as the pointer, as high as
//! allowed, and then the last of them is made lower until the length is right. Here all of them are, so that they
//! stay alike. Where they are too close to something they are made lower still, and then fewer.

use super::pattern::{Bends, Style};

/// What the bends may be.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub style: Style,
    pub spacing: f64,
    /// The highest and lowest they may be.
    pub most: f64,
    pub least: f64,
    /// How much of the base they may take.
    pub room: f64,
    /// How far tracks go beside the middle line of the bends.
    pub keep: f64,
}

/// How many times a height is halved to find the right one: a nanometre in a metre.
const HALVINGS: usize = 30;
/// The same to find one that keeps clear, which is slower to ask.
const CLEAR_HALVINGS: usize = 10;

/// The bends that add `wanted`, or as much as fits when nothing is wanted, and keep clear by `is_clear`.
pub(crate) fn fit(limits: Limits, wanted: Option<f64>, mut is_clear: impl FnMut(&Bends) -> bool) -> Bends {
    let bends = Bends {
        style: limits.style,
        spacing: limits.spacing,
        amplitude: limits.most,
        count: most_bends(limits),
        keep: limits.keep,
    };
    // As high as is clear first, so that the length can then be reached below that.
    let clear = keep_clear(bends, limits.least, &mut is_clear);
    match wanted {
        Some(wanted) => keep_clear(to_length(clear, limits.least, wanted), limits.least, &mut is_clear),
        None => clear,
    }
}

/// As many as the room takes, at their highest.
fn most_bends(limits: Limits) -> usize {
    let with = |count| Bends {
        style: limits.style,
        spacing: limits.spacing,
        amplitude: limits.most,
        count,
        keep: limits.keep,
    };
    let most = if limits.style == Style::Trombone { 1 } else { usize::MAX };
    let mut count = 0;
    while count < most && with(count + 1).span() <= limits.room {
        count += 1;
    }
    count
}

/// No more bends than it takes, all as high as it takes for exactly `wanted`, if they can add that much.
fn to_length(mut bends: Bends, least: f64, wanted: f64) -> Bends {
    if wanted <= 0.0 {
        bends.count = 0;
        return bends;
    }
    while bends.count > 1
        && (Bends {
            count: bends.count - 1,
            ..bends
        })
        .extra()
            >= wanted
    {
        bends.count -= 1;
    }
    if bends.extra() <= wanted {
        return bends;
    }
    let (mut low, mut high) = (least.min(bends.amplitude), bends.amplitude);
    for _ in 0..HALVINGS {
        let middle = (low + high) / 2.0;
        match (Bends {
            amplitude: middle,
            ..bends
        })
        .extra()
            > wanted
        {
            true => high = middle,
            false => low = middle,
        }
    }
    Bends {
        amplitude: low,
        ..bends
    }
}

/// As high as they can be and keep clear, and fewer when even the lowest are not.
fn keep_clear(mut bends: Bends, least: f64, is_clear: &mut impl FnMut(&Bends) -> bool) -> Bends {
    if bends.count == 0 || is_clear(&bends) {
        return bends;
    }
    let lowest = |bends: Bends| Bends {
        amplitude: least.min(bends.amplitude),
        ..bends
    };
    while bends.count > 0 && !is_clear(&lowest(bends)) {
        bends.count -= 1;
    }
    if bends.count == 0 || is_clear(&bends) {
        return bends;
    }
    let (mut low, mut high) = (lowest(bends).amplitude, bends.amplitude);
    for _ in 0..CLEAR_HALVINGS {
        let middle = (low + high) / 2.0;
        match is_clear(&Bends {
            amplitude: middle,
            ..bends
        }) {
            true => low = middle,
            false => high = middle,
        }
    }
    Bends {
        amplitude: low,
        ..bends
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        style: Style::Accordion,
        spacing: 600_000.0,
        most: 1_000_000.0,
        least: 200_000.0,
        room: 10_000_000.0,
        keep: 0.0,
    };

    #[test]
    fn the_length_that_is_wanted_is_added_to_a_nanometre() {
        let bends = fit(LIMITS, Some(3_210_000.0), |_| true);
        assert!((bends.extra() - 3_210_000.0).abs() < 1.0, "{}", bends.extra());
        // A bend of 1 mm with its corners cut adds 1.44 mm, so it takes three.
        assert_eq!(bends.count, 3);
        assert!(bends.span() <= LIMITS.room);
    }

    #[test]
    fn what_cannot_be_reached_gets_as_much_as_fits() {
        let all = fit(LIMITS, None, |_| true);
        let too_much = fit(LIMITS, Some(1e9), |_| true);
        assert_eq!(all, too_much);
        assert_eq!(all.count, 8);
        assert_eq!(fit(LIMITS, Some(-5.0), |_| true).count, 0);
    }

    #[test]
    fn bends_go_lower_and_then_fewer_to_keep_clear() {
        let lower = fit(LIMITS, None, |b| b.amplitude <= 500_000.0);
        assert!(lower.amplitude <= 500_000.0 && lower.amplitude > 490_000.0);
        assert_eq!(lower.count, 8);
        let fewer = fit(LIMITS, None, |b| b.count <= 3);
        assert_eq!((fewer.count, fewer.amplitude), (3, LIMITS.most));
    }

    #[test]
    fn a_trombone_has_one_bend() {
        let limits = Limits {
            style: Style::Trombone,
            ..LIMITS
        };
        let bends = fit(limits, Some(1_200_000.0), |_| true);
        assert_eq!(bends.count, 1);
        assert!((bends.extra() - 1_200_000.0).abs() < 1.0);
    }
}
