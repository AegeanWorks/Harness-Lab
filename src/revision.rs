//! Shell helper: a stable fingerprint of the harness source and its git
//! revision at run time. A speed difference measured with the same or an
//! uncommitted revision is caching, not an improvement (G-021).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Single source of truth for bounded git calls in the autopilot shell.
pub const GIT_TIMEOUT_SECS: u64 = 10;

/// A commit stages evidence files and can wait on a concurrent index lock, so
/// it gets a larger budget than a read. A commit that completes just after a
/// short timeout would otherwise be reported as a failure even though HEAD
/// moved (observed with a 10s kill racing a successful commit).
pub const COMMIT_TIMEOUT_SECS: u64 = 30;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Run git with a bounded wait, never hanging the harness on a stuck command.
fn git(args: &[&str]) -> Option<String> {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(root())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut output = child.stdout.take()?;
    let deadline = Instant::now() + Duration::from_secs(GIT_TIMEOUT_SECS);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    return None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    };
    if !status.success() {
        return None;
    }
    let mut text = String::new();
    output.read_to_string(&mut text).ok()?;
    Some(text.trim().to_string())
}

/// A transient index lock means no staging happened; retry is safe.
pub fn retryable_git_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("index.lock")
        || lower.contains("unable to create")
        || lower.contains("timed out")
}

/// Like `git`, but capture stderr so a caller can classify the failure.
fn git_with_stderr(args: &[&str], timeout_secs: u64) -> Result<String, String> {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(root())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    return Err("git timed out".to_string());
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    let mut errors = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut errors);
    }
    if !status.success() {
        return Err(errors.trim().to_string());
    }
    let mut text = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut text);
    }
    Ok(text.trim().to_string())
}

/// Backoff between retries. A concurrent git process can hold the index lock
/// longer than one scheduler tick, so waits grow but stay short enough for an
/// interactive autopilot cycle.
pub fn retry_delay_ms(attempt: usize) -> u64 {
    const DELAYS_MS: [u64; 4] = [50, 250, 750, 1_500];
    DELAYS_MS.get(attempt).copied().unwrap_or(1_500)
}

fn git_with_retry(args: &[&str], label: &str, timeout_secs: u64) -> Result<String, String> {
    for attempt in 0..4 {
        match git_with_stderr(args, timeout_secs) {
            Ok(output) => return Ok(output),
            Err(error) if attempt + 1 < 4 && retryable_git_error(&error) => {
                thread::sleep(Duration::from_millis(retry_delay_ms(attempt)));
            }
            Err(error) => return Err(format!("{} failed: {}", label, error)),
        }
    }
    Err(format!("{} failed after retries", label))
}

/// FNV-1a over Cargo.toml and every `src/*.rs` file, sorted by path.
fn fingerprint() -> String {
    let mut files: Vec<PathBuf> = vec![root().join("Cargo.toml")];
    if let Ok(entries) = fs::read_dir(root().join("src")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut hash = 0xcbf29ce4_8422_325u64;
    for path in files {
        if let Ok(bytes) = fs::read(path) {
            for byte in bytes {
                hash ^= byte as u64;
                hash = hash.wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    format!("{:016x}", hash)
}

/// Commit explicit paths with a conventional message. Used by autopilot so
/// every revision it measures exists in git history (G-021).
pub fn commit(paths: &[&str], message: &str) -> Result<String, String> {
    // Evidence may live under an ignored `lab/` directory; explicit paths
    // are still committed so every revision is reproducible.
    let mut args: Vec<&str> = vec!["add", "-f", "--"];
    args.extend_from_slice(paths);
    git_with_retry(&args, "git add", COMMIT_TIMEOUT_SECS)?;
    let add = git(&["diff", "--cached", "--quiet"]);
    if add.is_some() {
        return Ok("nothing to commit".to_string());
    }
    git_with_retry(&["commit", "-m", message], "git commit", COMMIT_TIMEOUT_SECS)
}

/// Format: `<source fingerprint>:<git HEAD>:<clean|dirty>`.
pub fn current() -> String {
    let head = git(&["rev-parse", "HEAD"]).unwrap_or_else(|| "nogit".to_string());
    let dirty = git(&["status", "--porcelain"])
        .map(|text| !text.is_empty())
        .unwrap_or(true);
    format!(
        "{}:{}:{}",
        fingerprint(),
        head,
        if dirty { "dirty" } else { "clean" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_timeout_is_transient_and_retried() {
        assert!(retryable_git_error("git timed out"));
        assert!(GIT_TIMEOUT_SECS >= 10);
        assert!(!retryable_git_error("fatal: pathspec 'x' did not match"));
    }

    #[test]
    fn timeout_is_retryable_git_error() {
        assert!(retryable_git_error("git timed out"));
        assert!(retryable_git_error("GIT TIMED OUT"));
        assert!(!retryable_git_error("fatal: pathspec 'x' did not match"));
    }

    #[test]
    fn index_lock_contention_is_retryable() {
        let lock = "fatal: Unable to create '.git/index.lock': File exists.";
        assert!(retryable_git_error(lock));
        assert!(retryable_git_error(&lock.to_ascii_uppercase()));
        assert!(!retryable_git_error("fatal: pathspec 'x' did not match"));
    }

    #[test]
    fn commit_timeout_is_longer_than_a_read_but_still_bounded() {
        assert!(COMMIT_TIMEOUT_SECS > GIT_TIMEOUT_SECS);
        assert!(COMMIT_TIMEOUT_SECS <= 60);
    }

    #[test]
    fn git_retry_backoff_grows_without_exceeding_a_short_wait() {
        let delays: Vec<u64> = (0..3).map(retry_delay_ms).collect();
        assert!(
            delays.windows(2).all(|pair| pair[1] > pair[0]),
            "{:?}",
            delays
        );
        assert!(delays.iter().all(|delay| *delay <= 1_500), "{:?}", delays);
    }

    #[test]
    fn revision_is_stable_and_well_formed() {
        let first = current();
        assert_eq!(first, current());
        assert_eq!(first.split(':').count(), 3);
    }

}
