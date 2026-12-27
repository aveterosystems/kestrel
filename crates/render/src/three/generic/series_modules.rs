//! Heights of modules, displays, sensors, batteries and filters, each from its maker's datasheet, in the same form as
//! `series`. Data only: `heights` looks them up.

#[rustfmt::skip]
pub(super) const MODULES: &[(&str, f64, &str)] = &[
    // Batteries and their holders
    ("TRUPOWER_BH-331P", 17.0, "TruPower BH-331P"),
    ("MPD_BK-18650-PC2", 21.41, "MPD BK-18650"),
    ("MPD_BH-18650-PC", 21.31, "MPD BH-18650"),
    // Radio modules
    ("RAK811", 1.7, "RAKwireless RAK811"),
    ("RMC20452T", 2.55, "Raspberry Pi RM2"),
    ("ESP32-S2-MINI-1", 2.4, "Espressif ESP32-S2-MINI-1"),
    ("ESP32-S2-MINI-1U", 2.4, "Espressif ESP32-S2-MINI-1"),
    ("ESP32-C6-MINI-1", 2.4, "Espressif ESP32-C6-MINI-1"),
    ("ESP32-WROOM-32UE", 3.2, "Espressif ESP32-WROOM-32E"),
    ("ESP32-WROOM-32D", 3.1, "Espressif ESP32-WROOM-32D"),
    ("ESP32-S2-WROVER", 3.3, "Espressif ESP32-S2-WROVER"),
    ("NINA-B111", 2.2, "u-blox NINA-B1"),
    ("SIM800C", 2.3, "SIMCom SIM800C"),
    ("SIM900", 3.0, "SIMCom SIM900"),
    ("ONION_OMEGA2S", 2.8, "Onion Omega2S"),
    // A LED, up to the shoulders of its leads
    ("LED_BL-FL7680RGB", 6.9, "BetLux BL-FL7680"),
    // Chokes
    ("T60405-S6123-X140", 33.0, "VAC T60405-S6123-X140"),
    ("PULSEELECTRONICS_PH9455*", 28.0, "Pulse PH9455"),
    // Antennas
    ("ABRACON_PRO-OB-440", 3.53, "Abracon PRO-OB-440"),
    ("ABRACON_PRO-OB-471", 4.93, "Abracon PRO-OB-471"),
    ("ASTROCAST_AST50127", 4.0, "Astrocast AST50127"),
    // Displays
    ("NHD-C0220BIZ", 6.8, "Newhaven NHD-C0220BiZ"),
    ("NHD-C0220BIZ-FSRGB", 6.8, "Newhaven NHD-C0220BiZ"),
    ("D1X8K", 8.0, "Cromatek D1x8K"),
    ("SX39-1", 7.0, "Kingbright SA39"),
    ("SA15-11", 12.5, "Kingbright SA15"),
    // Sensors
    ("MICS_5X7MM", 1.55, "SGX Sensortech MiCS"),
    ("INFINEON_PG-LLGA-5-2", 1.2, "Infineon IM73A135"),
    ("AMS_OLGA12", 1.4, "ams OSRAM TMF882x"),
    // Filters
    ("SRF0905", 5.0, "Bourns SRF0905"),
    ("PZB300", 16.0, "KEMET PZB300"),
];
