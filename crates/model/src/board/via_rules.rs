//! What a board asks of its vias beyond their spans: what each kind gets, how deep it may be for its width, whether a
//! via may be in a pad, and how many microvias may stand on each other. KiCad's files have no place for any of it.

use crate::{Cover, ViaKind};

/// What may become of a via in a pad that is soldered on its face.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViaInPad {
    /// As KiCad, which has no rule for it.
    #[default]
    Allowed,
    /// Only when filled and capped, IPC-4761 type VII, so that no solder runs down the hole.
    FilledAndCapped,
    Refused,
}

/// What a board asks of the vias of one kind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KindRules {
    /// What closes the hole of a new via of this kind. What it leaves open is as the board has it.
    pub cover: Cover,
    /// How many times deeper than wide its hole may be. `None` for no limit.
    pub aspect_ratio: Option<f64>,
}

/// What a board asks of its vias that KiCad's files have no place for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViaRules {
    /// Through, blind, buried and micro, as [`ViaRules::of`] finds them.
    pub kinds: [KindRules; 4],
    pub in_pad: ViaInPad,
    /// How many microvias may stand on each other. One means that they must be staggered. `None` for any number.
    pub stacked_microvias: Option<u8>,
}

impl ViaRules {
    pub fn of(&self, kind: ViaKind) -> &KindRules {
        &self.kinds[kind as usize]
    }

    pub fn of_mut(&mut self, kind: ViaKind) -> &mut KindRules {
        &mut self.kinds[kind as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_its_own_rules() {
        let mut rules = ViaRules::default();
        rules.of_mut(ViaKind::Micro).aspect_ratio = Some(1.0);
        rules.of_mut(ViaKind::Blind).cover.filled = Some(true);
        assert_eq!(rules.of(ViaKind::Micro).aspect_ratio, Some(1.0));
        assert_eq!(rules.of(ViaKind::Blind).cover.filled, Some(true));
        assert_eq!(rules.of(ViaKind::Through), &KindRules::default());
        assert_eq!(rules.of(ViaKind::Buried), &KindRules::default());
    }
}
