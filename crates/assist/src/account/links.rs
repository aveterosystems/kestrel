//! Which pages to sign in on are to be trusted. A program that was tampered with could name any.

/// Whether a link leads to one of these hosts, or a part of one, and nowhere else.
pub(super) fn leads_to(link: &str, hosts: &[&str]) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let is_plain = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    let is_at = |ours: &str| {
        host.strip_suffix(ours)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    };
    is_plain && hosts.iter().any(|ours| is_at(ours)) && !link.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_links_to_claude_are_passed_on() {
        let ours = |link: &str| leads_to(link, &["claude.ai", "claude.com", "anthropic.com"]);
        assert!(ours("https://claude.com/cai/oauth/authorize?code=true&state=a"));
        assert!(ours("https://console.anthropic.com"));
        for other in [
            "http://claude.ai/",
            "https://claude.ai@evil.example/",
            "https://evil.example/claude.ai",
            "https://evil.example?.claude.ai",
            "https://evil.example\\.claude.ai/",
            "https://notclaude.ai/",
            "file:///claude.ai",
            "https://claude.ai/ x",
        ] {
            assert!(!ours(other), "{other}");
        }
    }
}
