//! What Codex says of its account, and having it sign its user in. Its app server is asked both.

use std::{
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde_json::{Value, json};

use super::links::leads_to;
use crate::agent::{ask_once, codex::lines};

/// Where the page to sign in may be.
const HOSTS: [&str; 2] = ["openai.com", "chatgpt.com"];
const ACCOUNT: &str = "account";
const LOGIN: &str = "login";

pub(super) fn is_signed_in(program: &Path, patience: Duration) -> Result<bool, String> {
    let request = lines::request(ACCOUNT, "account/read", &json!({}));
    let answer = |line: &Value| (line["id"] == ACCOUNT).then(|| line["result"].clone());
    let said = ask_once(server(program), &greeted(request), |since| since < patience, answer);
    // One that is set up with a provider of the user's own may need no account.
    let is_needed = said.as_ref().and_then(|said| said["requiresOpenaiAuth"].as_bool());
    match (said, is_needed) {
        (Some(said), Some(is_needed)) => Ok(!is_needed || said["account"].is_object()),
        _ => Err("Codex didn't say whether you're signed in.".to_owned()),
    }
}

/// Has it sign its user in, in the browser. It says which page that is on, and hears itself when it is done.
pub(super) fn sign_in(program: &Path, given_up: &AtomicBool, tell: impl Fn(String)) -> Result<(), String> {
    let request = lines::request(LOGIN, "account/login/start", &json!({ "type": "chatgpt" }));
    let is_in = ask_once(
        server(program),
        &greeted(request),
        |_| !given_up.load(Ordering::Relaxed),
        |line| {
            let link = line["result"]["authUrl"].as_str().filter(|_| line["id"] == LOGIN);
            if let Some(link) = link.filter(|link| leads_to(link, &HOSTS)) {
                tell(link.to_owned());
            }
            let is_refused = line["id"] == LOGIN && link.is_none();
            let is_done = line["method"] == "account/login/completed";
            (is_done || is_refused).then(|| line["params"]["success"] == true)
        },
    );
    match is_in {
        Some(true) => Ok(()),
        _ => Err("Signing in didn't finish. Try again, or run “codex login” in a terminal.".to_owned()),
    }
}

fn server(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.arg(lines::SERVER);
    command
}

fn greeted(request: Value) -> [Value; 3] {
    [lines::hello(), lines::greeted(), request]
}
