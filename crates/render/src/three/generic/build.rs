//! Which builder makes which family.

use super::{
    Family, Generic, axial, boards, cans, cases, cells, coaxial, connectors, controls, cooling, displays, flex, fuses,
    jacks, leaded, lights, posts, power_plugs, sensors, shells, shroud, small, sockets, solid::Solid, strips, switches,
    tabbed, terminal_block, through_hole, windings, wires,
};

impl Generic {
    /// The package in its own frame: the middle at the origin, leads pointing along x.
    pub(super) fn solid(&self) -> Solid {
        let mut solid = Solid::default();
        match self.family {
            Family::ChipResistor
            | Family::ChipCapacitor
            | Family::ChipInductor
            | Family::ChipFuse
            | Family::ChipLed => small::chip(self, &mut solid),
            Family::PowerInductor => small::power_inductor(self, &mut solid),
            Family::SodDiode | Family::MouldedDiode | Family::TantalumCapacitor => small::diode(self, &mut solid),
            Family::Crystal => small::crystal(self, &mut solid),
            Family::Sot | Family::Soic | Family::Ssop | Family::Qfp => leaded::gull_wing(self, &mut solid),
            Family::Qfn => leaded::no_leads(self, &mut solid),
            Family::Bga => leaded::balls(self, &mut solid),
            Family::Electrolytic => through_hole::electrolytic(self, &mut solid),
            Family::ThroughHoleLed => through_hole::led(self, &mut solid),
            Family::PinHeader | Family::Socket => connectors::header(self, &mut solid),
            Family::UsbC => connectors::usb_c(self, &mut solid),
            Family::Relay => cases::relay(self, &mut solid),
            Family::PowerModule | Family::Transformer | Family::ReedSwitch => cases::block(self, &mut solid),
            Family::Buzzer => cases::buzzer(self, &mut solid),
            Family::OpenTransformer => windings::transformer(self, &mut solid),
            Family::AirCoil => windings::air_coil(self, &mut solid),
            Family::CylinderCrystal => cans::crystal(self, &mut solid),
            Family::Toroid => windings::toroid(self, &mut solid),
            Family::Fuse | Family::GasTube => fuses::fuse(self, &mut solid),
            Family::BladeFuse => fuses::blade(self, &mut solid),
            Family::ResettableFuse => fuses::resettable(self, &mut solid),
            Family::FuseClips => fuses::clips(self, &mut solid),
            Family::FuseHolder => fuses::holder(self, &mut solid),
            Family::TerminalBlock => terminal_block::terminal_block(self, &mut solid),
            Family::DinConnector | Family::WireHeader | Family::LockHeader | Family::CellHeader | Family::BoxHeader => {
                shroud::header(self, &mut solid)
            }
            Family::TabPackage => tabbed::tabbed(self, &mut solid),
            Family::MetalCan => cans::can(self, &mut solid),
            Family::SmallTransistor => cans::small(self, &mut solid),
            Family::AxialDiode | Family::AxialInductor => axial::axial(self, &mut solid),
            Family::BarePins => shroud::header(self, &mut solid),
            Family::SocketStrip => strips::socket_strip(self, &mut solid),
            Family::EdgeSocket => strips::edge_socket(self, &mut solid),
            Family::BoardToBoard => strips::board_to_board(self, &mut solid),
            Family::SpringContacts => strips::spring_contacts(self, &mut solid),
            Family::FlexConnector => flex::flex(self, &mut solid),
            Family::SolderWire => wires::wires(self, &mut solid),
            Family::Dip => sockets::dual_in_line(self, &mut solid),
            Family::Sip => sockets::single_in_line(self, &mut solid),
            Family::IcSocket => sockets::socket(self, &mut solid),
            Family::LeverSocket => sockets::lever_socket(self, &mut solid),
            Family::JLeaded => leaded::j_leads(self, &mut solid),
            Family::TopLed => lights::top_led(self, &mut solid),
            Family::PowerLed => lights::power_led(self, &mut solid),
            Family::OpticalSensor => lights::optical(self, &mut solid),
            Family::LightPipe => lights::light_pipe(self, &mut solid),
            Family::AudioJack | Family::Xlr | Family::PowerJack | Family::DinSocket | Family::FibreJack => {
                jacks::jack(self, &mut solid)
            }
            Family::DSub | Family::ModularJack | Family::UsbSocket | Family::Cage | Family::CardSocket => {
                shells::shell(self, &mut solid)
            }
            Family::Coaxial => coaxial::coaxial(self, &mut solid),
            Family::PowerPlug | Family::BananaSocket => power_plugs::poles(self, &mut solid),
            Family::Pin | Family::TestPoint | Family::SpringContact | Family::BoltTerminal => {
                posts::post(self, &mut solid)
            }
            Family::Potentiometer
            | Family::SlidePotentiometer
            | Family::Trimmer
            | Family::RotaryEncoder
            | Family::RotarySwitch => controls::control(self, &mut solid),
            Family::KeySwitch | Family::TactileSwitch | Family::SlideSwitch | Family::RockerSwitch => {
                switches::switch(self, &mut solid)
            }
            Family::CoinCell | Family::Supercapacitor => cells::cell(self, &mut solid),
            Family::BatteryHolder => cells::holder(self, &mut solid),
            Family::FilmCapacitor
            | Family::Varistor
            | Family::Choke
            | Family::Filter
            | Family::RfComponent
            | Family::PottedModule
            | Family::Inductor
            | Family::Oscillator => cases::block(self, &mut solid),
            Family::CurrentSensor => sensors::transducer(self, &mut solid),
            Family::CardLatch => cases::card_latch(self, &mut solid),
            Family::RelaySocket => cases::relay_socket(self, &mut solid),
            Family::Shunt => small::shunt(self, &mut solid),
            Family::ChipArray => sensors::chip_array(self, &mut solid),
            Family::RadioModule => boards::module(self, &mut solid),
            Family::BoardModule => boards::board(self, &mut solid),
            Family::Shield => boards::shield(self, &mut solid),
            Family::Antenna => sensors::antenna(self, &mut solid),
            Family::Display => displays::display(self, &mut solid),
            Family::SegmentDisplay => displays::digits(self, &mut solid),
            Family::Sensor | Family::PressureSensor => sensors::sensor(self, &mut solid),
            Family::Heatsink => cooling::heatsink(self, &mut solid),
            Family::Valve => cooling::valve(self, &mut solid),
            Family::VibrationMotor | Family::AudioPlug => controls::control(self, &mut solid),
            Family::FlexTail => cases::flat(self, &mut solid),
            Family::DirectFet => small::metal_lid(self, &mut solid),
        }
        solid
    }
}
