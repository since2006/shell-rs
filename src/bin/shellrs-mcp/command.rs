use serde::{Deserialize, Deserializer};

/// A literal program and arguments. Neither approval nor execution interprets shell syntax.
pub struct Command(String);

impl Command {
    pub fn text(&self) -> &str {
        &self.0
    }
    pub fn quoted(&self) -> String {
        self.0
            .split(' ')
            .map(|arg| format!("'{arg}'"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        shellrs::mcp_approvals::canonical(&text)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arbitrary_program_names_are_data_and_shell_syntax_is_rejected() {
        let cmd: Command =
            serde_json::from_value(serde_json::json!(" example-tool   version ")).unwrap();
        assert_eq!(cmd.text(), "example-tool version");
        assert_eq!(cmd.quoted(), "'example-tool' 'version'");
        for bad in ["rm *", "a;b", "x\ny", "cmd $(id)", "a|b", "    "] {
            assert!(serde_json::from_value::<Command>(serde_json::json!(bad)).is_err());
        }
    }
}
