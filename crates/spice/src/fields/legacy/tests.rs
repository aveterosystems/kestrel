use super::*;
use crate::library::Project;

fn migrated(reference: &str, given: &[(&str, &str)], pins: &[&str], project: Project) -> Named {
    let mut fields = Named(given.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect());
    let pins: Vec<String> = pins.iter().map(|p| p.to_string()).collect();
    migrate(&mut fields, reference, &pins, &mut Libraries::new(project));
    fields
}

fn simple(reference: &str, given: &[(&str, &str)]) -> Named {
    migrated(reference, given, &["1", "2"], Project::default())
}

fn named(list: &[(&str, &str)]) -> Named {
    Named(list.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect())
}

#[test]
fn node_sequence_puts_symbol_pins_on_model_pins() {
    assert_eq!(node_sequence("1 2"), "1=1 2=2");
    assert_eq!(node_sequence("2 1"), "2=1 1=2");
    assert_eq!(node_sequence("3,2;1"), "3=1 2=2 1=3");
    assert_eq!(node_sequence("1 2 "), "1=1 2=2");
    assert_eq!(node_sequence("1  x"), "1=1 0=2 0=3");
    let resistor = simple("R1", &[("Value", "1k"), (PRIMITIVE, "R"), (NODE_SEQUENCE, "2 1")]);
    assert_eq!(resistor, named(&[("Value", "1k"), (PINS, "2=1 1=2")]));
}

#[test]
fn model_comes_from_the_value_with_mega_as_m() {
    let resistor = simple("R1", &[("Value", "10Meg"), (PRIMITIVE, "R")]);
    assert_eq!(resistor, named(&[("Value", "10Meg")]));
    let diode = simple("D1", &[("Value", "1N4148 1Meg"), (PRIMITIVE, "D")]);
    let raw = "type=\"D\" model=\"1N4148 1M\" lib=\"\"";
    assert_eq!(
        diode,
        named(&[("Value", raw), (DEVICE, "SPICE"), (PARAMS, raw), (PINS, "1=1 2=2")])
    );
    assert_eq!(without_meg("1Meg 2MEG"), "1M 2M");
    assert_eq!(without_meg("Meg 1meg 1Megohm 1Meg2Meg"), "Meg 1meg 1Megohm 1M2Meg");
}

#[test]
fn source_functions_become_built_in_sources() {
    let sine = simple("V1", &[("Value", "VSIN"), (PRIMITIVE, "V"), (MODEL, "sin(0 1 60)")]);
    let expected = [
        ("Value", "VSIN"),
        (DEVICE, "V"),
        (KIND, "SIN"),
        (PARAMS, "dc=\"0\" ampl=\"1\" f=\"60\""),
        (PINS, "1=+ 2=-"),
    ];
    assert_eq!(sine, named(&expected));
    let fast = simple(
        "I1",
        &[("Value", "x"), (PRIMITIVE, "I"), (MODEL, "sin 0 1 100meg 1n 1e10")],
    );
    assert_eq!(
        fast.get(PARAMS),
        Some("dc=\"0\" ampl=\"1\" f=\"100M\" td=\"1n\" theta=\"10G\"")
    );
    let noise = simple("V2", &[(PRIMITIVE, "V"), (MODEL, "trnoise(0.1 0.5n 0 0)")]);
    assert_eq!(
        (noise.get(KIND), noise.get(PARAMS)),
        (Some("WHITENOISE"), Some("rms=\"0.1\" dt=\"0.5n\" ac=\"0\" ph=\"0\""))
    );
    let dc = simple("V3", &[("Value", "VDC"), (PRIMITIVE, "V"), (MODEL, "dc(1)")]);
    assert_eq!(
        dc,
        named(&[("Value", "1"), (DEVICE, "V"), (KIND, "DC"), (PINS, "1=+ 2=-")])
    );
}

#[test]
fn what_cant_be_read_is_passed_on_as_spice() {
    // More values than a source has parameters, as a list of points.
    let points = simple("I5", &[(PRIMITIVE, "I"), (MODEL, "pwl(0 1 1n 2 2n 3 3n 4)")]);
    let raw = "type=\"I\" model=\"pwl(0 1 1n 2 2n 3 3n 4)\" lib=\"\"";
    assert_eq!((points.get(DEVICE), points.get(PARAMS)), (Some("SPICE"), Some(raw)));
    let missing = migrated(
        "U1",
        &[(PRIMITIVE, "X"), (MODEL, "opamp gain=5"), (LIBRARY_FILE, "missing.lib")],
        &["1", "2", "3"],
        Project::default(),
    );
    let raw = "type=\"X\" model=\"opamp\" lib=\"missing.lib\"";
    assert_eq!(
        missing,
        named(&[(DEVICE, "SPICE"), (PARAMS, raw), (PINS, "1=1 2=2 3=3")])
    );
}

#[test]
fn library_models_that_are_found_are_named() {
    let folder = std::env::temp_dir().join(format!("ecad-spice-legacy-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("pot.lib"),
        ".SUBCKT pot a w b r=100k k=0.5\nR1 a w 1\n.ENDS\n",
    )
    .unwrap();
    let project = Project {
        folder: folder.clone(),
        shared_symbols: None,
    };
    let given = [
        ("Value", "1k"),
        (PRIMITIVE, "X"),
        (MODEL, "pot k=0.3 r=1k"),
        (LIBRARY_FILE, "pot.lib"),
    ];
    let pot = migrated("RV2", &given, &["1", "2", "3"], project);
    let expected = [
        ("Value", "1k"),
        (LIBRARY, "pot.lib"),
        (NAME, "pot"),
        (PARAMS, "k=0.3 r=1k"),
        (PINS, "1=a 2=w 3=b"),
    ];
    assert_eq!(pot, named(&expected));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn early_seven_pins_of_passives_become_plus_and_minus() {
    let turned = simple(
        "R1",
        &[("Sim_Device", "R"), ("Sim_Pins", "2 1"), ("Sim_Params", "r=1k")],
    );
    assert_eq!(turned, named(&[(DEVICE, "R"), (PARAMS, "r=1k"), (PINS, "1=- 2=+")]));
    assert_eq!(simple("C1", &[("Sim_Pins", "1 2")]).get(PINS), Some("1=+ 2=-"));
    let three = migrated(
        "Q1",
        &[("Sim_Type", "NPN"), ("Sim_Pins", "3 1 2")],
        &["1", "2", "3"],
        Project::default(),
    );
    assert_eq!(three, named(&[(KIND, "NPN"), (PINS, "1=3 2=1 3=2")]));
}

#[test]
fn spice_netlist_enabled_n_leaves_the_part_out() {
    let off = simple("R1", &[("Value", "1k"), (NETLIST_ENABLED, "N")]);
    assert_eq!(off, named(&[("Value", "1k"), (ENABLE, "0")]));
    assert_eq!(
        simple("R1", &[("Value", "1k"), (NETLIST_ENABLED, "Y")]),
        named(&[("Value", "1k")])
    );
}

#[test]
fn fields_of_seven_take_kicad_eights_fixes() {
    let pot = simple("RV1", &[(DEVICE, "R"), (KIND, "POT"), (PINS, "1=+ 2=wiper 3=-")]);
    assert_eq!(pot.get(PINS), Some("1=r1 2=wiper 3=r0"));
    let random = simple("V1", &[(KIND, "RANDNORMAL"), (PARAMS, "min=0 max=0 dt=1n")]);
    assert_eq!(
        (random.get(KIND), random.get(PARAMS)),
        (Some("RANDGAUSSIAN"), Some("ts=1n"))
    );
    let mutual = simple("K1", &[(DEVICE, "L"), (KIND, "MUTUAL")]);
    assert_eq!(mutual, named(&[(DEVICE, "K")]));
}
