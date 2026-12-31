//! The noise analysis: its command, and reading one back.
//!
//! Written as eeschema/dialogs/dialog_sim_command.cpp writes it, `.noise v(out, ref) V1 dec 10 1 1Meg`,
//! and read as eeschema/sim/spice_circuit_model.cpp, ParseNoiseCommand, reads it.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! ngspice gives the noise density at the output and referred to the input, in V/√Hz or A/√Hz,
//! and both integrated over the band: the ngspice manual, section 15.3.4 ".NOISE".

use super::analysis::{Analysis, Scale, frequencies};

impl Analysis {
    pub(super) fn noise_command(&self) -> Result<String, String> {
        let Self::Noise {
            output,
            reference,
            source,
            scale,
            points,
            start,
            stop,
        } = self
        else {
            return Err(String::new());
        };
        let named = |text: &str| !text.trim().is_empty() && !text.contains([' ', ',', '(', ')']);
        if !named(output) {
            return Err("Name the output net, such as /out.".into());
        }
        if !reference.trim().is_empty() && !named(reference) {
            return Err("The reference net is one net, such as /in, or nothing.".into());
        }
        if !named(source) {
            return Err("Name the input source, such as V1.".into());
        }
        let against = match reference.trim() {
            "" => String::new(),
            net => format!(", {net}"),
        };
        let spread = frequencies(*scale, points, start, stop)?;
        Ok(format!(
            ".noise v({}{against}) {} {spread}",
            output.trim(),
            source.trim()
        ))
    }

    pub(super) fn read_noise(line: &str) -> Option<Self> {
        let rest = line.trim().get(6..)?.trim_start();
        let inside = rest.strip_prefix("v(").or_else(|| rest.strip_prefix("V("))?;
        let (nets, after) = inside.split_once(')')?;
        let mut nets = nets.split([',', ' ', '\t']).filter(|n| !n.is_empty());
        let (output, reference) = (nets.next()?.to_owned(), nets.next().unwrap_or("").to_owned());
        let words: Vec<&str> = after.split_whitespace().collect();
        Some(Self::Noise {
            output,
            reference,
            source: words.first()?.to_string(),
            scale: Scale::read(words.get(1)?)?,
            points: words.get(2)?.to_string(),
            start: words.get(3)?.to_string(),
            stop: words.get(4)?.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(output: &str, reference: &str, source: &str) -> Analysis {
        let Analysis::Noise {
            scale,
            points,
            start,
            stop,
            ..
        } = Analysis::new(4)
        else {
            unreachable!()
        };
        Analysis::Noise {
            output: output.into(),
            reference: reference.into(),
            source: source.into(),
            scale,
            points,
            start,
            stop,
        }
    }

    #[test]
    fn noise_is_written_and_read_as_kicad_does() {
        assert_eq!(
            noise("/out", "", "V1").command().unwrap(),
            ".noise v(/out) V1 dec 10 1 1Meg"
        );
        let against = noise("/out", "/ref", "V1");
        assert_eq!(against.command().unwrap(), ".noise v(/out, /ref) V1 dec 10 1 1Meg");
        assert_eq!(Analysis::read(&against.command().unwrap()), Some(against));
        // KiCad leaves a space where "save all" would be.
        let read = Analysis::read(".noise v(/out) V1 oct 5 10 100k ").unwrap();
        assert_eq!(read.command().unwrap(), ".noise v(/out) V1 oct 5 10 100k");
    }

    #[test]
    fn noise_without_its_nets_is_refused() {
        assert!(noise("", "", "V1").command().unwrap_err().contains("output net"));
        assert!(noise("/out", "a b", "V1").command().is_err());
        assert!(noise("/out", "", "").command().unwrap_err().contains("input source"));
        assert_eq!(Analysis::read(".noise /out V1 dec 10 1 1k"), None);
    }
}
