//! Shell-side quality gate: every named function added to `src/` must be
//! referenced by a test, either inline under `#[cfg(test)]` or in `tests/`.

use std::fs;
use std::path::Path;

fn function_names(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in source.lines() {
        let line = line.trim();
        for marker in ["pub fn ", "pub(crate) fn ", "fn cmd_"] {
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

/// Assertion-bearing functions inside `#[cfg(test)] mod tests` that lost
/// their `#[test]` attribute would silently never run. Report them so the
/// gate catches the failure mode where an inserted sibling steals it.
/// Remove comments and string contents before counting call sites: neither
/// can invoke a test function, so neither may hide an orphan.
fn strip_noise(source: &str) -> String {
    let mut out = String::new();
    let mut chars = source.chars().peekable();
    let mut in_string = false;
    let mut in_block_comment = false;
    let mut escaped = false;
    while let Some(ch) = chars.next() {
        if in_block_comment {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_block_comment = false;
            } else if ch == '\n' {
                out.push('\n');
            }
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            in_block_comment = true;
            continue;
        }
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        // Rust raw strings (r"...", r#"..."#, br#"..."#) can contain
        // ordinary quotes; treating them as normal strings leaks fake calls.
        if ch == 'r' || ch == 'b' {
            let mut look = chars.clone();
            let mut prefix = 0usize;
            if ch == 'b' {
                if look.next() == Some('r') {
                    prefix = 1;
                } else {
                    out.push(ch);
                    continue;
                }
            }
            let mut hashes = 0usize;
            while look.peek() == Some(&'#') {
                look.next();
                hashes += 1;
            }
            if look.peek() == Some(&'"') {
                for _ in 0..prefix {
                    chars.next();
                }
                for _ in 0..hashes {
                    chars.next();
                }
                chars.next();
                while let Some(next) = chars.next() {
                    if next == '\n' {
                        out.push('\n');
                    }
                    if next == '"' {
                        let mut matched = 0usize;
                        while matched < hashes && chars.peek() == Some(&'#') {
                            chars.next();
                            matched += 1;
                        }
                        if matched == hashes {
                            break;
                        }
                    }
                }
                continue;
            }
        }
        if ch == '"' {
            in_string = true;
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            while let Some(next) = chars.next() {
                if next == '\n' {
                    out.push('\n');
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

pub fn orphaned_tests(source: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut in_tests = false;
    let scan = strip_noise(source);
    let lines: Vec<&str> = source.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("mod tests") && line.contains('{') {
            in_tests = true;
        }
        if !in_tests {
            continue;
        }
        let Some(rest) = line.trim().strip_prefix("fn ") else { continue; };
        let name: String = rest
            .chars()
            .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let mut body = String::new();
        for follow in lines.iter().skip(index + 1) {
            let follow_indent = follow.len() - follow.trim_start().len();
            if follow.trim() == "}" && follow_indent == indent {
                break;
            }
            body.push_str(follow);
        }
        if !body.contains("assert") && !line.contains("assert") {
            continue;
        }
        let previous = if index > 0 { lines[index - 1].trim() } else { "" };
        // Helpers called by real tests are covered indirectly; only an
        // uncalled, attribute-less assertion function is truly orphaned.
        let calls = scan.matches(&format!("{}(", name)).count();
        if previous != "#[test]" && calls <= 1 {
            result.push(name);
        }
    }
    result
}

/// Functions with no test reference anywhere in the project.
pub fn untested_functions(root: &Path) -> Vec<String> {
    let mut sources = String::new();
    let mut source_files: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join("src")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|v| v.to_str()) == Some("rs") {
                if let Ok(text) = fs::read_to_string(&path) {
                    sources.push_str(&text);
                    sources.push('\n');
                    source_files.push(text);
                }
            }
        }
    }
    // A function's own definition is not a reference to it. Keep the rest
    // of src/ (inline test modules) in the corpus, but drop definition lines
    // so an entirely untested pub fn cannot certify itself.
    let mut tests = String::new();
    for text in &source_files {
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("pub fn ")
                || trimmed.starts_with("fn ")
                || trimmed.starts_with("pub(crate) fn ")
            {
                continue;
            }
            tests.push_str(line);
            tests.push('\n');
        }
    }
    let mut test_files: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join("tests")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|v| v.to_str()) == Some("rs") {
                if let Ok(text) = fs::read_to_string(&path) {
                    tests.push_str(&text);
                    tests.push('\n');
                    test_files.push(text);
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
    for text in &source_files {
        missing.extend(orphaned_tests(text));
    }
    for text in &test_files {
        let wrapped = format!("mod tests {{\n{}\n}}", text);
        missing.extend(orphaned_tests(&wrapped));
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
    fn detects_orphaned_test_functions() {
        let source = [
            "#[cfg(test)]",
            "mod tests {",
            "    #[test]",
            "    fn good() { assert!(true); }",
            "    fn bad() { assert!(true); }",
            "}",
        ].join("\n");
        assert_eq!(orphaned_tests(&source), vec!["bad"]);
    }


    #[test]
    fn raw_string_mention_cannot_hide_an_orphaned_test() {
        let source = [
            "#[cfg(test)]",
            "mod tests {",
            "    #[test]",
            "    fn inserted() { assert!(true); }",
            "    const DOC: &str = r#\"docs say \"checks_total()\" here\"#;",
            "    fn checks_total() { assert_eq!(total(), 1); }",
            "}",
        ]
        .join("\n");
        assert!(orphaned_tests(&source).contains(&"checks_total".to_string()));
    }

    #[test]
    fn block_comment_mention_cannot_hide_an_orphaned_test() {
        let source = [
            "#[test]",
            "fn inserted() { assert!(true); }",
            "/* keep checks_total() for later */",
            "fn checks_total() { assert_eq!(total(), 1); }",
        ]
        .join("\n");
        let wrapped = format!("mod tests {{\n{}\n}}", source);
        assert!(orphaned_tests(&wrapped).contains(&"checks_total".to_string()));
    }

    #[test]
    fn comment_mention_cannot_hide_an_orphaned_test() {
        let source = [
            "#[test]",
            "fn inserted() { assert!(true); }",
            "// keep checks_total() for later",
            "fn checks_total() { assert_eq!(total(), 1); }",
        ]
        .join("\n");
        let wrapped = format!("mod tests {{\n{}\n}}", source);
        assert!(orphaned_tests(&wrapped).contains(&"checks_total".to_string()));
    }

    #[test]
    fn orphaned_tests_in_tests_directory_are_detected() {
        let root = std::env::temp_dir().join(format!("hl-quality-tests-{}", std::process::id()));
        let _ = std::fs::create_dir_all(root.join("src"));
        let _ = std::fs::create_dir_all(root.join("tests"));
        std::fs::write(root.join("src/lib.rs"), "pub fn helper() {}\n").unwrap();
        std::fs::write(root.join("tests/a.rs"), "fn orphan() { assert!(true); }\n").unwrap();
        let missing = untested_functions(&root);
        assert!(missing.contains(&"orphan".to_string()), "{:?}", missing);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_locks_can_be_taken_over() {
        assert!(lock_available(None, &[]));
        assert!(!lock_available(Some(42), &[42, 43]));
        assert!(lock_available(Some(42), &[43]));
    }

    #[test]
    fn untested_pub_crate_function_is_reported() {
        let root = std::env::temp_dir().join(format!("hl-quality-crate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub(crate) fn orphan_fn() {}\n").unwrap();
        let missing = untested_functions(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(missing.contains(&"orphan_fn".to_string()), "{:?}", missing);
    }

    #[test]
    fn untested_public_function_is_reported() {
        let root = std::env::temp_dir().join(format!("hl-quality-gap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub fn orphan_fn() {}\n").unwrap();
        let missing = untested_functions(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(missing.contains(&"orphan_fn".to_string()), "{:?}", missing);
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
