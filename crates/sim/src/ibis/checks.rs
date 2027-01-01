//! What the IBIS specification asks of a file once it has been read.

use super::{Ibis, Kind, Model, Note, Table, Waveform};

/// Model names that a pin may give without a model of that name.
const NO_MODEL: [&str; 4] = ["POWER", "GND", "NC", "CIRCUITCALL"];

/// The newest version that this was written for.
const NEWEST: f64 = 7.2;

/// Everything that is missing or can't be so.
pub(super) fn check(ibis: &Ibis) -> Vec<Note> {
    let mut notes = Notes(vec![]);
    match ibis.version.parse::<f64>() {
        Err(_) if ibis.version.is_empty() => notes.error("No [IBIS Ver].".into()),
        Err(_) => notes.error(format!("[IBIS Ver] “{}” isn't a version.", ibis.version)),
        Ok(version) if version > NEWEST => notes.warn(format!("IBIS {version} is newer than {NEWEST}.")),
        Ok(_) => {}
    }
    if ibis.file_name.is_empty() {
        notes.error("No [File Name].".into());
    }
    if ibis.components.is_empty() {
        notes.error("No [Component].".into());
    }
    for component in &ibis.components {
        let name = &component.name;
        if component.manufacturer.is_empty() {
            notes.error(format!("Component {name} has no [Manufacturer]."));
        }
        if component.package.iter().any(|corners| corners[0].is_nan()) {
            notes.error(format!("Component {name} has no R_pkg, L_pkg or C_pkg in [Package]."));
        }
        if component.pins.is_empty() {
            notes.error(format!("Component {name} has no [Pin]."));
        }
        for pin in &component.pins {
            let is_known = |name: &str| name.eq_ignore_ascii_case(&pin.model);
            let is_selector = ibis.selectors.iter().any(|(name, _)| is_known(name));
            if !NO_MODEL.iter().any(|name| is_known(name)) && !is_selector && ibis.model(&pin.model).is_none() {
                notes.error(format!(
                    "Pin {} names model {}, which isn't in the file.",
                    pin.number, pin.model
                ));
            }
        }
    }
    for (selector, models) in &ibis.selectors {
        for model in models.iter().filter(|model| ibis.model(model).is_none()) {
            notes.error(format!(
                "Model selector {selector} names model {model}, which isn't in the file."
            ));
        }
    }
    for model in &ibis.models {
        check_model(model, &mut notes);
    }
    notes.0
}

/// Notes on the file as a whole.
struct Notes(Vec<Note>);

impl Notes {
    fn error(&mut self, text: String) {
        self.0.push(Note {
            line: 0,
            is_error: true,
            text,
        });
    }

    fn warn(&mut self, text: String) {
        self.0.push(Note {
            line: 0,
            is_error: false,
            text,
        });
    }
}

fn check_model(model: &Model, notes: &mut Notes) {
    let name = &model.name;
    if model.kind == Kind::Unknown {
        notes.error(format!("Model {name} has no Model_type."));
    }
    if model.c_comp[0].is_nan() {
        notes.error(format!("Model {name} has no C_comp."));
    }
    let parts = [&model.pullup, &model.pulldown, &model.power_clamp, &model.gnd_clamp];
    let is_referenced = |at: usize| parts[at].is_empty() || !model.references[at][0].is_nan();
    if model.voltage[0].is_nan() && !(0..4).all(is_referenced) {
        notes.error(format!("Model {name} has no [Voltage Range]."));
    }
    let pulls_down = matches!(model.kind, Kind::OpenDrain | Kind::InputOutputOpenDrain);
    let pulls_up = matches!(model.kind, Kind::OpenSource | Kind::InputOutputOpenSource);
    if model.kind.drives() {
        if !pulls_up && model.pulldown.is_empty() {
            notes.error(format!("Model {name} drives but has no [Pulldown]."));
        }
        if !pulls_down && model.pullup.is_empty() {
            notes.error(format!("Model {name} drives but has no [Pullup]."));
        }
        if model.ramp.is_none() {
            notes.error(format!("Model {name} drives but has no [Ramp]."));
        }
    }
    let tables = [
        ("[Pullup]", &model.pullup),
        ("[Pulldown]", &model.pulldown),
        ("[POWER Clamp]", &model.power_clamp),
        ("[GND Clamp]", &model.gnd_clamp),
    ];
    for (keyword, table) in tables {
        if !rises(table) {
            notes.error(format!(
                "{keyword} of model {name}: voltages don't rise or fall from row to row."
            ));
        }
    }
    let waveforms = model.rising.iter().map(|w| ("[Rising Waveform]", w));
    for (keyword, waveform) in waveforms.chain(model.falling.iter().map(|w| ("[Falling Waveform]", w))) {
        check_waveform(name, keyword, waveform, notes);
    }
    if model.kind.receives() && model.kind != Kind::Terminator && (model.vinl[0].is_nan() || model.vinh[0].is_nan()) {
        notes.warn(format!("Model {name} has no Vinl or Vinh. 0.8 V and 2.0 V assumed."));
    }
    if model.vinl[0] > model.vinh[0] {
        notes.warn(format!("Model {name} has Vinl above Vinh."));
    }
}

fn check_waveform(name: &str, keyword: &str, waveform: &Waveform, notes: &mut Notes) {
    if waveform.r_fixture.is_nan() || waveform.r_fixture <= 0.0 {
        notes.error(format!("{keyword} of model {name} has no R_fixture."));
    }
    if waveform.v_fixture[0].is_nan() {
        notes.error(format!("{keyword} of model {name} has no V_fixture."));
    }
    if waveform.rows.len() < 2 {
        notes.error(format!("{keyword} of model {name} has fewer than two rows."));
    }
    let times: Vec<f64> = waveform.rows.iter().map(|(seconds, _)| *seconds).collect();
    if !times.windows(2).all(|pair| pair[0] < pair[1]) {
        notes.error(format!("{keyword} of model {name}: times don't rise from row to row."));
    }
}

/// Whether the voltages of a table rise from each row to the next, or fall.
fn rises(table: &Table) -> bool {
    let up = table.windows(2).all(|pair| pair[0].0 < pair[1].0);
    up || table.windows(2).all(|pair| pair[0].0 > pair[1].0)
}
