//! F001–F003: exercise only the public CLI and its filesystem effects.
#[path = "common/cli.rs"]
mod cli;
mod common;
#[path = "common/fixtures.rs"]
mod fixtures;
use cli::Mailbox;
use fixtures::{message, PRIVATE};
use std::fs;

const DEFAULT: &str = "temp_mbox_";

fn expect_split(messages: &[Vec<u8>], options: &[&str], prefix: &str, expected: &[Vec<u8>]) {
    let archive = messages.concat();
    let mailbox = Mailbox::new(&archive);
    let output = mailbox.invoke(mailbox.split(options).arg("--no-progress"));
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let summary = String::from_utf8(output.stdout).unwrap();
    mailbox.files(prefix, expected);
    assert_eq!(
        summary.trim(),
        format!(
            "messages={} files={} bytes={} oversized=0",
            messages.len(),
            expected.len(),
            archive.len()
        )
    );
}

#[test]
fn ac_001_default_settings_keep_both_messages_together() {
    expect_split(
        &[message(10), message(20)],
        &[],
        DEFAULT,
        &[[message(10), message(20)].concat()],
    );
}

#[test]
fn ac_002_each_file_takes_as_many_consecutive_messages_as_fit() {
    expect_split(
        &[message(15), message(20), message(10), message(25)],
        &["--max-size", "40", "--prefix", "box"],
        "box",
        &[
            [message(15), message(20)].concat(),
            [message(10), message(25)].concat(),
        ],
    );
}

#[test]
fn ac_003_exact_limit_keeps_the_last_fitting_message() {
    expect_split(
        &[message(15), message(25), message(10)],
        &["--max-size", "40"],
        DEFAULT,
        &[[message(15), message(25)].concat(), message(10)],
    );
}

#[test]
fn ac_004_empty_archive_succeeds_without_files() {
    expect_split(&[], &[], DEFAULT, &[]);
}

#[test]
fn ac_005_numeric_order_and_whole_messages_survive_buffer_boundaries() {
    let mut messages = vec![message(8190)];
    for i in 1..12 {
        let mut next = message(8192);
        next[5] = b'A' + i;
        messages.push(next);
    }
    expect_split(&messages, &["--max-size", "8192"], DEFAULT, &messages);
}

#[test]
fn ac_006_007_escaped_and_inline_from_binary_bytes_and_unterminated_last_message_are_preserved() {
    let messages = [
        b"From a\r\n>From b\n\xff\0 From c\n".to_vec(),
        b"From last\nprivate-token".to_vec(),
    ];
    expect_split(&messages, &["--max-size", "26"], DEFAULT, &messages);
}

#[test]
fn ac_008_reject_invalid_or_missing_source_without_publishing() {
    for bytes in [b"From".as_slice(), b"\nFrom a", b"badprivate-token"] {
        let m = Mailbox::new(bytes);
        m.fails(&mut m.split(&[]));
        assert!(!m.destination.exists() || fs::read_dir(&m.destination).unwrap().next().is_none());
    }
    let m = Mailbox::new(PRIVATE);
    for path in [".", "missing"] {
        m.fails(m.raw().args([path, "out"]));
    }
}

#[test]
fn ac_009_help_explains_arguments_and_defaults() {
    let m = Mailbox::new(PRIVATE);
    let help = m.succeeds(m.raw().arg("--help"));
    for term in [
        "source",
        "destination",
        "--max-size",
        "--prefix",
        "40000000",
        DEFAULT,
    ] {
        assert!(help.contains(term), "{term}");
    }
}

fn mixed(messages: &[Vec<u8>], groups: &[(usize, bool)], custom: bool) {
    for workers in [None, Some("1"), Some("2"), Some("4"), Some("8"), Some("16")] {
        mixed_with_workers(messages, groups, custom, workers);
    }
}

fn mixed_with_workers(
    messages: &[Vec<u8>],
    groups: &[(usize, bool)],
    custom: bool,
    workers: Option<&str>,
) {
    let source = messages.concat();
    let m = Mailbox::new(&source);
    let mut cmd = m.split(&["--max-size", "40"]);
    if let Some(n) = workers {
        cmd.args(["--workers", n]);
    }
    let prefix = if custom {
        cmd.args(["--prefix", "box"]);
        "box"
    } else {
        DEFAULT
    };
    #[cfg(unix)]
    cli::permissive_umask(&mut cmd);
    let result = m.invoke(&mut cmd);
    assert!(result.status.success(), "{result:?}");
    assert_eq!(fs::read_dir(&m.destination).unwrap().count(), groups.len());
    let mut start = 0;
    for (index, &(count, large)) in groups.iter().enumerate() {
        let suffix = if large { "_oversized" } else { "" };
        let path = m.destination.join(format!("{prefix}{index}{suffix}.mbox"));
        let bytes = fs::read(&path).unwrap();
        assert_eq!(bytes, messages[start..start + count].concat());
        assert_eq!(bytes.len() > 40, large);
        if large {
            assert_eq!(count, 1);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        start += count;
    }
    assert_eq!(start, messages.len());
    let oversized = groups.iter().filter(|g| g.1).count();
    assert_eq!(
        String::from_utf8(result.stdout).unwrap().trim(),
        format!(
            "messages={} files={} bytes={} oversized={oversized}",
            messages.len(),
            groups.len(),
            source.len()
        )
    );
    let warning = String::from_utf8(result.stderr).unwrap();
    assert!(
        warning.contains("warning") && warning.contains("exceed") && warning.contains("--max-size")
    );
}

#[test]
fn ac_013_to_018_and_020_global_order_and_summary() {
    let single = (1, false);
    let pair = (2, false);
    let large = (1, true);
    for (sizes, groups) in [
        (vec![15, 20, 60, 10, 25], vec![pair, large, pair]),
        (vec![60, 15, 20], vec![large, pair]),
        (vec![15, 20, 60], vec![pair, large]),
        (vec![60, 70, 80], vec![large; 3]),
        (vec![40, 41, 40], vec![single, large, single]),
        (vec![10, 60, 15], vec![single, large, single]),
    ] {
        let messages = sizes.into_iter().map(message).collect::<Vec<_>>();
        for custom in [false, true] {
            mixed(&messages, &groups, custom);
        }
    }
}

#[test]
fn ac_010_019_last_oversized_message_preserves_binary_data() {
    for count in [0, 1, 2, 3] {
        let mut messages = vec![message(40); count];
        messages.push(b"From last\r\n>From escaped\n\xff\0 From inline\nprivate-token".to_vec());
        let mut groups = vec![(1, false); count];
        groups.push((1, true));
        mixed(&messages, &groups, false);
    }
}

#[test]
fn ac_021_oversized_collision_preserves_prior_file() {
    let m = Mailbox::new(&[message(10), PRIVATE.to_vec()].concat());
    fs::create_dir(&m.destination).unwrap();
    let path = m.destination.join("temp_mbox_1_oversized.mbox");
    fs::write(&path, b"old").unwrap();
    m.fails(&mut m.split(&["--max-size", "10"]));
    assert_eq!(fs::read(path).unwrap(), b"old");
    fs::remove_file(m.destination.join("temp_mbox_1_oversized.mbox")).unwrap();
    m.files(DEFAULT, &[message(10)]);
}

#[cfg(unix)]
#[test]
fn ac_021_oversized_write_failure() {
    let m = Mailbox::new(&[message(10), PRIVATE.to_vec()].concat());
    let mut cmd = m.split(&["--max-size", "10"]);
    cli::restrict_file_size(&mut cmd, 12);
    assert!(m.fails(&mut cmd).contains("File too large"));
    m.files(DEFAULT, &[message(10)]);
}

#[test]
fn ac_011_reject_missing_arguments_invalid_limits_and_unsafe_prefixes() {
    let m = Mailbox::new(PRIVATE);
    m.fails(&mut m.raw());
    m.fails(m.raw().arg(&m.source));
    for (option, values) in [
        ("--max-size", ["0", "-1", "abc", "18446744073709551616"]),
        ("--prefix", ["", "../escape", "/absolute", "sub/file"]),
    ] {
        m.fails(&mut m.split(&[option]));
        for value in values {
            m.fails(&mut m.split(&[option, value]));
        }
    }
    assert!(!m.source.with_file_name("escape0.mbox").exists());
}

#[test]
fn ac_011_never_replace_existing_files_links_or_source() {
    let mut m = Mailbox::new(PRIVATE);
    fs::create_dir(&m.destination).unwrap();
    let target = m.destination.join("temp_mbox_0.mbox");
    fs::write(&target, b"old").unwrap();
    m.fails(&mut m.split(&[]));
    assert_eq!(fs::read(&target).unwrap(), b"old");
    fs::remove_file(&target).unwrap();
    #[cfg(unix)]
    {
        let missing = m.source.with_file_name("absent");
        for other in [&m.source, &missing] {
            std::os::unix::fs::symlink(other, &target).unwrap();
            m.fails(&mut m.split(&[]));
            assert_eq!(fs::read_link(&target).unwrap(), *other);
            fs::remove_file(&target).unwrap();
        }
        assert!(!missing.exists());
    }
    fs::rename(&m.source, &target).unwrap();
    m.source = target;
    m.fails(&mut m.split(&[]));
}

#[test]
fn ac_011_late_collision_preserves_both_files() {
    let m = Mailbox::new(&message(20).repeat(3));
    fs::create_dir(&m.destination).unwrap();
    fs::write(m.destination.join("temp_mbox_1.mbox"), b"old").unwrap();
    m.fails(&mut m.split(&["--max-size", "20"]));
    m.files(DEFAULT, &[message(20), b"old".to_vec()]);
}

#[cfg(unix)]
#[test]
fn ac_011_unwritable_destination_fails() {
    let mut m = Mailbox::new(PRIVATE);
    cli::make_unwritable(&mut m);
    m.fails(&mut m.split(&[]));
}

#[cfg(unix)]
#[test]
fn ac_011_late_write_failure_keeps_first_file_and_discloses_no_content() {
    let second = [PRIVATE, &[b'x'; 22]].concat();
    let m = Mailbox::new(&[message(20), second].concat());
    let mut split = m.split(&["--max-size", "40"]);
    cli::restrict_file_size(&mut split, 32);
    assert!(m.fails(&mut split).contains("File too large"));
    m.files(DEFAULT, &[message(20)]);
}

#[cfg(unix)]
#[test]
fn ac_011_output_is_private_even_with_permissive_umask() {
    use std::os::unix::fs::PermissionsExt;
    let m = Mailbox::new(PRIVATE);
    let mut cmd = m.split(&[]);
    cli::permissive_umask(&mut cmd);
    m.succeeds(&mut cmd);
    let file = m.destination.join("temp_mbox_0.mbox");
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
}

#[cfg(unix)]
#[test]
fn ac_011_reject_fifo_without_waiting_for_a_writer() {
    let m = Mailbox::new(PRIVATE);
    cli::create_fifo(&m);
    m.fails(m.raw().args(["fifo", "out"]));
}

#[cfg(unix)]
#[test]
fn ac_021_oversized_name_cannot_replace_link_or_source() {
    let mut m = Mailbox::new(PRIVATE);
    fs::create_dir(&m.destination).unwrap();
    let target = m.destination.join("temp_mbox_0_oversized.mbox");
    let missing = m.source.with_file_name("missing");
    for other in [&m.source, &missing] {
        std::os::unix::fs::symlink(other, &target).unwrap();
        m.fails(&mut m.split(&["--max-size", "1"]));
        assert_eq!(fs::read_link(&target).unwrap(), *other);
        fs::remove_file(&target).unwrap();
    }
    assert!(!missing.exists());
    fs::rename(&m.source, &target).unwrap();
    m.source = target;
    m.fails(&mut m.split(&["--max-size", "1"]));
}

#[test]
fn ac_024_partial_prefixes_and_separator_across_buffer_boundary() {
    let mut first = message(8190);
    first[10..25].copy_from_slice(b"\nF\nFr\nFro\nFrom\n");
    let last = b"From last\nFrom".to_vec();
    expect_split(
        &[first.clone(), last.clone()],
        &["--max-size", "8190"],
        DEFAULT,
        &[first, last],
    );
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires strace"]
fn ac_024_position_queries_are_not_per_message() {
    let mailbox = Mailbox::new(&message(256).repeat(10_000));
    let trace = mailbox.source.with_file_name("trace");
    let mut cmd = std::process::Command::new("strace");
    cmd.args(["-e", "trace=lseek", "-o"])
        .arg(&trace)
        .arg(env!("CARGO_BIN_EXE_mbox-splitter"))
        .arg(&mailbox.source)
        .arg(&mailbox.destination);
    let summary = mailbox.succeeds(&mut cmd);
    assert!(summary.contains("messages=10000 files=1 "));
    let queries = fs::read_to_string(trace)
        .unwrap()
        .matches("SEEK_CUR")
        .count();
    assert!(queries < 10, "{queries} position queries for one output");
}

#[test]
fn ac_023_worker_range_and_help() {
    let m = Mailbox::new(PRIVATE);
    let help = m.succeeds(m.raw().arg("--help"));
    assert!(help.contains("--workers") && help.contains("16"));
    m.fails(&mut m.split(&["--workers"]));
    for n in ["0", "-1", "17", "x", "18446744073709551616"] {
        m.fails(&mut m.split(&["--workers", n]));
    }
    assert!(!m.destination.exists());
    for n in 1..=16 {
        let m = Mailbox::new(&[]);
        assert_eq!(
            m.succeeds(&mut m.split(&["--workers", &n.to_string()]))
                .trim(),
            "messages=0 files=0 bytes=0 oversized=0"
        );
        m.files(DEFAULT, &[]);
    }
}

#[test]
fn ac_026_workers_preserve_binary_boundaries_and_order() {
    for n in ["1", "2", "4", "8", "16"] {
        let mut first = message(8190);
        first[10..25].copy_from_slice(b"\nF\nFr\nFro\nFrom\n");
        let archive = [
            first,
            message(6),
            b"From last\r\n>From escaped\n\xff\0 From inline\nprivate-token".to_vec(),
        ];
        expect_split(
            &archive,
            &["--workers", n, "--max-size", "8190"],
            DEFAULT,
            &[archive[0].clone(), archive[1..].concat()],
        );
        let distinct: Vec<_> = (0..64)
            .map(|i| {
                let mut item = message(32);
                item[6] = b'A' + i;
                item
            })
            .collect();
        expect_split(
            &distinct,
            &["--workers", n, "--max-size", "32"],
            DEFAULT,
            &distinct,
        );
    }
}

#[test]
fn ac_027_concurrent_collisions_keep_complete_outputs() {
    for (size, suffix) in [(32, ""), (64, "_oversized")] {
        let mut item = message(size);
        item[..PRIVATE.len()].copy_from_slice(PRIVATE);
        let m = Mailbox::new(&item.repeat(100));
        fs::create_dir(&m.destination).unwrap();
        let path = m.destination.join(format!("temp_mbox_20{suffix}.mbox"));
        fs::write(&path, b"old").unwrap();
        let error = m.fails(&mut m.split(&["--workers", "4", "--max-size", "32"]));
        assert!(!error.contains("unknown option"));
        assert_eq!(fs::read(&path).unwrap(), b"old");
        let mut count = 0;
        for entry in fs::read_dir(&m.destination).unwrap() {
            let entry = entry.unwrap();
            if entry.path() != path {
                assert!(entry
                    .file_name()
                    .to_str()
                    .unwrap()
                    .ends_with(&format!("{suffix}.mbox")));
                assert_eq!(fs::read(entry.path()).unwrap(), item);
                count += 1;
            }
        }
        assert!(count > 0);
    }
}

#[cfg(unix)]
#[test]
fn ac_027_concurrent_write_failures_do_not_publish_short_files() {
    for size in [32, 64] {
        let m = Mailbox::new(&message(size).repeat(100));
        let mut cmd = m.split(&["--workers", "4", "--max-size", "32"]);
        cli::restrict_file_size(&mut cmd, 16);
        assert!(m.fails(&mut cmd).contains("File too large"));
        m.files(DEFAULT, &[]);
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires strace"]
fn ac_031_copy_does_not_seek_on_scanner_descriptor() {
    for workers in [None, Some("4")] {
        let m = Mailbox::new(&message(250).repeat(100));
        let trace = m.source.with_file_name("io");
        let mut cmd = std::process::Command::new("strace");
        cmd.args(["-f", "-yy", "-e", "trace=read,lseek", "-o"])
            .arg(&trace)
            .arg(env!("CARGO_BIN_EXE_mbox-splitter"))
            .arg(&m.source)
            .arg(&m.destination)
            .args(["--max-size", "2500"]);
        if let Some(n) = workers {
            cmd.args(["--workers", n]);
        }
        m.succeeds(&mut cmd);
        m.files(DEFAULT, &vec![message(250).repeat(10); 10]);
        let log = fs::read_to_string(trace).unwrap();
        let fd = log
            .lines()
            .filter_map(|line| line.split_once("read("))
            .find(|(_, args)| args.contains(m.source.to_str().unwrap()))
            .unwrap()
            .1
            .split(',')
            .next()
            .unwrap();
        assert!(
            !log.contains(&format!("lseek({fd},")),
            "copy moved scanner {fd}"
        );
    }
}

#[cfg(unix)]
#[test]
fn ac_027_existing_links_do_not_redirect_concurrent_publications() {
    for size in [32, 64] {
        let m = Mailbox::new(&message(size).repeat(100));
        fs::create_dir(&m.destination).unwrap();
        let suffix = if size == 32 { "" } else { "_oversized" };
        let link = m.destination.join(format!("temp_mbox_7{suffix}.mbox"));
        let target = m.source.with_file_name("absent");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let error = m.fails(&mut m.split(&["--workers", "4", "--max-size", "32"]));
        assert!(error.contains("File exists"));
        assert_eq!(fs::read_link(link).unwrap(), target);
        assert!(!target.exists());
    }
}
