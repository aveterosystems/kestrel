//! What the assistant is told of a circuit simulation, against exact answers: a divider of 10 V
//! over 1k and 1k, each ±1 %.

use ecad_assist::Tools;
use gpui::TestAppContext;
use serde_json::json;

use super::tools_for;
use crate::design::open::open_design;

/// A folder with the divider's schematic, which goes afterwards.
struct Divider(std::path::PathBuf);

impl Divider {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ecad-asked-circuit-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let parts = [
            ("V1", "10", "", ["in", "0"]),
            ("R1", "1k", "±1%", ["in", "out"]),
            ("R2", "1k", "±1%", ["out", "0"]),
        ];
        let mut text = String::from(
            "(kicad_sch (version 20231120) (generator \"eeschema\")\n  (uuid \"00000000-0000-0000-0000-000000000001\")\n  (paper \"A4\")\n",
        );
        text += LIBRARY;
        for (at, (reference, value, tolerance, nets)) in parts.iter().enumerate() {
            let x = 20 + 20 * at;
            let property = |name: &str, value: &str| {
                format!("    (property \"{name}\" \"{value}\" (at {x} 50 0) (effects (font (size 1.27 1.27)) hide))\n")
            };
            text += &format!(
                "  (symbol (lib_id \"Test:Two\") (at {x} 50 0) (unit 1) (in_bom yes) (on_board yes) (uuid \"00000000-0000-0000-0000-0000000000{at:02}\")\n"
            );
            text += &(property("Reference", reference) + &property("Value", value) + &property("Tolerance", tolerance));
            text += &format!(
                "    (instances (project \"t\" (path \"/00000000-0000-0000-0000-000000000001\" (reference \"{reference}\") (unit 1))))\n  )\n"
            );
            for (pin, y) in [(0, "46.19"), (1, "53.81")] {
                text += &format!(
                    "  (label \"{}\" (at {x} {y} 0) (effects (font (size 1.27 1.27))) (uuid \"00000000-0000-0000-0000-0000000001{at}{pin}\"))\n",
                    nets[pin]
                );
            }
        }
        text += "  (sheet_instances (path \"/\" (page \"1\")))\n)\n";
        std::fs::write(folder.join("t.kicad_sch"), text).unwrap();
        Self(folder)
    }

    fn design(&self) -> crate::design::Design {
        open_design(&self.0.join("t.kicad_sch")).unwrap()
    }
}

impl Drop for Divider {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const LIBRARY: &str = r#"  (lib_symbols
    (symbol "Test:Two" (pin_numbers hide) (in_bom yes) (on_board yes)
      (property "Reference" "X" (at 0 0 0) (effects (font (size 1.27 1.27))))
      (property "Value" "" (at 0 0 0) (effects (font (size 1.27 1.27))))
      (symbol "Two_1_1"
        (pin passive line (at 0 3.81 270) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
        (pin passive line (at 0 -3.81 90) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27)))))
      )
    )
  )
"#;

#[gpui::test]
fn what_cant_be_simulated_is_refused_with_why(cx: &mut TestAppContext) {
    let divider = Divider::new("refused");
    let (reader, ..) = tools_for(divider.design(), cx);
    let refused = |figures| {
        reader
            .call("simulate", &json!({ "what": "circuit", "figures": figures }))
            .unwrap_err()
    };
    assert!(refused(json!({ "analysis": "pz" })).contains("op, dc, ac, tran or noise"));
    let points = refused(json!({ "analysis": "tran", "points": "10" }));
    assert_eq!(points, "tran has no setting points. It has step, stop, start.");
    assert!(refused(json!({ "analysis": "ac", "scale": "log" })).contains("dec, oct or lin"));
    assert!(refused(json!({ "analysis": "tran", "stop": "-1m" })).contains("above 0"));
    assert!(refused(json!({ "analysis": "op", "run": { "how": "sweep" } })).contains("takes part"));
    assert!(refused(json!({ "analysis": "op", "run": { "how": "twice" } })).contains("none of once"));
    let sweep = json!({ "analysis": "op", "run": { "how": "sweep", "part": "R2", "from": "1k", "to": "1k" } });
    assert!(refused(sweep).contains("must differ"));
    let tuned = json!({ "analysis": "op", "tuned": { "R9": 1 } });
    assert!(refused(tuned).contains("isn't in the circuit"));
}

#[gpui::test]
#[ignore = "needs ngspice"]
fn the_divider_is_simulated_as_the_window_does(cx: &mut TestAppContext) {
    let divider = Divider::new("asked");
    let (reader, ..) = tools_for(divider.design(), cx);
    let ask = |figures| {
        reader
            .call("simulate", &json!({ "what": "circuit", "figures": figures }))
            .unwrap()
    };
    let once = ask(json!({ "analysis": "op", "signals": ["V(/out)"] }));
    assert!(once.contains("V(/out):\n- 5.00 V"), "{once}");
    // A net and pins, as a click of the probe chooses them: 5 mA through both, out of the source's first pin.
    let probed = ask(json!({ "analysis": "op", "signals": ["/out", "R2.2", "V1.1"] }));
    assert!(probed.contains("V(/out):\n- 5.00 V"), "{probed}");
    assert!(
        probed.contains("I(R2), positive into pin 1 of R2:\n- 5.00 mA"),
        "{probed}"
    );
    assert!(
        probed.contains("I(V1), positive into pin 1 of V1:\n- -5.00 mA"),
        "{probed}"
    );
    let no_pin = json!({ "what": "circuit", "figures": { "analysis": "op", "signals": ["R1.7"] } });
    assert_eq!(
        reader.call("simulate", &no_pin).unwrap_err(),
        "Pin 7 of R1 isn't in its simulation model."
    );
    let ground = json!({ "what": "circuit", "figures": { "analysis": "op", "signals": ["GND"] } });
    assert!(reader.call("simulate", &ground).unwrap_err().contains("Ground is 0 V."));
    let tuned = ask(json!({ "analysis": "op", "signals": ["V(/out)"], "tuned": { "V1": 20 } }));
    assert!(tuned.contains("- 10.0 V"), "{tuned}");
    let sweep = json!({ "analysis": "op", "signals": ["V(/out)"], "run": { "how": "sweep", "part": "R2", "values": ["1k", "3k"] } });
    let swept = ask(sweep);
    assert!(
        swept.contains("- R2 = 1.00 kΩ, 5.00 V") && swept.contains("- R2 = 3.00 kΩ, 7.50 V"),
        "{swept}"
    );
    let worst = ask(json!({ "analysis": "op", "signals": ["V(/out)"], "run": { "how": "worst_case" } }));
    assert!(worst.contains("4.95 V to 5.05 V"), "{worst}");
    let monte_carlo = json!({ "analysis": "op", "signals": ["V(/out)"], "run": { "how": "monte_carlo", "runs": 400 } });
    let spread = ask(monte_carlo);
    // σ = √2 × 2.5 mV/Ω × 10 Ω/√3 = 20.4 mV, which 400 runs know to about 4 %.
    assert!(
        spread.contains("400 runs") && spread.contains("mean 5.00 V, σ 19.1 mV"),
        "{spread}"
    );
}
