//! Shell helper: wait for a child process with a hard bound.
//!
//! A waiter thread drains stdout/stderr and waits for the child, so a full
//! pipe cannot deadlock it. When the timeout elapses the process is terminated
//! (its whole tree on Windows, direct children elsewhere) and the caller gets
//! `TimedOut` instead of a hung harness.

use std::io;
use std::process::{Child, Output};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Result of a bounded wait.
pub enum Bounded {
    /// The child exited and its output was collected.
    Finished(Output),
    /// The timeout elapsed; the process tree was terminated.
    TimedOut,
}

/// Wait for `child` to finish, collecting stdout and stderr, and terminate
/// it if it is still running after `timeout` (the whole tree on Windows, the
/// direct children elsewhere).
pub fn wait_with_output_bounded(child: Child, timeout: Duration) -> io::Result<Bounded> {
    let pid = child.id();
    let (tx, rx) = mpsc::channel();
    let waiter = thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(timeout) {
        Ok(result) => {
            let _ = waiter.join();
            result.map(Bounded::Finished)
        }
        Err(_) => {
            let _ = terminate_tree(pid);
            if rx.recv_timeout(Duration::from_secs(5)).is_ok() {
                let _ = waiter.join();
            }
            Ok(Bounded::TimedOut)
        }
    }
}

/// Terminate a process and its children.
#[cfg(windows)]
fn terminate_tree(pid: u32) -> io::Result<()> {
    let status = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::Other, "taskkill failed"))
    }
}

/// Terminate a process and its direct children.
#[cfg(not(windows))]
fn terminate_tree(pid: u32) -> io::Result<()> {
    // std cannot walk the whole tree; kill direct children first so they
    // cannot keep the output pipes open.
    let _ = std::process::Command::new("pkill")
        .args(["-9", "-P", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let status = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::Other, "kill failed"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    #[test]
    fn finished_child_reports_status_and_output() {
        #[cfg(windows)]
        let child = Command::new("cmd")
            .args(["/C", "echo hi"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        #[cfg(not(windows))]
        let child = Command::new("sh")
            .args(["-c", "echo hi"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        match wait_with_output_bounded(child, Duration::from_secs(5)).unwrap() {
            Bounded::Finished(output) => {
                assert!(output.status.success());
                assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "hi");
            }
            Bounded::TimedOut => panic!("a finished child must not time out"),
        }
    }

    #[test]
    fn timed_out_child_is_terminated() {
        #[cfg(windows)]
        let child = Command::new("cmd")
            .args(["/C", "ping", "-n", "11", "127.0.0.1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        #[cfg(not(windows))]
        let child = Command::new("sleep")
            .arg("10")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        match wait_with_output_bounded(child, Duration::from_millis(150)).unwrap() {
            Bounded::TimedOut => assert!(started.elapsed() < Duration::from_secs(5)),
            Bounded::Finished(_) => panic!("a sleeper must time out"),
        }
    }

    #[test]
    fn terminating_an_unknown_process_is_an_error() {
        assert!(terminate_tree(u32::MAX).is_err());
    }
}