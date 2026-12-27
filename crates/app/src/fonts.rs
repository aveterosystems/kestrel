//! The typefaces the app brings with it.

use std::sync::Arc;

use gpui::{FontFeatures, Styled};

/// Geist in its middle weight, which the cube beside the 3D view also draws its letters with.
pub(crate) const MEDIUM: &[u8] = include_bytes!("../fonts/Geist-Medium.ttf");

/// Geist for the window, and IBM Plex Sans Condensed for names on copper and pads.
pub(crate) const FONTS: [&[u8]; 5] = [
    include_bytes!("../fonts/Geist-Regular.ttf"),
    MEDIUM,
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    ecad_text::plex::REGULAR,
    ecad_text::plex::SEMIBOLD,
];

/// Gives a view the letters of the window, with figures of equal width. Tooltips need it as well: they are drawn outside
/// the workspace, and take the system's font without it, which not every system has.
pub(crate) fn lettered<E: Styled>(view: E) -> E {
    view.font_family("Geist")
        .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
}
