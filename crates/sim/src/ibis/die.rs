//! A buffer on its die behind the package of its pin, as one end of what it drives or receives.
//!
//! The die holds C_comp and the buffer's currents. R and L of the package lie in series between the die and the pin,
//! and C of the package at the pin. Whatever hangs on the pin is the same at each step as a conductance `g` with a
//! current `j` beside it, so that it draws `g·v − j`. Inductance and capacitance are stepped by the rule of trapezia
//! (H. W. Dommel, IEEE Trans. PAS-88, 1969), which leaves one equation in the voltage of the die, solved by Newton's
//! method inside a bracket.

use super::{Buffer, Switching};

/// Volts within which an answer is taken as found.
const CLOSE: f64 = 1e-10;
const TRIES: usize = 100;

/// A buffer and its package, and where they are now.
#[derive(Clone, Debug)]
pub struct Die {
    buffer: Buffer,
    /// How the driver switches. `None` for a receiver, whose pullup and pulldown are off.
    switching: Option<Switching>,
    /// Resistance and inductance between the die and the pin, and capacitance at the pin.
    package: [f64; 3],
    step: f64,
    die: f64,
    pin: f64,
    /// From the die to the pin.
    current: f64,
    /// Of C_comp and of the package's capacitance: what they bring from the step before.
    brought: [f64; 2],
}

impl Die {
    /// `step` is the seconds from one moment to the next.
    pub fn new(buffer: Buffer, switching: Option<Switching>, package: [f64; 3], step: f64) -> Self {
        Self {
            buffer,
            switching,
            package: package.map(|value| value.max(0.0)),
            step,
            die: 0.0,
            pin: 0.0,
            current: 0.0,
            brought: [0.0; 2],
        }
    }

    /// The voltage at the die and at the pin.
    pub fn volts(&self) -> [f64; 2] {
        [self.die, self.pin]
    }

    /// Comes to rest as it was before it began to switch, with what hangs on the pin drawing `g·v − j`. Gives the
    /// voltage at the pin.
    pub fn rest(&mut self, g: f64, j: f64) -> f64 {
        let (ku, kd) = self.shares(f64::NEG_INFINITY);
        let r = self.package[0];
        // What the pin draws, seen from the die, with the resistance of the package in series.
        let away = |volts: f64| (g * volts - j) / (1.0 + g * r);
        let into_die = |volts: f64| {
            let (amps, slope) = self.buffer.current(volts, ku, kd);
            (-amps - away(volts), -slope - g / (1.0 + g * r))
        };
        self.die = solve(into_die, self.die);
        self.current = -self.buffer.current(self.die, ku, kd).0;
        self.pin = self.die - r * self.current;
        let [c_comp, c_pin] = self.capacitances();
        self.brought = [c_comp * self.die, c_pin * self.pin];
        self.pin
    }

    /// Goes on by one step to so many seconds after switching began, with what hangs on the pin drawing `g·v − j`.
    /// Gives the voltage at the pin.
    pub fn go_on(&mut self, seconds: f64, g: f64, j: f64) -> f64 {
        let (ku, kd) = self.shares(seconds);
        let [c_comp, c_pin] = self.capacitances();
        let [r, l, _] = self.package;
        let merged = l == 0.0 && r == 0.0;
        // The branch from the die to the pin carries a·(die − pin) + h.
        let (a, h) = match (l > 0.0, merged) {
            (true, _) => {
                let a = 1.0 / (2.0 * l / self.step + r);
                (a, a * (self.current * (2.0 * l / self.step - r) + self.die - self.pin))
            }
            (false, false) => (1.0 / r, 0.0),
            (false, true) => (0.0, 0.0),
        };
        let [from_comp, from_pin] = self.brought;
        let below = a + c_pin + g;
        let pin_of = |die: f64| (a * die + h + from_pin + j) / below;
        let into_die = |volts: f64| {
            let (amps, slope) = self.buffer.current(volts, ku, kd);
            if merged {
                let whole = c_comp + c_pin + g;
                return (-amps - whole * volts + from_comp + from_pin + j, -slope - whole);
            }
            let leaving = a * (volts - pin_of(volts)) + h;
            (
                -amps - c_comp * volts + from_comp - leaving,
                -slope - c_comp - a * (1.0 - a / below),
            )
        };
        self.die = solve(into_die, self.die);
        self.pin = if merged { self.die } else { pin_of(self.die) };
        self.current = a * (self.die - self.pin) + h;
        // A capacitor by the rule of trapezia brings 2C/Δt·v plus its current to the next step.
        let currents = [c_comp * self.die - from_comp, c_pin * self.pin - from_pin];
        self.brought = [c_comp * self.die + currents[0], c_pin * self.pin + currents[1]];
        self.pin
    }

    /// C_comp and the package's capacitance, each as 2C/Δt.
    fn capacitances(&self) -> [f64; 2] {
        [self.buffer.c_comp, self.package[2]].map(|farads| 2.0 * farads / self.step)
    }

    fn shares(&self, seconds: f64) -> (f64, f64) {
        self.switching.as_ref().map_or((0.0, 0.0), |s| s.at(seconds))
    }
}

/// Where a function that falls with its argument is nought, from a first guess. It gives its value and its slope.
pub(super) fn solve(f: impl Fn(f64) -> (f64, f64), guess: f64) -> f64 {
    let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
    let mut x = guess;
    for _ in 0..TRIES {
        let (value, slope) = f(x);
        if value > 0.0 {
            low = x;
        } else {
            high = x;
        }
        let newton = x - value / slope;
        let next = if slope < 0.0 && newton > low && newton < high {
            newton
        } else if low.is_finite() && high.is_finite() {
            (low + high) / 2.0
        } else if value > 0.0 {
            x + 1.0 + (x - guess).abs()
        } else {
            x - 1.0 - (x - guess).abs()
        };
        if (next - x).abs() < CLOSE {
            return next;
        }
        x = next;
    }
    x
}
