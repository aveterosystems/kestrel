//! What a designer asks of a signal at one pin.

/// How far from where it comes to rest a signal may be and still count as settled, as a share of that.
const NEAR: f64 = 0.1;

/// The voltages here are shares of where the signal comes to rest. Times are in seconds after the middle of the
/// driver's own edge, before anything holds it up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// How far it goes past where it comes to rest.
    pub overshoot: f64,
    /// How far it falls back below that once it has been there.
    pub undershoot: f64,
    /// When it is halfway for the first time.
    pub delay: Option<f64>,
    /// When it comes within 10 % for good.
    pub settled: f64,
}

/// Takes in the voltage at every step.
pub(super) struct Reader {
    out: Reading,
    been_there: bool,
    before: Option<(f64, f64)>,
}

impl Reader {
    pub fn new() -> Self {
        Self {
            out: Reading::default(),
            been_there: false,
            before: None,
        }
    }

    pub fn take(&mut self, seconds: f64, volts: f64) {
        self.out.overshoot = self.out.overshoot.max(volts - 1.0);
        self.been_there |= volts >= 1.0;
        if self.been_there {
            self.out.undershoot = self.out.undershoot.max(1.0 - volts);
        }
        let (then, was) = self.before.replace((seconds, volts)).unwrap_or((seconds, volts));
        let crossed = |level: f64| {
            let part = if volts == was {
                1.0
            } else {
                (level - was) / (volts - was)
            };
            then + (seconds - then) * part
        };
        if self.out.delay.is_none() && volts >= 0.5 {
            self.out.delay = Some(crossed(0.5));
        }
        // It came back from the side that it was on.
        let is_off = |volts: f64| (volts - 1.0).abs() > NEAR;
        if is_off(was) && !is_off(volts) {
            self.out.settled = crossed(if was > 1.0 { 1.0 + NEAR } else { 1.0 - NEAR });
        } else if is_off(volts) {
            self.out.settled = seconds;
        }
    }

    pub fn reading(&self) -> Reading {
        self.out
    }
}
