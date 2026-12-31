//! The published rules that the finders go by. Every one was read on the page it names.
//!
//! A figure is here only when the document has it. Those of one family of parts stand in for others until the data
//! sheet of the part itself is read, and the need says which document it comes from.

use crate::Rule;

/// A quarter of an inch, for a capacitor at a supply pin.
pub(crate) static DECOUPLING: Rule = Rule {
    title: "dsPIC33FJ32GP302/304, dsPIC33FJ64GPX02/X04 and dsPIC33FJ128GPX02/X04 data sheet",
    number: "Microchip DS70292G",
    page: "19",
    says: "A capacitor at every pair of supply pins, on the side of the device, with a trace under a quarter of an inch (6 mm).",
};

pub(crate) static CORE_SUPPLY: Rule = Rule {
    title: DECOUPLING.title,
    number: DECOUPLING.number,
    page: "20",
    says: "The capacitor of the internal regulator is close to its pin, with a trace no longer than a quarter of an inch (6 mm).",
};

pub(crate) static RESET: Rule = Rule {
    title: DECOUPLING.title,
    number: DECOUPLING.number,
    page: "20",
    says: "The parts at the reset pin are within a quarter of an inch (6 mm) of it.",
};

pub(crate) static CRYSTAL: Rule = Rule {
    title: DECOUPLING.title,
    number: DECOUPLING.number,
    page: "21",
    says: "The oscillator circuit is on the side of the device, within half an inch (12 mm) of its pins, with the load capacitors next to the crystal.",
};

pub(crate) static CRYSTAL_SERIES: Rule = Rule {
    title: "ESP32 Hardware Design Guidelines, PCB Layout Design",
    number: "docs.espressif.com/projects/esp-hardware-design-guidelines/en/latest/esp32/pcb-layout-design.html",
    page: "Crystal",
    says: "Parts in series with the crystal are close to the chip.",
};

pub(crate) static BULK: Rule = Rule {
    title: "Decoupling Techniques",
    number: "Analog Devices MT-101",
    page: "2",
    says: "A large capacitor (typically 10 to 100 µF) no more than 2 inches from the chip, and a small one as close to the supply pins as possible.",
};

pub(crate) static SUPPLY_ENTRY: Rule = Rule {
    title: "Sitara Processor Power Distribution Networks: Implementation and Analysis",
    number: "Texas Instruments SPRAC76H",
    page: "12",
    says: "The bulk capacitors are near the point where the supply enters the board.",
};

pub(crate) static CONVERTER_INPUT: Rule = Rule {
    title: "Five steps to a great PCB layout for a step-down converter",
    number: "Texas Instruments SLYT614",
    page: "11",
    says: "The input capacitor is placed first, as close to the IC as the making of the board allows. It matters most.",
};

/// That much only for a large capacitor with a small one nearer. Which of them are there differs, so it is what no
/// capacitor at the input may go past.
pub(crate) static CONVERTER_RESERVOIR: Rule = Rule {
    title: "PCB Layout Techniques of Buck Converter",
    number: "ROHM 60AN066E",
    page: "1",
    says: "The input capacitor is as close to the IC as possible. A large one can be about 2 cm away when a ceramic one is at the pins.",
};

pub(crate) static CONVERTER_PARTS: Rule = Rule {
    title: CONVERTER_INPUT.title,
    number: CONVERTER_INPUT.number,
    page: "12",
    says: "Inductor and snubber as close as possible with a small switch node, the output capacitor by the way back to the power ground, and small-signal parts at the IC.",
};

pub(crate) static OUTPUT_FILTER: Rule = Rule {
    title: "15-W, 30-W, 50-W Filter-Free Class-D Stereo Amplifier Family With AM Avoidance",
    number: "Texas Instruments SLOS708G",
    page: "28",
    says: "The coil and the capacitor of an output filter are close to the outputs, and the loop from output to ground through them as small as possible, as it is an antenna.",
};

pub(crate) static BOOST_OUTPUT: Rule = Rule {
    title: "Five Steps to a Good PCB Layout of a Boost Converter",
    number: "Texas Instruments SLVA773",
    page: "2",
    says: "The output capacitor of a boost converter matters most, and is as close to the IC as possible.",
};

pub(crate) static HOT_LOOP: Rule = Rule {
    title: "PCB Layout Considerations for Non-Isolated Switching Power Supplies",
    number: "Linear Technology AN-136",
    page: "2 to 4",
    says: "The loop of capacitor and switches that carries a pulsating current has the least circumference, with all its parts on one side.",
};

pub(crate) static CONTROLLER_PARTS: Rule = Rule {
    title: HOT_LOOP.title,
    number: HOT_LOOP.number,
    page: "10",
    says: "The capacitors at the sense, compensation, feedback and supply pins of a controller are close to them.",
};

pub(crate) static SENSE: Rule = Rule {
    title: HOT_LOOP.title,
    number: HOT_LOOP.number,
    page: "12",
    says: "The two sense traces run side by side from the resistor, as a Kelvin connection, with their filter at the pins of the IC.",
};

pub(crate) static REGULATOR: Rule = Rule {
    title: "LP2985 data sheet",
    number: "Texas Instruments SLVS522S",
    page: "20 to 21",
    says: "The capacitors at the input and at the output of the regulator are within 1 cm of its pins.",
};

pub(crate) static SERIES: Rule = Rule {
    title: "Hardware design with RP2040",
    number: "Raspberry Pi, hardware-design-with-rp2040.pdf",
    page: "12",
    says: "The series resistors of the USB lines are close to the chip.",
};

pub(crate) static PULL: Rule = Rule {
    title: CONVERTER_INPUT.title,
    number: CONVERTER_INPUT.number,
    page: "12 to 13",
    says: "Pull-up and pull-down resistors may be anywhere along the signal.",
};

pub(crate) static PROTECTION: Rule = Rule {
    title: "ESD Protection Layout Guide",
    number: "Texas Instruments SLVA680A",
    page: "4",
    says: "The protector is as near to the connector as the design rules allow, the protected IC much further, and no stub between line and protector.",
};

pub(crate) static MATCHING: Rule = Rule {
    title: CRYSTAL_SERIES.title,
    number: CRYSTAL_SERIES.number,
    page: "RF",
    says: "The matching network of the chip is close to its pin, that of the antenna close to the antenna.",
};

pub(crate) static FEED: Rule = Rule {
    title: CRYSTAL_SERIES.title,
    number: CRYSTAL_SERIES.number,
    page: "RF Layout on Four-layer PCB",
    says: "The line from the chip to the antenna is as short as possible.",
};

pub(crate) static MODULE_ANTENNA: Rule = Rule {
    title: CRYSTAL_SERIES.title,
    number: CRYSTAL_SERIES.number,
    page: "Positioning a module on a base board",
    says: "The antenna of the module is at or over the edge of the board. The figure of its keepout zone has at least 15 mm clear on both sides of it and in front.",
};
