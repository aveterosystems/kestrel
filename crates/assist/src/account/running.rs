//! Running the program for one thing, for no longer than it is waited for.

use std::{
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::{Kind, agent::quiet};

/// How often is looked whether it is done.
const BEAT: Duration = Duration::from_millis(100);

/// What the program prints, and whether it ended well.
pub(super) fn ask(
    kind: Kind,
    program: &Path,
    arguments: &[&str],
    patience: Duration,
) -> Result<(bool, String), String> {
    let mut command = Command::new(program);
    command.args(arguments);
    run(kind, command, patience)
}

/// The same of a command that is ready.
pub(super) fn run(kind: Kind, mut command: Command, patience: Duration) -> Result<(bool, String), String> {
    let until = Instant::now() + patience;
    quiet(command.stdin(Stdio::null()));
    let piped = command.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = piped.spawn().map_err(|e| no_start(kind, &e))?;
    let output = child.stdout.take();
    let (tell, said) = mpsc::channel();
    // On a thread of its own, as something it has started may hold on to the pipe for longer than it lives.
    thread::spawn(move || {
        let mut all = Vec::new();
        // What was read before an error is judged like the rest.
        let _ = output.map(|mut output| output.read_to_end(&mut all));
        tell.send(String::from_utf8_lossy(&all).into_owned())
    });
    let late = || format!("{} didn't answer in time.", kind.name());
    let is_well = ends_well(&mut child, || Instant::now() >= until).ok_or_else(late)?;
    let said = said.recv_timeout(until.saturating_duration_since(Instant::now()).max(BEAT));
    Ok((is_well, said.map_err(|_| late())?))
}

/// Waits until the program ends, and tells whether it ended well. `None` if it was given up, and then it is closed.
pub(super) fn ends_well(child: &mut Child, mut is_given_up: impl FnMut() -> bool) -> Option<bool> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if !is_given_up() => thread::sleep(BEAT),
            _ => break,
        }
    }
    // If it has ended meanwhile, that is as well.
    let _ = child.kill();
    let _ = child.wait();
    None
}

pub(super) fn no_start(kind: Kind, why: &std::io::Error) -> String {
    format!("Couldn't start {}: {why}.", kind.name())
}
