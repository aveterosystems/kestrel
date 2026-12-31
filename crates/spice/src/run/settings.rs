//! The settings of an analysis one at a time, as they are typed in boxes: what each is called,
//! its unit, and whether what was typed can stand.

use super::analysis::{Analysis, Scale, positive, value};

/// One setting of an analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Setting {
    /// The net whose noise is found.
    Output,
    /// The net it is measured against; none is ground.
    Reference,
    Source,
    Start,
    Stop,
    Step,
    Points,
}

impl Analysis {
    /// Its settings in the order they are shown, each with what is typed for it.
    pub fn settings(&self) -> Vec<(Setting, &str)> {
        match self {
            Self::OperatingPoint => vec![],
            Self::DcSweep {
                source,
                start,
                stop,
                step,
            } => {
                vec![
                    (Setting::Source, source),
                    (Setting::Start, start),
                    (Setting::Stop, stop),
                    (Setting::Step, step),
                ]
            }
            Self::Ac {
                points, start, stop, ..
            } => {
                vec![
                    (Setting::Points, points),
                    (Setting::Start, start),
                    (Setting::Stop, stop),
                ]
            }
            Self::Transient { step, stop, start } => {
                vec![(Setting::Step, step), (Setting::Stop, stop), (Setting::Start, start)]
            }
            Self::Noise {
                output,
                reference,
                source,
                points,
                start,
                stop,
                ..
            } => vec![
                (Setting::Output, output),
                (Setting::Reference, reference),
                (Setting::Source, source),
                (Setting::Points, points),
                (Setting::Start, start),
                (Setting::Stop, stop),
            ],
        }
    }

    /// The name of a setting in sentences, such as "Stop time".
    pub fn label(&self, setting: Setting) -> &'static str {
        match (self, setting) {
            (_, Setting::Output) => "Output",
            (_, Setting::Reference) => "Reference",
            (Self::Noise { .. }, Setting::Source) => "Input source",
            (_, Setting::Source) => "Source",
            (_, Setting::Points) => "Points",
            (Self::Ac { .. } | Self::Noise { .. }, Setting::Start) => "Start frequency",
            (Self::Ac { .. } | Self::Noise { .. }, Setting::Stop) => "Stop frequency",
            (Self::Transient { .. }, Setting::Start) => "Start time",
            (Self::Transient { .. }, Setting::Stop) => "Stop time",
            (Self::Transient { .. }, Setting::Step) => "Time step",
            (_, Setting::Start) => "Start",
            (_, Setting::Stop) => "Stop",
            (_, Setting::Step) => "Step",
        }
    }

    /// The unit that stands after what is typed: `V` or `A` for a sweep, by the source.
    pub fn unit(&self, setting: Setting) -> &'static str {
        match (self, setting) {
            (_, Setting::Source | Setting::Output | Setting::Reference) => "",
            (Self::DcSweep { source, .. }, _) if source.starts_with(['I', 'i']) => "A",
            (Self::DcSweep { .. }, _) => "V",
            (Self::Ac { scale, .. } | Self::Noise { scale, .. }, Setting::Points) => match scale {
                Scale::Decade => "per decade",
                Scale::Octave => "per octave",
                Scale::Linear => "in all",
            },
            (Self::Ac { .. } | Self::Noise { .. }, _) => "Hz",
            _ => "s",
        }
    }

    /// Puts in what was typed for one setting, or says why it can't stand. Whether the settings
    /// fit together, such as a stop after the start, is for [`Analysis::command`] to say.
    pub fn set(&mut self, setting: Setting, typed: &str) -> Result<(), String> {
        let label = self.label(setting);
        let typed = typed.trim();
        let must_be_above_zero = match (&*self, setting) {
            (Self::Noise { .. }, Setting::Source) if !is_name(typed) => {
                return Err("Name the input source, such as V1.".into());
            }
            (_, Setting::Source) if !is_name(typed) => {
                return Err("Name the source to sweep, such as V1.".into());
            }
            (_, Setting::Output) if !is_name(typed) => return Err("Name the output net, such as /out.".into()),
            (_, Setting::Reference) if !typed.is_empty() && !is_name(typed) => {
                return Err("The reference net is one net, such as /in, or nothing.".into());
            }
            (_, Setting::Source | Setting::Output | Setting::Reference) => false,
            (_, Setting::Points) => match typed.parse::<u32>() {
                Ok(points) if points > 0 => false,
                _ => return Err("Points must be a whole number above 0.".into()),
            },
            (Self::DcSweep { .. }, Setting::Start | Setting::Stop) => false,
            (Self::Transient { .. }, Setting::Start) => {
                let text = value(label, typed)?;
                if text.starts_with('-') {
                    return Err("Start time can't be before 0.".into());
                }
                false
            }
            _ => true,
        };
        if must_be_above_zero {
            positive(label, typed)?;
        } else if !matches!(
            setting,
            Setting::Source | Setting::Points | Setting::Output | Setting::Reference
        ) {
            value(label, typed)?;
        }
        if let Some(slot) = self.slot(setting) {
            *slot = typed.to_owned();
        }
        Ok(())
    }

    /// Chooses how AC or noise points are spread.
    pub fn set_scale(&mut self, to: Scale) {
        if let Self::Ac { scale, .. } | Self::Noise { scale, .. } = self {
            *scale = to;
        }
    }

    /// How AC or noise points are spread.
    pub fn scale(&self) -> Option<Scale> {
        match self {
            Self::Ac { scale, .. } | Self::Noise { scale, .. } => Some(*scale),
            _ => None,
        }
    }

    fn slot(&mut self, setting: Setting) -> Option<&mut String> {
        match (self, setting) {
            (Self::DcSweep { source, .. } | Self::Noise { source, .. }, Setting::Source) => Some(source),
            (Self::Noise { output, .. }, Setting::Output) => Some(output),
            (Self::Noise { reference, .. }, Setting::Reference) => Some(reference),
            (
                Self::DcSweep { start, .. }
                | Self::Ac { start, .. }
                | Self::Transient { start, .. }
                | Self::Noise { start, .. },
                Setting::Start,
            ) => Some(start),
            (
                Self::DcSweep { stop, .. }
                | Self::Ac { stop, .. }
                | Self::Transient { stop, .. }
                | Self::Noise { stop, .. },
                Setting::Stop,
            ) => Some(stop),
            (Self::DcSweep { step, .. } | Self::Transient { step, .. }, Setting::Step) => Some(step),
            (Self::Ac { points, .. } | Self::Noise { points, .. }, Setting::Points) => Some(points),
            _ => None,
        }
    }
}

/// A name of a net or a part, without spaces or the marks SPICE reads around names.
fn is_name(typed: &str) -> bool {
    !typed.is_empty() && !typed.contains(|c: char| c.is_whitespace() || ",()".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_setting_is_checked_as_it_is_typed() {
        let mut tran = Analysis::new(3);
        assert_eq!(tran.set(Setting::Stop, "-1m"), Err("Stop time must be above 0.".into()));
        assert_eq!(tran.set(Setting::Step, "0"), Err("Time step must be above 0.".into()));
        assert_eq!(
            tran.set(Setting::Start, "-1u"),
            Err("Start time can't be before 0.".into())
        );
        assert_eq!(
            tran.set(Setting::Stop, "two"),
            Err("Stop time isn't a number: two".into())
        );
        assert_eq!(tran.set(Setting::Stop, "5m"), Ok(()));
        assert_eq!(tran.command().unwrap(), ".tran 1u 5m");
        let mut ac = Analysis::new(2);
        assert!(ac.set(Setting::Points, "0").is_err());
        assert_eq!(ac.set(Setting::Points, "20"), Ok(()));
        assert_eq!(ac.unit(Setting::Points), "per decade");
        ac.set_scale(Scale::Linear);
        assert_eq!(ac.unit(Setting::Points), "in all");
        // Each may stand alone though together they don't fit.
        assert_eq!(ac.set(Setting::Start, "10Meg"), Ok(()));
        assert!(ac.command().is_err());
        let mut dc = Analysis::new(1);
        assert_eq!(dc.set(Setting::Start, "-5"), Ok(()));
        assert!(dc.set(Setting::Source, "").is_err());
        assert_eq!(dc.set(Setting::Source, "I1"), Ok(()));
        assert_eq!(dc.unit(Setting::Stop), "A");
        assert_eq!(dc.command().unwrap(), ".dc I1 -5 5 0.1");
        assert!(Analysis::OperatingPoint.settings().is_empty());
        let mut noise = Analysis::new(4);
        assert_eq!(
            noise.set(Setting::Output, ""),
            Err("Name the output net, such as /out.".into())
        );
        assert_eq!(noise.set(Setting::Output, "/out"), Ok(()));
        assert_eq!(noise.set(Setting::Reference, ""), Ok(()));
        assert!(noise.set(Setting::Reference, "a,b").is_err());
        assert!(noise.set(Setting::Source, "").unwrap_err().contains("input source"));
        noise.set_scale(Scale::Octave);
        assert_eq!(noise.unit(Setting::Points), "per octave");
        assert_eq!(noise.label(Setting::Start), "Start frequency");
        assert_eq!(noise.command().unwrap(), ".noise v(/out) V1 oct 10 1 1Meg");
    }
}
