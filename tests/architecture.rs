//! Architectural constraints, enforced the same way as `anvil/tests/architecture.rs`.

use std::path::Path;

#[test]
fn core_modules_import_no_io() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in [
        "src/core.rs",
        "src/state.rs",
        "src/needs.rs",
        "src/harness.rs",
        "src/bench.rs",
        "src/analyze.rs",
        "src/json.rs",
        "src/prompt.rs",
    ] {
        let source = std::fs::read_to_string(root.join(name)).expect("core source");
        for banned in ["std::fs", "std::env", "std::process", "std::net", "std::time"] {
            assert!(
                !source.contains(banned),
                "{} must not import {} (I/O belongs in the shell)",
                name,
                banned
            );
        }
    }
}

#[test]
fn shell_owns_the_effects() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let shell = std::fs::read_to_string(root.join("src/round.rs")).expect("shell source");
    for effect in [
        ".respond(",
        "Instant::now",
        "registry.insert",
        "sink.record",
    ] {
        assert!(shell.contains(effect), "shell must own effect {}", effect);
    }
    let core = std::fs::read_to_string(root.join("src/core.rs")).expect("core source");
    assert!(!core.contains(".respond("), "core must not call a model");
    assert!(!core.contains("sink"), "core must not write evidence");
}
