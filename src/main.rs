mod copy;
mod pipeline;
mod progress;
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    process::ExitCode,
};

const HELP: &str = "mbox-splitter <source> <destination> [OPTIONS]
  --max-size N   Maximum bytes per standard file (default 40000000)
  --workers N    Total processing threads including scanner (1 to 16, default 1)
  --prefix NAME  Filename prefix (default temp_mbox_)
  --no-progress  Disable progress on stderr
  --help         Show help
Messages above the limit are saved individually as <prefix><index>_oversized.mbox.";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
struct Options {
    source: PathBuf,
    destination: PathBuf,
    limit: u64,
    prefix: String,
    workers: usize,
    progress: bool,
}

fn options() -> Result<Option<Options>> {
    let mut args = env::args_os().skip(1);
    let mut paths = Vec::new();
    let mut limit = 40_000_000;
    let mut workers = 1;
    let mut progress = true;
    let mut prefix = String::from("temp_mbox_");
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--no-progress") => progress = false,
            Some("--help") => return Ok(None),
            Some("--max-size") => {
                limit = args
                    .next()
                    .and_then(|v| v.to_str()?.parse::<u64>().ok())
                    .filter(|n| *n > 0)
                    .ok_or("expected positive --max-size in bytes")?;
            }
            Some("--workers") => {
                workers = args
                    .next()
                    .and_then(|v| v.to_str()?.parse().ok())
                    .filter(|n| (1..=16).contains(n))
                    .ok_or("expected --workers from 1 to 16")?;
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
        workers,
        progress,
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
    let metadata = source.metadata()?;
    if !metadata.is_file() {
        return Err("expected regular source file".into());
    }
    #[cfg(unix)]
    let mut reader = BufReader::new(&source);
    #[cfg(windows)]
    let mut reader = BufReader::new(copy::Positioned(&source, 0));
    let mut messages = 0;
    let mut oversized = 0u64;
    let mut files = 0;
    let mut group = 0;
    let mut start = 0;
    let mut end = 0;
    let mut position = 0;
    let empty = reader.fill_buf()?.is_empty();
    if !empty && !separator(&mut reader, &mut position)? {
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
    progress::track(&opts, metadata.len(), |stats| {
        pipeline::execute(
            opts.workers,
            |submit| {
                if !empty {
                    loop {
                        let more = next_message(&mut reader, &mut position)?;
                        end = position - if more { 5 } else { 0 };
                        messages += 1u64;
                        let flush = group < start && end - group > opts.limit;
                        let isolate = end - start > opts.limit;
                        if let Some(stats) = stats {
                            if !more || flush || isolate || messages % 4096 == 0 {
                                stats.scan(position, messages);
                            }
                        }
                        if flush {
                            submit((files, group, start))?;
                            files += 1;
                            group = start;
                        }
                        if isolate {
                            submit((files, start, end))?;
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
                        submit((files, group, end))?;
                        files += 1;
                    }
                }
                Ok(())
            },
            |(index, start, end)| {
                publish(&opts, &source, index, start, end)?;
                if let Some(stats) = stats {
                    stats.publish(end - start);
                }
                Ok(())
            },
        )
    })?;
    if oversized > 0 {
        let _ = writeln!(
            io::stderr(),
            "warning: isolated files exceed --max-size ({} bytes)",
            opts.limit
        );
    }
    println!("messages={messages} files={files} bytes={end} oversized={oversized}");
    Ok(())
}

// Consume the separator or leave the first mismatching byte for skip_until.
fn separator(reader: &mut impl BufRead, position: &mut u64) -> io::Result<bool> {
    for b in b"From " {
        if reader.fill_buf()?.first() != Some(b) {
            return Ok(false);
        }
        reader.consume(1);
        *position += 1;
    }
    Ok(true)
}

fn next_message(reader: &mut impl BufRead, position: &mut u64) -> io::Result<bool> {
    loop {
        let skipped = reader.skip_until(b'\n')?;
        if skipped == 0 {
            return Ok(false);
        }
        *position += skipped as u64;
        if separator(reader, position)? {
            return Ok(true);
        }
    }
}

fn publish(opts: &Options, source: &File, index: u64, start: u64, end: u64) -> Result<()> {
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
        if copy::range(source, start, end - start, &mut file)? != end - start {
            return Err("short source read".into());
        }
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
            let _ = writeln!(io::stderr(), "mbox-splitter: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_031_redirected_source_path_does_not_change_copy_or_cursor() -> Result<()> {
        use std::io::{Read, Seek, Write};
        let root = env::temp_dir().join(format!("mbox-source-test-{}", std::process::id()));
        fs::create_dir(&root)?;
        let opts = Options {
            source: root.join("input"),
            destination: root.clone(),
            limit: 100,
            prefix: "part".into(),
            workers: 1,
            progress: false,
        };
        let mut original = File::create_new(&opts.source)?;
        original.write_all(b"From original")?;
        drop(original);
        let mut source = File::open(&opts.source)?;
        source.read_exact(&mut [0; 2])?;
        fs::rename(&opts.source, root.join("moved"))?;
        fs::write(&opts.source, b"From replaced")?;
        publish(&opts, &source, 0, 0, 13)?;
        assert_eq!(fs::read(root.join("part0.mbox"))?, b"From original");
        #[cfg(unix)]
        assert_eq!(source.stream_position()?, 2);
        let mut data = [0; 8];
        copy::Positioned(&source, 5).read_exact(&mut data)?;
        assert_eq!(&data, b"original");
        drop(source);
        for name in ["part0.mbox", "input", "moved"] {
            fs::remove_file(root.join(name))?;
        }
        fs::remove_dir(root)?;
        Ok(())
    }
}
