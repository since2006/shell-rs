use gpui_kit::Keystroke;

/// An interactive input, before encoding for each recipient's terminal mode.
/// Protocol replies, mouse reports, IME preedit and automated commands never
/// enter this path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalInput {
    Key(Keystroke),
    Bytes(Vec<u8>),
    Paste(String),
}

/// Input accepted by a terminal view. The connection generation prevents an
/// input queued before a reconnect from reaching the new connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalInputEvent {
    input: TerminalInput,
    generation: u64,
}

impl TerminalInputEvent {
    pub(super) fn new(input: TerminalInput, generation: u64) -> Self {
        Self { input, generation }
    }

    pub fn input(&self) -> &TerminalInput {
        &self.input
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// How many characters a paste or a copy carries, for the status bar's
/// note after it. Counted in characters rather than bytes, so a pasted
/// password of a few Chinese characters reads as that many, and line
/// breaks between lines aren't counted as characters (in a paste they
/// press Enter).
pub fn character_count(text: &str) -> usize {
    text.chars()
        .filter(|character| *character != '\n' && *character != '\r')
        .count()
}

#[cfg(test)]
mod tests {
    use super::character_count;

    /// A paste or a copy counts in characters, not bytes, and its line
    /// breaks don't read as characters.
    #[test]
    fn counts_characters_without_line_breaks() {
        assert_eq!(character_count("secret123"), 9);
        assert_eq!(character_count("中文密码"), 4);
        assert_eq!(character_count("a\r\nb\rc\nd"), 4);
        assert_eq!(character_count(""), 0);
    }
}
