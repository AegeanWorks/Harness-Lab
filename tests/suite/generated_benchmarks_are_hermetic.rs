//! Generated autopilot benchmarks must carry their own evidence, not read
//! the mutable live audit log at test time.

use std::path::Path;

#[test]
fn generated_benchmarks_do_not_embed_hash_stub_evidence() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("suite");
    for entry in std::fs::read_dir(root).expect("tests directory") {
        let path = entry.expect("entry").path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.starts_with("autopilot_cycle_") || !name.ends_with("_bench.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("generated benchmark");
        assert!(
            !source.contains("cap_be8aab")
                && !source.contains("cap_22beb4")
                && !source.contains("cap_dee2dc"),
            "{} embeds a withheld hash stub",
            name
        );
    }
}

#[test]
fn generated_benchmark_with_no_capability_does_not_claim_verification() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("suite");
    let mut checked = 0;
    for entry in std::fs::read_dir(root).expect("tests directory") {
        let path = entry.expect("entry").path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.starts_with("autopilot_cycle_") || !name.ends_with("_bench.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("generated benchmark");
        if source.contains("vec![]") {
            assert!(
                source.contains("assert!(lines.is_empty()"),
                "{} claims no capability but asserts no emptiness",
                name
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no zero-capability benchmarks found");
}

#[test]
fn generated_benchmarks_do_not_read_live_log() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("suite");
    let mut checked = 0;
    for entry in std::fs::read_dir(root).expect("tests directory") {
        let path = entry.expect("entry").path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.starts_with("autopilot_cycle_") || !name.ends_with("_bench.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("generated benchmark");
        assert!(
            !source.contains("events.jsonl") && !source.contains("read_lines"),
            "{} reads the live audit log",
            name
        );
        checked += 1;
    }
    assert!(checked > 0, "no generated benchmarks found");
}
