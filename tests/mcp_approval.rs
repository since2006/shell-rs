use serde_json::{Value, json};
use shellrs::mcp_approvals::{Decision, Policy};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

#[test]
fn stdio_returns_local_decisions_and_accepts_ping_while_waiting() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("settings.json"), r#"{"mcp_enabled":true}"#).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_shellrs-mcp"))
        .args(["--bastion", "test-bastion"])
        .env("SHELLRS_DATA_DIR", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx
                .send(serde_json::from_str::<Value>(&line).unwrap())
                .is_err()
            {
                break;
            }
        }
    });
    let mut stdin = child.stdin.take().unwrap();
    let mut send = |mut msg: Value| {
        msg["jsonrpc"] = json!("2.0");
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    };
    let read = || rx.recv_timeout(Duration::from_secs(12)).unwrap();
    send(json!({"id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}));
    assert_eq!(read()["id"], 1);
    send(json!({"method":"notifications/initialized"}));
    for (seq, choice, expected) in [
        (10, Decision::Similar, "approved_similar"),
        (20, Decision::Reject, "rejected"),
    ] {
        let cmd = format!("example-tool item-{seq}");
        send(
            json!({"id":seq,"method":"tools/call","params":{"name":"inspect_asset","arguments":{"ip":"192.0.2.1","command":cmd,"request_approval":true,"suggested_regex":"^example-tool item-[0-9]+$"}}}),
        );
        send(json!({"id":seq+1,"method":"ping"}));
        assert_eq!(read()["id"], seq + 1);
        let path = dir.path().join("mcp-history.sqlite3");
        let mut policy = Policy::open(&path, "").unwrap();
        let id = policy.pending().unwrap()[0].id;
        policy.decide(id, choice).unwrap();
        let reply = read();
        assert_eq!(reply["id"], seq);
        let result: Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(result["decision"], expected);
        assert_eq!(result["executed"], false);
        send(
            json!({"id":seq+2,"method":"tools/call","params":{"name":"await_approval","arguments":{"request_id":id}}}),
        );
        assert_eq!(read()["id"], seq + 2);
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}
