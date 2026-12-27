//! Which agent programs the assistant can run on, and what the user knows them by.

/// An agent program that the user may have on this computer, with an account of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Claude,
    Codex,
}

impl Kind {
    pub const ALL: [Self; 2] = [Self::Claude, Self::Codex];

    /// The program.
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }

    /// Who answers.
    pub fn model(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
        }
    }

    /// The account that it is used on.
    pub fn account(self) -> &'static str {
        match self {
            Self::Claude => "Claude account",
            Self::Codex => "ChatGPT account",
        }
    }

    /// Who gets what it is asked.
    pub fn company(self) -> &'static str {
        match self {
            Self::Claude => "Anthropic",
            Self::Codex => "OpenAI",
        }
    }

    /// The page that says how to install it.
    pub fn install_page(self) -> &'static str {
        match self {
            Self::Claude => "https://code.claude.com/docs/en/setup",
            Self::Codex => "https://developers.openai.com/codex/cli",
        }
    }

    /// Whether it keeps conversations, to go on with them another time. One that doesn't is told what was said.
    pub fn keeps_conversations(self) -> bool {
        self == Self::Claude
    }

    /// Whether it can search the web with a tool of its own and nothing else of them.
    pub fn can_search(self) -> bool {
        self == Self::Claude
    }

    /// What it is called on the command line.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}
