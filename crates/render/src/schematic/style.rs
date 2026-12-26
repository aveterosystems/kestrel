//! How sheets are drawn, whatever their files hold.

use std::sync::Arc;

use ecad_model::NetSettings;

use super::{Lettering, SymbolStyle};

/// What the user chooses about the drawing of every sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetStyle {
    /// What its texts are drawn with.
    pub lettering: Lettering,
    /// Which way its resistors and the like are drawn.
    pub symbols: SymbolStyle,
    /// The design variant it is drawn as. `None` draws the design as it is.
    pub variant: Option<Arc<str>>,
    /// What gives nets the colours that their wires are drawn in. `None` draws them all alike.
    pub net_colours: Option<Arc<NetSettings>>,
}
