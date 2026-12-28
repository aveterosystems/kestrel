//! Asking GitHub which releases there are, and choosing the one that is newer than this.

use std::process::{Command, Stdio};

use semver::Version;
use serde::Deserialize;

use super::{REPOSITORY, is_nightly, package_name};
use crate::VERSION;

/// A release that is newer than the one that runs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub version: Version,
    /// What to install it from. Only a nightly installs itself.
    pub package: Option<Package>,
    /// The change that a nightly was built from.
    pub change: String,
}

/// A file of a release, as GitHub lists it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(crate) struct Package {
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
    name: Option<String>,
    #[serde(default)]
    assets: Vec<Package>,
}

/// The newest release if it is newer than this one.
pub(super) fn ask() -> Result<Option<Found>, String> {
    newer(&list()?, &mine()?).map_err(|e| e.to_string())
}

/// All nightlies that can be had but this one, the newest first.
pub(super) fn others() -> Result<Vec<Found>, String> {
    all_but(&list()?, &mine()?).map_err(|e| e.to_string())
}

fn mine() -> Result<Version, String> {
    Version::parse(VERSION).map_err(|e| e.to_string())
}

/// What GitHub says of all releases.
fn list() -> Result<Vec<u8>, String> {
    let list = REPOSITORY.replacen("github.com", "api.github.com/repos", 1) + "/releases";
    run(curl().args(["--max-time", "15"]).arg(list))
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

fn all_but(answer: &[u8], mine: &Version) -> serde_json::Result<Vec<Found>> {
    let all: Vec<Listed> = serde_json::from_slice(answer)?;
    let mut others: Vec<_> = all.into_iter().filter_map(nightly).collect();
    others.retain(|found| found.version != *mine);
    others.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(others)
}

fn numbered(release: &Listed, mine: &Version) -> Option<Found> {
    let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
    (version.pre.is_empty() || !mine.pre.is_empty()).then_some(Found {
        version,
        package: None,
        change: String::new(),
    })
}

/// A nightly with a package for this system. There is none if GitHub had no computer free to build it.
fn nightly(release: Listed) -> Option<Found> {
    let version = Version::parse(release.tag_name.strip_prefix("nightly-v")?).ok()?;
    let package = release.assets.into_iter().find(|file| file.name == package_name())?;
    let name = release.name.unwrap_or_default();
    let change = name.split_once(": ").map_or("", |(_, change)| change).to_owned();
    is_nightly(&version).then_some(Found {
        version,
        package: Some(package),
        change,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn listed(tag: &str, file: &str) -> Value {
        let file = json!({ "name": file, "browser_download_url": format!("https://x/{tag}"), "digest": "sha256:0" });
        json!({ "tag_name": tag, "name": "Nightly 7: Fix it: all (#7)", "draft": false, "assets": [file] })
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
    fn the_other_nightlies_are_listed_the_newest_first() {
        let tags = [
            "nightly-v0.1.0-nightly.20261227.9",
            "nightly-v0.1.0-nightly.20261228.10",
            "v0.1.0",
        ];
        let mut list: Vec<_> = tags.iter().map(|tag| listed(tag, &package_name())).collect();
        list.push(listed("nightly-v0.1.0-nightly.20261228.11", &package_name()));
        let mine = Version::parse("0.1.0-nightly.20261228.10").unwrap();
        let all = all_but(&serde_json::to_vec(&list).unwrap(), &mine).unwrap();
        let versions: Vec<_> = all.iter().map(|found| found.version.to_string()).collect();
        assert_eq!(versions, ["0.1.0-nightly.20261228.11", "0.1.0-nightly.20261227.9"]);
        assert_eq!(all[0].change, "Fix it: all (#7)");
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
