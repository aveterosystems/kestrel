//! The typefaces the app brings with it.

/// Geist in its middle weight, which the cube beside the 3D view also draws its letters with.
pub(crate) const MEDIUM: &[u8] = include_bytes!("../fonts/Geist-Medium.ttf");

/// Geist for the window, and IBM Plex Sans Condensed for names on copper and pads.
pub(crate) const FONTS: [&[u8]; 5] = [
    include_bytes!("../fonts/Geist-Regular.ttf"),
    MEDIUM,
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/IBMPlexSansCondensed-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexSansCondensed-SemiBold.ttf"),
];
