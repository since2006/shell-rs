//! Access rules and the local history shared by the MCP process and Settings.
use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use regex::Regex;
use rusqlite::{Connection, OpenFlags, params};

use crate::settings::AppSettings;

fn matches(pattern: &str, value: &str) -> Result<bool> {
    let pattern = regex::escape(pattern)
        .replace(r"\*", ".*")
        .replace(r"\?", ".");
    Ok(Regex::new(&format!(r"\A{pattern}\z"))?.is_match(value))
}

pub fn authorize(settings: &AppSettings, tool: &str, commands: &[&str]) -> Result<()> {
    let patterns = |s: &str| -> Vec<String> {
        s.lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    for deny in patterns(&settings.mcp_denylist) {
        for action in std::iter::once(tool).chain(commands.iter().copied()) {
            ensure!(!matches(&deny, action)?, "MCP denylist blocked {action}");
        }
    }
    let allow = patterns(&settings.mcp_allowlist);
    if allow.is_empty() {
        return Ok(());
    }
    let allowed = |action: &str| -> Result<bool> {
        for pattern in &allow {
            if matches(pattern, action)? {
                return Ok(true);
            }
        }
        Ok(false)
    };
    if allowed(tool)? {
        return Ok(());
    }
    ensure!(!commands.is_empty(), "MCP allowlist does not permit {tool}");
    for cmd in commands {
        ensure!(allowed(cmd)?, "MCP allowlist does not permit {cmd}");
    }
    Ok(())
}

pub fn history_path() -> PathBuf {
    crate::app::data_dir().join("mcp-history.sqlite3")
}

pub struct Attempt {
    db: Connection,
    id: i64,
}

impl Attempt {
    pub fn start(
        path: &Path,
        bastion: &str,
        target: &str,
        tool: &str,
        commands: &[&str],
    ) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS calls (
            id INTEGER PRIMARY KEY, time TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            bastion TEXT NOT NULL, target TEXT NOT NULL, tool TEXT NOT NULL,
            commands TEXT NOT NULL, status TEXT NOT NULL
        )",
        )?;
        db.execute("INSERT INTO calls (bastion,target,tool,commands,status) VALUES (?1,?2,?3,?4,'started')",
            params![bastion,target,tool,commands.join(" · ")])?;
        let id = db.last_insert_rowid();
        Ok(Self { db, id })
    }

    pub fn finish(self, status: &str) -> Result<()> {
        self.db.execute(
            "UPDATE calls SET status=?1 WHERE id=?2",
            params![status, self.id],
        )?;
        Ok(())
    }
}

pub struct HistoryRow {
    pub id: i64,
    pub time: String,
    pub bastion: String,
    pub target: String,
    pub tool: String,
    pub commands: String,
    pub status: String,
}

pub const PAGE_SIZE: usize = 25;

pub fn search(path: &Path, term: &str, before: Option<i64>) -> Result<Vec<HistoryRow>> {
    if !path.try_exists()? {
        return Ok(Vec::new());
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut q = db.prepare("SELECT id,datetime(time,'localtime'),bastion,target,tool,commands,status
        FROM calls WHERE (?1 IS NULL OR id < ?1)
        AND instr(lower(tool || ' ' || commands || ' ' || target || ' ' || bastion || ' ' || status), lower(?2)) > 0
        ORDER BY id DESC LIMIT ?3")?;
    let rows = q.query_map(params![before, term, PAGE_SIZE as i64 + 1], |r| {
        Ok(HistoryRow {
            id: r.get(0)?,
            time: r.get(1)?,
            bastion: r.get(2)?,
            target: r.get(3)?,
            tool: r.get(4)?,
            commands: r.get(5)?,
            status: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_overrides_tool_allow_and_every_command_needs_permission() {
        let mut settings = AppSettings {
            mcp_allowlist: "inspect_*".into(),
            mcp_denylist: "rm*\na.b".into(),
            ..Default::default()
        };
        assert!(authorize(&settings, "inspect_asset", &["hostname", "rm -f x"]).is_err());
        assert!(authorize(&settings, "inspect_asset", &["axb"]).is_ok());
        assert!(authorize(&settings, "create_host", &[]).is_err());
        settings.mcp_allowlist = "hostname*\nid -?n".into();
        assert!(authorize(&settings, "inspect_asset", &["hostname -I", "id -un"]).is_ok());
        assert!(authorize(&settings, "inspect_asset", &["hostname -I", "df -Pk"]).is_err());
    }

    #[test]
    fn history_is_searchable_across_connections() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("history");
        assert!(search(&path, "", None).unwrap().is_empty());
        let a = Attempt::start(&path, "b", "192.0.2.1", "inspect_asset", &["df -Pk"]).unwrap();
        let b = Attempt::start(&path, "b", "", "list_assets", &[]).unwrap();
        b.finish("success").unwrap();
        a.finish("blocked").unwrap();
        let rows = search(&path, "DF", None).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].status, "blocked");
        assert!(search(&path, "DF", Some(rows[0].id)).unwrap().is_empty());
    }
}
