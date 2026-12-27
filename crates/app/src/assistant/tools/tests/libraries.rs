//! Finding parts in libraries small enough to know by heart, and in those of the KiCad on this computer.

use ecad_assist::Tools;
use gpui::TestAppContext;
use serde_json::json;

use super::reader_of;
use crate::parts::{places::Places, tests::Project};

#[gpui::test]
fn parts_are_found_with_their_pins_and_footprints(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    let (tools, ..) = reader_of(&view, cx);
    let find = |words: &str| tools.call("find_parts", &json!({ "words": words })).unwrap();
    assert_eq!(
        find("amplifier low"),
        "1 part:\n- Small:AMP4: Amplifier, low noise, 5 pins, footprint Small:SO4"
    );
    assert!(find("Small:R").contains("- Small:R: Resistor, 2 pins"));
    // Not every word has to be there, but then it says so.
    let near = find("amplifier 3.3V rail");
    assert!(
        near.starts_with("No part has all of these words. 1 part with 1 of them"),
        "{near}"
    );
    assert!(near.contains("Small:AMP4"), "{near}");
    assert!(find("gyroscope").starts_with("No part has any"));

    let read = tools
        .call("read_symbols", &json!({ "symbols": ["Small:AMP4", "Small:R"] }))
        .unwrap();
    for line in [
        "Datasheet: https://example.org/a",
        "Footprints that fit: Small:SO4",
        "5 pins:",
        "- 1 IN, input",
        "- 4 GND, passive, hidden",
        // The board has that one already.
        "Footprints that fit: Small:R_0603, Small:R_0402",
    ] {
        assert!(read.contains(line), "{line} in {read}");
    }
    let wrong = tools
        .call("read_symbols", &json!({ "symbols": ["Other:AMP"] }))
        .unwrap_err();
    assert_eq!(wrong, "There's no symbol Other:AMP. Close: Small:AMP4.");
}

#[gpui::test]
#[ignore = "needs KiCad, and prints what the agent reads"]
fn the_installed_libraries_have_common_parts(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = project.window(cx);
    view.update(cx, |this, _| this.parts.places = Places::usual());
    let (tools, ..) = reader_of(&view, cx);
    for words in [
        "LDO 3.3V",
        "USB_C_Receptacle",
        "STM32G031K8",
        "temperature sensor I2C",
        "ESP32-C3",
        "Device:R",
    ] {
        let start = std::time::Instant::now();
        let found = tools.call("find_parts", &json!({ "words": words })).unwrap();
        println!("== {words} {:?}\n{found}\n", start.elapsed());
        assert!(!found.starts_with("No part has any"));
    }
    let read =
        json!({ "symbols": ["MCU_ST_STM32G0:STM32G031K8Tx", "Amplifier_Operational:LM358"], "functions": "I2C" });
    println!("{}", tools.call("read_symbols", &read).unwrap());
}
