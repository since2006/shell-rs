//! Links in the terminal: web addresses found in the text, and the ones a
//! program marks itself with OSC 8 (`ls --hyperlink`, gcc, systemd), whose
//! text may differ from where they lead.
//!
//! Only `http` and `https` count, by the rules in [`crate::shared`]'s
//! `web_link`.

use alacritty_terminal::index::{Boundary, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Hyperlink;
use alacritty_terminal::term::search::{Match, RegexSearch};
use gpui_kit::SharedString;

use super::search::visible_matches;
use crate::shared::{URL_PATTERN, trim_url};

pub fn url_search() -> RegexSearch {
    RegexSearch::new(URL_PATTERN).expect("the link pattern is valid")
}

pub fn is_web_link(uri: &str) -> bool {
    let lower = uri.get(..8).unwrap_or(uri).to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// The web addresses on screen, in reading order, each with the cells it
/// covers. One that wraps onto the next line is one link.
pub fn visible_links<T>(term: &Term<T>, regex: &mut RegexSearch) -> Vec<(Match, SharedString)> {
    visible_matches(term, regex)
        .into_iter()
        .filter_map(|found| {
            let text = term.bounds_to_string(*found.start(), *found.end());
            let url = trim_url(&text)?;
            // What was cut is ASCII punctuation, one cell a character.
            let cut = text[url.len()..].chars().count();
            let end = found.end().sub(term, Boundary::Grid, cut);
            Some((*found.start()..=end, SharedString::from(url.to_string())))
        })
        .collect()
}

/// Tells, cell by cell in reading order, which link a cell belongs to, and
/// collects the links' addresses. A link marked with OSC 8 takes its cells
/// over any address found in their text; the cells of one such link (the
/// same id and address) are one link wherever they are, as the spec asks.
pub struct LinkMarker {
    found: Vec<(Match, SharedString)>,
    next: usize,
    /// The link the found address `next` became, once a cell of it is marked.
    next_link: Option<usize>,
    marked: Vec<(Hyperlink, usize)>,
    links: Vec<SharedString>,
}

impl LinkMarker {
    /// `found` must be in reading order, as `visible_links` returns it.
    pub fn new(found: Vec<(Match, SharedString)>) -> Self {
        Self {
            found,
            next: 0,
            next_link: None,
            marked: Vec::new(),
            links: Vec::new(),
        }
    }

    /// The link of the cell at `point`, which carries `hyperlink`. Points
    /// must come in reading order.
    pub fn mark(&mut self, point: Point, hyperlink: Option<Hyperlink>) -> Option<usize> {
        if let Some(hyperlink) = hyperlink.filter(|link| is_web_link(link.uri())) {
            if let Some((_, link)) = self.marked.iter().find(|(seen, _)| *seen == hyperlink) {
                return Some(*link);
            }
            let link = self.push(hyperlink.uri());
            self.marked.push((hyperlink, link));
            return Some(link);
        }
        while self
            .found
            .get(self.next)
            .is_some_and(|(found, _)| *found.end() < point)
        {
            self.next += 1;
            self.next_link = None;
        }
        let (found, url) = self.found.get(self.next)?;
        if !found.contains(&point) {
            return None;
        }
        if self.next_link.is_none() {
            let url = url.clone();
            self.next_link = Some(self.push(&url));
        }
        self.next_link
    }

    /// The addresses, by the numbers `mark` gave.
    pub fn into_links(self) -> Vec<SharedString> {
        self.links
    }

    fn push(&mut self, uri: &str) -> usize {
        self.links.push(uri.to_string().into());
        self.links.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_links() {
        assert!(is_web_link("https://example.com"));
        assert!(is_web_link("HTTP://example.com"));
        assert!(!is_web_link("file://host/etc/passwd"));
        assert!(!is_web_link("mailto:a@b.c"));
        assert!(!is_web_link("http"));
    }
}
