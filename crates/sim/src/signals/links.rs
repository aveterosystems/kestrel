//! The kinds of link a board can have, how quick the edges of each may be, and which words in a name give
//! it away. Tables of data, with one short function that reads them.

use super::Edge;
use super::pairs::other_names;
use super::words::{Word, words};
use crate::Signals;

/// A kind of link, and the quickest edge a transmitter of it may have.
#[derive(Debug, PartialEq)]
pub struct Link {
    /// Projects are saved with it, so it stays as it is.
    pub name: &'static str,
    /// Seconds from 10 to 90 %, or from 20 to 80 %.
    stated: Stated,
    /// Who states that, and of what.
    pub source: &'static str,
}

#[derive(Debug, PartialEq)]
enum Stated {
    From10(f64),
    From20(f64),
}

impl Link {
    pub fn edge(&self) -> Edge {
        match self.stated {
            Stated::From10(seconds) => Edge::from_10_to_90(seconds),
            Stated::From20(rise) => Edge { rise },
        }
    }

    /// The impedance between the halves of a pair of it, in ohms: USB 2.0, 7.1.1, and USB 3.2, 6.7; PCI Express CEM 2.0,
    /// 4.7.8; and 100 Ω by HDMI 1.4, TIA-644-A (LVDS), IEEE 802.3, Serial ATA, SFF-8431 and MIPI D-PHY. `None` for links
    /// that aren't pairs as a whole.
    pub fn pair_ohms(&self) -> Option<f64> {
        let is_one_of = |all: &[&Self]| all.iter().any(|link| link.name == self.name);
        match () {
            () if is_one_of(&[&ORDINARY, &LPDDR4, &DDR4, &DDR3]) => None,
            () if is_one_of(&[&USB2, &USB3]) => Some(90.0),
            () if is_one_of(&[&PCIE]) => Some(85.0),
            () => Some(100.0),
        }
    }

    /// The quickest edge in words, such as "30 ps (20–80 %)".
    pub fn quickest(&self) -> String {
        let (seconds, levels) = match self.stated {
            Stated::From10(seconds) => (seconds, "10–90"),
            Stated::From20(seconds) => (seconds, "20–80"),
        };
        format!("{} ps ({levels} %)", (seconds * 1e13).round() / 10.0)
    }
}

/// What a signal is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Link(&'static Link),
    /// A protocol of the user's own, by its place in [`Signals::protocols`].
    Own(usize, Edge),
    /// It is slow, or switches so seldom that nobody minds what its edges do.
    Slow,
}

impl Kind {
    /// What slow signals are called where a protocol is set. Projects are saved with it.
    pub const SLOW: &str = "Slow";

    /// The one with this name. `None` if there is none any more.
    pub fn called(name: &str, said: &Signals) -> Option<Self> {
        let built_in = LINKS.iter().find(|link| link.name == name);
        let own = || {
            said.own_protocol(name)
                .map(|(i, p)| Self::Own(i, Edge::from_10_to_90(p.seconds)))
        };
        match built_in {
            _ if name == Self::SLOW => Some(Self::Slow),
            Some(link) => Some(Self::Link(link)),
            None => own(),
        }
    }

    pub fn name(self, said: &Signals) -> &str {
        match self {
            Self::Link(link) => link.name,
            Self::Own(i, _) => said.protocols.get(i).map_or("", |p| &p.name),
            Self::Slow => Self::SLOW,
        }
    }
}

use Stated::{From10, From20};

macro_rules! links {
    ($($id:ident: $name:literal, $stated:expr, $source:literal;)*) => {
        $(pub(super) static $id: Link = Link { name: $name, stated: $stated, source: $source };)*
        /// Every kind of link that is built in.
        pub static LINKS: &[&Link] = &[$(&$id),*];
    };
}

// Where a standard states a slew rate, the time is that for the stretch of volts it is measured over. From 20 to
// 80 % takes no less. docs/RETURN_PATHS.md quotes each source and says how it was read.
links! {
    ORDINARY: "Ordinary logic", From10(800e-12),
        "fastest Microchip SAM9X60 pin, 10 pF load";
    PAIR: "LVDS", From20(200e-12), "fastest TI DS90LV049Q-Q1 output";
    PCIE: "PCI Express at 5 GT/s", From20(30e-12), "PCI Express 2.0 draft, 0.15 UI (via Tektronix)";
    PCIE_CLOCK: "PCI Express clock", From20(75e-12),
        "PCI Express CEM, 4 V/ns over 300 mV (via TI SNAA386)";
    USB3: "USB 3", From20(40e-12), "TI TUSB546-DCI (no limit in the standard)";
    USB2: "USB 2.0 High Speed", From10(300e-12), "USB-IF test EL_6";
    HDMI: "HDMI 2.0", From20(42.5e-12), "HDMI test HF1-2 (via Diodes)";
    HDMI_CLOCK: "HDMI clock", From20(75e-12), "HDMI test HF1-2 (via Diodes)";
    DISPLAY_PORT: "DisplayPort", From20(40e-12), "TI TUSB546-DCI, USB 3 side";
    MIPI: "MIPI D-PHY 1.2", From20(50e-12), "Synopsys, MIPI Alliance 2017";
    SFI: "SFI at 10 Gb/s", From20(34e-12), "SFF-8431 4.1, table 12";
    SGMII: "SGMII", From20(100e-12), "TI DP83869HM";
    SATA: "SATA at 6 Gb/s", From20(33e-12), "Serial ATA 3.5a, table 54";
    LPDDR4: "LPDDR4", From20(24.4e-12), "Micron data sheet, 9 V/ns over 0.2 V, memory outputs";
    DDR4: "DDR4", From20(40e-12), "JESD79-4, 9 V/ns over 0.36 V, memory outputs";
    DDR3: "DDR3", From20(48.6e-12), "Micron data sheet, 5 V/ns over 0.24 V, memory outputs";
    ETHERNET: "Ethernet to 1 Gb/s", From10(3e-9), "ANSI X3.263 9.1.6 (via UNH IOL)";
}

/// Words that give a link away.
struct Mark {
    link: &'static Link,
    /// One of these has to be there.
    any: &'static [&'static str],
    /// And one of these, if there are some.
    with: &'static [&'static str],
    /// Only for the two nets of a pair.
    pair: bool,
}

const fn mark(link: &'static Link, any: &'static [&'static str], with: &'static [&'static str], pair: bool) -> Mark {
    Mark { link, any, with, pair }
}

const CLOCK: &[&str] = &["CLK*", "CK*", "REFCLK*", "CKREF*"];
const PCI: &[&str] = &["PCI*", "PEX*", "PEG*"];
const SERIAL: &[&str] = &[
    "SFP*", "SFI*", "XFI*", "QSFP*", "GTH*", "GTX*", "GTY*", "GTP*", "MGT*", "UPHY*",
];

/// The first one that fits counts.
static MARKS: [Mark; 23] = [
    mark(&PCIE_CLOCK, PCI, CLOCK, true),
    mark(&PCIE, PCI, &[], true),
    mark(&PCIE, &["PET", "PER", "PETP", "PETN", "PERP", "PERN"], &[], true),
    mark(&USB3, &["USB*", "SS"], &["TX*", "RX*"], true),
    mark(&USB3, &["SSTX*", "SSRX*"], &[], false),
    mark(&USB3, &["USB*"], &["RXDP", "RXDM", "TXDP", "TXDM"], false),
    mark(&USB2, &["USB*"], &["D", "DP", "DM", "DN"], false),
    mark(&USB2, &["USB*"], &[], true),
    mark(&HDMI_CLOCK, &["HDMI*", "TMDS*", "DVI*"], CLOCK, true),
    mark(&HDMI, &["HDMI*", "TMDS*", "DVI*"], &[], true),
    mark(
        &DISPLAY_PORT,
        &["DP", "EDP", "DISPLAYPORT"],
        &["TX", "ML", "LANE", "D", "L"],
        true,
    ),
    // The main link of DisplayPort, whose lanes many call ML0 to ML3 or DP0 to DP3 and nothing more.
    mark(&DISPLAY_PORT, &["ML"], &[], true),
    mark(&DISPLAY_PORT, &["DP"], &["P", "N"], true),
    mark(&MIPI, &["CSI*", "DSI*", "DPHY*", "MIPI*"], &[], true),
    mark(&SATA, &["SATA*"], &[], true),
    mark(&SGMII, &["SGMII*", "QSGMII*"], &[], true),
    mark(&PAIR, SERIAL, CLOCK, true),
    mark(&SFI, SERIAL, &[], true),
    mark(&ETHERNET, &["ETH*", "MDI", "TRD", "TRX", "TD", "RD"], &[], true),
    mark(&LPDDR4, &["LPDDR*"], &[], false),
    mark(&DDR4, &["DDR4*", "DDR5*"], &[], false),
    mark(&DDR3, &["DDR*", "DQS*"], &[], false),
    mark(&USB2, &["D"], &[], true),
];

/// Resets, enables, lights, buses that a resistor pulls up, and nets that carry no signal at all.
#[rustfmt::skip]
static SLOW: [&str; 101] = [
    "RST", "RESET", "PERST", "POR", "SRST", "HRESET", "EN", "ENABLE", "PEN", "SHDN", "SLEEP", "STBY", "SUSCLK", "DIS",
    "DISABLE", "TXDIS", "RECOVERY", "LED*", "BL", "PG", "PGOOD", "PWRGD", "PWR", "POWER", "GOOD", "DONE", "INIT",
    "PROG", "INT", "IRQ", "ALERT", "FAULT", "FLT", "FLG", "ERR", "WAKE", "PEWAKE", "CLKREQ", "PRSNT", "PRESENT",
    "DET", "DETECT", "HPD", "HPDIN", "HOTPLUG", "CEC", "CC", "SBU", "AUX", "ID", "MODABS", "ABS", "RSSI", "LOS",
    "VCONN", "DISCH", "SCL", "SDA", "I2C", "SMB", "SMBUS", "MDC", "MDIO", "UART", "CTS", "RTS", "CAN", "BOOT",
    "BOOTSEL", "MODE", "STRAP", "CFG", "SEL", "WP", "HOLD", "BTN", "BUTTON", "BUT", "KEY", "SW", "LX", "PHASE",
    "VDRV", "FB", "COMP", "ISET", "ILIM", "SENSE", "MON", "VREF", "VBUS", "ZQ", "NTC", "TEMP", "FAN", "PWM", "TACH",
    "ADC", "XTAL", "XTALIN", "XTALOUT",
];

/// Whether the name of a pair says that it is some serial link, without a word on which.
pub(super) fn is_serial(words: &[Word]) -> bool {
    words.iter().any(|word| word.is_one_of(&["TX", "RX"]))
}

/// Nothing if no word says what it is.
pub(super) fn kind(words: &[Word], pair: bool) -> Option<Kind> {
    let any = |all: &[&str]| words.iter().any(|w| w.is_one_of(all));
    if any(&SLOW) || words.iter().any(|w| w.without_mark().is_one_of(&SLOW)) {
        return Some(Kind::Slow);
    }
    let fits = |m: &&Mark| (pair || !m.pair) && any(m.any) && (m.with.is_empty() || any(m.with));
    MARKS.iter().find(fits).map(|m| Kind::Link(m.link))
}

/// The same for the name of a pin. One that can be many things does not say which of them this is, and one that
/// is no half of a pair says nothing of pairs, such as the D30 of a connector.
pub(super) fn kind_of_pin(function: &str, pair: bool) -> Option<Kind> {
    let words = words(function);
    let open = words.iter().any(|w| w.is_of_a_port() || w.is_one_of(&["GPIO*", "IO*"]));
    (!open && !function.contains(['/', ',']) && !function.contains("{slash}"))
        .then(|| kind(&words, pair && !other_names(function).is_empty()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Protocol;

    fn named(name: &str, pair: bool) -> Option<String> {
        kind(&words(name), pair).map(|kind| kind.name(&Signals::default()).to_owned())
    }

    #[test]
    fn names_from_real_boards_say_what_they_are() {
        // From the CM5 Minima, Jetson AGX Thor baseboard, VME-WREN and Tiny Tapeout boards that come with KiCad.
        for (name, wanted) in [
            ("/M.2/PCIe_{C5x4}.TX3+", Some("PCI Express at 5 GT/s")),
            ("/M.2/M2_M_PET0_P", Some("PCI Express at 5 GT/s")),
            ("/SoM_IO2/PCIe_{C2x1}R_CLK+", Some("PCI Express clock")),
            ("/USB Hub/USBC3_TX_{1}+", Some("USB 3")),
            ("/SoM_IO2/USBSS1.RX+", Some("USB 3")),
            ("/USB_C.D_P", Some("USB 2.0 High Speed")),
            ("/Debugger/D+", Some("USB 2.0 High Speed")),
            ("/CM5/HDMI_PI.D0_P", Some("HDMI 2.0")),
            ("/CM5/HDMI_PI.CK_P", Some("HDMI clock")),
            ("/SoM_IO2/DP0.TX0_C+", Some("DisplayPort")),
            ("/CSI/CAM0.CSI2_CLK+", Some("MIPI D-PHY 1.2")),
            ("/CM5/DPHY0_P.D0_P", Some("MIPI D-PHY 1.2")),
            ("/SFP/SFI_CONN_RX_P", Some("SFI at 10 Gb/s")),
            ("SFP1.TX_P", Some("SFI at 10 Gb/s")),
            ("/SoM_IO2/SFI_REFCLK+", Some("LVDS")),
            ("/CM5/ETH_PI.TRD0_P", Some("Ethernet to 1 Gb/s")),
            ("/USB DP Alt mode/USBC1_SBU_P", Some("Slow")),
            ("/SoM_IO2/DP0.AUX+", Some("Slow")),
            ("RS1_DATA0_P", None),
            ("/Video switch/M1_ML0_N", Some("DisplayPort")),
            ("/USB-C port 1/C1_DP0_N", Some("DisplayPort")),
        ] {
            assert_eq!(named(name, true).as_deref(), wanted, "{name}");
        }
        for (name, wanted) in [
            ("/DDR4-PS.DQ17", Some("DDR4")),
            ("/DDR4-PS.RSTN", Some("Slow")),
            ("Net-(U21-USB3DN_RXDP3)", Some("USB 3")),
            ("Net-(U21-USB2DN_DM3)", Some("USB 2.0 High Speed")),
            ("/CM5/PCIE_PI.nWAKE", Some("Slow")),
            ("/M.2/PCIe_{C1x1}.~{RST}", Some("Slow")),
            ("/CM5/ETH_nLED_ACTIVITY", Some("Slow")),
            ("/I2C_{SYS}.SCL", Some("Slow")),
            ("PWR_EN", Some("Slow")),
            // Too little to go by.
            ("/RP2040/QSPI_SD0", None),
            ("uio4", None),
            ("Net-(R5-Pad1)", None),
            ("Net-(U1-DP)", None),
            ("UART_TX", Some("Slow")),
            ("TX", None),
            ("/USB DP Alt mode/USBC1_SSEQ0", None),
        ] {
            assert_eq!(named(name, false).as_deref(), wanted, "{name}");
        }
    }

    #[test]
    fn a_pin_with_many_uses_says_nothing() {
        assert_eq!(kind_of_pin("SCL", false), Some(Kind::Slow));
        for pin in ["GPIO29_ADC3", "PA9/I2C1_SCL", "PB6_SCL", "SDA{slash}SDIO", "Pin_1"] {
            assert_eq!(kind_of_pin(pin, false), None, "{pin}");
        }
        assert_eq!(kind_of_pin("D+", true), Some(Kind::Link(&USB2)));
        for pin in ["d30", "D"] {
            assert_eq!(kind_of_pin(pin, true), None, "{pin}");
        }
    }

    #[test]
    fn every_name_finds_its_own_kind_again() {
        let mut said = Signals::default();
        for link in LINKS {
            assert_eq!(Kind::called(link.name, &said), Some(Kind::Link(link)));
        }
        assert_eq!(Kind::called(Kind::SLOW, &said), Some(Kind::Slow));
        assert_eq!(Kind::called("Mine", &said), None);
        said.protocols = vec![Protocol {
            name: "Mine".into(),
            seconds: 1e-10,
        }];
        let own = Kind::called("Mine", &said).unwrap();
        assert_eq!(
            (own, own.name(&said)),
            (Kind::Own(0, Edge::from_10_to_90(1e-10)), "Mine")
        );
    }

    #[test]
    fn edges_are_quoted_as_their_source_states_them() {
        assert_eq!(HDMI.quickest(), "42.5 ps (20–80 %)");
        assert_eq!(USB2.quickest(), "300 ps (10–90 %)");
        assert!((USB2.edge().rise - 197.0e-12).abs() < 0.1e-12 && HDMI.edge().rise == 42.5e-12);
    }
}
