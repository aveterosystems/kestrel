//! Asking GitHub which releases there are, and choosing the one that is newer than this.

use std::process::{Command, Stdio};

use semver::Version;
use serde::Deserialize;

use super::{REPOSITORY, is_nightly, package_name};
use crate::VERSION;

/// A release that is newer than the one that runs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Found {
    pub version: Version,
    /// What to install it from. Only a nightly installs itself.
    pub package: Option<Package>,
}

/// A file of a release, as GitHub lists it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(super) struct Package {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub address: String,
    /// What GitHub worked out when it was uploaded: `sha256:` and the sum.
    #[serde(default)]
    pub digest: Option<String>,
}

/// A release as GitHub lists it.
#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Package>,
}

/// The newest release if it is newer than this one.
pub(super) fn ask() -> Result<Option<Found>, String> {
    let mine = Version::parse(VERSION).map_err(|e| e.to_string())?;
    let list = REPOSITORY.replacen("github.com", "api.github.com/repos", 1) + "/releases";
    let answer = run(curl().args(["--max-time", "15"]).arg(list))?;
    newer(&answer, &mine).map_err(|e| e.to_string())
}

/// `curl` that fails unless it gets the file, and never without encryption. It comes with macOS and Windows, and with
/// most of Linux.
pub(super) fn curl() -> Command {
    let mut curl = Command::new("curl");
    curl.args(["--silent", "--show-error", "--fail", "--location", "--proto", "=https"]);
    curl
}

/// What a program says, or why it failed.
pub(super) fn run(command: &mut Command) -> Result<Vec<u8>, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let out = command.output().map_err(|e| format!("{name}: {e}"))?;
    match out.status.success() {
        true => Ok(out.stdout),
        false => Err(format!("{name}: {}", String::from_utf8_lossy(&out.stderr).trim())),
    }
}

/// The newest release in GitHub's answer, if it is newer than `mine`. An alpha is only for those who run one, and a
/// nightly for those who run a nightly.
fn newer(answer: &[u8], mine: &Version) -> serde_json::Result<Option<Found>> {
    let all: Vec<Listed> = serde_json::from_slice(answer)?;
    let found = all.into_iter().filter_map(|release| match is_nightly(mine) {
        true => nightly(release),
        false => numbered(&release, mine),
    });
    Ok(found
        .filter(|found| found.version > *mine)
        .max_by(|a, b| a.version.cmp(&b.version)))
}

fn numbered(release: &Listed, mine: &Version) -> Option<Found> {
    let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
    (version.pre.is_empty() || !mine.pre.is_empty()).then_some(Found { version, package: None })
}

/// A nightly with a package for this system. There is none if GitHub had no computer free to build it.
fn nightly(release: Listed) -> Option<Found> {
    let version = Version::parse(release.tag_name.strip_prefix("nightly-v")?).ok()?;
    let package = release.assets.into_iter().find(|file| file.name == package_name())?;
    is_nightly(&version).then_some(Found {
        version,
        package: Some(package),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn listed(tag: &str, file: &str) -> Value {
        let file = json!({ "name": file, "browser_download_url": format!("https://x/{tag}"), "digest": "sha256:0" });
        json!({ "tag_name": tag, "draft": false, "assets": [file] })
    }

    fn found(tags: &[&str], mine: &str) -> Option<String> {
        let list: Vec<_> = tags.iter().map(|tag| listed(tag, &package_name())).collect();
        let found = newer(&serde_json::to_vec(&list).unwrap(), &Version::parse(mine).unwrap());
        found.unwrap().map(|found| found.version.to_string())
    }

    #[test]
    fn only_a_newer_release_is_found() {
        assert_eq!(found(&[], "0.1.0-alpha.1"), None);
        assert_eq!(found(&["v0.1.0-alpha.1"], "0.1.0-alpha.1"), None);
        assert_eq!(found(&["v0.1.0-alpha.1"], "0.1.0-alpha.2"), None);
        // By number and not by letter, whatever order they are listed in.
        let tags = ["v0.1.0-alpha.2", "v0.1.0-alpha.10", "v0.1.0-alpha.9"];
        assert_eq!(found(&tags, "0.1.0-alpha.1").as_deref(), Some("0.1.0-alpha.10"));
        assert_eq!(found(&["v0.1.0"], "0.1.0-alpha.10").as_deref(), Some("0.1.0"));
    }

    #[test]
    fn an_alpha_is_only_for_those_who_run_one() {
        assert_eq!(found(&["v0.2.0-alpha.1"], "0.1.0"), None);
        assert_eq!(found(&["v0.2.0-alpha.1", "v0.1.1"], "0.1.0").as_deref(), Some("0.1.1"));
    }

    #[test]
    fn a_nightly_is_only_for_those_who_run_one_and_they_get_nothing_else() {
        let tags = [
            "nightly-v0.1.0-nightly.20261228.9",
            "nightly-v0.1.0-nightly.20261228.10",
            "v0.1.0-alpha.1",
            "v0.1.0",
        ];
        assert_eq!(found(&tags[..2], "0.1.0-alpha.1"), None);
        assert_eq!(found(&tags, "0.1.0-alpha.1").as_deref(), Some("0.1.0"));
        let newest = Some("0.1.0-nightly.20261228.10");
        assert_eq!(found(&tags, "0.1.0-nightly.20261227.8").as_deref(), newest);
        assert_eq!(found(&tags, "0.1.0-nightly.20261228.10"), None);
        // After a release, the number in front goes up.
        let next = ["nightly-v0.1.1-nightly.20270102.11"];
        assert_eq!(
            found(&next, "0.1.0-nightly.20261228.10").as_deref(),
            Some("0.1.1-nightly.20270102.11")
        );
    }

    #[test]
    fn a_nightly_without_a_package_for_this_system_is_passed_over() {
        let list = json!([
            listed("nightly-v0.1.0-nightly.20261228.10", "Kestrel-Nightly-amiga.lha"),
            listed("nightly-v0.1.0-nightly.20261228.9", &package_name()),
        ]);
        let mine = Version::parse("0.1.0-nightly.20261227.8").unwrap();
        let found = newer(&serde_json::to_vec(&list).unwrap(), &mine).unwrap().unwrap();
        assert_eq!(found.version.to_string(), "0.1.0-nightly.20261228.9");
        let package = found.package.unwrap();
        assert_eq!(package.address, "https://x/nightly-v0.1.0-nightly.20261228.9");
        assert_eq!(package.digest.as_deref(), Some("sha256:0"));
    }

    #[test]
    fn what_is_no_version_is_passed_over_and_what_is_no_list_is_an_error() {
        assert_eq!(
            found(&["keep-heat", "v../../evil", "v0.3.0"], "0.1.0").as_deref(),
            Some("0.3.0")
        );
        let limited = br#"{"message":"API rate limit exceeded"}"#;
        assert!(newer(limited, &Version::new(0, 1, 0)).is_err());
    }
}
