//! How high parts of a family usually are, for those whose name, description and series do not say it.

use super::{Family, Form, Generic, axial, standard::standard, tails::Contacts, wires};

/// What most parts of a family have, where nothing narrower is known. Each figure is one of the series'
/// in `series`, or a standard's.
pub(super) fn usual(generic: &Generic) -> f64 {
    let [length, width, _] = generic.mm();
    let (long, wide) = (length.max(width), length.min(width));
    let upright = generic.form == Form::Upright;
    let through = generic.terminals.iter().any(|t| t.hole);
    match generic.family {
        Family::WireHeader
        | Family::LockHeader
        | Family::CellHeader
        | Family::BoxHeader
        | Family::BarePins
        | Family::SocketStrip
        | Family::EdgeSocket
        | Family::BoardToBoard
        | Family::SpringContacts
        | Family::FlexConnector => connector(generic),
        // As CUI's SJ1 and SJ2 for 3.5 mm plugs, and slim jacks for 6.35 mm ones.
        Family::AudioJack if generic.name.contains("6.35MM") => {
            if upright {
                22.0
            } else {
                wide * 0.8
            }
        }
        Family::AudioJack if upright => 10.0,
        Family::AudioJack => 5.5,
        // KiCad's footprints of the same series that open upwards show how high their fronts are.
        Family::Xlr if generic.name.contains("SPEAKON") => {
            if upright {
                22.0
            } else {
                31.0
            }
        }
        Family::Xlr if upright => 22.0,
        Family::Xlr => length * 0.95,
        // CUI's and Kycon's for 5.5 mm plugs.
        Family::PowerJack if wide < 8.5 => 5.3,
        Family::PowerJack => 11.0,
        Family::DinSocket => wide * 0.8,
        Family::FibreJack => 10.0,
        // The front of IEC 60603-7 with its shield.
        Family::ModularJack if upright => 17.3,
        Family::ModularJack if generic.name.contains("RJ45") => 13.4,
        Family::ModularJack => 11.6,
        Family::UsbSocket => usb(&generic.name, upright),
        // SFF-8432, the cage of an SFP.
        Family::Cage => 9.8,
        Family::CardSocket if long > 40.0 => 5.0,
        Family::CardSocket if long > 21.0 => 2.9,
        Family::CardSocket => 1.7,
        Family::Coaxial => coaxial(&generic.name, upright, long),
        // Vertical halves of DIN 41612 are near 11 mm high, and those on the edge as high as three rows are wide.
        Family::DinConnector => 11.0,
        // The flange of a D-Sub, DIN 41652.
        Family::DSub => 12.5,
        Family::PowerPlug if upright => 13.0,
        Family::PowerPlug if generic.name.contains("XT60") => 8.2,
        Family::PowerPlug => 5.2,
        Family::BananaSocket if upright => 15.0,
        Family::BananaSocket => 13.0,
        Family::BoltTerminal => 10.0,
        Family::Pin => pin(&generic.name),
        Family::SpringContact => (wide * 1.2).clamp(1.5, 7.25),
        Family::TestPoint if through => 4.6,
        Family::TestPoint => 1.4,
        // Shafts come in several lengths: these are the shortest most series have, body included.
        Family::Potentiometer | Family::RotaryEncoder
            if generic.name.contains("HOLE") && !generic.name.contains("MOUNTINGHOLES") =>
        {
            5.0
        }
        Family::Potentiometer | Family::RotaryEncoder if upright => 20.0,
        Family::Potentiometer | Family::RotaryEncoder => length,
        // The lever of a fader, 10 mm over its case.
        Family::SlidePotentiometer => 16.6,
        Family::Trimmer if upright => (wide * 0.6).clamp(1.5, 6.5),
        // A thin one stands on its edge, so it is as high as it is wide.
        Family::Trimmer => length.min(wide * 2.0).max(wide),
        Family::RotarySwitch => 9.0,
        Family::KeySwitch => 15.2,
        Family::SlideSwitch if generic.name.contains("MSK12C02") => 1.4,
        Family::SlideSwitch if wide < 3.0 => 2.5,
        Family::SlideSwitch if through => 7.0,
        Family::SlideSwitch => 3.5,
        Family::RockerSwitch => 9.0,
        Family::ReedSwitch => wide,
        Family::TactileSwitch if through => 5.0,
        Family::TactileSwitch => 3.0,
        // A cell stands on the ends of its tabs, a little over the board.
        Family::Supercapacitor if generic.name.contains("CAP-XX") => 3.2,
        Family::CoinCell | Family::Supercapacitor if wide < long * 0.7 => long + 0.5,
        Family::CoinCell => cell(&generic.name) + 0.8,
        Family::Supercapacitor => 6.0,
        // A holder is about as high as the cell in it is thick: 3.2 mm for a CR2032, 14.5 mm for an AA.
        Family::BatteryHolder if ["2032", "2450", "2998"].iter().any(|n| generic.name.contains(n)) => 5.5,
        Family::BatteryHolder if generic.name.contains("590") => 12.0,
        Family::BatteryHolder if generic.name.contains("AAA") => 12.0,
        Family::BatteryHolder if generic.name.contains("PP3") => 19.0,
        Family::BatteryHolder => 16.0,
        // Film capacitors are near twice as high as they are wide.
        Family::FilmCapacitor => (wide * 1.6).max(6.5),
        Family::Choke if !through => wide * 0.6,
        Family::Choke => long * 0.8,
        Family::Varistor if !through => 3.2,
        Family::Varistor => long,
        // Moulded ones are near half as high as they are wide.
        Family::PowerInductor => (wide * 0.5).clamp(0.5, 8.0),
        Family::Filter if through => wide * 1.0,
        Family::Filter if wide > 5.0 => 3.5,
        Family::Filter => 1.2,
        Family::RfComponent => (wide * 0.45).clamp(0.9, 6.0),
        Family::PottedModule if wide < 15.0 => 39.0,
        Family::PottedModule if generic.name.contains("SENSEAIR") => 8.5,
        Family::PottedModule => 15.0,
        Family::Shunt => (wide * 0.25).max(0.6),
        Family::ChipArray => (wide * 0.45).clamp(0.35, 0.8),
        Family::RadioModule if through => 6.4,
        Family::RadioModule => 2.8,
        // With the plastic of its pin headers, 2.54 mm, and connectors such as USB type B on it.
        Family::BoardModule if long > 60.0 => 15.0,
        Family::BoardModule if through => 7.5,
        Family::BoardModule => 4.0,
        Family::Shield if long > 40.0 => 5.0,
        Family::Shield => 3.0,
        Family::Antenna if generic.name.contains("SW868") => wide,
        Family::Antenna if long > 60.0 => 6.0,
        Family::Antenna if long > 10.0 => 4.0,
        Family::Antenna => 1.2,
        Family::Display if generic.name.contains("DE1") => 2.8,
        Family::Display if long > 100.0 => 14.0,
        Family::Display if through && long > 60.0 => 9.0,
        Family::Display if through => 4.0,
        Family::Display => 1.6,
        Family::SegmentDisplay => 8.0,
        Family::Sensor if generic.form == Form::Round => long * 0.85,
        Family::Sensor if generic.name.contains("AM2302") => {
            if long > 20.0 {
                7.7
            } else {
                25.1
            }
        }
        Family::Sensor if wide > 8.0 => 6.5,
        Family::Sensor => (wide * 0.35).clamp(0.5, 2.5),
        Family::PressureSensor if wide > 9.0 => 7.0,
        Family::PressureSensor => wide * 0.7,
        // Transducers with the conductor inside stand near 12 mm over the board.
        Family::CurrentSensor if long > 40.0 && wide > 30.0 => 22.0,
        Family::CurrentSensor => 12.0,
        // The shortest length most profiles are cut to.
        Family::Heatsink if generic.name.contains("HORIZONTAL") => 10.0,
        Family::Heatsink => 25.4,
        Family::Valve if generic.name.contains("GLIMM") => 13.0,
        Family::Valve => 55.0,
        Family::RelaySocket if generic.name.contains("WELLS") => 13.0,
        Family::RelaySocket => 20.0,
        Family::CardLatch => 4.0,
        Family::VibrationMotor | Family::AudioPlug => long.min(wide),
        Family::FlexTail => 0.2,
        // JEDEC's MS-001 and MS-018, MS-027, and Infineon's drawings of its DirectFETs.
        Family::Dip => 4.6,
        Family::JLeaded if generic.name.contains("PLCC") => 4.4,
        Family::JLeaded => 3.5,
        Family::DirectFet => 0.7,
        // A PLCC-2 of 3.5 by 2.8 mm is 1.9 mm high, a 5 by 5 mm LED 1.6 mm, and chips with a clear top half their width.
        Family::TopLed if wide < 1.9 => (wide * 0.7).max(0.35),
        Family::TopLed => 1.7,
        Family::ThroughHoleLed => 7.0,
        // Cree's XP is 3.45 mm wide and 2 mm high.
        Family::PowerLed => wide * 0.58,
        Family::OpticalSensor => (wide * 0.4).clamp(0.6, 4.0),
        Family::LightPipe => wide.min(8.0),
        // Such as TE's 8-pin DIP socket, and its sockets for PLCC.
        Family::IcSocket if generic.name.contains("PLCC") => 7.6,
        Family::IcSocket => 5.1,
        Family::LeverSocket => 14.0,
        Family::Sip => wide * 2.0 + 1.0,
        // Chips in wafer level packages are 0.3 to 0.65 mm high with their balls.
        Family::Bga if ["CSP", "WLP", "DSBGA"].iter().any(|n| generic.name.contains(n)) => 0.6,
        f if f.leads_across() => standard(f, thin(&generic.name)).height,
        Family::SodDiode => 1.0,
        Family::MouldedDiode => wide.min(2.1),
        Family::SolderWire => wires::height(wires::diameter(generic), !generic.holes.is_empty()),
        // The cap of a TO-46 is low, that of a TO-99 for amplifiers half as high as it is wide, and others are higher.
        Family::MetalCan if generic.name.contains("TO-46") => 2.6,
        Family::MetalCan
            if ["TO-75", "TO-78", "TO-99", "TO-100"]
                .iter()
                .any(|n| generic.name.contains(n)) =>
        {
            4.7
        }
        Family::MetalCan if wide > 7.0 => 6.6,
        Family::MetalCan => 5.3,
        Family::SmallTransistor if generic.form == Form::Upright => 4.5,
        Family::SmallTransistor => 3.6,
        // A bare diode in glass or plastic is near twice as long as thick.
        Family::AxialDiode => axial::height([wide * 2.0, wide], generic.form == Form::Upright),
        // Signal relays, such as Axicom's IM, are near 5.7 mm high.
        Family::Relay if long < 15.5 => 5.65,
        // Low power relays, such as Omron's G2RL, are 15 to 16 mm high.
        Family::Relay => 15.7,
        // Most converters in SIP and DIP cases are 10.2 mm high.
        Family::PowerModule => 10.2,
        // Parts for a few watts are near two thirds of their width; small ones for signals near 5.5 mm.
        Family::Transformer | Family::OpenTransformer => (wide * 0.6).max(5.5),
        // Distributors list Würth's WE-CMB as 5 mm higher than long, in each of three sizes.
        Family::Toroid if upright && generic.name.contains("WE-CMB") => long + 5.0,
        Family::Toroid if upright => long + 0.5,
        Family::AirCoil => long * 0.26,
        // A shielded drum core is as high as it is wide, a pot core lower.
        Family::Inductor if generic.name.contains("SELF") => long * 0.55,
        Family::Inductor => long,
        Family::AxialInductor => axial::height([wide * 2.0, wide], upright),
        Family::CylinderCrystal => {
            generic
                .drawing
                .boxes()
                .next()
                .map_or(wide, |[min, max]| max[0] - min[0])
                + 0.1
        }
        Family::Oscillator => 12.7,
        Family::TantalumCapacitor => 2.0,
        // The core and a layer of wire on both sides, as on Amidon's T30 to T50.
        Family::Toroid => long * 0.45,
        // Such as Star Micronics' QMX, and Murata's PKLCS1212E for surface mounting.
        Family::Buzzer => {
            if through {
                9.0
            } else {
                3.0
            }
        }
        // Fuses and gas discharge tubes have a round or a square section.
        Family::Fuse | Family::GasTube => wide,
        // The plastic of a regular blade fuse in ISO 8820-3 over the board, and of a mini one.
        Family::BladeFuse => long * 0.62,
        Family::ResettableFuse => (long * 1.3).min(30.0),
        // A 5 mm fuse stands 2 mm over the board in its clips, a 6.3 mm one the same.
        Family::FuseClips => wide.min(6.5) + 2.0,
        // An upright holder has to be longer than its 20 mm fuse; Schurter's FPG4 is 32.6 mm high.
        Family::FuseHolder if long < 17.0 && long < wide * 1.2 => 32.6,
        // Keystone's 3555 for blade fuses is this high.
        Family::FuseHolder if through => 11.3,
        Family::FuseHolder => (wide * 1.1).max(4.0),
        // Blocks for surface mounting take a wire pushed in, and are near as high as one pole is wide.
        Family::TerminalBlock if !through => 4.0,
        // Screw terminals with 5 mm pitch are 10 mm high most often.
        Family::TerminalBlock => 10.0,
        Family::UsbC => 3.3,
        family => standard(family, "").height,
    }
}

/// The thickness of a coin cell from its size, such as 3.2 mm for a `CR2032`: after its diameter in millimetres.
fn cell(name: &str) -> f64 {
    let after = name
        .split_once("CR")
        .and_then(|(_, after)| after.get(2..4)?.parse::<f64>().ok());
    after.map_or(3.2, |tenths| tenths / 10.0)
}

/// How far a pin stands above the board: what is left of its length, `L11.0mm`, under the board and in it.
fn pin(name: &str) -> f64 {
    let long = name
        .split(['_', ' '])
        .find_map(|w| w.strip_prefix('L')?.strip_suffix("MM")?.parse::<f64>().ok());
    long.map_or(7.0, |long| (long - 3.0).max(1.0))
}

/// How high USB sockets are, by the openings in the USB specifications: 5.1 mm for type A, 7.8 for type B, 3.1 for
/// mini and 1.8 for micro, with their shells and the way to the board.
fn usb(name: &str, upright: bool) -> f64 {
    let is = |key: &str| name.contains(key);
    match () {
        () if is("STACKED") => 15.6,
        () if is("MICRO") => {
            if upright {
                5.0
            } else {
                2.7
            }
        }
        () if is("MINI") => {
            if upright {
                8.0
            } else {
                3.9
            }
        }
        () if is("USB_B") && upright => 16.0,
        () if is("USB_B") => 11.0,
        () if upright => 14.0,
        () => 7.0,
    }
}

/// How high coaxial connectors are: upright ones by the length of their barrel, others by their base.
fn coaxial(name: &str, upright: bool, long: f64) -> f64 {
    let is = |key: &str| name.contains(key);
    match () {
        () if is("U.FL") => 1.25,
        () if is("COAXIALSWITCH") => 1.4,
        () if is("MMCX") => {
            if upright {
                3.5
            } else {
                3.8
            }
        }
        () if is("SMB") => 8.0,
        () if is("BNC") => {
            if upright {
                20.0
            } else {
                14.5
            }
        }
        () if is("SMA") && upright => 9.5,
        () if is("SMA") => 6.35,
        () => long.min(12.0),
    }
}

/// The word of a chip's name that says how thin it is, such as `WQFN` in `Texas_RGV_WQFN-16`.
fn thin(name: &str) -> &str {
    let of = |w: &&str| ["QFN", "DFN", "SON", "QFP", "SOP"].iter().any(|end| w.ends_with(end));
    name.split([' ', '_', '-']).find(of).unwrap_or("")
}

/// What connectors have that take a plug on wires, which goes by the way from one contact to the next.
fn connector(generic: &Generic) -> f64 {
    let contacts = Contacts::new(generic);
    let upright = generic.form == Form::Upright;
    match generic.family {
        // The box of DIN 41651 is near 9 mm high, and as wide.
        // An angled row of pins stands as high as its strip is wide.
        Family::BarePins => contacts.pitch,
        // Samtec's HLE, and Harwin's M20 for the wider pitches of upright strips.
        Family::SocketStrip => 3.66,
        // Samtec's MECF and HSEC8 stand 8 to 8.8 mm; a card that lies is held at most 4 mm up, as in JEDEC's SO-DIMM.
        Family::EdgeSocket if upright => 8.0,
        Family::EdgeSocket => 4.0,
        // The lowest pairs of most series are stacked 1.5 mm at 0.4 mm pitch, and 3 mm at 0.5 mm and more.
        Family::BoardToBoard if contacts.pitch < 0.45 => 1.0,
        Family::BoardToBoard => 2.8,
        // Samtec's lowest FSI is for boards 3 mm apart.
        Family::SpringContacts => 3.0,
        // Hirose's FH12 and its like at 0.5 mm; those at 1 mm are 2.5 mm high.
        Family::FlexConnector if upright => 5.5,
        Family::FlexConnector if contacts.pitch < 0.45 => 1.0,
        Family::FlexConnector if contacts.pitch < 0.8 => 2.0,
        Family::FlexConnector => 2.5,
        Family::BoxHeader if contacts.pitch < 2.4 => 6.5,
        Family::BoxHeader => 9.0,
        // The cavities of Molex's Mini-Fit Jr are as deep as three contacts are apart, and its walls add 1.2 mm.
        Family::CellHeader if upright => contacts.pitch * 3.05,
        Family::CellHeader => contacts.rows.len() as f64 * contacts.pitch + 1.2,
        // JST's VH, at 3.96 mm.
        Family::LockHeader if upright => contacts.pitch * 2.75,
        // JST's series from 0.8 mm (SUR) to 2.5 mm (XH) are within a fifth of these.
        _ if upright => (contacts.pitch * 3.0).min(12.0),
        _ => (contacts.pitch * 2.4).min(9.0),
    }
}
