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
    BarePins,
    SocketStrip,
    EdgeSocket,
    BoardToBoard,
    SpringContacts,
    FlexConnector,
    SolderWire,
    Dip,
    Sip,
    IcSocket,
    LeverSocket,
    JLeaded,
    DirectFet,
    TopLed,
    PowerLed,
    OpticalSensor,
    LightPipe,
    AudioJack,
    Xlr,
    PowerJack,
    DinSocket,
    FibreJack,
    ModularJack,
    UsbSocket,
    Cage,
    CardSocket,
    Coaxial,
    DinConnector,
    DSub,
    PowerPlug,
    BananaSocket,
    Pin,
    TestPoint,
    SpringContact,
    BoltTerminal,
    Potentiometer,
    SlidePotentiometer,
    Trimmer,
    RotaryEncoder,
    RotarySwitch,
    KeySwitch,
    SlideSwitch,
    RockerSwitch,
    ReedSwitch,
    CoinCell,
    Supercapacitor,
    BatteryHolder,
    FilmCapacitor,
    Varistor,
    Choke,
    Filter,
    RfComponent,
    Shunt,
    ChipArray,
    RadioModule,
    BoardModule,
    Shield,
    Antenna,
    Display,
    SegmentDisplay,
    Sensor,
    PressureSensor,
    CurrentSensor,
    Heatsink,
    Valve,
    RelaySocket,
    CardLatch,
    Inductor,
    AxialInductor,
    AirCoil,
    CylinderCrystal,
    Oscillator,
    TantalumCapacitor,
    VibrationMotor,
    AudioPlug,
    FlexTail,
    PottedModule,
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
            Self::BarePins => "Angled pin header",
            Self::SocketStrip => "Socket strip",
            Self::EdgeSocket => "Card edge socket",
            Self::BoardToBoard => "Board-to-board connector",
            Self::SpringContacts => "Spring contacts",
            Self::FlexConnector => "FFC/FPC connector",
            Self::SolderWire => "Soldered wire",
            Self::Dip => "DIP",
            Self::Sip => "SIP",
            Self::IcSocket => "IC socket",
            Self::LeverSocket => "Zero insertion force socket",
            Self::JLeaded => "PLCC and SOJ",
            Self::DirectFet => "DirectFET",
            Self::TopLed => "LED",
            Self::PowerLed => "Power LED",
            Self::OpticalSensor => "Optical sensor",
            Self::LightPipe => "Light pipe",
            Self::AudioJack => "Audio jack",
            Self::Xlr => "XLR or speakON connector",
            Self::PowerJack => "Barrel jack",
            Self::DinSocket => "DIN socket",
            Self::FibreJack => "Fibre optic connector",
            Self::ModularJack => "Modular jack",
            Self::UsbSocket => "USB socket",
            Self::Cage => "Module cage",
            Self::CardSocket => "Card socket",
            Self::Coaxial => "Coaxial connector",
            Self::DinConnector => "DIN 41612 connector",
            Self::DSub => "D-Sub connector",
            Self::PowerPlug => "Battery connector",
            Self::BananaSocket => "Banana socket",
            Self::Pin => "Pin",
            Self::TestPoint => "Test point",
            Self::SpringContact => "Spring contact",
            Self::BoltTerminal => "Terminal for a bolt",
            Self::Potentiometer => "Potentiometer",
            Self::SlidePotentiometer => "Slide potentiometer",
            Self::Trimmer => "Trimmer",
            Self::RotaryEncoder => "Rotary encoder",
            Self::RotarySwitch => "Rotary switch",
            Self::KeySwitch => "Key switch",
            Self::SlideSwitch => "Slide switch",
            Self::RockerSwitch => "Rocker switch",
            Self::ReedSwitch => "Reed switch",
            Self::CoinCell => "Coin cell",
            Self::Supercapacitor => "Supercapacitor",
            Self::BatteryHolder => "Battery holder",
            Self::FilmCapacitor => "Film capacitor",
            Self::Varistor => "Varistor",
            Self::Choke => "Common mode choke",
            Self::Filter => "Filter",
            Self::RfComponent => "RF component",
            Self::Shunt => "Shunt",
            Self::ChipArray => "Chip array",
            Self::RadioModule => "Radio module",
            Self::BoardModule => "Board on headers",
            Self::Shield => "Shield",
            Self::Antenna => "Antenna",
            Self::Display => "Display",
            Self::SegmentDisplay => "Seven-segment display",
            Self::Sensor => "Sensor",
            Self::PressureSensor => "Pressure sensor",
            Self::CurrentSensor => "Current transducer",
            Self::Heatsink => "Heatsink",
            Self::Valve => "Valve",
            Self::RelaySocket => "Relay socket",
            Self::CardLatch => "Card latch",
            Self::Inductor => "Inductor",
            Self::AxialInductor => "Axial inductor",
            Self::AirCoil => "Air coil",
            Self::CylinderCrystal => "Cylinder crystal",
            Self::Oscillator => "Oscillator",
            Self::TantalumCapacitor => "Tantalum capacitor",
            Self::VibrationMotor => "Vibration motor",
            Self::AudioPlug => "Audio plug",
            Self::FlexTail => "Flat cable",
            Self::PottedModule => "Potted module",
        }
    }

    /// Whether it has a front, away from the pads of its contacts: the side a connector's mate comes from, or a tab.
    pub(super) fn has_front(self) -> bool {
        self.at_the_edge()
            || self.has_nose()
            || matches!(
                self,
                Self::WireHeader
                    | Self::LockHeader
                    | Self::CellHeader
                    | Self::BoxHeader
                    | Self::TabPackage
                    | Self::SmallTransistor
                    | Self::BarePins
                    | Self::SocketStrip
                    | Self::EdgeSocket
                    | Self::BoardToBoard
                    | Self::SpringContacts
                    | Self::FlexConnector
                    | Self::DinConnector
                    | Self::CylinderCrystal
            )
    }

    /// Whether a shaft, a lever or a port comes out of its body: upwards, unless its name says that it lies.
    pub(super) fn has_nose(self) -> bool {
        matches!(
            self,
            Self::Potentiometer
                | Self::SlidePotentiometer
                | Self::Trimmer
                | Self::RotaryEncoder
                | Self::RotarySwitch
                | Self::SlideSwitch
                | Self::RockerSwitch
                | Self::PressureSensor
                | Self::VibrationMotor
                | Self::AudioPlug
        )
    }

    /// Whether its contacts stand closer along the part than from row to row.
    pub(super) fn in_long_rows(self) -> bool {
        matches!(
            self,
            Self::SocketStrip | Self::EdgeSocket | Self::BoardToBoard | Self::SpringContacts | Self::FlexConnector
        )
    }

    /// Whether its x is across its rows of leads and its y along them.
    pub(super) fn leads_across(self) -> bool {
        matches!(
            self,
            Self::Sot
                | Self::Soic
                | Self::Ssop
                | Self::Qfp
                | Self::Qfn
                | Self::Bga
                | Self::Dip
                | Self::IcSocket
                | Self::JLeaded
                | Self::SegmentDisplay
        )
    }

    /// Whether its front goes to the edge of the board, or over it.
    pub(super) fn at_the_edge(self) -> bool {
        matches!(
            self,
            Self::AudioJack
                | Self::Xlr
                | Self::PowerJack
                | Self::DinSocket
                | Self::FibreJack
                | Self::ModularJack
                | Self::UsbSocket
                | Self::Cage
                | Self::CardSocket
                | Self::Coaxial
                | Self::DSub
                | Self::PowerPlug
                | Self::BananaSocket
        )
    }
}
