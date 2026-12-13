use std::net::IpAddr;
use std::sync::LazyLock;

use anyhow::{Result, bail, ensure};
use regex::Regex;
use serde::Serialize;

static CSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").unwrap());
static COLS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\s*[|│]\s*|\s{2,}|\t+)").unwrap());

pub fn plain(bytes: &[u8]) -> String {
    CSI.replace_all(&String::from_utf8_lossy(bytes), "")
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

pub fn asset_page_ready(text: &str) -> bool {
    menu(text) && rows(text).is_ok()
}

pub fn menu(text: &str) -> bool {
    matches!(
        text.lines().last().unwrap_or("").trim(),
        "Opt>" | "[Host]>" | "[Asset]>" | "Host>" | "Asset>"
    )
}

/// An interactive challenge after the bastion login needs a person's input.
pub fn challenge(text: &str) -> bool {
    let last = text.lines().last().unwrap_or("").trim().to_lowercase();
    [
        "password:",
        "verification code:",
        "otp:",
        "密码：",
        "验证码：",
    ]
    .iter()
    .any(|suffix| last.ends_with(suffix))
}

/// Only use explicit denial messages. An empty search result says nothing about
/// why the account cannot see an asset.
pub fn denied(text: &str) -> bool {
    text.lines().rev().take(3).any(|line| {
        matches!(
            line.trim()
                .trim_end_matches(['.', '。'])
                .to_lowercase()
                .as_str(),
            "permission denied" | "access denied" | "无权限访问该资产" | "没有权限访问该资产"
        )
    })
}

pub fn shell(text: &str) -> bool {
    let last = text.lines().last().unwrap_or("").trim_end();
    last.ends_with('$') || last.ends_with('#')
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Asset {
    pub id: u32,
    pub address: String,
}

fn cells(line: &str) -> Vec<&str> {
    let line = line.trim().trim_matches(['|', '│']).trim();
    if line.contains(['|', '│']) {
        line.split(['|', '│']).map(str::trim).collect()
    } else {
        COLS.split(line).collect()
    }
}

pub fn rows(text: &str) -> Result<Vec<Asset>> {
    let mut columns = None;
    let mut rows = Vec::new();
    for line in text.lines() {
        let parts = cells(line);
        let one_of = |labels: &[&str]| {
            parts
                .iter()
                .position(|v| labels.iter().any(|l| v.eq_ignore_ascii_case(l)))
        };
        if let (Some(id), Some(address)) = (
            one_of(&["ID", "Number", "编号", "序号"]),
            one_of(&["IP", "Address", "地址", "IP地址"]),
        ) {
            columns = Some((id, address));
            continue;
        }
        if let Some((i, a)) = columns
            && let Some(id) = parts.get(i).and_then(|s| s.parse::<u32>().ok())
        {
            let address = parts
                .get(a)
                .ok_or_else(|| anyhow::anyhow!("Incomplete asset row"))?;
            ensure!(
                id > 0 && !address.is_empty() && !address.contains("..."),
                "Incomplete asset row"
            );
            ensure!(
                !rows.iter().any(|row: &Asset| row.id == id),
                "Duplicate asset number"
            );
            rows.push(Asset {
                id,
                address: (*address).to_owned(),
            });
        }
    }
    if columns.is_none()
        && !text.contains("没有资产")
        && !text.to_ascii_lowercase().contains("no assets")
    {
        bail!("Unrecognized asset menu; no selection made");
    }
    Ok(rows)
}

pub fn select(rows: &[Asset], target: IpAddr) -> Result<u32> {
    let mut matches = rows
        .iter()
        .filter(|row| row.address.parse::<IpAddr>().ok() == Some(target));
    let id = matches
        .next()
        .ok_or_else(|| anyhow::anyhow!("No exact asset address visible for {target}"))?
        .id;
    ensure!(
        matches.next().is_none(),
        "Multiple visible assets have address {target}"
    );
    Ok(id)
}

/// Classic KoKo reports either a page number or the final row on screen.
pub fn progress(text: &str) -> Option<(usize, usize)> {
    static PAGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^\s*(?:Page|页码)[:：]\s*(\d+).*?(?:Total Page|总页数)[:：]\s*(\d+)")
            .unwrap()
    });
    static RANGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^\s*\d+\s*-\s*(\d+)\s*/\s*(?:Connectable|可连接|可連線)?\s*(\d+)")
            .unwrap()
    });
    let result = PAGE.captures(text).or_else(|| RANGE.captures(text))?;
    Some((result[1].parse().ok()?, result[2].parse().ok()?))
}

pub fn framed<'a>(screen: &'a str, begin: &str, end: &str) -> Option<(&'a str, i32)> {
    let (_, tail) = screen.split_once(&format!("\n{begin}\n"))?;
    let (body, status) = tail.split_once(&format!("\n{end} "))?;
    Some((body, status.split_once('\n')?.0.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selects_address_not_name_or_comment() {
        let table = "ID | Name | Address | Comment\n1 | 192.0.2.1 | 192.0.2.10 | 192.0.2.1\n2 | server | 192.0.2.1 | db\n[Host]> ";
        let result = rows(table).unwrap();
        assert_eq!(select(&result, "192.0.2.1".parse().unwrap()).unwrap(), 2);
        assert!(select(&result, "192.0.2.2".parse().unwrap()).is_err());
        let mut duplicate = result;
        duplicate.push(Asset {
            id: 3,
            address: "192.0.2.1".into(),
        });
        assert!(select(&duplicate, "192.0.2.1".parse().unwrap()).is_err());
    }
    #[test]
    fn chinese_asset_list_is_not_ready_at_the_echoed_home_prompt() {
        let redraw = "Opt> p\r\nOpt> ";
        assert!(menu(redraw));
        assert!(!asset_page_ready(redraw));
        let table = format!(
            "{redraw}\r\n ID | 名称         | 地址         | 平台\r\n----+------------+-------------+-----\r\n 3  | 192.0.2.100 | 192.0.2.100 | linux-new\r\n页码: 1, 每页行数: 42, 总页数: 1, 总数量: 1\r\n搜索：\r\n[Host]> "
        );
        assert!(asset_page_ready(&table));
        assert_eq!(progress(&table), Some((1, 1)));
        assert_eq!(
            select(&rows(&table).unwrap(), "192.0.2.100".parse().unwrap()).unwrap(),
            3
        );
    }

    #[test]
    fn recognizes_classic_prompts_and_pagination() {
        assert!(menu("Asset> "));
        assert!(menu(&plain(b"\x1b[32m[Host]>\x1b[0m ")));
        assert!(!menu("Welcome: Opt>\nPassword: "));
        assert_eq!(
            progress("Page: 1, Count: 10, Total Page: 4, Total Count: 36"),
            Some((1, 4))
        );
        assert_eq!(
            progress("页码：2，每页行数：10，总页数：3，总数量：26"),
            Some((2, 3))
        );
        assert_eq!(progress("1-20 / Connectable 38 / Total 43"), Some((20, 38)));
        assert_eq!(progress("no page status"), None);
    }
    #[test]
    fn empty_inventory_is_distinct_from_explicit_denial() {
        let empty = "没有资产\n[Host]> ";
        assert!(rows(empty).unwrap().is_empty());
        assert!(!denied(empty));
        assert!(denied("Access denied.\r\nOpt> "));
        assert!(!denied(
            "ID  Name  Address  Comment\n1  demo  192.0.2.1  access denied\nHost>"
        ));
    }

    #[test]
    fn refuses_unknown_table_and_incomplete_reply() {
        assert!(rows("banner 192.0.2.1\nOpt>").is_err());
        assert!(framed("echo X Y\nX\npayload\nY 0", "X", "Y").is_none());
        assert_eq!(
            framed("\nX\npayload\nY 0\n# ", "X", "Y"),
            Some(("payload", 0))
        );
    }
}
