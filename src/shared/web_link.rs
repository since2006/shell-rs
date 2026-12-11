//! Web addresses in text: in a terminal's output, in what a server says
//! before the login (issue #212).
//!
//! Only `http` and `https` count. Any other scheme names something on the
//! server (`file://`) or starts a local program, neither of which a click on
//! text from a host should open.

use std::ops::Range;
use std::sync::LazyLock;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// A web address: the characters RFC 3986 allows after `http://` or
/// `https://`. Written in lower case, for searches that ignore case.
/// Anything else, a space or a Chinese comma, ends it.
pub const URL_PATTERN: &str = r"https?://[a-z0-9\-._~:/?#\[\]@!$&'()*+,;=%]+";

/// `text` without what ends a sentence rather than the address: a full
/// stop, a comma, a quote, or a closing bracket with no opening one inside.
/// `None` when nothing but the scheme is left.
pub fn trim_url(text: &str) -> Option<&str> {
    let mut url = text;
    while let Some(last) = url.chars().last() {
        let unbalanced = |open: char, close: char| {
            last == close && url.matches(open).count() < url.matches(close).count()
        };
        if ".,;:!?'\"*".contains(last) || unbalanced('(', ')') || unbalanced('[', ']') {
            url = &url[..url.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    let (_, rest) = url.split_once("://")?;
    (!rest.is_empty()).then_some(url)
}

/// Where the web addresses in `text` are, in order.
pub fn web_links(text: &str) -> Vec<Range<usize>> {
    static PATTERN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(&format!("(?i){URL_PATTERN}")).expect("the link pattern is valid")
    });
    PATTERN
        .find_iter(text)
        .filter_map(|found| {
            let url = trim_url(found.as_str())?;
            Some(found.start()..found.start() + url.len())
        })
        .collect()
}

/// `text` with its web addresses drawn as links, which a click opens in
/// the browser. Shown as it is: the address is what it reads, so it opens
/// without asking.
pub fn linked_text(id: impl Into<ElementId>, text: SharedString, cx: &App) -> InteractiveText {
    let links = web_links(&text);
    let style = HighlightStyle {
        color: Some(cx.theme().link),
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: Some(cx.theme().link),
            wavy: false,
        }),
        ..Default::default()
    };
    let urls: Vec<String> = links
        .iter()
        .map(|range| text[range.clone()].to_string())
        .collect();
    let styled =
        StyledText::new(text).with_highlights(links.iter().map(|range| (range.clone(), style)));
    InteractiveText::new(id, styled).on_click(links, move |ix, _, cx| {
        if let Some(url) = urls.get(ix) {
            cx.open_url(url);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{trim_url, web_links};

    #[test]
    fn what_ends_a_sentence_is_not_part_of_the_address() {
        assert_eq!(
            trim_url("https://help.ubuntu.com."),
            Some("https://help.ubuntu.com")
        );
        assert_eq!(
            trim_url("https://example.com/a?b=1,"),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(trim_url("https://a.b/c)"), Some("https://a.b/c"));
        assert_eq!(trim_url("https://a.b/c)."), Some("https://a.b/c"));
        assert_eq!(
            trim_url("https://en.wikipedia.org/wiki/Rust_(programming_language)"),
            Some("https://en.wikipedia.org/wiki/Rust_(programming_language)")
        );
        assert_eq!(trim_url("https://a.b/[1]"), Some("https://a.b/[1]"));
        assert_eq!(trim_url("https://a.b/c'"), Some("https://a.b/c"));
        assert_eq!(trim_url("https://."), None);
        assert_eq!(trim_url("http://"), None);
    }

    #[test]
    fn the_web_addresses_in_text_are_found() {
        let text = "# To authenticate, visit: https://login.tailscale.com/a/la01d736289d2a\n\
                    或 HTTP://Example.com/x。也不是 file:///etc/passwd";
        let found: Vec<_> = web_links(text)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(
            found,
            [
                "https://login.tailscale.com/a/la01d736289d2a",
                "HTTP://Example.com/x"
            ]
        );
    }
}
