//! Persistent local rules. The stdio client can propose a rule, but only the desktop can grant it.
use anyhow::{Context, Result, ensure};
use regex::Regex;
use rusqlite::{Connection, TransactionBehavior, params};
use std::path::Path;

pub struct Policy(Connection);

#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub id: i64,
    pub bastion: String,
    pub target: String,
    pub command: String,
    pub suggested: String,
}
pub struct Rule {
    pub id: i64,
    pub bastion: String,
    pub target: String,
    pub expression: String,
}
#[derive(Clone, Copy)]
pub enum Decision {
    Exact,
    Similar,
    Reject,
}

fn literal(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b" _./-:=@,+%".contains(&b)
}
pub fn canonical(text: &str) -> Result<String> {
    ensure!(
        !text.is_empty() && text.len() <= 512 && text.bytes().all(literal),
        "Expected a literal program and arguments (maximum 512 bytes)"
    );
    let words: Vec<_> = text.split_ascii_whitespace().collect();
    ensure!(
        words
            .first()
            .is_some_and(|w| w.as_bytes()[0].is_ascii_alphanumeric()),
        "Expected a program name"
    );
    Ok(words.join(" "))
}

/// Preserve argument boundaries: the program and options are fixed, and one named
/// argument may vary over a character class. No wildcard can absorb another argument.
fn scoped_regex(text: &str) -> Result<Regex> {
    ensure!(text.len() <= 1024, "Pattern too long");
    let body = text
        .strip_prefix('^')
        .and_then(|s| s.strip_suffix('$'))
        .context("Use ^ and $ around the complete command")?;
    let mut varies = false;
    for (i, word) in body.split(' ').enumerate() {
        ensure!(!word.is_empty(), "Empty argument in pattern");
        if body.starts_with("kubectl logs ")
            && matches!(word, "--tail=[1-9][0-9]?" | "--limit-bytes=[1-9][0-9]{0,2}")
        {
            continue;
        }
        let mut fixed = String::new();
        let mut chars = word.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '[' {
                ensure!(
                    i > 0
                        && !varies
                        && fixed.len() >= 2
                        && fixed.as_bytes()[0].is_ascii_alphanumeric()
                        && fixed.ends_with(['-', '_', '.']),
                    "A variable argument needs a fixed name prefix ending in -, _ or ."
                );
                let class: String = chars.by_ref().take_while(|c| *c != ']').collect();
                ensure!(
                    matches!(class.as_str(), "0-9" | "a-z0-9" | "a-z0-9-" | "A-Za-z0-9_-")
                        && chars.next() == Some('+'),
                    "Use a named argument such as gateway-[a-z0-9-]+"
                );
                varies = true;
            } else if c == '\\' {
                let escaped = chars.next().context("Incomplete escape")?;
                ensure!(
                    matches!(escaped, '.' | '+' | '-'),
                    "Escape only literal punctuation"
                );
                fixed.push(escaped);
            } else {
                ensure!(
                    c.is_ascii() && literal(c as u8) && !matches!(c, '.' | '+'),
                    "Unsupported pattern character; escape . or + when literal"
                );
                fixed.push(c);
            }
        }
        ensure!(
            i != 0
                || fixed
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric),
            "Enter a fixed program name"
        );
    }
    Ok(Regex::new(text)?)
}

fn check_proposed_command(command: &str) -> Result<()> {
    ensure!(
        !matches!(command, "list_assets" | "create_host"),
        "This name configures an MCP tool. Manage tool permissions in Settings."
    );
    Ok(())
}

fn normalize_rule(s: &str) -> Result<String> {
    if s.starts_with('^') {
        scoped_regex(s)?;
        Ok(s.to_owned())
    } else {
        canonical(s)
    }
}
/// Generalize display limits only within a bounded range on a log read.
fn review_pattern(command: &str, pattern: &str) -> String {
    if !command.starts_with("kubectl logs ") {
        return pattern.to_owned();
    }
    let Some(body) = pattern.strip_prefix('^').and_then(|s| s.strip_suffix('$')) else {
        return pattern.to_owned();
    };
    let words = body
        .split(' ')
        .map(|word| {
            for (prefix, max, replacement) in [
                ("--tail=", 99, "--tail=[1-9][0-9]?"),
                ("--limit-bytes=", 999, "--limit-bytes=[1-9][0-9]{0,2}"),
            ] {
                if let Some(n) = word.strip_prefix(prefix)
                    && n.bytes().all(|b| b.is_ascii_digit())
                    && !n.starts_with('0')
                    && n.parse::<u16>().is_ok_and(|n| n > 0 && n <= max)
                {
                    return replacement;
                }
            }
            word
        })
        .collect::<Vec<_>>();
    format!("^{}$", words.join(" "))
}

impl Policy {
    pub fn open(path: &Path, legacy: &str) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS mcp_rules(
            id INTEGER PRIMARY KEY AUTOINCREMENT,bastion TEXT NOT NULL,target TEXT NOT NULL,expression TEXT NOT NULL,UNIQUE(bastion,target,expression));
            CREATE TABLE IF NOT EXISTS mcp_proposals(
            id INTEGER PRIMARY KEY AUTOINCREMENT,bastion TEXT NOT NULL,target TEXT NOT NULL,command TEXT NOT NULL,suggested TEXT NOT NULL,state TEXT NOT NULL DEFAULT 'pending');
            CREATE UNIQUE INDEX IF NOT EXISTS mcp_pending ON mcp_proposals(bastion,target,command,suggested) WHERE state='pending';
            CREATE TABLE IF NOT EXISTS mcp_policy_versions(version INTEGER PRIMARY KEY);")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute("INSERT OR IGNORE INTO mcp_policy_versions VALUES (1)", [])? == 1 {
            for entry in legacy
                .lines()
                .filter_map(|line| canonical(line.trim()).ok())
            {
                tx.execute(
                    "INSERT OR IGNORE INTO mcp_rules(bastion,target,expression) VALUES ('','',?1)",
                    [entry],
                )?;
            }
        }
        tx.commit()?;
        Ok(Self(db))
    }
    pub fn rules(&self) -> Result<Vec<Rule>> {
        let mut q = self
            .0
            .prepare("SELECT id,bastion,target,expression FROM mcp_rules ORDER BY id")?;
        Ok(q.query_map([], |r| {
            Ok(Rule {
                id: r.get(0)?,
                bastion: r.get(1)?,
                target: r.get(2)?,
                expression: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn allows(&self, bastion: &str, target: &str, cmd: &str) -> Result<bool> {
        for rule in self.rules()? {
            if !(rule.bastion.is_empty() || (rule.bastion == bastion && rule.target == target)) {
                continue;
            }
            if if rule.expression.starts_with('^') {
                scoped_regex(&rule.expression)?.is_match(cmd)
            } else {
                rule.expression == cmd
            } {
                return Ok(true);
            }
        }
        Ok(false)
    }
    pub fn save(&self, id: Option<i64>, text: &str) -> Result<i64> {
        let value = normalize_rule(text.trim())?;
        if let Some(id) = id {
            ensure!(
                self.0.execute(
                    "UPDATE mcp_rules SET expression=?1 WHERE id=?2",
                    params![value, id]
                )? == 1,
                "Rule no longer exists"
            );
            Ok(id)
        } else {
            self.0.execute(
                "INSERT INTO mcp_rules(bastion,target,expression) VALUES ('','',?1)",
                [value],
            )?;
            Ok(self.0.last_insert_rowid())
        }
    }
    pub fn remove(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM mcp_rules WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn submit(
        &mut self,
        bastion: &str,
        target: &str,
        cmd: &str,
        suggested: &str,
    ) -> Result<i64> {
        check_proposed_command(cmd)?;
        ensure!(
            canonical(cmd)? == cmd && scoped_regex(suggested)?.is_match(cmd),
            "Suggested pattern must match the concrete command"
        );
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT OR IGNORE INTO mcp_proposals(bastion,target,command,suggested) VALUES (?1,?2,?3,?4)",params![bastion,target,cmd,suggested])?;
        let id=tx.query_row("SELECT id FROM mcp_proposals WHERE bastion=?1 AND target=?2 AND command=?3 AND suggested=?4 AND state='pending'",params![bastion,target,cmd,suggested],|r|r.get(0))?;
        tx.commit()?;
        Ok(id)
    }
    pub fn pending(&self) -> Result<Vec<Request>> {
        Self::pending_rows(&self.0)
    }
    pub fn read_pending(path: &Path) -> Result<Vec<Request>> {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Self::pending_rows(&db)
    }
    fn pending_rows(db: &Connection) -> Result<Vec<Request>> {
        let mut q=db.prepare("SELECT id,bastion,target,command,suggested FROM mcp_proposals WHERE state='pending' ORDER BY id DESC LIMIT 100")?;
        Ok(q.query_map([], |r| {
            let command: String = r.get(3)?;
            let suggested = review_pattern(&command, &r.get::<_, String>(4)?);
            Ok(Request {
                id: r.get(0)?,
                bastion: r.get(1)?,
                target: r.get(2)?,
                command,
                suggested,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn proposal_state(path: &Path, bastion: &str, id: i64) -> Result<String> {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(db.query_row(
            "SELECT state FROM mcp_proposals WHERE id=?1 AND bastion=?2",
            params![id, bastion],
            |r| r.get(0),
        )?)
    }
    pub fn decide(&mut self, id: i64, choice: Decision) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !matches!(choice, Decision::Reject) {
            let (c, s): (String, String) = tx.query_row(
                "SELECT command,suggested FROM mcp_proposals WHERE id=?1 AND state='pending'",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            check_proposed_command(&c)?;
            let value = match choice {
                Decision::Similar => {
                    let s = review_pattern(&c, &s);
                    ensure!(scoped_regex(&s)?.is_match(&c), "Pattern mismatch");
                    s
                }
                _ => canonical(&c)?,
            };
            tx.execute(
                "INSERT INTO mcp_rules(bastion,target,expression) VALUES ('','',?1)
                 ON CONFLICT(bastion,target,expression) DO NOTHING",
                [&value],
            )?;
            // A fresh global grant supersedes earlier host-specific copies of this rule.
            tx.execute(
                "DELETE FROM mcp_rules WHERE bastion != '' AND expression=?1",
                [&value],
            )?;
        }
        ensure!(
            tx.execute(
                "UPDATE mcp_proposals SET state=?1 WHERE id=?2 AND state='pending'",
                params![
                    match choice {
                        Decision::Reject => "rejected",
                        Decision::Exact => "approved_exact",
                        Decision::Similar => "approved_similar",
                    },
                    id
                ]
            )? == 1,
            "Request changed. Refresh the list."
        );
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reapproval_promotes_only_the_reviewed_rule() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history");
        let mut p = Policy::open(&path, "").unwrap();
        p.0.execute_batch(
            "INSERT INTO mcp_rules(bastion,target,expression) VALUES
            ('a','host1','hostname'),('a','host2','date')",
        )
        .unwrap();
        let request = p.submit("a", "host1", "hostname", "^hostname$").unwrap();
        p.decide(request, Decision::Reject).unwrap();
        assert!(!p.allows("b", "host3", "hostname").unwrap());
        for _ in 0..2 {
            let request = p.submit("a", "host1", "hostname", "^hostname$").unwrap();
            p.decide(request, Decision::Exact).unwrap();
        }
        assert_eq!(p.rules().unwrap().len(), 2);
        assert!(p.allows("b", "host3", "hostname").unwrap());
        assert!(!p.allows("b", "host3", "date").unwrap());
        assert!(p.allows("a", "host2", "date").unwrap());
        assert!(
            p.submit("a", "host1", "list_assets", "^list_assets$")
                .is_err()
        );
    }

    #[test]
    fn grant_persists_across_clients_and_edits_and_removal_are_immediate() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("history");
        let mut p = Policy::open(&path, "*").unwrap();
        let other = Policy::open(&path, "*").unwrap();
        let cmd = "kubectl logs -n game gateway-abc --tail=1";
        let pat = "^kubectl logs -n game gateway-[a-z0-9-]+ --tail=1$";
        let id = p.submit("b", "ip", cmd, pat).unwrap();
        assert_eq!(p.submit("b", "ip", cmd, pat).unwrap(), id);
        assert!(!other.allows("b", "ip", cmd).unwrap());
        p.decide(id, Decision::Similar).unwrap();
        for _ in 0..2 {
            assert!(
                other
                    .allows("b", "ip", "kubectl logs -n game gateway-def --tail=1")
                    .unwrap()
            );
        }
        assert!(
            other
                .allows("different-bastion", "different-host", cmd)
                .unwrap()
        );
        assert!(
            !other
                .allows("b", "ip", "kubectl logs -n game gateway-def --tail=100")
                .unwrap()
        );
        let rule = p.rules().unwrap()[0].id;
        p.save(Some(rule), cmd).unwrap();
        assert!(
            !other
                .allows("b", "ip", "kubectl logs -n game gateway-def --tail=1")
                .unwrap()
        );
        p.remove(rule).unwrap();
        assert!(!other.allows("b", "ip", cmd).unwrap());
        let exact = p.submit("b", "ip", cmd, pat).unwrap();
        p.decide(exact, Decision::Exact).unwrap();
        assert!(
            other
                .allows("different-bastion", "different-host", cmd)
                .unwrap()
        );
        let global = other.rules().unwrap();
        assert_eq!(global.len(), 1);
        assert!(global[0].target.is_empty() && global[0].bastion.is_empty());
        assert!(
            !other
                .allows("b", "ip", "kubectl logs -n game gateway-def --tail=1")
                .unwrap()
        );
        for broad in [
            ".*",
            "^.*$",
            "^sh [a-z0-9]+$",
            "^kubectl .* logs$",
            "^cmd prefix-[a-z0-9-]+|other$",
        ] {
            assert!(p.save(None, broad).is_err());
        }
    }
}
