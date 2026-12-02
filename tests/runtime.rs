#![cfg(all(target_arch = "aarch64", target_os = "macos"))]

use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn clamp_reads_each_input_after_linking() {
    let directory = std::env::temp_dir().join(format!("fleon-runtime-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let binary = directory.join("clamp");
    let compiled = Command::new(env!("CARGO_BIN_EXE_fleonc"))
        .args(["runtime", "examples/runtime-clamp.fl", "-o"])
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let machine = Command::new("otool")
        .arg("-tvV")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(machine.status.success());
    let instructions = String::from_utf8(machine.stdout).unwrap();
    assert!(
        instructions
            .lines()
            .any(|line| line.contains("bl\t") && line.contains("fleon_read_int"))
    );
    for (input, expected) in [
        ("-9223372036854775808\n", Some("0\n")),
        ("  +13\r\n", Some("13\n")),
        ("9223372036854775807", Some("100\n")),
        ("9223372036854775808", None),
        ("1x\n", None),
        ("", None),
    ] {
        let mut child = Command::new(&binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let run = child.wait_with_output().unwrap();
        match expected {
            Some(text) => {
                assert!(run.status.success());
                assert_eq!(run.stdout, text.as_bytes());
            }
            None => {
                assert_eq!(run.status.code(), Some(65));
                assert!(!run.stderr.is_empty());
            }
        }
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn branches_skip_input_and_loops_call_recursive_functions() {
    let dir = std::env::temp_dir().join(format!("fleon-flow-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let binary = dir.join("flow");
    let compiler = env!("CARGO_BIN_EXE_fleonc");
    assert!(
        Command::new(compiler)
            .args(["runtime", "examples/runtime-flow.fl", "-o"])
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    let run = Command::new(&binary)
        .arg("9")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(run.stdout, b"24\n");
    let invalid = Command::new(&binary).arg("bad").output().unwrap();
    assert_eq!(invalid.status.code(), Some(65));
    fs::remove_dir_all(dir).unwrap();
}
