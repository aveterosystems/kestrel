//! The boxes on the page that figures are typed in.

use ecad_edit::{Command, SheetSetting, StackEdit};
use ecad_model::{MM, Nm};
use ecad_sim::Profile;
use gpui::{Context, Div, InteractiveElement, Styled, TextAlign, Window, px};

use super::via_rules;
use crate::{
    editing::{amount, typed::new_box},
    settings::Unit,
    workspace::{Selection, Workspace},
};

/// What a box is for. Sheets go by their place in the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Figure {
    Thickness(usize),
    Permittivity(usize),
    LossTangent(usize),
    /// The frequency the two above hold at, in gigahertz.
    SpecFrequency(usize),
    /// Rz of copper in micrometres, of its upper face or its lower one.
    Roughness(usize, bool),
    /// How thick the finished board was ordered.
    Ordered,
    /// Of an impedance profile, by its place among them.
    Ohms(usize),
    Gap(usize),
    /// The most for a kind of via, by its place among them.
    AspectRatio(usize),
    StackedMicrovias,
}

/// A thickness as it is ordered, with its unit.
pub(super) fn thin_in_words(length: Nm, unit: Unit) -> String {
    let name = if unit == Unit::Mil { "mil" } else { "µm" };
    format!("{} {name}", thin(length, unit))
}

/// Without needless noughts.
fn thin(length: Nm, unit: Unit) -> String {
    match unit {
        Unit::Mm => format!("{}", length as f64 / 1e3),
        Unit::Mil => format!("{}", (length as f64 / 254.).round() / 100.),
    }
}

impl Figure {
    fn name(self) -> &'static str {
        match self {
            Self::Thickness(_) => "Thickness",
            Self::Permittivity(_) => "Dielectric constant",
            Self::LossTangent(_) => "Loss tangent",
            Self::SpecFrequency(_) => "Spec frequency",
            Self::Roughness(_, true) => "Rz of the upper face",
            Self::Roughness(_, false) => "Rz of the lower face",
            Self::Ordered => "Target thickness",
            Self::Ohms(_) => "Impedance",
            Self::Gap(_) => "Gap",
            Self::AspectRatio(_) => "Aspect ratio",
            Self::StackedMicrovias => "Max stacked microvias",
        }
    }

    /// What can be said to be empty.
    fn placeholder(self) -> &'static str {
        match self {
            Self::Ordered | Self::AspectRatio(_) | Self::StackedMicrovias => "Any",
            Self::Gap(_) => "Least",
            // KiCad takes 1 GHz where the file says none.
            Self::SpecFrequency(_) => "1",
            _ => "–",
        }
    }

    /// The change to the stack that was typed. `None` for what is no part of it.
    fn read(self, typed: &str, unit: Unit) -> Result<Option<(usize, SheetSetting)>, String> {
        Ok(Some(match self {
            Self::Thickness(i) => (i, SheetSetting::Thickness(amount::thickness(typed, unit)?)),
            Self::Permittivity(i) => (i, SheetSetting::Permittivity(amount::plain(typed)?)),
            Self::LossTangent(i) => (i, SheetSetting::LossTangent(amount::plain(typed)?)),
            Self::SpecFrequency(i) => (i, SheetSetting::SpecFrequency(read_gigahertz(typed)?)),
            Self::Roughness(i, upper) => (
                i,
                SheetSetting::Roughness {
                    upper,
                    rz: read_roughness(typed)?,
                },
            ),
            _ => return Ok(None),
        }))
    }
}

/// The thickness a board can be ordered in. Nothing means that it does not matter.
fn read_ordered(typed: &str, unit: Unit) -> Result<Option<Nm>, String> {
    if typed.is_empty() {
        return Ok(None);
    }
    let length = amount::length(typed, unit)?;
    if !(MM / 10..=10 * MM).contains(&length) {
        return Err("Board thickness must be 0.1 to 10 mm.".into());
    }
    Ok(Some(length))
}

/// Hertz, from gigahertz.
fn read_gigahertz(typed: &str) -> Result<f64, String> {
    let gigahertz = amount::plain(typed.trim_end_matches(['G', 'H', 'z', ' ']))?;
    Ok((gigahertz * 1e9).round())
}

/// Nanometres, from micrometres. Nothing means that it isn't known.
fn read_roughness(typed: &str) -> Result<Option<Nm>, String> {
    if typed.is_empty() {
        return Ok(None);
    }
    let micrometres = amount::plain(typed.trim_end_matches(['µ', 'u', 'm', ' ']))?;
    Ok(Some((micrometres * 1e3).round() as Nm))
}

/// The ohms of a profile.
fn read_ohms(typed: &str) -> Result<f64, String> {
    let ohms = amount::plain(typed.trim_end_matches(['Ω', ' ']))?;
    if (10. ..=300.).contains(&ohms) {
        Ok(ohms)
    } else {
        Err("Impedance must be 10 to 300 Ω.".into())
    }
}

/// The gap of a pair. Nothing means the smallest that the rules allow.
fn read_gap(typed: &str, unit: Unit) -> Result<Option<Nm>, String> {
    if typed.is_empty() {
        return Ok(None);
    }
    let gap = amount::length(typed, unit)?;
    if (20_000..=MM).contains(&gap) {
        Ok(Some(gap))
    } else {
        Err("The gap must be 0.02 to 1 mm.".into())
    }
}

impl Workspace {
    pub(super) fn stack_box(&mut self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let shown = self.stack_figure(figure);
        let about = (self.stack_page.version, Selection::Nothing);
        let make = |window: &mut Window, cx: &mut Context<Self>| {
            let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
                this.stack_figure_entered(figure, leaving, window, cx)
            };
            let state = new_box(figure.name().into(), entered, window, cx);
            state.update(cx, |state, cx| state.set_text_align(TextAlign::Right, cx));
            state
        };
        let theme = self.theme.clone();
        self.stack_page
            .boxes
            .show(&figure, (shown, figure.placeholder(), about), make, &theme, window, cx)
            .h(px(23.))
            .px(px(7.))
            .rounded(px(6.))
            .debug_selector(|| format!("{figure:?}"))
    }

    fn stack_figure(&self, figure: Figure) -> String {
        let sheet = |i: usize| self.design.board.stackup.get(i);
        let plain = |v: Option<f64>| v.map_or(String::new(), |v| v.to_string());
        match figure {
            Figure::Thickness(i) => sheet(i).map_or(String::new(), |s| thin(s.thickness, self.unit())),
            Figure::Permittivity(i) => plain(sheet(i).and_then(|s| s.permittivity)),
            Figure::LossTangent(i) => plain(sheet(i).and_then(|s| s.loss_tangent)),
            Figure::SpecFrequency(i) => plain(sheet(i).and_then(|s| s.spec_frequency).map(|f| f / 1e9)),
            Figure::Roughness(i, upper) => {
                let faces = sheet(i).map(|s| s.roughness).unwrap_or_default();
                plain(if upper { faces.upper } else { faces.lower }.map(|rz| rz as f64 / 1e3))
            }
            Figure::Ordered => {
                let ordered = self.simulation.setup.ordered_thickness;
                ordered.map_or(String::new(), |v| self.unit().show(v as f64, 2))
            }
            Figure::Ohms(i) => plain(self.profile(i).map(|p| p.ohms)),
            Figure::Gap(i) => {
                let gap = self.profile(i).and_then(|p| p.gap);
                gap.map_or(String::new(), |v| self.unit().show(v as f64, 3))
            }
            Figure::AspectRatio(_) | Figure::StackedMicrovias => via_rules::shown(&self.design.board.via_rules, figure),
        }
    }

    /// Makes the change that was typed, or says why it cannot be done.
    fn stack_figure_entered(&mut self, figure: Figure, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((words, shown, (version, _))) = self.stack_page.boxes.typed(&figure, cx) else {
            return;
        };
        if words == shown || version != self.stack_page.version {
            return self.fill_stack_box(figure, window, cx);
        }
        match self.enter_stack_figure(figure, &words, cx) {
            Ok(()) => self.fill_stack_box(figure, window, cx),
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", figure.name()), cx);
                self.fill_stack_box(figure, window, cx);
            }
            Err(why) => self.stack_page.boxes.refuse(&figure, why),
        }
        cx.notify();
    }

    fn enter_stack_figure(&mut self, figure: Figure, words: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let unit = self.unit();
        if let Some(rules) = via_rules::typed_rules(&self.design.board.via_rules, figure, words)? {
            return self.try_stack(StackEdit::ViaRules(rules), cx);
        }
        let Some((sheet, to)) = figure.read(words, unit)? else {
            return self.enter_wish(figure, words, cx);
        };
        let mirrored = self.stack_page.keep_symmetric;
        self.try_stack(StackEdit::Sheet { sheet, to, mirrored }, cx)
    }

    /// Makes a change to the stack, or says why the board cannot have it.
    fn try_stack(&mut self, edit: StackEdit, cx: &mut Context<Self>) -> Result<(), String> {
        Command::Stack(edit.clone())
            .on(&self.design.board)
            .map_err(|why| why.to_string())?;
        self.change_stack(edit, cx);
        Ok(())
    }

    /// What is asked of the board and not said by its file, so it is kept with the setup.
    fn enter_wish(&mut self, figure: Figure, words: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let unit = self.unit();
        match figure {
            Figure::Ordered => {
                let ordered = read_ordered(words, unit)?;
                self.change_setup(cx, |s| s.setup.ordered_thickness = ordered);
            }
            Figure::Ohms(i) => {
                let ohms = read_ohms(words)?;
                self.change_profile(i, |profile| profile.ohms = ohms, cx);
            }
            Figure::Gap(i) => {
                let gap = read_gap(words, unit)?;
                self.change_profile(i, |profile| profile.gap = gap, cx);
            }
            _ => {}
        }
        Ok(())
    }

    fn profile(&self, i: usize) -> Option<&Profile> {
        self.simulation.setup.signals.profiles.get(i)
    }

    fn change_profile(&mut self, i: usize, change: impl FnOnce(&mut Profile), cx: &mut Context<Self>) {
        self.change_setup(cx, |s| {
            if let Some(profile) = s.setup.signals.profiles.get_mut(i) {
                change(profile);
            }
        });
    }

    fn fill_stack_box(&mut self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.stack_figure(figure);
        let about = (self.stack_page.version, Selection::Nothing);
        self.stack_page.boxes.fill(&figure, words, about, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thin_sheets_are_shown_and_read_in_units_that_suit_them() {
        assert_eq!(thin(35_000, Unit::Mm), "35");
        assert_eq!(thin(210_400, Unit::Mm), "210.4");
        assert_eq!(thin_in_words(35_000, Unit::Mil), "1.38 mil");
        assert_eq!(thin_in_words(35_000, Unit::Mm), "35 µm");
        assert_eq!(amount::thickness("210.4", Unit::Mm), Ok(210_400));
        assert_eq!(amount::thickness("0.2mm", Unit::Mm), Ok(200_000));
        assert_eq!(amount::thickness("2", Unit::Mil), Ok(50_800));
        assert_eq!(amount::plain("4,5"), Ok(4.5));
        assert!(amount::plain("4 mm").is_err() && amount::thickness("thin", Unit::Mm).is_err());
    }

    #[test]
    fn spec_frequencies_are_typed_in_gigahertz() {
        assert_eq!(read_gigahertz("1"), Ok(1e9));
        assert_eq!(read_gigahertz("0.01 GHz"), Ok(1e7));
        assert_eq!(read_gigahertz("2,5"), Ok(2.5e9));
        assert!(read_gigahertz("fast").is_err() && read_gigahertz("").is_err());
    }

    #[test]
    fn roughness_is_typed_in_micrometres_and_may_be_unknown() {
        assert_eq!(read_roughness("3.048"), Ok(Some(3_048)));
        assert_eq!(read_roughness("4,445 µm"), Ok(Some(4_445)));
        assert_eq!(read_roughness("0.5um"), Ok(Some(500)));
        assert_eq!(read_roughness(""), Ok(None));
        assert!(read_roughness("rough").is_err());
    }

    #[test]
    fn a_board_is_ordered_in_a_thickness_that_is_made() {
        assert_eq!(read_ordered("1.6", Unit::Mm), Ok(Some(1_600_000)));
        assert_eq!(read_ordered("0.1", Unit::Mm), Ok(Some(100_000)));
        assert_eq!(read_ordered("", Unit::Mm), Ok(None));
        for wrong in ["0.09", "10.1", "-1", "thick"] {
            assert!(read_ordered(wrong, Unit::Mm).is_err(), "{wrong}");
        }
    }

    #[test]
    fn profiles_keep_to_what_tracks_can_have() {
        assert_eq!((read_ohms("10"), read_ohms("300 Ω")), (Ok(10.), Ok(300.)));
        assert!(
            ["9.9", "301", "", "50 mm"]
                .iter()
                .all(|wrong| read_ohms(wrong).is_err())
        );
        assert_eq!(read_gap("", Unit::Mm), Ok(None));
        assert_eq!(
            (read_gap("0.02", Unit::Mm), read_gap("5", Unit::Mil)),
            (Ok(Some(20_000)), Ok(Some(127_000)))
        );
        assert!(
            ["0.019", "1.01", "wide"]
                .iter()
                .all(|wrong| read_gap(wrong, Unit::Mm).is_err())
        );
    }
}
