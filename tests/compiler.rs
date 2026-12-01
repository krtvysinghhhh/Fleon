use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn compiles_an_arm64_macos_executable() {
    if std::env::consts::ARCH != "aarch64" || std::env::consts::OS != "macos" {
        return;
    }
    let root = std::env::temp_dir().join(format!(
        "fleon-test-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let source = root.join("hello.fl");
    let binary = root.join("hello");
    fs::write(
        &source,
        "fn double(value: Int) -> Int { return value * 2 } fn main() { print(double(20) + 2) }",
    )
    .unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_fleonc"))
        .args([source.as_os_str(), "-o".as_ref(), binary.as_os_str()])
        .status()
        .unwrap();
    assert!(status.success());
    let output = Command::new("file").arg(&binary).output().unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("arm64"));
    assert_eq!(
        String::from_utf8(Command::new(&binary).output().unwrap().stdout).unwrap(),
        "42\n"
    );
    fs::remove_dir_all(root).unwrap();
}
