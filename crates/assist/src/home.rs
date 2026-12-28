//! The folder that Antigravity has for its work for us, apart from what the user does with it: the login it makes there,
//! its copies of what is said, and the agent it runs as. Nothing here reads the login.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use crate::{agent::quiet, new_id};

/// Where it looks in a home folder by itself, which its commands without a choice of folder go by.
const PROFILE: &str = ".gemini";
/// It runs in here, so nothing of a project is read as an instruction.
const WORK: &str = "work";
const AGENT: &str = "ecad";
/// An agent with none of its own tools. Without this file it would run as its usual one, which has them all.
const AGENT_FILE: &str = "\
---
name: ecad
description: Answers questions about the open design.
excludeDefaultComponents: true
mainAgent: true
subagent: false
tools: []
commandExecutionPolicy: \"off\"
---
You answer questions about the open design with the tools of the ecad server.
";
/// Accounts and projects that would be used, and paid for, in place of the one that is signed in.
const OTHER_ACCOUNTS: [&str; 9] = [
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "GOOGLE_CLOUD_PROJECT",
    "GOOGLE_CLOUD_LOCATION",
    "GOOGLE_CLOUD_QUOTA_PROJECT",
    "GOOGLE_GENAI_USE_VERTEXAI",
    "GCLOUD_PROJECT",
    "CLOUDSDK_CORE_PROJECT",
];

#[derive(Clone, Debug)]
pub(crate) struct Home(PathBuf);

impl Home {
    /// Makes the folder ready. It has to be there with the agent in it before the program starts.
    pub fn open(folder: Option<&Path>) -> Result<Self, String> {
        let folder = folder.ok_or("There's no folder to keep its login in.")?;
        let home = Self(folder.to_owned());
        let made = home.make();
        made.map_err(|why| format!("Couldn't write to {}: {why}.", folder.display()))?;
        Ok(home)
    }

    fn make(&self) -> io::Result<()> {
        make_private(&self.0)?;
        fs::create_dir_all(self.0.join(PROFILE))?;
        let agents = self.work().join(".agents/agents");
        fs::create_dir_all(&agents)?;
        let file = agents.join(format!("{AGENT}.md"));
        if fs::read(&file).is_ok_and(|there| there == AGENT_FILE.as_bytes()) {
            return Ok(());
        }
        // In one piece, as another window may be starting the program with it.
        let part = agents.join(format!("{}.part", new_id()));
        fs::write(&part, AGENT_FILE)?;
        fs::rename(&part, &file)
    }

    pub fn work(&self) -> PathBuf {
        self.0.join(WORK)
    }

    /// Has the program started to be talked to by the Agent Client Protocol, which it offers for windows of others.
    pub fn converse(&self, command: &mut Command) {
        let profile = self.0.join(PROFILE);
        command.arg("acp").arg("--gemini-dir").arg(&profile);
        command.args(["--agent", AGENT, "--sandbox"]);
        command.current_dir(self.work()).env("GEMINI_HOME", profile);
        alone(command);
    }

    /// The program, for one of its other commands. Those find the folder by the home of the user.
    pub fn command(&self, program: &Path, arguments: &[&str]) -> Command {
        let mut command = Command::new(program);
        command.args(arguments).current_dir(self.work());
        command.env("HOME", &self.0).env("USERPROFILE", &self.0);
        alone(&mut command);
        command
    }

    /// Has the program delete its own copies: that of one conversation, or those that were left behind before today.
    pub fn forget(&self, program: &Path, conversation: Option<&str>) {
        let which: &[&str] = match &conversation {
            Some(id) => &[id],
            None => &["--older-than", "24h"],
        };
        let mut command = self.command(program, &[&["conversations", "clean", "--yes"], which].concat());
        quiet(command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()));
        // What it leaves is deleted at a later start.
        thread::spawn(move || command.status());
    }
}

/// The login stays in the folder, and is not that of the user's own use of the program.
fn alone(command: &mut Command) {
    command.env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1");
    for name in OTHER_ACCOUNTS {
        command.env_remove(name);
    }
}

/// A folder that only this user can read.
fn make_private(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_without_tools_is_there_before_the_program_starts() {
        let folder = std::env::temp_dir().join(format!("ecad-home-{}", new_id()));
        let home = Home::open(Some(&folder)).unwrap();
        let file = home.work().join(".agents/agents/ecad.md");
        assert_eq!(fs::read_to_string(&file).unwrap(), AGENT_FILE);
        // Whatever became of it, it is right again at the next start.
        fs::write(&file, "tools: [everything]").unwrap();
        Home::open(Some(&folder)).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), AGENT_FILE);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
        }
        let mut command = Command::new("agy");
        home.converse(&mut command);
        let arguments: Vec<_> = command.get_args().map(|one| one.to_string_lossy()).collect();
        assert!(arguments.join(" ").ends_with("--agent ecad --sandbox"), "{arguments:?}");
        assert_eq!(command.get_current_dir(), Some(&*home.work()));
        fs::remove_dir_all(&folder).unwrap();
        // Without the file it would have all its tools, so it doesn't start at all then.
        fs::write(&folder, "").unwrap();
        assert!(Home::open(Some(&folder)).is_err() && Home::open(None).is_err());
        fs::remove_file(&folder).unwrap();
    }
}
