use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::PathBuf,
    process::ExitCode,
};

const HELP: &str = "mbox-splitter <source> <destination> [OPTIONS]
  --max-size N   Maximum bytes per standard file (default 40000000)
  --prefix NAME  Filename prefix (default temp_mbox_)
  --help         Show help
Messages above the limit are saved individually as <prefix><index>_oversized.mbox.";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Options {
    source: PathBuf,
    destination: PathBuf,
    limit: u64,
    prefix: String,
}

fn options() -> Result<Option<Options>> {
    let mut args = env::args_os().skip(1);
    let mut paths = Vec::new();
    let mut limit = 40_000_000;
    let mut prefix = String::from("temp_mbox_");
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help") => return Ok(None),
            Some("--max-size") => {
                limit = args
                    .next()
                    .and_then(|v| v.to_str()?.parse::<u64>().ok())
                    .filter(|n| *n > 0)
                    .ok_or("expected positive --max-size in bytes")?;
            }
            Some("--prefix") => {
                prefix = args
                    .next()
                    .and_then(|s| s.into_string().ok())
                    .ok_or("missing or invalid --prefix")?;
                if prefix.is_empty()
                    || prefix.contains(['/', '\\', ':'])
                    || prefix.starts_with("--")
                {
                    return Err("invalid --prefix".into());
                }
            }
            Some(s) if s.starts_with('-') => return Err("unknown option, see --help".into()),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let [source, destination] = paths
        .try_into()
        .map_err(|_: Vec<PathBuf>| "expected source and destination, see --help")?;
    Ok(Some(Options {
        source,
        destination,
        limit,
        prefix,
    }))
}

fn run() -> Result<()> {
    let Some(mut opts) = options()? else {
        println!("{HELP}");
        return Ok(());
    };
    let mut open = OpenOptions::new();
    open.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.custom_flags(libc::O_NONBLOCK);
    }
    let source = open
        .open(&opts.source)
        .map_err(|e| format!("opening source: {e}"))?;
    if !source.metadata()?.is_file() {
        return Err("expected regular source file".into());
    }
    let mut reader = BufReader::new(source);
    let mut messages = 0;
    let mut oversized = 0u64;
    let mut files = 0;
    let mut group = 0;
    let mut start = 0;
    let mut end = 0;
    let empty = reader.fill_buf()?.is_empty();
    if !empty && !separator(&mut reader)? {
        return Err("invalid MBOX separator at byte 0".into());
    }
    fs::create_dir_all(&opts.destination)?;
    // Pin the chosen directory even if its path is subsequently redirected.
    #[cfg(target_os = "linux")]
    let _directory = {
        use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_PATH)
            .open(&opts.destination)?;
        opts.destination = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
        dir
    };
    if !empty {
        loop {
            let more = next_message(&mut reader)?;
            end = reader.stream_position()? - if more { 5 } else { 0 };
            messages += 1u64;
            if group < start && end - group > opts.limit {
                publish(&opts, &mut reader, files, group, start)?;
                files += 1;
                group = start;
            }
            if end - start > opts.limit {
                publish(&opts, &mut reader, files, start, end)?;
                files += 1;
                oversized += 1;
                group = end;
            }
            if !more {
                break;
            }
            start = end;
        }
        if group < end {
            publish(&opts, &mut reader, files, group, end)?;
            files += 1;
        }
    }
    if oversized > 0 {
        eprintln!(
            "warning: isolated files exceed --max-size ({} bytes)",
            opts.limit
        );
    }
    println!("messages={messages} files={files} bytes={end} oversized={oversized}");
    Ok(())
}

// Consume the separator or leave the first mismatching byte for skip_until.
fn separator(reader: &mut impl BufRead) -> io::Result<bool> {
    for b in b"From " {
        if reader.fill_buf()?.first() != Some(b) {
            return Ok(false);
        }
        reader.consume(1);
    }
    Ok(true)
}

fn next_message(reader: &mut impl BufRead) -> io::Result<bool> {
    while reader.skip_until(b'\n')? != 0 {
        if separator(reader)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn publish(
    opts: &Options,
    reader: &mut BufReader<File>,
    index: u64,
    start: u64,
    end: u64,
) -> Result<()> {
    let suffix = if end - start > opts.limit {
        "_oversized"
    } else {
        ""
    };
    let path = opts
        .destination
        .join(format!("{}{index}{suffix}.mbox", opts.prefix));
    let staging = opts
        .destination
        .join(format!(".mbox-{}-{index}.partial", std::process::id()));
    let mut open = OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(0o600);
    }
    let mut file = open.open(&staging)?;
    let result = (|| -> Result<()> {
        let resume = reader.stream_position()?;
        reader.seek(SeekFrom::Start(start))?;
        if io::copy(&mut reader.by_ref().take(end - start), &mut file)? != end - start {
            return Err("short source read".into());
        }
        reader.seek(SeekFrom::Start(resume))?;
        file.sync_all()?;
        // Atomic no-replace publication, including for dangling symlinks.
        fs::hard_link(&staging, path)?;
        Ok(())
    })();
    let cleanup = fs::remove_file(staging);
    result?;
    cleanup?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mbox-splitter: {e}");
            ExitCode::FAILURE
        }
    }
}
