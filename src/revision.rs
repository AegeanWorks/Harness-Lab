//! Shell helper: a stable fingerprint of the harness source and its git
//! revision at run time. A speed difference measured with the same or an
//! uncommitted revision is caching, not an improvement (G-021).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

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
    let deadline = Instant::now() + Duration::from_secs(2);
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
    git(&args).ok_or_else(|| "git add failed".to_string())?;
    let add = git(&["diff", "--cached", "--quiet"]);
    if add.is_some() {
        return Ok("nothing to commit".to_string());
    }
    git(&["commit", "-m", message]).ok_or_else(|| "git commit failed".to_string())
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
    fn revision_is_stable_and_well_formed() {
        let first = current();
        assert_eq!(first, current());
        assert_eq!(first.split(':').count(), 3);
    }

}
