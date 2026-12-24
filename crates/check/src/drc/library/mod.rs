//! Footprints that their library does not have, or has in another form.
//!
//! - `alike`: whether a footprint is still the one in its library; `pads`, `shapes` and `zones`: the same for
//!   what is in it
//! - `pairs`: pairing up two lists that need not have the same order
//! - `turned_over`: the footprint of a library as it is on the bottom of a board
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_library_parity.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

mod alike;
mod pads;
mod pairs;
mod shapes;
mod turned_over;
mod zones;

use ecad_rules::Item;

use super::checks::{Check, item_of, items, never_near};
use super::{Finding, Kind, Scene};

pub(super) const LIBRARY: Check = Check {
    kinds: &[Kind::LibraryMissing, Kind::LibraryMismatch],
    subjects: |scene| items(scene, |_, item| matches!(item, Item::Footprint(_))),
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, Item::Footprint(own))) = item_of(scene, subject) else {
            return;
        };
        // Without the libraries nobody knows, and whoever runs the checks says so.
        let libraries = scene.rules.settings().library_footprints.as_ref();
        let kind = match libraries.and_then(|all| all.by_name.get(&own.library)) {
            Some(Err(why)) => return out.push(at(own, Kind::LibraryMissing, id).noting(&**why)),
            Some(Ok(library)) if !alike::is_alike(scene, own, library) => Kind::LibraryMismatch,
            _ => return,
        };
        out.push(at(own, kind, id).noting(&*own.library));
    },
};

fn at(own: &ecad_model::Footprint, kind: Kind, id: ecad_rules::ItemId) -> Finding {
    Finding::new(kind, [id], own.place.at)
}
