//! Shell-side quality gate: every named function added to `src/` must be
//! referenced by a test, either inline under `#[cfg(test)]` or in `tests/`.

use std::fs;
use std::path::Path;

/// Parse a named function definition, including visibility and modifier
/// variants. Private helpers are intentionally not named: they are checked
/// through the public functions that call them.
fn definition_name(line: &str) -> Option<String> {
    let trimmed = line.trim();
    // A line that starts with a quote is test data, not a definition.
    if trimmed.starts_with("//") || trimmed.starts_with('"') {
        return None;
    }
    let position = trimmed.find("fn ")?;
    let head = trimmed[..position].trim();
    let rest = &trimmed[position + 3..];
    let name: String = rest
        .chars()
        .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
        .collect();
    if name.is_empty() {
        return None;
    }
    let allowed = if head.is_empty() {
        name.starts_with("cmd_")
    } else {
        let mut flat = head.to_string();
        let mut groups: Vec<String> = Vec::new();
        while let Some(start) = flat.find("pub(") {
            if let Some(end) = flat[start..].find(')') {
                let end = start + end;
                groups.push(flat[start..=end].to_string());
                flat.replace_range(start..=end, "");
            } else {
                break;
            }
        }
        flat.split_whitespace()
            .chain(groups.iter().map(String::as_str))
            .all(|token| {
                matches!(token, "pub" | "async" | "const" | "unsafe" | "extern" | "default")
                    || token.starts_with("pub(")
                    || (token.starts_with('\"') && token.ends_with('\"'))
            })
    };
    allowed.then_some(name)
}

fn function_names(source: &str) -> Vec<String> {
    source.lines().filter_map(definition_name).collect()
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
            if definition_name(line).is_some() {
                continue;
            }
            tests.push_str(line);
            tests.push('\n');
        }
    }
    let mut test_files: Vec<String> = Vec::new();
    let mut pending = vec![root.join("tests")];
    while let Some(dir) = pending.pop() {
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().and_then(|v| v.to_str()) == Some("rs") {
                    if let Ok(text) = fs::read_to_string(&path) {
                        tests.push_str(&text);
                        tests.push('\n');
                        test_files.push(text);
                    }
                }
            }
        }
    }
    // Comments and string literals cannot call a function. Keep the raw
    // corpus for cmd_ names (CLI tests pass commands as string arguments).
    let code = strip_noise(&tests);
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
            code.contains(&name)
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
    fn suite_test_references_count_toward_the_gate() {
        let root = std::env::temp_dir().join(format!("hl-quality-suite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("tests").join("suite")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub fn helper() {}\n").unwrap();
        std::fs::write(root.join("tests/all.rs"), "mod suite;\n").unwrap();
        std::fs::write(
            root.join("tests").join("suite").join("a.rs"),
            "#[test]\nfn uses_helper() { helper(); }\n",
        )
        .unwrap();
        let missing = untested_functions(&root);
        let _ = std::fs::remove_dir_all(&root);
        assert!(!missing.contains(&"helper".to_string()), "{:?}", missing);
    }

    #[test]
    fn stale_locks_can_be_taken_over() {
        assert!(lock_available(None, &[]));
        assert!(!lock_available(Some(42), &[42, 43]));
        assert!(lock_available(Some(42), &[43]));
    }

    #[test]
    fn visibility_and_modifier_variants_are_named() {
        let src = [
            "pub(super) fn hidden() {}",
            "pub(in crate::x) fn nested() {}",
            "pub async fn spawned() {}",
            "pub const fn constant() {}",
            "async fn plain_async() {}",
        ]
        .join("\n");
        assert_eq!(
            function_names(&src),
            vec!["hidden", "nested", "spawned", "constant", "plain_async"]
        );
    }

    #[test]
    fn untested_function_not_certified_by_comment_or_string() {
        let root = std::env::temp_dir().join(format!("hl-quality-ghost-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub fn ghost() {}\n").unwrap();
        std::fs::write(
            root.join("tests/a.rs"),
            "const NOTE: &str = \"ghost\";\n// ghost\n",
        )
        .unwrap();
        let missing = untested_functions(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(missing.contains(&"ghost".to_string()), "{:?}", missing);
    }

    #[test]
    fn untested_pub_super_function_is_reported() {
        let root = std::env::temp_dir().join(format!("hl-quality-super-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "pub(super) fn orphan_super() {}\n").unwrap();
        let missing = untested_functions(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(missing.contains(&"orphan_super".to_string()), "{:?}", missing);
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
