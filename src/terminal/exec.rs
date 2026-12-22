//! Commands the right sidebar's tools run beside an SSH terminal's shell.

use std::sync::mpsc;
use std::time::Duration;

use futures::future::{self, Either};
use gpui_kit::*;
use tokio::sync::oneshot;

use super::{
    BackgroundCommand, ExecLimits, ExecOutput, ExecResult, RemoteTerminalId, TerminalView,
};

/// The most kept of what a slow command printed: Docker names what it did
/// and says why not, a line for each.
const SLOW_LIMITS: ExecLimits = ExecLimits {
    head: 64 << 10,
    tail: 64 << 10,
};

/// How often an answer on its way is looked for. It comes from the
/// terminal's transport thread, which must not wake the UI itself.
const POLL: Duration = Duration::from_millis(50);

/// The SSH terminal whose host a tool reads, over that terminal's own
/// connection.
#[derive(Clone, PartialEq)]
pub struct ExecTarget {
    pub terminal: RemoteTerminalId,
    pub view: WeakEntity<TerminalView>,
}

/// Look for a command's answer until it comes, its output as text. `None`
/// when the transport drops the request instead: the terminal went away.
pub async fn exec_answer(
    reply: mpsc::Receiver<ExecOutput>,
    cx: &mut AsyncApp,
) -> Option<ExecResult> {
    let answer = exec_output(reply, cx).await?;
    Some(answer.map(|output| String::from_utf8_lossy(&output).into_owned()))
}

/// [`exec_answer`] with the output's bytes as they came, for output that
/// is not all UTF-8 until it is decoded (zsh's history file).
pub async fn exec_output(
    reply: mpsc::Receiver<ExecOutput>,
    cx: &mut AsyncApp,
) -> Option<ExecOutput> {
    loop {
        match reply.try_recv() {
            Ok(result) => return Some(result),
            Err(mpsc::TryRecvError::Empty) => cx.background_executor().timer(POLL).await,
            Err(mpsc::TryRecvError::Disconnected) => return None,
        }
    }
}

/// What came of waiting for a slow command.
#[derive(Debug, PartialEq, Eq)]
pub enum Waited {
    /// It ended, with its output, or could not run.
    Answered(ExecResult),
    /// It has not ended yet, and is left to run on.
    StillRunning,
    /// The terminal has no connection to run it on.
    NoConnection,
}

/// Wait until `patience` completes for a command that takes its time,
/// `opened` by [`TerminalChannels::open_exec`](super::TerminalChannels::open_exec):
/// there the sidebar's other tools do not wait in line behind it. One that
/// takes longer is not stopped: it is only no longer waited for.
pub async fn wait_for_command(
    opened: oneshot::Receiver<Result<BackgroundCommand, String>>,
    patience: impl Future<Output = ()>,
) -> Waited {
    let answer = async {
        let running = match opened.await {
            Err(_) => return Waited::NoConnection,
            Ok(Err(why)) => return Waited::Answered(Err(why)),
            Ok(Ok(running)) => running,
        };
        // Never told to stop: that would end the command on the host.
        let outcome = running.finish(SLOW_LIMITS, future::pending()).await;
        Waited::Answered(outcome.map(|outcome| {
            let mut output = outcome.stdout.head().to_vec();
            output.extend(outcome.stdout.tail());
            String::from_utf8_lossy(&output).into_owned()
        }))
    };
    match future::select(std::pin::pin!(answer), std::pin::pin!(patience)).await {
        Either::Left((waited, _)) => waited,
        Either::Right(_) => Waited::StillRunning,
    }
}

#[cfg(test)]
mod tests {
    use futures::future;
    use tokio::sync::oneshot;

    use super::{Waited, wait_for_command};
    use crate::terminal::{BackgroundCommand, ExecEnd, ExecOutcome, KeptBytes};

    fn wait(opened: Option<Result<BackgroundCommand, String>>, late: bool) -> Waited {
        let (reply, answer) = oneshot::channel();
        match opened {
            Some(opened) => assert!(reply.send(opened).is_ok()),
            None => drop(reply),
        }
        let patience = async move {
            if !late {
                future::pending::<()>().await;
            }
        };
        futures::executor::block_on(wait_for_command(answer, patience))
    }

    #[test]
    fn a_slow_command_is_waited_for_and_never_stopped() {
        let ended = BackgroundCommand::new(|limits, _| {
            Box::pin(async move {
                let mut stdout = KeptBytes::new(limits);
                stdout.push(b"web\n@@status 0\n");
                Ok(ExecOutcome {
                    stdout,
                    stderr: KeptBytes::new(limits),
                    end: ExecEnd::Exited(None),
                })
            })
        });
        assert_eq!(
            wait(Some(Ok(ended)), false),
            Waited::Answered(Ok("web\n@@status 0\n".into()))
        );

        // It would end here if it were told to stop.
        let stuck = BackgroundCommand::new(|_, stop| {
            Box::pin(async move {
                stop.await;
                panic!("stopped on the host");
            })
        });
        assert_eq!(wait(Some(Ok(stuck)), true), Waited::StillRunning);

        assert_eq!(
            wait(Some(Err("refused".into())), false),
            Waited::Answered(Err("refused".into()))
        );
        assert_eq!(wait(None, false), Waited::NoConnection);
    }
}
