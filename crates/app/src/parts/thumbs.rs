//! The small footprints in the list. They are read in the background once their rows are in sight.

use std::{collections::HashMap, sync::Arc};

use ecad_model::Footprint;
use ecad_parts::{Index, SymbolPlace, footprints_for};
use gpui::{Context, SharedString, Task};

use crate::{
    parts::{chosen::read_footprint, reading::in_background},
    workspace::Workspace,
};

/// More than are ever in sight. Each takes some tens of kilobytes.
const MOST: usize = 400;

#[derive(Default)]
pub(super) struct Thumbs {
    known: HashMap<SymbolPlace, Thumb>,
    reading: Option<Task<()>>,
}

/// What the list shows of the footprint of a part.
#[derive(Clone, Default)]
pub(super) struct Thumb {
    /// A short name for it.
    pub name: SharedString,
    pub footprint: Option<Arc<Footprint>>,
}

impl Thumbs {
    pub fn of(&self, at: SymbolPlace) -> Option<&Thumb> {
        self.known.get(&at)
    }

    pub fn forget(&mut self, at: SymbolPlace) {
        self.known.remove(&at);
    }
}

impl Workspace {
    /// Reads the footprints of the parts that are in sight, unless that is under way.
    pub(super) fn need_thumbs(&mut self, in_sight: &[SymbolPlace], cx: &mut Context<Self>) {
        let parts = &mut self.parts;
        let Some(search) = parts.search.clone().filter(|_| parts.thumbs.reading.is_none()) else {
            return;
        };
        let missing = in_sight.iter().filter(|at| !parts.thumbs.known.contains_key(at));
        let missing: Vec<_> = missing
            .filter_map(|&at| {
                let (library, entry) = search.index.symbol(at)?;
                let id = library.id(entry);
                Some((at, parts.footprints.get(&id).cloned(), parts.used.footprints(&id)))
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let made = in_background(cx, move || {
            let thumbs = missing.into_iter();
            let thumbs = thumbs.map(|(at, wanted, used)| (at, thumb(&search.index, at, wanted, &used)));
            thumbs.collect::<Vec<_>>()
        });
        parts.thumbs.reading = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                let thumbs = &mut this.parts.thumbs;
                if thumbs.known.len() > MOST {
                    thumbs.known.clear();
                }
                // Without them it is tried again, as nobody may ever see why a row stays empty.
                thumbs.known.extend(made.into_iter().flatten());
                thumbs.reading = None;
                cx.notify();
            });
        }));
    }
}

fn thumb(index: &Index, at: SymbolPlace, wanted: Option<String>, used: &[String]) -> Thumb {
    let usual = || {
        let (_, entry) = index.symbol(at).filter(|(_, entry)| !entry.is_power)?;
        let used: Vec<_> = used.iter().map(|id| &**id).collect();
        footprints_for(index, entry, &used).into_iter().next()
    };
    let Some(id) = wanted.or_else(usual) else {
        return Thumb::default();
    };
    Thumb {
        name: short_name(&id).into(),
        footprint: read_footprint(index, &id).ok(),
    }
}

/// The name of a footprint without its library and most of its measures, as it is only there to tell a few apart.
fn short_name(id: &str) -> String {
    const LEFT_OUT: [&str; 8] = [
        "1EP",
        "ThermalVias",
        "Vertical",
        "Horizontal",
        "ClockwisePinNumbering",
        "LayoutBorder3x4y",
        "TopMnt",
        "",
    ];
    let is_measure =
        |text: &str| !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'x'));
    let is_left_out = |word: &str| {
        let measure = word.strip_prefix("EP").or(word.strip_prefix('P')).unwrap_or(word);
        LEFT_OUT.contains(&word)
            || measure.strip_suffix("mm").is_some_and(is_measure)
            || word.strip_suffix("Metric").is_some_and(is_measure)
    };
    let name = id.split_once(':').map_or(id, |(_, name)| name);
    let words = name.split('_').filter(|word| !is_left_out(word));
    words.collect::<Vec<_>>().join(" ").replace("-1EP", "")
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn short_names_leave_out_measures() {
        for (id, short) in [
            ("Resistor_SMD:R_0603_1608Metric", "R 0603"),
            ("Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", "SOIC-8"),
            ("Package_DFN_QFN:QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm", "QFN-56"),
            ("Package_TO_SOT_SMD:SOT-23-5", "SOT-23-5"),
            ("Connector:USB_C_Receptacle", "USB C Receptacle"),
        ] {
            assert_eq!(short_name(id), short);
        }
    }
}
