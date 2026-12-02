#![cfg(any(
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    all(target_os = "windows", target_arch = "x86_64")
))]

use std::{fs, path::PathBuf, process::Command};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn static_program_has_host_format_and_runs_from_a_path_with_spaces() {
    let tmp = Scratch(std::env::temp_dir().join(format!("fleon portable {}", std::process::id())));
    fs::create_dir(&tmp.0).unwrap();
    let source = tmp.0.join("static input.fl");
    let binary = tmp.0.join(if cfg!(windows) {
        "Fleon output.exe"
    } else {
        "Fleon output"
    });
    let compiler = env!("CARGO_BIN_EXE_fleonc");
    for (program, expected) in [
        ("fn main() {}", "".to_owned()),
        (
            "fn main() { print(-42) print(true) print(\"東京\") }",
            "-42\ntrue\n東京\n".to_owned(),
        ),
    ] {
        fs::write(&source, program).unwrap();
        let result = Command::new(compiler)
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let bytes = fs::read(&binary).unwrap();
        if cfg!(windows) {
            assert_eq!(&bytes[..2], b"MZ");
            let offset = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
            assert_eq!(&bytes[offset..offset + 6], b"PE\0\0\x64\x86");
        } else {
            assert_eq!(&bytes[..6], b"\x7fELF\x02\x01");
            let machine = u16::from_le_bytes(bytes[18..20].try_into().unwrap());
            assert_eq!(
                machine,
                if cfg!(target_arch = "aarch64") {
                    183
                } else {
                    62
                }
            );
        }
        let run = Command::new(&binary).output().unwrap();
        assert!(run.status.success());
        assert_eq!(run.stdout, expected.as_bytes());
    }
    fs::write(&source, "fn main() { print(unknown) }").unwrap();
    let invalid = Command::new(compiler)
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert_eq!(
        Command::new(&binary).output().unwrap().stdout,
        b"-42\ntrue\n\xe6\x9d\xb1\xe4\xba\xac\n"
    );
}
