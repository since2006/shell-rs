//! Byte ranges refer to the original command so display and copy retain its exact spelling.
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Program,
    Option,
    Argument,
    Number,
    Pattern,
}

pub(super) fn parts(text: &str) -> Vec<(Range<usize>, Part)> {
    let pattern = text.starts_with('^');
    let bytes = text.as_bytes();
    let mut spans: Vec<(Range<usize>, Part)> = Vec::new();
    let mut at = 0;
    let mut first = true;
    while at < bytes.len() {
        if bytes[at].is_ascii_whitespace() {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let word = &text[start..at];
        let option = word.starts_with('-');
        let equals = if option { word.find('=') } else { None };
        let value = equals.map_or(start, |i| start + i + 1);
        let numeric = text[value..at]
            .trim_end_matches('$')
            .bytes()
            .all(|b| b.is_ascii_digit());
        let base = if first {
            Part::Program
        } else if option {
            Part::Option
        } else {
            Part::Argument
        };
        let mut i = start;
        while i < at {
            let from = i;
            let role = if pattern && bytes[i] == b'[' {
                i += text[i..at].find(']').map_or(at - i, |len| len + 1);
                Part::Pattern
            } else if pattern && bytes[i] == b'{' {
                i += text[i..at].find('}').map_or(at - i, |len| len + 1);
                Part::Pattern
            } else if pattern && bytes[i] == b'\\' {
                i += 1;
                if let Some(ch) = text[i..at].chars().next() {
                    i += ch.len_utf8();
                }
                Part::Pattern
            } else {
                let ch = text[i..].chars().next().unwrap();
                i += ch.len_utf8();
                if pattern && "^$+?*|().".contains(ch) {
                    Part::Pattern
                } else if from >= value && numeric {
                    Part::Number
                } else if equals.is_some() && from >= value {
                    Part::Argument
                } else {
                    base
                }
            };
            if let Some((last, prev)) = spans.last_mut()
                && *prev == role
                && last.end == from
            {
                last.end = i;
                continue;
            }
            spans.push((from..i, role));
        }
        first = false;
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_and_pattern_ranges_preserve_the_displayed_text() {
        let cmd = "kubectl  logs 网关 --tail=10";
        let read = |text: &'static str| {
            parts(text)
                .into_iter()
                .map(|(span, role)| (&text[span], role))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            read(cmd),
            vec![
                ("kubectl", Part::Program),
                ("logs", Part::Argument),
                ("网关", Part::Argument),
                ("--tail=", Part::Option),
                ("10", Part::Number)
            ]
        );
        let re = r"^kubectl logs gateway-[a-z0-9-]+ --limit-bytes=[1-9][0-9]{0,2}$";
        let spans = read(re);
        assert!(spans.contains(&("[a-z0-9-]+", Part::Pattern)));
        assert!(spans.contains(&("[1-9][0-9]{0,2}$", Part::Pattern)));
        assert_eq!(read(r"^rm a\.txt$")[0], ("^", Part::Pattern));
        assert!(parts("").is_empty());
    }
}
