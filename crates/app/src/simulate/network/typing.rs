//! What the user types of a supply: its voltage, how much it may ripple, by how much its current steps, how far up the target holds,
//! and its regulator.

use ecad_model::NetId;
use ecad_sim::Ripple;
use gpui::Context;

use crate::{
    simulate::{Figure, figures::figure},
    workspace::Workspace,
};

impl Workspace {
    /// Takes in a figure typed for a supply's decoupling. False if it can't be one.
    pub(in crate::simulate) fn ripple_figure_typed(
        &mut self,
        what: Figure,
        typed: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let blank = typed.is_empty();
        let number = |units: &[&str], range: std::ops::RangeInclusive<f64>| {
            let bare = units.iter().fold(typed, |t, unit| t.trim_end_matches(unit).trim_end());
            figure(bare).filter(|v| range.contains(v))
        };
        let (net, change): (NetId, Box<dyn FnOnce(&mut Ripple)>) = match what {
            Figure::SupplyVolts(net) => {
                let Some(v) = number(&["V"], 0.01..=10_000.) else {
                    return blank && self.set_ripple(net, |r| r.volts = None, cx);
                };
                (net, Box::new(move |r| r.volts = Some(v)))
            }
            Figure::Ripple(net) => {
                let Some(v) = number(&["%"], 0.001..=100.) else {
                    return blank && self.set_ripple(net, |r| r.share = None, cx);
                };
                (net, Box::new(move |r| r.share = Some(v / 100.)))
            }
            Figure::Step(net) => {
                let Some(v) = number(&["A"], 1e-6..=10_000.) else {
                    return blank && self.set_ripple(net, |r| r.step = None, cx);
                };
                (net, Box::new(move |r| r.step = Some(v)))
            }
            Figure::UpTo(net) => {
                let Some(v) = number(&["MHz"], 0.01..=1000.) else {
                    return blank && self.set_ripple(net, |r| r.up_to = None, cx);
                };
                (net, Box::new(move |r| r.up_to = Some(v * 1e6)))
            }
            Figure::RegulatorOhms(net) => {
                let Some(v) = number(&["mΩ", "m"], 0. ..=10_000.) else {
                    return blank && self.set_ripple(net, |r| r.ohms = None, cx);
                };
                (net, Box::new(move |r| r.ohms = Some(v / 1e3)))
            }
            Figure::RegulatorHenries(net) => {
                let Some(v) = number(&["nH"], 0. ..=100_000.) else {
                    return blank && self.set_ripple(net, |r| r.henries = None, cx);
                };
                (net, Box::new(move |r| r.henries = Some(v * 1e-9)))
            }
            _ => return false,
        };
        self.set_ripple(net, change, cx)
    }

    /// Changes what is said of one supply and keeps it with the rest of the setup. A supply with nothing said goes.
    fn set_ripple(&mut self, net: NetId, change: impl FnOnce(&mut Ripple), cx: &mut Context<Self>) -> bool {
        let mut ripple = self.ripple_of(net);
        change(&mut ripple);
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
