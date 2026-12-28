//! Which agent programs the assistant can run on, and what the user knows them by.

/// An agent program that the user may have on this computer, with an account of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Claude,
    Codex,
    Gemini,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Gemini];

    /// The program.
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Gemini => "Antigravity",
        }
    }

    /// Who answers.
    pub fn model(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini",
        }
    }

    /// The account that it is used on.
    pub fn account(self) -> &'static str {
        match self {
            Self::Claude => "Claude account",
            Self::Codex => "ChatGPT account",
            Self::Gemini => "Google account",
        }
    }

    /// Who gets what it is asked.
    pub fn company(self) -> &'static str {
        match self {
            Self::Claude => "Anthropic",
            Self::Codex => "OpenAI",
            Self::Gemini => "Google",
        }
    }

    /// The page that says how to install it.
    pub fn install_page(self) -> &'static str {
        match self {
            Self::Claude => "https://code.claude.com/docs/en/setup",
            Self::Codex => "https://developers.openai.com/codex/cli",
            Self::Gemini => "https://antigravity.google/docs/install/?tab=cli",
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

    /// Whether it has a folder of ours for its work, with a login of its own in it. The others use the user's.
    pub fn has_own_login(self) -> bool {
        self == Self::Gemini
    }

    /// What it is called on the command line.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "agy",
        }
    }
}
