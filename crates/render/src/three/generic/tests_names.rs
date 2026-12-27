//! What names of packages say, in each of the styles that are read.

use super::{Family, names::read};

#[test]
fn kicad_names_give_family_and_sizes() {
    let soic = read("Package_SO:SOIC-8_3.9x4.9mm_P1.27mm").unwrap();
    assert_eq!(soic.family, Some(Family::Soic));
    assert_eq!(
        (soic.leads, soic.width, soic.length, soic.pitch),
        (Some(8), Some(3.9), Some(4.9), Some(1.27))
    );
    let chip = read("Resistor_SMD:R_0603_1608Metric").unwrap();
    assert_eq!((chip.family, chip.kind.as_str()), (Some(Family::ChipResistor), "0603"));
    let qfn = read("QFN-28-1EP_4x4mm_P0.4mm").unwrap();
    assert_eq!(
        (qfn.family, qfn.leads, qfn.length, qfn.pitch),
        (Some(Family::Qfn), Some(28), Some(4.0), Some(0.4))
    );
    let header = read("PinHeader_2x05_P2.54mm_Vertical").unwrap();
    assert_eq!(
        (header.family, header.grid, header.pitch),
        (Some(Family::PinHeader), Some([2, 5]), Some(2.54))
    );
    let elco = read("CP_Elec_6.3x7.7").unwrap();
    assert_eq!(
        (elco.family, elco.diameter, elco.height),
        (Some(Family::Electrolytic), Some(6.3), Some(7.7))
    );
    let crystal = read("Crystal_SMD_5032-2Pin_5.0x3.2mm").unwrap();
    assert_eq!(
        (crystal.length, crystal.width, crystal.kind.as_str()),
        (Some(5.0), Some(3.2), "5032")
    );
}

#[test]
fn easyeda_names_give_family_and_sizes() {
    let soic = read("${EASYEDA2KICAD}/easyeda2kicad.3dshapes/SOIC-8_L4.9-W3.9-H1.7-LS6.0-P1.27.wrl").unwrap();
    let got = (
        soic.family,
        soic.leads,
        soic.length,
        soic.width,
        soic.height,
        soic.span,
        soic.pitch,
    );
    assert_eq!(
        got,
        (
            Some(Family::Soic),
            Some(8),
            Some(4.9),
            Some(3.9),
            Some(1.7),
            Some(6.0),
            Some(1.27)
        )
    );
    let sot = read("SOT-23-6_L2.9-W1.6-H1.5-LS2.8-P0.95").unwrap();
    assert_eq!(
        (sot.family, sot.kind.as_str(), sot.leads, sot.span),
        (Some(Family::Sot), "SOT-23-6", Some(6), Some(2.8))
    );
    let tssop = read("TSSOP-20_L6.5-W4.4-H1.0-LS6.4-P0.65").unwrap();
    assert_eq!(
        (tssop.family, tssop.leads, tssop.height),
        (Some(Family::Ssop), Some(20), Some(1.0))
    );
    let qfn = read("easyeda2kicad:VQFN-29_L4.0-W4.0-P0.40-BL").unwrap();
    assert_eq!(
        (qfn.family, qfn.leads, qfn.pitch, qfn.height),
        (Some(Family::Qfn), Some(29), Some(0.4), None)
    );
    let chip = read("C0805_L2.0-W1.3-H1.3").unwrap();
    assert_eq!(
        (chip.family, chip.length, chip.width, chip.height),
        (Some(Family::ChipCapacitor), Some(2.0), Some(1.3), Some(1.3))
    );
    assert_eq!(read("easyeda2kicad:R0603").unwrap().family, Some(Family::ChipResistor));
    let led = read("LED0603-RD_RED").unwrap();
    assert_eq!((led.family, led.light), (Some(Family::ChipLed), Some("RED")));
    let socket = read("easyeda2kicad:HDR-TH_4P-P2.54-V-F").unwrap();
    assert_eq!((socket.family, socket.leads), (Some(Family::Socket), Some(4)));
    let through = read("LED-TH_BD3.8-P2.54-FD_BLUE").unwrap();
    assert_eq!(
        (through.family, through.diameter, through.light),
        (Some(Family::ThroughHoleLed), Some(3.8), Some("BLUE"))
    );
    assert_eq!(
        read("USB-C-SMD_G-SWITCH_GT-USB-7010ASV").unwrap().family,
        Some(Family::UsbC)
    );
    assert_eq!(
        read("SMB_L4.4-W3.6-LS5.3-RD").unwrap().family,
        Some(Family::MouldedDiode)
    );
}

#[test]
fn ipc_names_give_family_and_sizes() {
    let chip = read("RESC1608X55N").unwrap();
    assert_eq!(
        (chip.family, chip.length, chip.width, chip.height),
        (Some(Family::ChipResistor), Some(1.6), Some(0.8), Some(0.55))
    );
    let diode = read("BAS16J,135:SOD2512X80N").unwrap();
    assert_eq!(
        (diode.family, diode.span, diode.width, diode.height),
        (Some(Family::SodDiode), Some(2.5), Some(1.2), Some(0.8))
    );
}

#[test]
fn names_of_other_things_are_refused() {
    let refused = [
        "TestPoint:TestPoint_Pad_D1.5mm",
        "easyeda2kicad:BAT-SMD_BH-18650-B5BA016",
        "easyeda2kicad:CONN-SMD_1.25-4PWB",
        "MountingHole:MountingHole_3.2mm_M3",
        "Jumper:SolderJumper-3_P1.3mm_Bridged12_RoundedPad1.0x1.5mm",
        "easyeda2kicad:WIRELM-SMD_ESP32-C6-WROOM-1",
        "R_Array_Convex_4x0603",
        "C_Disc_D5.0mm_W2.5mm_P5.00mm",
        "",
    ];
    for name in refused {
        assert_eq!(read(name).and_then(|n| n.family), None, "{name}");
    }
    // Sizes that no package has are not sizes.
    assert_eq!(read("SOIC-8_L0-W-3-Hinf").unwrap().length, None);
}
