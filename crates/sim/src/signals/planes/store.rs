//! What is kept from one via to the next. Most vias of a board are of a few sizes, and nearly all of
//! the work is in what a barrel does by itself.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, PoisonError};

use super::Number;
use super::patterns::{Patterns, Size};
use super::space::Space;
use super::stack::Gap;

/// Figures as their bits, which can be looked up.
type Figures<const N: usize> = [u64; N];
type Kept<K, V> = Mutex<HashMap<K, V>>;

#[derive(Default)]
pub struct Store {
    patterns: Kept<(Figures<2>, Size), Option<Arc<Patterns>>>,
    lone: Kept<(Figures<6>, Size), Arc<Space>>,
}

fn bits<const N: usize>(figures: [f64; N]) -> Figures<N> {
    figures.map(f64::to_bits)
}

/// Works it out if it is not there. Two threads may both do so, which does no harm.
fn kept<K: Eq + Hash, V: Clone>(store: &Kept<K, V>, key: K, make: impl FnOnce() -> V) -> V {
    let known = store.lock().unwrap_or_else(PoisonError::into_inner).get(&key).cloned();
    known.unwrap_or_else(|| {
        let made = make();
        let mut store = store.lock().unwrap_or_else(PoisonError::into_inner);
        store.entry(key).or_insert(made).clone()
    })
}

impl Store {
    pub fn patterns(&self, barrel: f64, opening: f64, size: Size) -> Option<Arc<Patterns>> {
        kept(&self.patterns, (bits([barrel, opening]), size), || {
            Patterns::new(barrel, opening, size).map(Arc::new)
        })
    }

    pub fn lone(&self, gap: &Gap, radius: f64, patterns: &Arc<Patterns>, hertz: Number) -> Arc<Space> {
        let figures = bits([
            gap.height,
            gap.permittivity,
            radius,
            patterns.opening(),
            hertz.re,
            hertz.im,
        ]);
        kept(&self.lone, (figures, patterns.size), || {
            Arc::new(Space::lone(gap, radius, patterns, hertz))
        })
    }
}
