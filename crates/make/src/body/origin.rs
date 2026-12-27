//! Where a size is from, so that whoever accepts a model can look it up.

use std::fmt;

/// See the [module](self).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A document with its page, such as "G2RL datasheet, page 3".
    Document(String),
    /// The user gave it.
    User,
    /// Nobody gave it, and this is why it is what it is.
    Assumed(String),
}

impl Origin {
    /// Reads "G2RL datasheet, page 3", "user" or "assumed: the wall has no size".
    pub fn read(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let lower = text.to_lowercase();
        if lower == "user" || lower == "the user" {
            return Ok(Self::User);
        }
        if lower.starts_with("assumed") {
            let why = text["assumed".len()..].trim_start_matches([':', ',', ' ']).trim();
            return match why.is_empty() {
                true => Err("An assumed size needs a reason, such as “assumed: the wall has no size”.".into()),
                false => Ok(Self::Assumed(why.to_owned())),
            };
        }
        let page = lower.rsplit_once("page ").map(|(before, page)| (before.trim(), page));
        let has_page =
            page.is_some_and(|(before, page)| !before.is_empty() && page.starts_with(|c: char| c.is_ascii_digit()));
        match has_page {
            true => Ok(Self::Document(text.to_owned())),
            false => Err(format!(
                "The source “{text}” names no page. Write a document with its page, “user”, or “assumed: ” and why."
            )),
        }
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Document(name) => f.write_str(name),
            Self::User => f.write_str("user"),
            Self::Assumed(why) => write!(f, "assumed: {why}"),
        }
    }
}
