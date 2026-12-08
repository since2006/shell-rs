//! Keep approval calls open without blocking stdin, cancellation, or other tool calls.
use anyhow::Result;
use serde_json::{Value, json};
use shellrs::mcp_approvals::Policy;
use std::{
    collections::HashMap,
    io::Write,
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub fn write(message: &Value) -> Result<()> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, message)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

pub struct Wait {
    pub rpc_id: Value,
    pub proposal: i64,
    pub progress_token: Option<Value>,
}
pub enum Event {
    Start(Wait),
    Cancel(Value),
}

pub fn start(path: PathBuf, bastion: String) -> mpsc::Sender<Event> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut waiting: HashMap<String, (Wait, Instant, u64)> = HashMap::new();
        let tick = Duration::from_millis(400);
        let mut next = Instant::now() + tick;
        loop {
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Event::Start(w)) => {
                    waiting.insert(w.rpc_id.to_string(), (w, Instant::now(), 0));
                }
                Ok(Event::Cancel(id)) => {
                    waiting.remove(&id.to_string());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() < next {
                continue;
            }
            next = Instant::now() + tick;
            waiting.retain(|_,(w,heartbeat,count)|{
                let state=Policy::proposal_state(&path,&bastion,w.proposal);
                if matches!(&state,Ok(s) if s=="pending"){
                    if let Some(token)=&w.progress_token && (*count==0 || heartbeat.elapsed()>=Duration::from_secs(5)){
                        *count+=1; *heartbeat=Instant::now();
                        if write(&json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":token,"progress":count,"message":format!("Waiting for local review of request #{}",w.proposal)}})).is_err(){return false}
                    }
                    return true
                }
                let (error,body)=match state {
                    Ok(s)=>{let granted=matches!(s.as_str(),"approved_exact"|"approved_similar"|"granted");
                        (false,json!({"request_id":w.proposal,"decision":s,"approved":granted,"executed":false,
                            "next_action":if granted{"retry the original command; current rules are checked again"}else{"stop this operation"}}).to_string())
                    }
                    Err(e)=>(true,e.to_string()),
                };
                let _=write(&json!({"jsonrpc":"2.0","id":w.rpc_id,"result":{"isError":error,"content":[{"type":"text","text":body}]}}));
                false
            });
        }
    });
    tx
}
