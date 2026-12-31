#[cfg(unix)]
#[test]
fn cli() {
    assert!(std::process::Command::new("python3")
        .args(["tests/cli.py", env!("CARGO_BIN_EXE_mbox-splitter")])
        .status()
        .unwrap()
        .success());
}
