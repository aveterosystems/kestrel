//! What the canvas and GPUI have to say.

/// Prints what the canvas and GPUI have to say, which the test runner shows when the test fails.
struct Log;

impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        eprintln!("{} {}: {}", record.level(), record.target(), record.args());
    }

    fn flush(&self) {}
}

/// Starts printing. Once is enough for the whole program.
pub fn print_log() {
    log::set_logger(&Log).unwrap();
    log::set_max_level(log::LevelFilter::Info);
}
