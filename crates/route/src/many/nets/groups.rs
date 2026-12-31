//! Nets that lead from one part to another together, such as the lines of a memory card. A person lays them as one
//! bundle, so they look for each other from the first round on.

use ecad_model::NetId;

use crate::many::board::walls::{Owner, owner};

/// The group of each net by its number, and where in it the net comes. A search asks at every step.
#[derive(Clone, Debug, Default)]
pub(in crate::many) struct Groups(Vec<Option<(usize, usize)>>);

impl Groups {
    pub fn new(groups: &[Vec<NetId>]) -> Self {
        let mut of = Vec::new();
        for (group, nets) in groups.iter().enumerate() {
            for (n, &net) in nets.iter().enumerate() {
                let net = usize::from(owner(net));
                if net >= of.len() {
                    of.resize(net + 1, None);
                }
                of[net] = Some((group, n));
            }
        }
        Self(of)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The group of a net and its place in it, by which they are laid one beside the other.
    pub fn place(&self, net: Owner) -> Option<(usize, usize)> {
        self.0.get(usize::from(net)).copied().flatten()
    }

    pub fn are_together(&self, net: Owner, other: Owner) -> bool {
        let group = |net| self.place(net).map(|(group, _)| group);
        group(net).is_some() && group(net) == group(other)
    }
}
