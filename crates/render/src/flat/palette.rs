//! Which place in the shader's lists each layer and colour has.

/// Layers that are not in the file: holes and rings that belong to several at once, and the bare board.
pub(crate) const THROUGH: usize = 128;
pub(crate) const VIAS: usize = 129;
pub(crate) const BOARD: usize = 130;
/// Where lit pads and vias go.
pub(crate) const LIT: usize = 131;
pub(crate) const LAYERS: usize = 132;

/// Colours after those of the layers.
#[derive(Clone, Copy)]
#[repr(u32)]
pub(crate) enum Palette {
    Hole = LAYERS as u32,
    Faint,
    Ink,
    Ground,
    Gold,
    Error,
    Action,
    ActionFaint,
    OnCopper,
    OnGold,
    Halo,
    /// Connections still to route, and those of the lit nets.
    Route,
    RouteHalo,
    LitRoute,
    LitRouteHalo,
    /// Marks where something is wrong.
    Flag,
    FlagHalo,
    WarningFlag,
    WarningFlagHalo,
    /// Round the one that is looked at.
    FlagGlow,
}
pub(crate) const PALETTE: usize = LAYERS + 20;
