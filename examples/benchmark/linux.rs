use std::{
    env,
    fs::{self, File},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    path::Path,
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MIB: u64 = 1 << 20;
const BLOCK: usize = 4 << 20;
const MIX: [(usize, u64); 3] = [(512, 4096), (32, 65536), (2, 3 * MIB)];

fn generate(generator: &Path, args: &[&str]) -> Result<()> {
    if !Command::new(generator).args(args).status()?.success() {
        return Err(format!("fixture generation failed for {args:?}").into());
    }
    Ok(())
}

fn generate_mix(generator: &Path) -> Result<()> {
    let mut block = Vec::new();
    for (count, size) in MIX {
        let path = format!("part-{size}");
        generate(
            generator,
            &[
                "--messages",
                &count.to_string(),
                "--message-size",
                &size.to_string(),
                "--output",
                &path,
            ],
        )?;
        File::open(&path)?.read_to_end(&mut block)?;
        fs::remove_file(path)?;
    }
    let mut file = File::create_new("mix.mbox")?;
    for _ in 0..1024 {
        file.write_all(&block)?;
    }
    Ok(())
}

// The oracle only knows the generated sizes. It never parses MBOX data.
fn plan(sizes: impl Iterator<Item = u64>, limit: u64) -> (u64, Vec<u64>) {
    let mut files = Vec::new();
    let mut group = 0;
    let mut messages = 0;
    for size in sizes {
        if group != 0 && group + size > limit {
            files.push(group);
            group = 0;
        }
        group += size;
        messages += 1;
    }
    if group != 0 {
        files.push(group);
    }
    (messages, files)
}

fn prepare(path: &str, bytes: u64, cold: bool) -> Result<(usize, usize)> {
    let mut file = File::open(path)?;
    if file.metadata()?.len() != bytes {
        return Err("wrong fixture length".into());
    }
    file.sync_all()?;
    let fd = file.as_raw_fd();
    if cold {
        // SAFETY: file owns fd for the duration of this call.
        let error = unsafe { libc::posix_fadvise(fd, 0, 0, libc::POSIX_FADV_DONTNEED) };
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error).into());
        }
    } else {
        let mut buf = vec![0; BLOCK];
        while file.read(&mut buf)? != 0 {}
    }

    let len = usize::try_from(bytes)?;
    // SAFETY: sysconf takes a constant and no pointers.
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) })?;
    let mut pages = vec![0u8; len.div_ceil(page)];
    // SAFETY: map a live file privately without dereferencing it. mincore gets
    // one byte per page, and the same mapping is released even on error.
    unsafe {
        let addr = libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ,
            libc::MAP_PRIVATE,
            fd,
            0,
        );
        if addr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error().into());
        }
        let status = libc::mincore(addr, len, pages.as_mut_ptr());
        let error = (status != 0).then(io::Error::last_os_error);
        if libc::munmap(addr, len) != 0 {
            return Err(io::Error::last_os_error().into());
        }
        if let Some(e) = error {
            return Err(e.into());
        }
    }
    Ok((pages.iter().filter(|&&b| b & 1 != 0).count(), pages.len()))
}

fn verify(source: &Path, dir: &Path, files: &[u64], limit: u64) -> Result<()> {
    if fs::read_dir(dir)?.count() != files.len() {
        return Err("unexpected file count".into());
    }
    let mut input = File::open(source)?;
    let mut expected = vec![0; BLOCK];
    let mut actual = vec![0; BLOCK];
    let mut verified = Vec::new();
    for (index, &size) in files.iter().enumerate() {
        let suffix = if size > limit { "_oversized" } else { "" };
        let path = dir.join(format!("temp_mbox_{index}{suffix}.mbox"));
        let mut output = File::open(&path)?;
        if output.metadata()?.len() != size {
            return Err(format!("wrong length for {path:?}").into());
        }
        let mut left = size;
        while left > 0 {
            let n = left.min(BLOCK as u64) as usize;
            input.read_exact(&mut expected[..n])?;
            output.read_exact(&mut actual[..n])?;
            if expected[..n] != actual[..n] {
                return Err(format!("content mismatch in {path:?}").into());
            }
            left -= n as u64;
        }
        verified.push(path);
    }
    if input.read(&mut [0])? != 0 {
        return Err("unconsumed source bytes".into());
    }
    for path in verified {
        fs::remove_file(path)?;
    }
    fs::remove_dir(dir)?;
    Ok(())
}

fn benchmark(
    cli: &Path,
    workers: Option<&std::ffi::OsString>,
    id: &str,
    source: &str,
    limit: u64,
    sizes: impl Iterator<Item = u64>,
) -> Result<()> {
    let (messages, files) = plan(sizes, limit);
    let bytes = files.iter().sum();
    let oversized = files.iter().filter(|&&n| n > limit).count();
    let summary = format!(
        "messages={messages} files={} bytes={bytes} oversized={oversized}",
        files.len()
    );
    if let Some(base) = env::var_os("F004_BASE") {
        let rounds = env::var("F004_ROUNDS")
            .unwrap_or_else(|_| "3".into())
            .parse::<usize>()?;
        for workers in [1, 4, 8] {
            if env::var("F004_CASES")
                .is_ok_and(|list| !list.split(',').any(|v| v == format!("{id}-{workers}")))
            {
                continue;
            }
            let mut states = ["F003", "OFF", "ON"];
            for pass in 0..rounds {
                for state in states {
                    let dir = format!("{id}-{workers}-{pass}-{state}");
                    fs::create_dir(&dir)?;
                    let (resident, pages) = prepare(source, bytes, false)?;
                    let binary = if state == "F003" {
                        Path::new(&base)
                    } else {
                        cli
                    };
                    let result = Command::new("python3")
                        .args(["-c", include_str!("terminal.py"), state])
                        .arg(binary)
                        .args([
                            source,
                            &dir,
                            "--max-size",
                            &limit.to_string(),
                            "--workers",
                            &workers.to_string(),
                        ])
                        .output()?;
                    let metrics = String::from_utf8(result.stderr)?;
                    if !result.status.success()
                        || String::from_utf8(result.stdout)? != format!("{summary}\n")
                    {
                        return Err(format!("{dir}: {metrics}").into());
                    }
                    verify(Path::new(source), Path::new(&dir), &files, limit)?;
                    println!(
                        "{id},{workers},{pass},{state},{resident},{pages},{},OK",
                        metrics.trim()
                    );
                }
                states.rotate_left(1);
            }
        }
        return Ok(());
    }
    for pass in 0..4 {
        let dir = format!("{id}-{pass}");
        fs::create_dir(&dir)?;
        let (resident, pages) = prepare(source, bytes, pass == 0)?;
        println!("{dir} {resident} {pages}");
        let result = Command::new("/usr/bin/time")
            .env("LC_ALL", "C")
            .args(["-v", "-o", &format!("{dir}.time")])
            .arg(cli)
            .args([source, &dir, "--max-size", &limit.to_string()])
            .args(
                workers
                    .into_iter()
                    .flat_map(|n| [std::ffi::OsStr::new("--workers"), n.as_os_str()]),
            )
            .output()?;
        let stdout = String::from_utf8(result.stdout)?;
        println!(
            "{} {}",
            stdout.trim(),
            String::from_utf8_lossy(&result.stderr).trim()
        );
        if !result.status.success() || stdout.trim() != summary {
            return Err(format!("{dir}: status {}, expected {summary}", result.status).into());
        }
        verify(Path::new(source), Path::new(&dir), &files, limit)?;
        println!("OK");
    }
    Ok(())
}

pub fn run() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if !(1..=3).contains(&args.len()) {
        return Err("usage: benchmark NEW_DIRECTORY [CLI [WORKERS]]".into());
    }
    let directory = &args[0];
    let workers = args.get(2);
    let exe = env::current_exe()?;
    let examples = exe.parent().ok_or("missing examples directory")?;
    let generator = examples.join("generate_fixtures");
    let cli = examples
        .parent()
        .ok_or("missing profile directory")?
        .join("mbox-splitter");
    let cli = match args.get(1) {
        Some(path) => fs::canonicalize(path)?,
        None => cli,
    };
    if !generator.is_file() || !cli.is_file() {
        return Err("run cargo build --locked --release --bins --examples first".into());
    }
    fs::create_dir(directory)?;
    env::set_current_dir(directory)?;
    generate(&generator, &["--directory", ".", "--large", "--many"])?;
    for (id, limit) in [("B01", 256 * MIB), ("B02", 64 * MIB)] {
        benchmark(
            &cli,
            workers,
            id,
            "large.mbox",
            limit,
            [128 * MIB; 8].into_iter(),
        )?;
    }
    fs::remove_file("large.mbox")?;
    benchmark(
        &cli,
        workers,
        "B03",
        "many.mbox",
        40_000_000,
        std::iter::repeat_n(256, 4_000_000),
    )?;
    fs::remove_file("many.mbox")?;
    generate_mix(&generator)?;
    let block = MIX
        .into_iter()
        .flat_map(|(count, size)| std::iter::repeat_n(size, count));
    benchmark(
        &cli,
        workers,
        "B04",
        "mix.mbox",
        40_000_000,
        (0..1024).flat_map(|_| block.clone()),
    )?;
    fs::remove_file("mix.mbox")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_limit_and_oversized_messages_keep_their_order() {
        let sizes = [4, 6, 3, 11, 12, 8, 3];
        assert_eq!(plan(sizes.into_iter(), 10), (7, vec![10, 3, 11, 12, 8, 3]));
    }

    #[test]
    fn corruption_preserves_all_outputs_until_verification_succeeds() -> Result<()> {
        let root = env::temp_dir().join(format!("benchmark-test-{}", std::process::id()));
        fs::create_dir(&root)?;
        let source = root.join("source");
        let dir = root.join("out");
        fs::create_dir(&dir)?;
        let first = dir.join("temp_mbox_0.mbox");
        let second = dir.join("temp_mbox_1_oversized.mbox");
        fs::write(&source, b"abcdefg")?;
        fs::write(&first, b"abc")?;
        fs::write(&second, b"defX")?;
        let check = || verify(&source, &dir, &[3, 4], 3);
        assert!(check().is_err());
        assert_eq!(fs::read(first)?, b"abc");
        assert_eq!(fs::read(&second)?, b"defX");
        fs::write(second, b"defg")?;
        check()?;
        assert!(!dir.exists());
        fs::remove_file(source)?;
        fs::remove_dir(root)?;
        Ok(())
    }
}
