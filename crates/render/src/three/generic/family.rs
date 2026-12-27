//! The kinds of part Kestrel can build, and what each is called.

/// The kinds of package Kestrel can build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    ChipResistor,
    ChipCapacitor,
    ChipInductor,
    ChipFuse,
    ChipLed,
    PowerInductor,
    SodDiode,
    MouldedDiode,
    Sot,
    Soic,
    Ssop,
    Qfp,
    Qfn,
    Bga,
    Crystal,
    Electrolytic,
    PinHeader,
    Socket,
    TactileSwitch,
    UsbC,
    ThroughHoleLed,
    Relay,
    PowerModule,
    Transformer,
    OpenTransformer,
    Toroid,
    Buzzer,
    Fuse,
    BladeFuse,
    ResettableFuse,
    GasTube,
    FuseClips,
    FuseHolder,
    TerminalBlock,
    WireHeader,
    LockHeader,
    CellHeader,
    BoxHeader,
    TabPackage,
    MetalCan,
    SmallTransistor,
    AxialDiode,
}

impl Family {
    /// Its name for the user.
    pub fn name(self) -> &'static str {
        match self {
            Self::ChipResistor => "Chip resistor",
            Self::ChipCapacitor => "Chip capacitor",
            Self::ChipInductor => "Chip inductor",
            Self::ChipFuse => "Chip fuse",
            Self::ChipLed => "Chip LED",
            Self::PowerInductor => "Power inductor",
            Self::SodDiode => "SOD diode",
            Self::MouldedDiode => "Moulded diode",
            Self::Sot => "SOT",
            Self::Soic => "SOIC",
            Self::Ssop => "TSSOP and SSOP",
            Self::Qfp => "QFP",
            Self::Qfn => "QFN and DFN",
            Self::Bga => "BGA",
            Self::Crystal => "Crystal",
            Self::Electrolytic => "Electrolytic",
            Self::PinHeader => "Pin header",
            Self::Socket => "Socket",
            Self::TactileSwitch => "Tactile switch",
            Self::UsbC => "USB-C socket",
            Self::ThroughHoleLed => "Through-hole LED",
            Self::Relay => "Relay",
            Self::PowerModule => "Power module",
            Self::Transformer => "Transformer",
            Self::OpenTransformer => "Transformer with an open core",
            Self::Toroid => "Toroid",
            Self::Buzzer => "Buzzer",
            Self::Fuse => "Fuse",
            Self::BladeFuse => "Blade fuse",
            Self::ResettableFuse => "Resettable fuse",
            Self::GasTube => "Gas discharge tube",
            Self::FuseClips => "Fuse in clips",
            Self::FuseHolder => "Fuse holder",
            Self::TerminalBlock => "Terminal block",
            Self::WireHeader => "Wire-to-board header",
            Self::LockHeader => "Header with friction lock",
            Self::CellHeader => "Power header",
            Self::BoxHeader => "Box header",
            Self::TabPackage => "Package with a cooling tab",
            Self::MetalCan => "Metal can",
            Self::SmallTransistor => "TO-92",
            Self::AxialDiode => "Axial diode",
        }
    }

    /// Whether it has a front, away from the pads of its contacts: the side a connector's mate comes from, or a tab.
    pub(super) fn has_front(self) -> bool {
        matches!(
            self,
            Self::WireHeader
                | Self::LockHeader
                | Self::CellHeader
                | Self::BoxHeader
                | Self::TabPackage
                | Self::SmallTransistor
        )
    }
}
