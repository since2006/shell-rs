//! The parts a reading's output comes in.

use std::collections::HashMap;

/// What a reading's command printed, by part: each comes under an `@@name`
/// line of its own.
pub(crate) struct Sections<'a> {
    sections: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Sections<'a> {
    pub(crate) fn new(output: &'a str) -> Self {
        let mut sections: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut current = None;
        // `lines` takes a `\r` off too, which a host may send.
        for line in output.lines() {
            if let Some(name) = line.strip_prefix("@@") {
                let name = name.trim();
                current = Some(name);
                sections.entry(name).or_default();
            } else if let Some(name) = current {
                sections.entry(name).or_default().push(line);
            }
        }
        Self { sections }
    }

    /// Whether the command printed the part, even with nothing under it.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.sections.contains_key(name)
    }

    pub(crate) fn lines(&self, name: &str) -> &[&'a str] {
        self.sections
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The part's first line with something on it, trimmed.
    pub(crate) fn first(&self, name: &str) -> Option<&'a str> {
        self.lines(name)
            .iter()
            .map(|line| line.trim())
            .find(|line| !line.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_go_to_the_part_above_them() {
        let sections = Sections::new("before\r\n@@one\r\n\r\n  a \r\nb\n@@two\n@@one\nc\n");
        assert_eq!(sections.lines("one"), ["", "  a ", "b", "c"]);
        assert_eq!(sections.first("one"), Some("a"));
        // Printed, though empty: a part the host has nothing for.
        assert!(sections.has("two"));
        assert_eq!(sections.first("two"), None);
        assert!(!sections.has("three"));
        assert!(sections.lines("three").is_empty());
    }
}
