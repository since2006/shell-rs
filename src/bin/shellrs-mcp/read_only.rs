//! Only validated query words can reach the SSH terminal.
use anyhow::{Result, bail};

pub struct Command {
    text: String,
    supported: bool,
}

impl Command {
    pub fn parse(input: &str) -> Self {
        if input.len() <= 512 && input.bytes().all(|b| (b' '..=b'~').contains(&b)) {
            let words: Vec<_> = input.split_ascii_whitespace().collect();
            if supported(&words) {
                return Self {
                    text: words.join(" "),
                    supported: true,
                };
            }
        }
        // Keep the attempted program for the audit log, not unvalidated arguments
        // that might contain credentials or control characters.
        let program = input.split_ascii_whitespace().next().unwrap_or("");
        let label = if !program.is_empty()
            && program.len() <= 32
            && program
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            program
        } else {
            "[invalid command]"
        };
        Self {
            text: label.to_owned(),
            supported: false,
        }
    }

    pub fn audit_text(&self) -> &str {
        &self.text
    }

    pub fn executable(&self) -> Result<&str> {
        if !self.supported {
            bail!("Unsupported read-only command or arguments");
        }
        Ok(&self.text)
    }
}

fn name(s: &str) -> bool {
    let letter = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let bytes = s.as_bytes();
    (1..=253).contains(&bytes.len())
        && letter(bytes[0])
        && letter(bytes[bytes.len() - 1])
        && bytes.iter().all(|&b| letter(b) || b == b'-' || b == b'.')
}

fn supported(words: &[&str]) -> bool {
    match words {
        ["hostname" | "whoami" | "uptime" | "id" | "df"]
        | ["hostname", "-I"]
        | ["id", "-un"]
        | ["df", "-h" | "-Pk"] => true,
        ["kubectl", "get", "nodes" | "namespaces", rest @ ..] => {
            matches!(rest, [] | [_]) && rest.iter().all(|s| name(s))
        }
        [
            "kubectl",
            "get",
            "pods" | "services" | "deployments",
            rest @ ..,
        ] => match rest {
            [] => true,
            [resource] => name(resource),
            ["-n", ns] => name(ns),
            [resource, "-n", ns] => name(resource) && name(ns),
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supports_queries_without_accepting_shell_syntax_or_arbitrary_kubectl_flags() {
        for cmd in [
            "kubectl get nodes",
            "kubectl get pods example-1 -n default",
            "kubectl get services -n qa",
            "df -h",
            "id -un",
        ] {
            assert_eq!(Command::parse(cmd).executable().unwrap(), cmd);
        }
        assert_eq!(
            Command::parse(" kubectl   get nodes ")
                .executable()
                .unwrap(),
            "kubectl get nodes"
        );
        for cmd in [
            "kubectl get secrets",
            "kubectl get nodes --raw=/x",
            "kubectl get pods -n -A",
            "kubectl get pods x;id",
            "hostname\nid",
            "df -h | sh",
            "rm -rf /",
            "env",
            "hostname $(id)",
            "kubectl get pods --kubeconfig=x",
        ] {
            assert!(Command::parse(cmd).executable().is_err(), "{cmd}");
        }
    }
}
