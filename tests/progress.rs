mod common;
use common::Workspace;
use std::fs;

#[test]
fn ac_032_help_and_opt_out() {
    let dir = Workspace::new();
    fs::write(dir.0.join("box"), b"From a").unwrap();
    for workers in ["1", "8"] {
        let out = dir
            .cli()
            .args(["box", workers, "--workers", workers, "--no-progress"])
            .output()
            .unwrap();
        assert!(out.status.success() && out.stderr.is_empty());
        assert_eq!(out.stdout, b"messages=1 files=1 bytes=6 oversized=0\n");
    }
    assert!(
        String::from_utf8(dir.cli().arg("--help").output().unwrap().stdout)
            .unwrap()
            .contains("--no-progress")
    );
}

#[test]
fn ac_033_034_036_038_redirected() {
    for n in 1..=16 {
        let dir = Workspace::new();
        let name = if cfg!(unix) { "box\x1b[2J\n" } else { "box" };
        fs::write(dir.0.join(name), b"From a\nFrom private\nFrom c").unwrap();
        let out = dir
            .cli()
            .args([name, "out", "--workers", &n.to_string(), "--max-size", "7"])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, b"messages=3 files=3 bytes=26 oversized=1\n");
        let s = String::from_utf8(out.stderr).unwrap();
        assert!(!s.contains(['\x1b', '\r']) && !s.contains("private"));
        let lines: Vec<_> = s.lines().collect();
        assert!(lines.last().unwrap().starts_with("warning"));
        let last = lines
            .iter()
            .find(|l| l.contains("Complete"))
            .expect("terminal success");
        for field in [
            "box",
            "Scan 26/26 B",
            "Publication 100.0%",
            "26/26 B",
            "Average throughput",
            "Files published 3",
            "Estimated remaining 0 s",
            "3 messages detected",
            &format!("{n} workers"),
        ] {
            assert!(last.contains(field), "{field}: {last}");
        }
    }
    let dir = Workspace::new();
    fs::write(dir.0.join("empty"), []).unwrap();
    let out = dir.cli().args(["empty", "out"]).output().unwrap();
    let s = String::from_utf8(out.stderr).unwrap();
    assert!(
        out.status.success()
            && s.contains("Complete")
            && s.contains("0/0 B")
            && s.contains("Files published 0")
            && !s.contains("NaN")
    );
}

#[test]
fn ac_037_collision() {
    for n in ["1", "4"] {
        let dir = Workspace::new();
        fs::write(dir.0.join("box"), b"From a\nFrom b").unwrap();
        fs::write(dir.0.join("temp_mbox_1.mbox"), b"keep").unwrap();
        let out = dir
            .cli()
            .args(["box", ".", "--workers", n, "--max-size", "7"])
            .output()
            .unwrap();
        let s = String::from_utf8(out.stderr).unwrap();
        assert!(
            !out.status.success()
                && !s.contains("Complete")
                && s.contains("Failed")
                && s.lines().last().unwrap().starts_with("mbox-splitter:")
        );
        assert_eq!(fs::read(dir.0.join("temp_mbox_1.mbox")).unwrap(), b"keep");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn ac_037_full_stderr_with_warning() {
    let dir = Workspace::new();
    fs::write(dir.0.join("box"), b"From a").unwrap();
    let out = dir
        .cli()
        .args(["box", "out", "--max-size", "1"])
        .stderr(fs::File::options().write(true).open("/dev/full").unwrap())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"messages=1 files=1 bytes=6 oversized=1\n");
}

#[cfg(target_os = "linux")]
#[test]
fn ac_033_terminal() {
    use std::{io::Read, os::fd::FromRawFd};
    for cols in [40, 100] {
        let dir = Workspace::new();
        let name = "very_long_untrusted_\x1b[2J_name_of_a_mailbox.mbox";
        fs::write(dir.0.join(name), b"From private").unwrap();
        let (mut master, mut slave) = (-1, -1);
        let size = libc::winsize {
            ws_row: 24,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: openpty initializes two fresh descriptors on success.
        let (mut reader, writer) = unsafe {
            assert_eq!(
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    &size
                ),
                0
            );
            (fs::File::from_raw_fd(master), fs::File::from_raw_fd(slave))
        };
        let out = dir
            .cli()
            .args([name, "out"])
            .env("TERM", "xterm")
            .env_remove("NO_COLOR")
            .stderr(writer)
            .output()
            .unwrap();
        assert!(out.status.success());
        let mut bytes = Vec::new();
        if let Err(e) = reader.read_to_end(&mut bytes) {
            assert_eq!(e.raw_os_error(), Some(libc::EIO));
        }
        let s = String::from_utf8(bytes).unwrap();
        assert!(!s.contains("\x1b[2J") && !s.contains("private"));
        for field in [
            "very_long",
            "Scan",
            "Publication",
            "Average",
            "Files",
            "Estimated",
            "messages",
            "workers",
            "Complete",
            "\x1b[34m",
            "\x1b[32m",
            "A\r",
        ] {
            assert!(s.contains(field), "{field}: {s}");
        }
        for line in s.lines() {
            let plain = line
                .replace("\x1b[34m", "")
                .replace("\x1b[32m", "")
                .replace("\x1b[0m", "")
                .replace("\x1b[K", "");
            assert!(
                plain.split('\r').next_back().unwrap().chars().count() < cols as usize,
                "{line}"
            );
        }
    }
}
