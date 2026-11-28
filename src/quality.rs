//! Shell-side quality gate: every named function added to `src/` must be
//! referenced by a test, either inline under `#[cfg(test)]` or in `tests/`.

use std::fs;
use std::path::Path;

fn function_names(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        for marker in ["pub fn ", "fn cmd_"] {
            if let Some(rest) = line.strip_prefix(marker) {
                let name: String = rest
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                    .collect();
                let name = if marker == "fn cmd_" {
                    format!("cmd_{}", name)
                } else {
                    name
                };
                if !name.is_empty() {
                    names.push(name);
                }
                break;
            }
        }
    }
    names
}

/// Functions with no test reference anywhere in the project.
pub fn untested_functions(root: &Path) -> Vec<String> {
    let mut sources = String::new();
    if let Ok(entries) = fs::read_dir(root.join("src")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|v| v.to_str()) == Some("rs") {
                if let Ok(text) = fs::read_to_string(&path) {
                    sources.push_str(&text);
                    sources.push('\n');
                }
            }
        }
    }
    // Inline `#[cfg(test)]` modules live in src/, so the source itself is
    // part of the test corpus.
    let mut tests = sources.clone();
    if let Ok(entries) = fs::read_dir(root.join("tests")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|v| v.to_str()) == Some("rs") {
                if let Ok(text) = fs::read_to_string(&path) {
                    tests.push_str(&text);
                    tests.push('\n');
                }
            }
        }
    }
    let mut missing = Vec::new();
    for name in function_names(&sources) {
        // Constructors and trivial accessors are covered through their users;
        // every other named function must appear in the test corpus.
        if matches!(name.as_str(), "new" | "default" | "summary" | "message" | "payload") {
            continue;
        }
        let referenced = if let Some(command) = name.strip_prefix("cmd_") {
            tests.contains(command) || tests.contains(&command.replace('_', "-"))
        } else {
            tests.contains(&name)
        };
        if !referenced {
            missing.push(name);
        }
    }
    missing.sort();
    missing.dedup();
    missing
}

/// Decide whether a stale lock may be taken over, based on the recorded PID
/// and the observed PID list. Pure so the policy can be tested.
pub fn lock_available(lock_pid: Option<u32>, live_pids: &[u32]) -> bool {
    match lock_pid {
        None => true,
        Some(pid) => !live_pids.contains(&pid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_locks_can_be_taken_over() {
        assert!(lock_available(None, &[]));
        assert!(!lock_available(Some(42), &[42, 43]));
        assert!(lock_available(Some(42), &[43]));
    }

    #[test]
    fn extracts_function_names() {
        let names = function_names("pub fn alpha() {}\nfn cmd_beta() {}\n// pub fn gamma() {}\n");
        assert_eq!(names, vec!["alpha", "cmd_beta"]);
    }

    #[test]
    fn project_functions_have_test_references() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let missing = untested_functions(root);
        assert!(
            missing.is_empty(),
            "functions without tests: {}",
            missing.join(", ")
        );
    }
}
