//! The words in the names of nets, net classes and pins.

/// One word of a name, in capitals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Word(String);

impl Word {
    /// Whether it is one of these, whatever number follows it. One with a star only has to begin like that.
    pub(super) fn is_one_of(&self, all: &[&str]) -> bool {
        let stem = self.0.trim_end_matches(|c: char| c.is_ascii_digit());
        all.iter().any(|word| match word.strip_suffix('*') {
            Some(start) => self.0.starts_with(start),
            None => self.0 == *word || stem == *word,
        })
    }

    /// Whether it is a pin of a port, such as PA9.
    pub(super) fn is_of_a_port(&self) -> bool {
        let mut letters = self.0.chars();
        letters.next() == Some('P')
            && letters.next().is_some_and(|c| c.is_ascii_uppercase())
            && letters.as_str().starts_with(|c: char| c.is_ascii_digit())
    }

    /// The same without the letter that marks a signal that is active when low, as in RSTN.
    pub(super) fn without_mark(&self) -> Self {
        Self(self.0.strip_suffix('N').unwrap_or(&self.0).to_owned())
    }
}

/// The words of a name without its sheet. A net that is called after a pin has the words of that pin.
pub(super) fn words(name: &str) -> Vec<Word> {
    let name = name.rsplit('/').next().unwrap_or(name).replace("{slash}", " ");
    let pin = name.strip_prefix("Net-(").and_then(|rest| rest.split_once('-'));
    let name = pin.map_or(&*name, |(_, pin)| pin);
    let parts = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let word = |part: &str| {
        // A small n before capitals marks a signal that is active when low, as in nRST.
        let bare = part
            .strip_prefix('n')
            .filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
        Word(bare.unwrap_or(part).to_uppercase())
    };
    parts.map(word).collect()
}

/// The reference of the part that a net is called after, if nobody gave it a name.
pub(super) fn called_after(name: &str) -> Option<&str> {
    let name = name.rsplit('/').next().unwrap_or(name);
    Some(name.strip_prefix("Net-(")?.split_once('-')?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_apart_into_words() {
        for (name, wanted) in [
            ("/PCIe/PCIe_{C4x8}.TX0+", vec!["PCIE", "C4X8", "TX0"]),
            ("/x/~{RST}", vec!["RST"]),
            ("PCIE_PI.nWAKE", vec!["PCIE", "PI", "WAKE"]),
            ("Net-(U3-USB3DN_RXDP2)", vec!["USB3DN", "RXDP2"]),
            ("SDO{slash}out1", vec!["SDO", "OUT1"]),
            ("net", vec!["NET"]),
            ("", vec![]),
        ] {
            let found: Vec<String> = words(name).into_iter().map(|w| w.0).collect();
            assert_eq!(found, wanted, "{name}");
        }
        assert_eq!(called_after("/leds/Net-(D12-A)"), Some("D12"));
        assert_eq!(called_after("LED"), None);
    }

    #[test]
    fn numbers_after_a_word_do_not_matter() {
        let word = |w: &str| Word(w.into());
        assert!(word("DDR4").is_one_of(&["DDR"]) && word("DDR4").is_one_of(&["DDR4"]));
        assert!(!word("DDRX").is_one_of(&["DDR"]) && word("USBSS1").is_one_of(&["USB*"]));
        assert!(word("PG12").is_of_a_port() && !word("PG").is_of_a_port() && !word("PET0").is_of_a_port());
        assert!(word("RSTN").without_mark().is_one_of(&["RST"]));
    }
}
