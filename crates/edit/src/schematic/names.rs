//! Names that nothing else has.

use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;

/// A random uuid, of the kind KiCad makes.
pub(super) fn new_uuid() -> Arc<str> {
    // The standard library seeds each of these with random numbers from the system, and counts on.
    let half = |n: u8| RandomState::new().hash_one(n);
    let bits = (u128::from(half(0)) << 64) | u128::from(half(1));
    let bits = bits & !(0xf << 76) & !(0x3 << 62) | (0x4 << 76) | (0x2 << 62);
    let hex = format!("{bits:032x}");
    let parts = [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]];
    parts.join("-").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_random_ones_and_differ() {
        let (a, b) = (new_uuid(), new_uuid());
        assert_ne!(a, b);
        assert_eq!((a.len(), &a[14..15]), (36, "4"));
        assert!("89ab".contains(&a[19..20]));
    }
}
