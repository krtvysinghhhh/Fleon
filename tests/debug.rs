#![cfg(all(target_arch = "aarch64", target_os = "macos"))]

use std::{fs, process::Command};

#[test]
fn lldb_stops_on_fleon_source_and_reads_a_local() {
    let root = std::env::temp_dir().join(format!("fleon-debug-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let binary = root.join("flow");
    assert!(
        Command::new(env!("CARGO_BIN_EXE_fleonc"))
            .args(["debug", "examples/runtime-flow.fl", "-o"])
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    let output = Command::new("lldb")
        .args([
            "--batch",
            "-o",
            "settings set target.run-args 9",
            "-o",
            "breakpoint set --file runtime-flow.fl --line 13",
            "-o",
            "run",
            "-o",
            "frame variable fl_total_0",
        ])
        .arg(&binary)
        .output()
        .unwrap();
    let transcript = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{transcript}");
    assert!(transcript.contains("runtime-flow.fl:13"), "{transcript}");
    assert!(transcript.contains("fl_total_0 = 8"), "{transcript}");
    fs::remove_dir_all(root).unwrap();
}
