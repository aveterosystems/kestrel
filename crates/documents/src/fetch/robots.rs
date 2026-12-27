//! What a server asks of programs in its `robots.txt`, by RFC 9309. We aren't one that reads a whole web site, but a
//! maker that wants no programs at its documents is taken at its word.

use url::Url;

/// What we go by in these files, as in the name we give to servers.
const OUR_NAME: &str = "document-reader";
/// The most that is read of a file, by RFC 9309, 2.5.
pub(super) const MOST_BYTES: u64 = 500 << 10;

/// The rules of one server for us, each a pattern and whether it allows. None of them means that everything may be asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Rules(Vec<(String, bool)>);

impl Rules {
    pub fn read(text: &str) -> Self {
        let (mut ours, mut everyones) = (None::<Vec<_>>, Vec::new());
        let (mut is_ours, mut is_everyones, mut in_rules) = (false, false, true);
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.split('#').next().unwrap_or_default();
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            match &*key {
                "user-agent" => {
                    if in_rules {
                        (is_ours, is_everyones, in_rules) = (false, false, false);
                    }
                    is_everyones |= value == "*";
                    is_ours |= value.eq_ignore_ascii_case(OUR_NAME);
                    if is_ours {
                        ours.get_or_insert_default();
                    }
                }
                "allow" | "disallow" => {
                    in_rules = true;
                    // An empty one says nothing.
                    let rule = (!value.is_empty()).then(|| (value.to_owned(), key == "allow"));
                    if is_ours {
                        ours.get_or_insert_default().extend(rule.clone());
                    }
                    if is_everyones {
                        everyones.extend(rule);
                    }
                }
                _ => {}
            }
        }
        Self(ours.unwrap_or(everyones))
    }

    /// The longest pattern that fits decides. Of two as long, the one that allows does.
    pub fn allow(&self, url: &Url) -> bool {
        let path = &url[url::Position::BeforePath..url::Position::AfterQuery];
        let fitting = self.0.iter().filter(|(pattern, _)| fits(pattern, path));
        let decides = fitting.max_by_key(|(pattern, allows)| (pattern.len(), *allows));
        decides.is_none_or(|(_, allows)| *allows)
    }
}

/// Whether a path begins as a pattern says. `*` stands for anything, and `$` for the end.
fn fits(pattern: &str, path: &str) -> bool {
    let (pattern, to_the_end) = match pattern.strip_suffix('$') {
        Some(pattern) => (pattern, true),
        None => (pattern, false),
    };
    let mut pieces = pattern.split('*');
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = path.strip_prefix(first) else {
        return false;
    };
    let mut pieces = pieces.peekable();
    if pieces.peek().is_none() {
        return !to_the_end || rest.is_empty();
    }
    while let Some(piece) = pieces.next() {
        if to_the_end && pieces.peek().is_none() {
            return rest.ends_with(piece);
        }
        let Some(place) = rest.find(piece) else { return false };
        rest = &rest[place + piece.len()..];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allows(rules: &str, path: &str) -> bool {
        Rules::read(rules).allow(&Url::parse(&format!("https://example.org{path}")).unwrap())
    }

    /// The examples of RFC 9309, 5.1 and 5.2.
    #[test]
    fn the_examples_of_the_standard() {
        let simple = "User-Agent: *\nDisallow: *.gif$\nDisallow: /example/\nAllow: /publications/\n\n\
                      User-Agent: foobot\nDisallow:/\nAllow:/example/page.html\nAllow:/example/allowed.gif\n\n\
                      User-Agent: barbot\nUser-Agent: bazbot\nDisallow: /example/page.html\n\n\
                      User-Agent: quxbot\n\nEOF";
        assert!(allows(simple, "/publications/a.pdf") && allows(simple, "/other"));
        assert!(!allows(simple, "/example/a.pdf") && !allows(simple, "/a.gif") && allows(simple, "/a.gif?b"));
        let longest = "User-Agent: *\nAllow: /example/page/\nDisallow: /example/page/disallowed.gif\n";
        assert!(!allows(longest, "/example/page/disallowed.gif") && allows(longest, "/example/page/a"));
    }

    #[test]
    fn groups_for_the_same_name_belong_together_and_ours_comes_first() {
        // As on the server of a maker of diodes: the second group is easily missed.
        let two = "User-agent: *\nContent-Signal: search=yes\nAllow: /\n\nUser-agent: GPTBot\nDisallow: /\n\n\
                   User-Agent: *\nDisallow: /search\nDisallow: /assets/Datasheets/";
        assert!(!allows(two, "/assets/Datasheets/AP1117.pdf") && allows(two, "/datasheets/AP1117.pdf"));
        let ours = "User-agent: *\nDisallow: /\n\nUser-agent: Document-Reader\nDisallow: /private\n";
        assert!(allows(ours, "/a.pdf") && !allows(ours, "/private/a.pdf"));
    }

    #[test]
    fn wildcards_ends_and_ties() {
        assert!(!allows("User-agent: *\nDisallow: /*/search", "/en/a/search?q=1"));
        assert!(
            !allows("User-agent: *\nDisallow: /a*b$", "/a-b-b") && allows("User-agent: *\nDisallow: /a*b$", "/abc")
        );
        assert!(allows("User-agent: *\nDisallow: /a\nAllow: /a", "/a"));
        assert!(
            !allows("User-agent: *\nDisallow: /\nAllow: /$", "/a")
                && allows("User-agent: *\nDisallow: /\nAllow: /$", "/")
        );
        assert!(allows("User-agent: *\nDisallow:", "/a") && allows("<html>User agents: all</html>", "/a"));
    }
}
