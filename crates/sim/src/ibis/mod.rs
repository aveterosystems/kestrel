//! IBIS files: what a chip maker says of the pins of a part, and how its drivers and receivers behave.
//!
//! [`read`] takes the text of a file as IBIS 1.1 to 7.2 write it and gives back its components and models, with a
//! [`Note`] for everything odd in it. A damaged file gives notes and never a panic. Only what a waveform needs is kept:
//! the package, the I-V and V-T tables, the ramp, C_comp and the thresholds. Keywords for other things are read past.
//!
//! - `lines`: lines without their comments, keywords and numbers as IBIS writes them
//! - `reader`: the keywords and tables of a file, in the order they come, and in `reader/rows.rs` the rows of each
//! - `checks`: what the IBIS specification asks of a file once it has been read
//! - `buffer`: one corner of a model as currents against voltage, and the switching of a driver
//! - `die`: a buffer behind the package of its pin, stepped in time as one end of a line
//! - `fixture`: a driver into the load its own waveforms were taken with
//! - `fields`: what KiCad's `Sim.*` fields say of an IBIS model on a symbol

mod buffer;
mod checks;
mod die;
mod fields;
mod fixture;
mod lines;
mod reader;
#[cfg(test)]
mod tests;

pub use buffer::{Buffer, Switching};
pub use die::Die;
pub(crate) use die::solve;
pub use fields::{FromFields, from_fields};
pub use fixture::{OWN_WITHIN, into_fixture, off_own_waveforms};

/// Typical, minimum and maximum, in this order, as IBIS writes them. A figure that is not given is `NaN`.
pub type Corners = [f64; 3];

/// Which of the three columns of an IBIS file is used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    #[default]
    Typical,
    /// The weak and slow end: low supply, high temperature, slow silicon.
    Minimum,
    /// The strong and fast end.
    Maximum,
}

impl Corner {
    /// All three, in the order of the columns.
    pub const ALL: [Corner; 3] = [Corner::Typical, Corner::Minimum, Corner::Maximum];

    /// Of a figure with all three: the column of this corner, or the typical one where that is not given.
    pub fn of(self, corners: Corners) -> f64 {
        let value = corners[self as usize];
        if value.is_nan() { corners[0] } else { value }
    }
}

/// What a file says, once it has been read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ibis {
    /// Such as "3.2" or "7.0".
    pub version: String,
    pub file_name: String,
    pub components: Vec<Component>,
    pub models: Vec<Model>,
    /// Each with the models it chooses from, the first being the usual one.
    pub selectors: Vec<(String, Vec<String>)>,
}

/// A part, with its package and its pins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Component {
    pub name: String,
    pub manufacturer: String,
    /// Resistance, inductance and capacitance of the package, for every pin that says nothing else.
    pub package: [Corners; 3],
    pub pins: Vec<Pin>,
}

/// One row of a component's [Pin] table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub number: String,
    pub signal: String,
    /// The name of a model or of a model selector, or POWER, GND or NC.
    pub model: String,
    /// R_pin, L_pin and C_pin, each `NaN` where the package is taken.
    pub package: [f64; 3],
}

/// What a buffer does as a whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Input,
    Output,
    InputOutput,
    ThreeState,
    /// Only pulls down, such as open drain and open sink.
    OpenDrain,
    InputOutputOpenDrain,
    /// Only pulls up.
    OpenSource,
    InputOutputOpenSource,
    Terminator,
    /// ECL, differential and series models, which a single line can't be driven or ended with.
    Other,
    /// The file doesn't say.
    Unknown,
}

impl Kind {
    /// Whether it can drive a line.
    pub fn drives(self) -> bool {
        use Kind::*;
        matches!(
            self,
            Output | InputOutput | ThreeState | OpenDrain | InputOutputOpenDrain | OpenSource | InputOutputOpenSource
        )
    }

    /// Whether it can end a line as a receiver.
    pub fn receives(self) -> bool {
        use Kind::*;
        matches!(
            self,
            Input | InputOutput | InputOutputOpenDrain | InputOutputOpenSource | Terminator
        )
    }
}

/// Currents against voltage: rows of a voltage and the current at each corner. Current flows into the pin.
pub type Table = Vec<(f64, Corners)>;

/// How fast a driver swings into `R_load`, from 20 to 80 %: volts and seconds at each corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ramp {
    pub rising: [(f64, f64); 3],
    pub falling: [(f64, f64); 3],
    pub r_load: f64,
}

/// The voltage at the die of a driver against time, into a known load.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waveform {
    /// The load: a resistor to a voltage, with its inductance in series and its capacitance across.
    pub r_fixture: f64,
    /// V_fixture, V_fixture_min and V_fixture_max.
    pub v_fixture: Corners,
    pub l_fixture: f64,
    pub c_fixture: f64,
    /// R_dut, L_dut and C_dut: package between the die and the load while it was measured.
    pub dut: [f64; 3],
    /// Seconds, and volts at each corner.
    pub rows: Vec<(f64, Corners)>,
}

/// A buffer of a chip, at its three corners.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub name: String,
    pub kind: Kind,
    pub is_inverting: bool,
    /// Capacitance of the die, the four parts of it added up where it is given that way.
    pub c_comp: Corners,
    /// The supply, unless each part names its own reference.
    pub voltage: Corners,
    /// Pullup, pulldown, power clamp and ground clamp: what each part's voltage is measured from.
    pub references: [Corners; 4],
    /// The thresholds of a receiver.
    pub vinl: Corners,
    pub vinh: Corners,
    /// The timing reference load: the voltage where an edge is timed, into Rref and Cref to Vref.
    pub vmeas: Corners,
    pub vref: Corners,
    pub rref: Corners,
    pub cref: Corners,
    pub pullup: Table,
    pub pulldown: Table,
    pub power_clamp: Table,
    pub gnd_clamp: Table,
    pub ramp: Option<Ramp>,
    pub rising: Vec<Waveform>,
    pub falling: Vec<Waveform>,
}

/// Something odd in a file: where, and what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// Counted from 1. Nought for the file as a whole.
    pub line: usize,
    /// An error makes the file unusable. Anything else is a warning, and the file is read as well as it can be.
    pub is_error: bool,
    pub text: String,
}

/// What a file holds, and every note on it. Fails with the notes if any of them is an error. IBIS allows only 7-bit
/// ASCII, so anything else is an error too.
pub fn read(bytes: &[u8]) -> Result<(Ibis, Vec<Note>), Vec<Note>> {
    let mut notes = vec![];
    if let Some(at) = bytes.iter().position(|b| !b.is_ascii()) {
        notes.push(Note {
            line: 1 + bytes[..at].iter().filter(|b| **b == b'\n').count(),
            is_error: true,
            text: format!(
                "A byte that isn't ASCII ({:#04x}). IBIS files are plain text.",
                bytes[at]
            ),
        });
    }
    let (ibis, read) = reader::read(&String::from_utf8_lossy(bytes));
    notes.extend(read);
    notes.extend(checks::check(&ibis));
    if notes.iter().any(|note| note.is_error) {
        return Err(notes);
    }
    Ok((ibis, notes))
}

impl Ibis {
    /// A component by its name, which IBIS compares without case.
    pub fn component(&self, name: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// A model by its name, which IBIS compares without case.
    pub fn model(&self, name: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.name.eq_ignore_ascii_case(name))
    }

    /// The models that a pin can have: the one it names, or those of the selector it names.
    pub fn models_of(&self, pin: &Pin) -> Vec<&Model> {
        let selector = self
            .selectors
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&pin.model));
        match selector {
            Some((_, names)) => names.iter().filter_map(|name| self.model(name)).collect(),
            None => self.model(&pin.model).into_iter().collect(),
        }
    }
}

impl Component {
    /// A pin by its number, which IBIS compares without case.
    pub fn pin(&self, number: &str) -> Option<&Pin> {
        self.pins.iter().find(|pin| pin.number.eq_ignore_ascii_case(number))
    }

    /// The resistance, inductance and capacitance between a pin and its die, at one corner.
    pub fn package_of(&self, pin: &Pin, corner: Corner) -> [f64; 3] {
        std::array::from_fn(|i| match pin.package[i] {
            own if own.is_finite() => own,
            _ => corner.of(self.package[i]).max(0.0),
        })
        .map(|value| if value.is_finite() { value } else { 0.0 })
    }
}
