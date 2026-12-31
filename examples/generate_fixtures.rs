//! Generate synthetic MBOX test data without depending on the splitter.

use std::{
    env,
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

const MIB: u64 = 1024 * 1024;
const HELP: &str = "\
Usage: cargo run --release --example generate_fixtures -- [OPTIONS]

  --directory PATH      Destination for predefined fixtures (default: target/manual-fixtures)
  --small               Generate the seven small fixtures (default)
  --large               Generate a 1 GiB archive, eight 128 MiB messages
  --many                Generate four million 256-byte messages
  --messages N          Number of messages for a custom archive
  --message-size N      Exact message size in bytes for a custom archive
  --output PATH         Output path for a custom archive
  --help, -h            Display this help

Existing files are never overwritten.
";

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn header(index: u64, eol: &str) -> Vec<u8> {
    [
        format!("From sender{index}@example.test Sat Jan  1 00:00:00 2022"),
        format!("From: sender{index}@example.test"),
        "To: recipient@example.test".to_owned(),
        format!("Subject: Test message {index}"),
        String::new(),
        String::new(),
    ]
    .join(eol)
    .into_bytes()
}

fn write_message<W: Write>(
    writer: &mut W,
    index: u64,
    size: u64,
    eol: &str,
    extra: &[u8],
    final_eol: bool,
) -> io::Result<()> {
    let start = header(index, eol);
    let end = if final_eol {
        eol.repeat(2)
    } else {
        String::new()
    };
    let overhead = (start.len() + extra.len() + end.len()) as u64;
    let mut remaining = size.checked_sub(overhead).ok_or_else(|| {
        invalid(format!(
            "Message {index} requires at least {overhead} bytes"
        ))
    })?;

    writer.write_all(&start)?;
    writer.write_all(extra)?;
    let fill = [b'A' + (index % 26) as u8; 64 * 1024];
    while remaining > 0 {
        let count = remaining.min(fill.len() as u64) as usize;
        writer.write_all(&fill[..count])?;
        remaining -= count as u64;
    }
    writer.write_all(end.as_bytes())
}

fn output(path: &Path) -> io::Result<BufWriter<File>> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;
    Ok(BufWriter::new(file))
}

fn write_sequence(path: &Path, sizes: &[u64]) -> io::Result<()> {
    let mut writer = output(path)?;
    for (index, size) in sizes.iter().enumerate() {
        write_message(&mut writer, index as u64 + 1, *size, "\n", b"", true)?;
    }
    writer.flush()
}

fn write_small(directory: &Path) -> io::Result<()> {
    write_sequence(&directory.join("nominal.mbox"), &[1500, 2000, 1000, 2500])?;
    write_sequence(&directory.join("exact-limit.mbox"), &[1500, 2500, 1000])?;
    write_sequence(&directory.join("single.mbox"), &[1024])?;
    write_sequence(&directory.join("oversized.mbox"), &[1500, 2500, 1000, 5000])?;
    output(&directory.join("empty.mbox"))?.flush()?;
    let mut malformed = output(&directory.join("invalid.mbox"))?;
    malformed.write_all(b"Not an MBOX\n")?;
    malformed.flush()?;

    let mut tricky = output(&directory.join("tricky.mbox"))?;
    write_message(
        &mut tricky,
        1,
        1024,
        "\n",
        b">From escaped body line\nText From here\n",
        true,
    )?;
    write_message(
        &mut tricky,
        2,
        1024,
        "\r\n",
        b"Non-UTF8: \xff\x80\r\n",
        true,
    )?;
    write_message(&mut tricky, 3, 1024, "\n", b"", false)?;
    tricky.flush()
}

fn write_large(directory: &Path) -> io::Result<()> {
    let mut writer = output(&directory.join("large.mbox"))?;
    for index in 1..=8 {
        write_message(&mut writer, index, 128 * MIB, "\n", b"", true)?;
    }
    writer.flush()
}

fn write_many(directory: &Path) -> io::Result<()> {
    let mut sample = Vec::new();
    write_message(&mut sample, 1, 256, "\n", b"", true)?;
    let batch = sample.repeat(10_000);
    let mut writer = output(&directory.join("many.mbox"))?;
    for _ in 0..400 {
        writer.write_all(&batch)?;
    }
    writer.flush()
}

fn write_custom(path: &Path, count: u64, size: u64) -> io::Result<()> {
    if count == 0 || size == 0 {
        return Err(invalid("Message count and size must be positive"));
    }
    // The decimal index in the last header is at least as long as all earlier ones.
    let minimum = header(count, "\n").len() as u64 + 2;
    if size < minimum {
        return Err(invalid(format!(
            "Message size must be at least {minimum} bytes"
        )));
    }
    count
        .checked_mul(size)
        .ok_or_else(|| invalid("Total size overflow"))?;
    let mut writer = output(path)?;
    for index in 1..=count {
        write_message(&mut writer, index, size, "\n", b"", true)?;
    }
    writer.flush()
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let mut directory = PathBuf::from("target/manual-fixtures");
    let (mut small, mut large, mut many) = (false, false, false);
    let (mut count, mut size, mut path) = (None, None, None);
    let mut directory_set = false;

    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| invalid(format!("Missing value for {arg}")))
        };
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{HELP}");
                return Ok(());
            }
            "--directory" => {
                directory = PathBuf::from(value()?);
                directory_set = true;
            }
            "--small" => small = true,
            "--large" => large = true,
            "--many" => many = true,
            "--messages" => count = Some(value()?.parse::<u64>()?),
            "--message-size" => size = Some(value()?.parse::<u64>()?),
            "--output" => path = Some(PathBuf::from(value()?)),
            _ => return Err(invalid(format!("Unknown option: {arg}")).into()),
        }
    }

    if count.is_some() || size.is_some() || path.is_some() {
        if small || large || many || directory_set {
            return Err(invalid(
                "Custom options cannot be combined with predefined fixture options",
            )
            .into());
        }
        let count = count.ok_or_else(|| invalid("--messages is required"))?;
        let size = size.ok_or_else(|| invalid("--message-size is required"))?;
        let path = path.ok_or_else(|| invalid("--output is required"))?;
        write_custom(&path, count, size)?;
        println!("Generated {}", path.display());
        return Ok(());
    }

    if !small && !large && !many {
        small = true;
    }
    if small {
        write_small(&directory)?;
    }
    if large {
        write_large(&directory)?;
    }
    if many {
        write_many(&directory)?;
    }
    println!("Fixtures written to {}", directory.display());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
