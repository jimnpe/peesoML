//! robots.txt (RFC 9309): the group for our product token, else `*`; the longest matching
//! Allow/Disallow rule wins (Allow on a tie); `*` and a final `$` in rules; `Crawl-delay` is
//! read and honoured as a longer gap. A missing robots.txt (4xx) allows everything; one that
//! can't be fetched (5xx, network error) disallows everything for this run.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Robots {
    rules: Vec<(bool, String)>,
    pub crawl_delay: Option<f32>,
    deny_all: bool,
}

impl Robots {
    pub fn allow_all() -> Self {
        Self::default()
    }

    pub fn deny_all() -> Self {
        Self { deny_all: true, ..Self::default() }
    }

    /// Parses `text` for `agent` (the product token, e.g. "peesoML").
    pub fn parse(text: &str, agent: &str) -> Self {
        let agent = agent.to_lowercase();
        // (agents of the group, rules, crawl delay)
        type Rules = (Vec<(bool, String)>, Option<f32>);
        type Group = (Vec<String>, Vec<(bool, String)>, Option<f32>);
        let mut groups: Vec<Group> = Vec::new();
        let mut open_agents = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else { continue };
            let (key, value) = (key.trim().to_lowercase(), value.trim().to_string());
            match key.as_str() {
                "user-agent" => {
                    if !open_agents {
                        groups.push((Vec::new(), Vec::new(), None));
                    }
                    open_agents = true;
                    if let Some(g) = groups.last_mut() {
                        g.0.push(value.to_lowercase());
                    }
                }
                "allow" | "disallow" => {
                    open_agents = false;
                    if let Some(g) = groups.last_mut()
                        && !value.is_empty()
                    {
                        g.1.push((key == "allow", value));
                    }
                }
                "crawl-delay" => {
                    open_agents = false;
                    if let Some(g) = groups.last_mut() {
                        g.2 = value.parse().ok();
                    }
                }
                _ => {}
            }
        }
        let pick = |want: &dyn Fn(&str) -> bool| -> Option<Rules> {
            let mut found: Option<Rules> = None;
            for g in groups.iter().filter(|g| g.0.iter().any(|a| want(a))) {
                let f = found.get_or_insert((Vec::new(), None));
                f.0.extend(g.1.iter().cloned());
                f.1 = f.1.or(g.2);
            }
            found
        };
        let (rules, crawl_delay) = pick(&|a| a != "*" && agent.starts_with(a)).or_else(|| pick(&|a| a == "*")).unwrap_or_default();
        Self { rules, crawl_delay, deny_all: false }
    }

    /// May `path` (with its query) be fetched?
    pub fn allowed(&self, path: &str) -> bool {
        if self.deny_all {
            return false;
        }
        let mut best: Option<(usize, bool)> = None;
        for (allow, rule) in &self.rules {
            if matches(rule, path) {
                let len = rule.len();
                if best.is_none_or(|(l, a)| len > l || (len == l && *allow && !a)) {
                    best = Some((len, *allow));
                }
            }
        }
        best.is_none_or(|(_, allow)| allow)
    }
}

/// Does robots rule `rule` (with `*` wildcards and an optional final `$`) match `path`?
fn matches(rule: &str, path: &str) -> bool {
    let (rule, anchored) = match rule.strip_suffix('$') {
        Some(r) => (r, true),
        None => (rule, false),
    };
    let parts: Vec<&str> = rule.split('*').collect();
    let mut pos = 0;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            if !path.starts_with(part) {
                return false;
            }
            pos = part.len();
            continue;
        }
        match path[pos..].find(part) {
            Some(at) => pos += at + part.len(),
            None => return false,
        }
    }
    !anchored || pos == path.len() || (parts.len() > 1 && parts.last().is_some_and(|p| p.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_longest_match_wildcards_and_delay() {
        let txt = "User-agent: *\nDisallow: /w/\nAllow: /w/load.php\nDisallow: /*?action=edit\n\nUser-agent: BadBot\nDisallow: /\n\nUser-agent: peesoml\nUser-agent: other\nDisallow: /private\nCrawl-delay: 7\n";
        let star = Robots::parse(txt, "SomeBot");
        assert!(star.allowed("/wiki/Btrfs") && !star.allowed("/w/index.php") && star.allowed("/w/load.php"));
        assert!(!star.allowed("/wiki/X?action=edit"));
        let us = Robots::parse(txt, "peesoML-online");
        assert!(us.allowed("/w/index.php") && !us.allowed("/private/x"));
        assert_eq!(us.crawl_delay, Some(7.0));
        assert!(!Robots::parse(txt, "BadBot").allowed("/wiki/A"));
        assert!(matches("/*.php$", "/a/b.php") && !matches("/*.php$", "/a/b.php?x"));
        assert!(Robots::allow_all().allowed("/x") && !Robots::deny_all().allowed("/x"));
    }
}
