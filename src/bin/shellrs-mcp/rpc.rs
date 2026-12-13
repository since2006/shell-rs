#[cfg(test)]
mod tests;

use std::net::IpAddr;

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inspection {
    pub ip: IpAddr,
    pub command: super::command::Command,
    #[serde(default)]
    pub request_approval: bool,
    pub suggested_regex: Option<String>,
    pub wait_for_decision: Option<bool>,
}

pub const VERIFY_ADDRESS: &str = "hostname -I";

pub enum BastionTask {
    List,
    Inspect(Inspection),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewHost {
    pub name: String,
    pub ip: IpAddr,
    pub user: String,
    pub port: Option<std::num::NonZeroU16>,
}

pub enum Call {
    Bastion(BastionTask),
    Create(NewHost),
    Await(i64),
}

#[derive(Default)]
pub struct Server {
    allow_create: bool,
    initialized: bool,
    ready: bool,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code,"message":message}})
}

impl Server {
    pub fn new(allow_create: bool) -> Self {
        Self {
            allow_create,
            ..Self::default()
        }
    }
    pub fn handle(
        &mut self,
        line: &[u8],
        run: impl FnOnce(Call) -> anyhow::Result<Value>,
    ) -> Option<Value> {
        let Ok(msg) = serde_json::from_slice::<Value>(line) else {
            return Some(error(&Value::Null, -32700, "Invalid JSON"));
        };
        let id = &msg["id"];
        let Some(method) = msg["method"].as_str().filter(|_| msg["jsonrpc"] == "2.0") else {
            return Some(error(&Value::Null, -32600, "Invalid request"));
        };
        if msg.get("id").is_none() {
            if method == "notifications/initialized" && self.initialized {
                self.ready = true;
            }
            return None;
        }
        if !id.is_string() && !id.is_i64() && !id.is_u64() {
            return Some(error(&Value::Null, -32600, "Invalid request ID"));
        }
        let params = &msg["params"];
        let result = match method {
            "ping" => json!({}),
            "initialize" if !self.initialized => {
                let Some(version) = params["protocolVersion"].as_str() else {
                    return Some(error(id, -32602, "Missing protocolVersion"));
                };
                let version = match version {
                    "2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25" => version,
                    _ => "2025-11-25",
                };
                self.initialized = true;
                json!({"protocolVersion":version,"capabilities":{"tools":{}},
                       "serverInfo":{"name":"shellrs-mcp","version":env!("CARGO_PKG_VERSION")}})
            }
            _ if !self.ready => return Some(error(id, -32600, "Initialize the client first")),
            "tools/list" => {
                let mut tools = vec![
                    json!(
                {"name":"list_assets","description":"List authorized assets on this bastion. IDs are local to their page. Returns complete=false when the menu does not report pagination.",
                 "inputSchema":{"type":"object","properties":{},"additionalProperties":false}}),
                    json!({"name":"inspect_asset","description":"Run a locally approved literal command on an exact IP. To propose a lasting command rule for all authorized hosts for desktop review, send request_approval=true and suggested_regex. The call returns after the local decision. Set wait_for_decision=false for an immediate request ID and use await_approval to resume. Propose a meaningful family (workload prefix and bounded display limits), fixing the operation and namespace. Approval never executes the command.",
                 "inputSchema":{"type":"object","properties":{"ip":{"type":"string"},"command":{"type":"string","minLength":1,"maxLength":512},"request_approval":{"type":"boolean","default":false},"suggested_regex":{"type":"string","maxLength":1024},"wait_for_decision":{"type":"boolean","default":true}},"required":["ip","command"],"additionalProperties":false}}),
                ];
                tools.push(json!({"name":"await_approval","description":"Wait for the local decision on a request from this bastion. After rejection stop; after approval retry the original command.","inputSchema":{"type":"object","properties":{"request_id":{"type":"integer","minimum":1}},"required":["request_id"],"additionalProperties":false}}));
                if self.allow_create {
                    tools.push(json!({"name":"create_host","description":"Save a new SSH host using the running desktop app. No passwords or credentials are accepted.",
                        "inputSchema":{"type":"object","properties":{"name":{"type":"string","minLength":1},"ip":{"type":"string"},"user":{"type":"string","minLength":1},"port":{"type":"integer","minimum":1,"maximum":65535}},"required":["name","ip","user"],"additionalProperties":false}}));
                }
                json!({"tools":tools})
            }

            "tools/call" => {
                let call = match params["name"].as_str() {
                    Some("list_assets")
                        if params.get("arguments").is_none()
                            || params["arguments"]
                                .as_object()
                                .is_some_and(|o| o.is_empty()) =>
                    {
                        Call::Bastion(BastionTask::List)
                    }
                    Some("await_approval") => {
                        let a = &params["arguments"];
                        match a["request_id"]
                            .as_i64()
                            .filter(|id| *id > 0 && a.as_object().is_some_and(|obj| obj.len() == 1))
                        {
                            Some(id) => Call::Await(id),
                            None => {
                                return Some(error(id, -32602, "Expected a positive request_id"));
                            }
                        }
                    }
                    Some("inspect_asset") => {
                        match serde_json::from_value::<Inspection>(params["arguments"].clone()).ok()
                        {
                            Some(args) => Call::Bastion(BastionTask::Inspect(args)),
                            None => {
                                return Some(error(
                                    id,
                                    -32602,
                                    "Expected an IP address and one command string",
                                ));
                            }
                        }
                    }
                    Some("create_host") if self.allow_create => {
                        match serde_json::from_value::<NewHost>(params["arguments"].clone()) {
                            Ok(host)
                                if !host.name.trim().is_empty() && !host.user.trim().is_empty() =>
                            {
                                Call::Create(host)
                            }
                            _ => {
                                return Some(error(
                                    id,
                                    -32602,
                                    "Expected a name, IP, user and optional port",
                                ));
                            }
                        }
                    }
                    _ => return Some(error(id, -32602, "Unknown tool or invalid arguments")),
                };
                let (failed, text) = match run(call) {
                    Ok(value) => (
                        value["exit_code"]
                            .as_i64()
                            .is_some_and(|status| status != 0),
                        value.to_string(),
                    ),
                    Err(err) => (true, err.to_string()),
                };
                json!({"content":[{"type":"text","text":text}],"isError":failed})
            }
            _ => return Some(error(id, -32601, "Unknown method")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}
