//! What the user types of a supply: its voltage, how much it may ripple, by how much its current steps, how far up the
//! target holds, and its regulator. The assistant says the same through `said`.

use ecad_sim::Ripple;
use gpui::Context;

use crate::{
    simulate::{Figure, figures::figure},
    workspace::Workspace,
};

/// One figure of a supply, in the units it is typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Said {
    Volts,
    RipplePercent,
    StepAmps,
    UpToMegahertz,
    RegulatorMilliohms,
    RegulatorNanohenries,
}

impl Said {
    /// Every figure, with the name the assistant gives it and the unit it may be typed with.
    pub(crate) const ALL: [(Said, &'static str, &'static [&'static str]); 6] = [
        (Said::Volts, "volts", &["V"]),
        (Said::RipplePercent, "ripple_percent", &["%"]),
        (Said::StepAmps, "step_amps", &["A"]),
        (Said::UpToMegahertz, "up_to_mhz", &["MHz"]),
        (Said::RegulatorMilliohms, "regulator_milliohms", &["mΩ", "m"]),
        (Said::RegulatorNanohenries, "regulator_nanohenries", &["nH"]),
    ];
}

/// Sets one figure of a supply, or the usual one where it is `None`. False if it is out of what a board could have.
pub(crate) fn said(ripple: &mut Ripple, what: Said, value: Option<f64>) -> bool {
    let (range, scale, slot) = match what {
        Said::Volts => (0.01..=10_000., 1., &mut ripple.volts),
        Said::RipplePercent => (0.001..=100., 1e-2, &mut ripple.share),
        Said::StepAmps => (1e-6..=10_000., 1., &mut ripple.step),
        Said::UpToMegahertz => (0.01..=1000., 1e6, &mut ripple.up_to),
        Said::RegulatorMilliohms => (0. ..=10_000., 1e-3, &mut ripple.ohms),
        Said::RegulatorNanohenries => (0. ..=100_000., 1e-9, &mut ripple.henries),
    };
    match value {
        None => *slot = None,
        Some(v) if range.contains(&v) => *slot = Some(v * scale),
        Some(_) => return false,
    }
    true
}

impl Workspace {
    /// Takes in a figure typed for a supply's decoupling. False if it can't be one.
    pub(in crate::simulate) fn ripple_figure_typed(
        &mut self,
        what: Figure,
        typed: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let (net, which) = match what {
            Figure::SupplyVolts(net) => (net, Said::Volts),
            Figure::Ripple(net) => (net, Said::RipplePercent),
            Figure::Step(net) => (net, Said::StepAmps),
            Figure::UpTo(net) => (net, Said::UpToMegahertz),
            Figure::RegulatorOhms(net) => (net, Said::RegulatorMilliohms),
            Figure::RegulatorHenries(net) => (net, Said::RegulatorNanohenries),
            _ => return false,
        };
        let units = Said::ALL
            .iter()
            .find(|(w, ..)| *w == which)
            .map_or(&[][..], |(.., units)| *units);
        let bare = units.iter().fold(typed, |t, unit| t.trim_end_matches(unit).trim_end());
        let value = match bare.is_empty() {
            true => None,
            false => match figure(bare) {
                Some(v) => Some(v),
                None => return false,
            },
        };
        let mut ripple = self.ripple_of(net);
        said(&mut ripple, which, value) && self.set_ripple(ripple, cx)
    }

    /// Keeps what is said of one supply with the rest of the setup. A supply with nothing said goes.
    fn set_ripple(&mut self, ripple: Ripple, cx: &mut Context<Self>) -> bool {
        let name = ripple.net.clone();
        let is_plain = ripple
            == Ripple {
                net: name.clone(),
                ..Ripple::default()
            };
        self.change_setup(cx, |s| {
            let all = &mut s.setup.ripples;
            all.retain(|r| r.net != name);
            if !is_plain {
                all.push(ripple);
            }
        });
        self.network_follows_figures(cx);
        true
    }
}
