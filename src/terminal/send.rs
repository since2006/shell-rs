//! 行延迟 and 字符延迟, as Xshell and SecureCRT have them: text that goes
//! in one go (a paste, the compose pane, a snippet) sent a line and a
//! character at a time, for a network device that drops what comes faster
//! than it reads, such as a switch on a serial console. After PR #55's idea
//! (gzx19990101), each line waiting after its Enter instead of before it.

use crate::host::SendDelay;

/// The writes `text` is made of, each with how long to wait before it, in
/// milliseconds; the first is due at once. A line ends with Enter (`\r`)
/// and the next line waits `line_ms` after it; characters within a line,
/// its Enter included, wait `character_ms` from one to the next. A text
/// that ends with a line break presses Enter for its last line too, and
/// one that doesn't leaves its last line typed, as a paste does.
pub(crate) fn delayed_steps(text: &str, delay: SendDelay) -> Vec<(u64, Vec<u8>)> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len() - 1;
    let character = u64::from(delay.character_ms);
    // Between lines, never less than between characters.
    let between_lines = u64::from(delay.line_ms).max(character);
    let mut steps = Vec::new();
    let mut wait = 0;
    for (index, line) in lines.into_iter().enumerate() {
        let enter = index < last;
        if character == 0 {
            let mut bytes = line.as_bytes().to_vec();
            if enter {
                bytes.push(b'\r');
            }
            if !bytes.is_empty() {
                steps.push((wait, bytes));
            }
        } else {
            let mut buffer = [0; 4];
            let mut writes: Vec<Vec<u8>> = line
                .chars()
                .map(|each| each.encode_utf8(&mut buffer).as_bytes().to_vec())
                .collect();
            if enter {
                writes.push(b"\r".to_vec());
            }
            for (at, bytes) in writes.into_iter().enumerate() {
                steps.push((if at == 0 { wait } else { character }, bytes));
            }
        }
        wait = between_lines;
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(text: &str, line_ms: u32, character_ms: u32) -> Vec<(u64, String)> {
        delayed_steps(text, SendDelay::new(line_ms, character_ms))
            .into_iter()
            .map(|(wait, bytes)| (wait, String::from_utf8(bytes).unwrap()))
            .collect()
    }

    #[test]
    fn a_line_waits_after_its_enter() {
        assert_eq!(
            steps("one\ntwo\n", 200, 0),
            [(0, "one\r".into()), (200, "two\r".into())]
        );
    }

    #[test]
    fn characters_wait_from_one_to_the_next() {
        assert_eq!(
            steps("ab\nc", 100, 20),
            [
                (0, "a".into()),
                (20, "b".into()),
                (20, "\r".into()),
                (100, "c".into())
            ]
        );
        // Between lines at least as long as between characters.
        assert_eq!(
            steps("a\nb", 0, 20),
            [(0, "a".into()), (20, "\r".into()), (20, "b".into())]
        );
        // A character is a whole one, not a byte.
        assert_eq!(steps("中文", 0, 5), [(0, "中".into()), (5, "文".into())]);
    }

    #[test]
    fn blank_lines_are_pressed_through() {
        assert_eq!(
            steps("a\n\nb", 50, 0),
            [(0, "a\r".into()), (50, "\r".into()), (50, "b".into())]
        );
    }

    #[test]
    fn windows_and_old_mac_line_breaks_are_the_same() {
        assert_eq!(
            steps("a\r\nb\rc", 10, 0),
            [(0, "a\r".into()), (10, "b\r".into()), (10, "c".into())]
        );
    }

    #[test]
    fn a_text_without_a_last_break_does_not_press_enter() {
        assert_eq!(steps("one", 10, 0), [(0, "one".into())]);
        assert_eq!(steps("", 10, 0), []);
    }
}
