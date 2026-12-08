use super::*;

fn request(server: &mut Server, method: &str, params: Value) -> Value {
    let request = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    server
        .handle(request.to_string().as_bytes(), |_| {
            panic!("unexpected SSH operation")
        })
        .unwrap()
}

#[test]
fn requires_handshake_and_checks_arguments_before_login() {
    let mut server = Server::default();
    assert!(
        request(&mut server, "tools/list", json!({}))
            .get("error")
            .is_some()
    );
    let init = request(
        &mut server,
        "initialize",
        json!({"protocolVersion":"2025-06-18"}),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert!(
        server
            .handle(
                br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                |_| unreachable!()
            )
            .is_none()
    );
    let tools = request(&mut server, "tools/list", json!({}));
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 2);
    assert_eq!(
        tools["result"]["tools"][1]["inputSchema"]["required"],
        json!(["ip", "command"])
    );
    for args in [
        json!({"ip":"192.0.2.1; echo test","check":"disk"}),
        json!({"ip":"192.0.2.1","check":"something_else"}),
        json!({"ip":"192.0.2.1","check":"identity","command":"whoami"}),
    ] {
        assert_eq!(
            request(
                &mut server,
                "tools/call",
                json!({"name":"inspect_asset","arguments":args})
            )["error"]["code"],
            -32602
        );
    }
}

#[test]
fn passes_a_typed_target_and_preserves_tool_failures() {
    let mut server = Server {
        allow_create: false,
        initialized: true,
        ready: true,
    };
    let raw = br#"{"jsonrpc":"2.0","id":"abc","method":"tools/call","params":{"name":"inspect_asset","arguments":{"ip":"192.0.2.1","check":"disk"}}}"#;
    let value = server
        .handle(raw, |call| {
            let Call::Bastion(BastionTask::Inspect(request)) = call else {
                panic!("wrong tool")
            };
            assert!(matches!(request.action, Action::Legacy(Check::Disk)));
            assert_eq!(request.ip.to_string(), "192.0.2.1");
            anyhow::bail!("asset not visible")
        })
        .unwrap();
    assert_eq!(value["id"], "abc");
    assert_eq!(value["result"]["isError"], true);
}

#[test]
fn creating_a_host_requires_opt_in_and_never_accepts_passwords() {
    let mut server = Server {
        ready: true,
        initialized: true,
        ..Server::default()
    };
    let args = json!({"name":"demo","ip":"192.0.2.5","user":"ops"});
    assert_eq!(
        request(
            &mut server,
            "tools/call",
            json!({"name":"create_host","arguments":args})
        )["error"]["code"],
        -32602
    );
    server.allow_create = true;
    let mut with_secret = args.clone();
    with_secret["password"] = json!("placeholder");
    assert_eq!(
        request(
            &mut server,
            "tools/call",
            json!({"name":"create_host","arguments":with_secret})
        )["error"]["code"],
        -32602
    );
    let msg = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"create_host","arguments":args}});
    let result = server
        .handle(msg.to_string().as_bytes(), |call| {
            let Call::Create(host) = call else {
                panic!("wrong tool")
            };
            Ok(json!({"name":host.name}))
        })
        .unwrap();
    assert_eq!(result["result"]["isError"], false);
}
