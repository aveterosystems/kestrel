//! How high parts of a family usually are, for those whose name, description and series do not say it.

use super::{Family, Form, Generic, axial, standard::standard, tails::Contacts, wires};

/// What most parts of a family have, where nothing narrower is known. Each figure is one of the series'
/// in `series`, or a standard's.
pub(super) fn usual(generic: &Generic) -> f64 {
    let [length, width, _] = generic.mm();
    let (long, wide) = (length.max(width), length.min(width));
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
        // JEDEC's MS-001 and MS-018, MS-027, and Infineon's drawings of its DirectFETs.
        Family::Dip => 4.6,
        Family::JLeaded if generic.name.contains("PLCC") => 4.4,
        Family::JLeaded => 3.5,
        Family::DirectFet => 0.7,
        // A PLCC-2 of 3.5 by 2.8 mm is 1.9 mm high, a 5 by 5 mm LED 1.6 mm, and chips with a clear top half their width.
        Family::TopLed if wide < 1.9 => (wide * 0.7).max(0.35),
        Family::TopLed => 1.7,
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
        _ => 10.0,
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
