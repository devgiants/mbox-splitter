//! F001: exercise only the public CLI and its filesystem effects.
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
    let summary = mailbox.succeeds(&mut mailbox.split(options));
    mailbox.files(prefix, expected);
    assert_eq!(
        summary.trim(),
        format!(
            "messages={} files={} bytes={}",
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

#[test]
fn ac_010_report_the_oversized_message_without_publishing_fragments() {
    for count in [0, 1, 3] {
        let m = Mailbox::new(&[message(20).repeat(count), message(21)].concat());
        let error = m.fails(&mut m.split(&["--max-size", "20"]));
        assert!(error.contains(&format!("message {}", count + 1)) && error.contains("exceeds"));
        if m.destination.exists() {
            let files = fs::read_dir(&m.destination).unwrap().count();
            assert!(files <= count);
            m.files(DEFAULT, &vec![message(20); files]);
        }
    }
}

#[test]
fn ac_010_oversized_last_message_preserves_finalized_output() {
    let m = Mailbox::new(&[message(10), message(10), message(11)].concat());
    m.fails(&mut m.split(&["--max-size", "10"]));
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
