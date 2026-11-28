//! Compile-check the harness inventory recovered from the audit log.
//!
//! The harness renders generated functions into a Rust module; this tool
//! writes that module to a temporary file and asks `rustc` for metadata. It is
//! an on-demand capability check, not a claim about model quality.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use harness_lab::events::EventLog;
use harness_lab::harness::{conformance_errors, contract_for, render_module, FunctionRegistry, FunctionSpec};
use harness_lab::needs::parse_needs;
use harness_lab::verify::{parse_check, render_runner};

/// Pure: the exact rustc invocation. Tests pin these flags so a future edit
/// cannot silently stop checking compilation.
fn build_command(source: &Path, out_dir: &Path) -> Vec<String> {
    vec![
        "rustc".to_string(),
        "--edition".to_string(),
        "2021".to_string(),
        "--crate-type".to_string(),
        "lib".to_string(),
        "--emit".to_string(),
        "metadata".to_string(),
        "--out-dir".to_string(),
        out_dir.to_string_lossy().to_string(),
        source.to_string_lossy().to_string(),
    ]
}

/// Pure: the rustc invocation for an executable verifier.
fn build_runner_command(source: &Path, binary: &Path) -> Vec<String> {
    vec![
        "rustc".to_string(),
        "--edition".to_string(),
        "2021".to_string(),
        "-o".to_string(),
        binary.to_string_lossy().to_string(),
        source.to_string_lossy().to_string(),
    ]
}

/// Pure: recover unique, conforming function specs from the log. A need that
/// parsed but whose generated body is a stub is withheld here too.
fn collect_specs(lines: &[String]) -> Vec<FunctionSpec> {
    // Removal events are tombstones: a withdrawn capability is not compiled
    // even if its older functions_added line is still in the append-only log.
    let removed: Vec<String> = lines
        .iter()
        .filter(|line| line.contains("\"kind\":\"capability_removed\""))
        .filter_map(|line| harness_lab::events::extract_str(line, "name"))
        .collect();
    let mut specs: Vec<FunctionSpec> = Vec::new();
    for line in lines {
        if !line.contains("\"kind\":\"needs_declared\"") {
            continue;
        }
        let Some(raw) = extract_raw_probe(line) else {
            continue;
        };
        for need in parse_needs(&raw) {
            if specs.iter().any(|spec| spec.name == need.name) {
                continue;
            }
            let spec = FunctionRegistry::from_need(&need, "log");
            if conformance_errors(&spec).is_empty() {
                specs.push(spec);
            }
        }
    }
    // Autopilot capabilities are logged by name only. Recover their real
    // contract so the compile gate covers the whole inventory, not just the
    // needs a model declared. Names without a contract are withheld.
    for line in lines {
        if !line.contains("\"kind\":\"functions_added\"") {
            continue;
        }
        let added = harness_lab::events::extract_list(line, "added");
        let signatures = harness_lab::events::extract_list(line, "signature");
        let bodies = harness_lab::events::extract_list(line, "body");
        for (index, name) in added.iter().enumerate() {
            if specs.iter().any(|spec| spec.name == *name) {
                continue;
            }
            let persisted = signatures.get(index).zip(bodies.get(index)).map(|(s, b)| {
                FunctionSpec {
                    name: name.clone(),
                    signature: s.clone(),
                    body: b.clone(),
                    origin: "log".into(),
                }
            });
            let spec = persisted
                .filter(|spec| conformance_errors(spec).is_empty())
                .or_else(|| contract_for(name, "log"));
            if let Some(spec) = spec {
                specs.push(spec);
            }
        }
    }
    specs.retain(|spec| !removed.contains(&spec.name));
    specs.sort_by(|a, b| a.name.cmp(&b.name));
    specs
}

fn extract_raw_probe(line: &str) -> Option<String> {
    // Delegate to the public parser for escaping; the field is a JSON string.
    harness_lab::events::extract_str(line, "raw_probe")
}

/// Run a subprocess with a bounded wait so a stuck compiler cannot hang the
/// capability check.
fn run_bounded(args: &[String], seconds: u64) -> io::Result<(bool, String, String)> {
    let mut child = Command::new(&args[0])
        .args(&args[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match child.try_wait()? {
            Some(status) => {
                let mut output = String::new();
                let mut errors = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = stdout.read_to_string(&mut output);
                }
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut errors);
                }
                return Ok((status.success(), output, errors));
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "subprocess timed out",
                ));
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    }
}

fn temp_dir() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("harness-compile-{}-{}", std::process::id(), stamp))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut dir: Option<String> = None;
    let mut write: Option<String> = None;
    let mut verify: Option<String> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dir" => dir = args.next(),
            "--write" => write = args.next(),
            "--verify" => verify = args.next(),
            other => {
                eprintln!("unknown argument: {}", other);
                std::process::exit(2);
            }
        }
    }
    let Some(dir) = dir else {
        eprintln!("usage: compile-check --dir <lab> [--write <file>] [--verify <tasks-file>]");
        eprintln!("Why: a lab directory is needed to recover the function inventory.");
        std::process::exit(2);
    };
    let path = Path::new(&dir).join("events.jsonl");
    let lines = match EventLog::read_lines(&path) {
        Ok(lines) => lines,
        Err(error) => {
            eprintln!("cannot read {}: {}", path.display(), error);
            std::process::exit(2);
        }
    };
    let specs = collect_specs(&lines);
    if specs.is_empty() {
        println!("compile-check: no conforming functions recorded in {}", path.display());
        return;
    }
    let source = render_module(&specs);
    if let Some(file) = write {
        if let Err(error) = fs::write(&file, &source) {
            eprintln!("cannot write {}: {}", file, error);
            std::process::exit(2);
        }
        println!("compile-check: wrote generated source to {}", file);
    }

    let workspace = temp_dir();
    let out = workspace.join("out");
    if let Err(error) = fs::create_dir_all(&out) {
        eprintln!("cannot create {}: {}", out.display(), error);
        std::process::exit(2);
    }
    let source_file = workspace.join("harness_functions.rs");
    if let Err(error) = fs::write(&source_file, &source) {
        eprintln!("cannot write {}: {}", source_file.display(), error);
        std::process::exit(2);
    }
    let command = build_command(&source_file, &out);
    match run_bounded(&command, 30) {
        Ok((true, _, _)) => println!(
            "compile-check: {} function(s) compiled from {}",
            specs.len(),
            path.display()
        ),
        Ok((false, _, errors)) => {
            eprintln!("compile-check: generated module did not compile:\n{}", errors.trim());
            let _ = fs::remove_dir_all(&workspace);
            std::process::exit(1);
        }
        Err(error) => {
            eprintln!("compile-check failed: {}", error);
            let _ = fs::remove_dir_all(&workspace);
            std::process::exit(1);
        }
    }

    // Compiling is not enough: run the functions against the task sample
    // answers so a plausible-looking declaration cannot hide a wrong result.
    if let Some(tasks_file) = verify {
        let task_lines = match fs::read_to_string(&tasks_file) {
            Ok(text) => text.lines().map(str::to_string).collect::<Vec<_>>(),
            Err(error) => {
                eprintln!("cannot read {}: {}", tasks_file, error);
                let _ = fs::remove_dir_all(&workspace);
                std::process::exit(2);
            }
        };
        let available: BTreeSet<String> = specs.iter().map(|spec| spec.name.clone()).collect();
        let checks: Vec<_> = task_lines
            .iter()
            .filter_map(|line| parse_check(line, &available))
            .collect();
        if checks.is_empty() {
            println!("compile-check: no executable checks for the current inventory");
        } else {
            let runner_source = render_runner(&checks, &specs);
            let runner_file = workspace.join("runner.rs");
            let binary = out.join("runner.exe");
            if let Err(error) = fs::write(&runner_file, &runner_source) {
                eprintln!("cannot write {}: {}", runner_file.display(), error);
                std::process::exit(2);
            }
            let command = build_runner_command(&runner_file, &binary);
            match run_bounded(&command, 30) {
                Ok((true, _, _)) => (),
                Ok((false, _, errors)) => {
                    eprintln!("compile-check: verifier did not compile:\n{}", errors.trim());
                    let _ = fs::remove_dir_all(&workspace);
                    std::process::exit(1);
                }
                Err(error) => {
                    eprintln!("compile-check verifier failed: {}", error);
                    let _ = fs::remove_dir_all(&workspace);
                    std::process::exit(1);
                }
            }
            match run_bounded(&[binary.to_string_lossy().to_string()], 10) {
                Ok((true, output, _)) => {
                    for line in output.lines() {
                        println!("compile-check: {}", line);
                    }
                }
                Ok((false, _, errors)) => {
                    eprintln!("compile-check: execution failed:\n{}", errors.trim());
                    let _ = fs::remove_dir_all(&workspace);
                    std::process::exit(1);
                }
                Err(error) => {
                    eprintln!("compile-check execution failed: {}", error);
                    let _ = fs::remove_dir_all(&workspace);
                    std::process::exit(1);
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&workspace);
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_lab::events::{Event, Value};

    #[test]
    fn collect_specs_recovers_contracts_for_logged_capabilities() {
        let lines = vec![Event {
            seq: 1,
            ts_ms: 1,
            round: 1,
            kind: "functions_added".into(),
            model: "judge".into(),
            payload: vec![(
                "added".into(),
                Value::List(vec!["filter_evens".into(), "formatter".into()]),
            )],
        }
        .to_json()];
        let specs = collect_specs(&lines);
        assert_eq!(
            specs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            vec!["filter_evens"]
        );
        assert!(specs[0].body.contains(".filter(|n| n % 2 == 0)"));
    }

    #[test]
    #[test]
    fn collect_specs_honors_removal_tombstones() {
        let added = Event {
            seq: 1, ts_ms: 1, round: 1, kind: "functions_added".into(),
            model: "judge".into(),
            payload: vec![("added".into(), Value::List(vec!["filter_evens".into()]))],
        }.to_json();
        let removed = Event {
            seq: 2, ts_ms: 2, round: 2, kind: "capability_removed".into(),
            model: "judge".into(),
            payload: vec![("name".into(), Value::Str("filter_evens".into()))],
        }.to_json();
        assert!(collect_specs(&[added, removed]).is_empty());
    }

    fn build_command_asks_for_metadata_only() {
        let args = build_command(Path::new("src.rs"), Path::new("out"));
        assert_eq!(args[0], "rustc");
        assert!(args.windows(2).any(|pair| pair == ["--crate-type", "lib"]));
        assert!(args.windows(2).any(|pair| pair == ["--emit", "metadata"]));
        assert_eq!(args.last().unwrap(), "src.rs");
    }

    #[test]
    fn build_runner_command_produces_an_executable() {
        let args = build_runner_command(Path::new("runner.rs"), Path::new("runner.exe"));
        assert_eq!(args[0], "rustc");
        assert!(args.windows(2).any(|pair| pair == ["-o", "runner.exe"]));
        assert_eq!(args.last().unwrap(), "runner.rs");
        assert!(!args.iter().any(|arg| arg == "--emit"));
    }

    #[test]
    fn collect_specs_deduplicates_and_withholds_stubs() {
        let lines = vec![Event {
            seq: 1,
            ts_ms: 1,
            round: 1,
            kind: "needs_declared".into(),
            model: "alpha".into(),
            payload: vec![(
                "raw_probe".into(),
                Value::Str(
                    "NEED|add|fn(a: i64, b: i64) -> i64|a + b|sum\n\
                     NEED|add|fn()|9|duplicate\n\
                     NEED|stub|fn()|\u{20}|placeholder\n\
                     NEED|bad|fn(<args>) -> <ret>|1|copied"
                        .into(),
                ),
            )],
        }
        .to_json()];
        let specs = collect_specs(&lines);
        assert_eq!(specs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["add"]);
        assert_eq!(specs[0].body, "a + b");
    }
}

