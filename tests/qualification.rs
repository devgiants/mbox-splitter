//! Run separately with cargo test --release --test qualification -- --ignored --nocapture
#![cfg(target_os = "linux")]
mod common;
use common::Workspace;
use std::{
    fs::{self, File},
    io::{Read, Write},
    process::Command,
};

const MIB: u64 = 1024 * 1024;

#[test]
#[ignore = "AC-012 requires a release build and over 2 GiB of temporary storage"]
fn ac_012_large_lines_and_millions_of_messages_stay_within_64_mib() {
    if cfg!(debug_assertions) {
        panic!("use cargo test --release");
    }
    qualify(8, 128 * MIB, Some(256 * MIB), &[256 * MIB; 4]);
    qualify(
        4_000_000,
        64,
        None,
        &[
            40_000_000, 40_000_000, 40_000_000, 40_000_000, 40_000_000, 40_000_000, 16_000_000,
        ],
    );
}

fn qualify(count: u64, size: u64, limit: Option<u64>, expected: &[u64]) {
    let dir = Workspace::new();
    let source = dir.0.join("source");
    let out = dir.0.join("out");
    generate(File::create(&source).unwrap(), count, size);
    assert_eq!(source.metadata().unwrap().len(), count * size);

    let mut cmd = dir.cli();
    cmd.arg(&source).arg(&out);
    if let Some(bytes) = limit {
        cmd.arg("--max-size").arg(bytes.to_string());
    }
    let rss = peak_rss_kib(cmd);
    println!("{count} messages of {size} bytes: {rss} KiB peak RSS");
    assert!(rss <= 65536);
    assert_eq!(fs::read_dir(&out).unwrap().count(), expected.len());
    let mut original = File::open(source).unwrap();
    let mut a = vec![0; MIB as usize];
    let mut b = vec![0; MIB as usize];
    for (i, &bytes) in expected.iter().enumerate() {
        let mut part = File::open(out.join(format!("temp_mbox_{i}.mbox"))).unwrap();
        assert_eq!(part.metadata().unwrap().len(), bytes);
        assert!(bytes <= limit.unwrap_or(40_000_000));
        loop {
            let n = part.read(&mut a).unwrap();
            if n == 0 {
                break;
            }
            original.read_exact(&mut b[..n]).unwrap();
            assert!(a[..n] == b[..n], "content mismatch in output {i}");
        }
    }
    assert_eq!(original.read(&mut a).unwrap(), 0);
}

fn generate(mut file: File, count: u64, size: u64) {
    if size == 64 {
        let mut msg = [b'x'; 64];
        msg[..5].copy_from_slice(b"From ");
        msg[63] = b'\n';
        let batch = msg.repeat(10_000);
        assert_eq!(count % 10_000, 0);
        for _ in 0..count / 10_000 {
            file.write_all(&batch).unwrap();
        }
    } else {
        let block = vec![b'x'; MIB as usize];
        for _ in 0..count {
            file.write_all(b"From ").unwrap();
            let mut left = size - 6;
            while left > 0 {
                let n = left.min(MIB);
                file.write_all(&block[..n as usize]).unwrap();
                left -= n;
            }
            file.write_all(b"\n").unwrap();
        }
    }
}

#[expect(
    clippy::zombie_processes,
    reason = "wait4 reaps the child and reports its RSS"
)]
fn peak_rss_kib(mut cmd: Command) -> libc::c_long {
    let child = cmd.spawn().unwrap();
    let pid = child.id() as libc::pid_t;
    let mut status = 0;
    let mut usage = std::mem::MaybeUninit::uninit();
    loop {
        // wait4 reaps this exact child and initializes both outputs on success.
        let result = unsafe { libc::wait4(pid, &mut status, 0, usage.as_mut_ptr()) };
        if result == pid {
            break;
        }
        let err = std::io::Error::last_os_error();
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted, "wait4: {err}");
    }
    assert_eq!(status, 0, "CLI failed");
    unsafe { usage.assume_init().ru_maxrss }
}
