use crate::{Options, Result};
use std::{
    io::{self, IsTerminal, Write},
    sync::{
        mpsc::{self, RecvTimeoutError},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const PERIOD: Duration = Duration::from_millis(500);

#[derive(Default, Clone, Copy)]
struct Counts {
    scan: u64,
    messages: u64,
    bytes: u64,
    files: u64,
}

// Copy the snapshot before formatting or touching stderr.
#[derive(Default)]
pub struct Stats(Mutex<Counts>);
impl Stats {
    pub fn scan(&self, bytes: u64, messages: u64) {
        let mut c = self.0.lock().unwrap();
        c.scan = bytes;
        c.messages = messages;
    }
    pub fn publish(&self, bytes: u64) {
        let mut c = self.0.lock().unwrap();
        c.bytes += bytes;
        c.files += 1;
    }
}

struct Frame {
    counts: Counts,
    total: u64,
    status: &'static str,
    percent: f64,
    rate: Option<u64>,
    eta: String,
}
impl Frame {
    fn new(counts: Counts, total: u64, elapsed: Duration, outcome: Option<bool>) -> Self {
        let bytes = counts.bytes;
        let status = match outcome {
            Some(true) => "Complete",
            Some(false) => "Failed",
            None if bytes == total => "Finalizing",
            None => "Running",
        };
        let percent = if bytes == total {
            if total > 0 || outcome == Some(true) {
                100.0
            } else {
                0.0
            }
        } else {
            (bytes as f64 * 100.0 / total as f64).min(99.9)
        };
        let (rate, mut eta) = if bytes == 0 || elapsed.is_zero() {
            (None, "—".into())
        } else {
            let speed = bytes as f64 / elapsed.as_secs_f64();
            (
                Some(speed.round() as u64),
                format!("{:.0} s", ((total - bytes) as f64 / speed).ceil()),
            )
        };
        if outcome == Some(true) {
            eta = "0 s".into();
        }
        Self {
            counts,
            total,
            status,
            percent,
            rate,
            eta,
        }
    }
    fn text(&self) -> String {
        let c = self.counts;
        let rate = self.rate.map_or_else(|| "—".into(), |n| format!("{n} B/s"));
        format!("{} | Scan {}/{} B | Publication {:.1}% {}/{} B | Average throughput {} | Files published {} | Estimated remaining {} | {} messages detected",self.status,c.scan,self.total,self.percent,c.bytes,self.total,rate,c.files,self.eta,c.messages)
    }
}

pub fn track(
    opts: &Options,
    total: u64,
    work: impl FnOnce(Option<&Stats>) -> Result<()>,
) -> Result<()> {
    if !opts.progress {
        return work(None);
    }
    let stats = Stats::default();
    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let data = &stats;
        let start = Instant::now();
        let handle =
            thread::Builder::new()
                .name("progress".into())
                .spawn_scoped(scope, move || {
                    let name: String = opts
                        .source
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .chars()
                        .map(|c| {
                            if c.is_ascii_graphic() || c == ' ' {
                                c
                            } else {
                                '?'
                            }
                        })
                        .collect();
                    let mut display = Display::new();
                    let mut outcome = None;
                    loop {
                        let counts = *data.0.lock().unwrap();
                        let frame = Frame::new(counts, total, start.elapsed(), outcome);
                        if display.draw(&name, opts.workers, &frame).is_err() || outcome.is_some() {
                            break;
                        }
                        outcome = match rx.recv_timeout(PERIOD) {
                            Ok(ok) => Some(ok),
                            Err(RecvTimeoutError::Disconnected) => break,
                            Err(RecvTimeoutError::Timeout) => None,
                        };
                    }
                });
        let Ok(handle) = handle else {
            return work(None);
        };
        let result = work(Some(&stats));
        let _ = tx.send(result.is_ok());
        let _ = handle.join();
        result
    })
}

#[cfg(unix)]
fn width() -> Option<usize> {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: TIOCGWINSZ writes to the supplied winsize.
    if unsafe { libc::ioctl(libc::STDERR_FILENO, libc::TIOCGWINSZ, &mut size) } == 0
        && size.ws_col >= 32
        && size.ws_row >= 14
    {
        Some(usize::from(size.ws_col - 1).min(120))
    } else {
        None
    }
}
#[cfg(not(unix))]
fn width() -> Option<usize> {
    None
}

struct Display {
    width: Option<usize>,
    color: bool,
    rows: usize,
}
impl Display {
    fn new() -> Self {
        let tty = io::stderr().is_terminal()
            && std::env::var("TERM").is_ok_and(|t| !t.is_empty() && t != "dumb");
        Self {
            width: if tty { width() } else { None },
            color: std::env::var_os("NO_COLOR").is_none(),
            rows: 0,
        }
    }
    fn draw(&mut self, name: &str, workers: usize, f: &Frame) -> io::Result<()> {
        let Some(w) = self.width else {
            return writeln!(io::stderr(), "{name} | {} | {workers} workers", f.text());
        };
        let c = f.counts;
        let size = volume(f.total);
        let mut lines = vec![
            columns(&name[..name.len().min(w - size.len() - 1)], &size, w),
            columns("Scan", &format!("{} / {}", volume(c.scan), size), w),
            self.bar(w, c.scan, f, 34),
            columns("Publication", &format!("{:.1}%", f.percent), w),
            self.bar(w, c.bytes, f, 32),
        ];
        let files = c.files.to_string();
        let rate = if let Some(n) = f.rate {
            format!("{}/s", volume(n))
        } else {
            "—".into()
        };
        if w >= 72 {
            let col = w / 3;
            lines.push(format!(
                "{:<col$}{:<col$}{}",
                "Average throughput", "Files published", "Estimated remaining"
            ));
            lines.push(format!("{rate:<col$}{files:<col$}{}", f.eta));
            lines.push(columns(
                &format!("{} messages detected", c.messages),
                &format!("{workers} workers"),
                w,
            ));
        } else {
            lines.extend([
                columns("Average throughput", &rate, w),
                columns("Files published", &files, w),
                columns("Estimated remaining", &f.eta, w),
                format!("{} messages detected", c.messages),
                format!("{workers} workers"),
            ]);
        }
        lines.push(f.status.into());
        let mut buf = String::new();
        if self.rows > 0 {
            buf.push_str(&format!("\x1b[{}A\r", self.rows));
        }
        self.rows = lines.len();
        for line in lines {
            if !line.contains('\x1b') && line.chars().count() > w {
                let split = line[..w].rfind(' ').unwrap_or(w);
                buf.push_str(&line[..split]);
                buf.push_str("\x1b[K\n");
                self.rows += 1;
                buf.push_str(line[split..].trim_start());
            } else {
                buf.push_str(&line);
            }
            buf.push_str("\x1b[K\n");
        }
        io::stderr().write_all(buf.as_bytes())
    }
    fn bar(&self, w: usize, n: u64, f: &Frame, color: u8) -> String {
        let len = w - 2;
        let count = if f.total == 0 {
            if f.status == "Complete" {
                len
            } else {
                0
            }
        } else {
            (n as u128 * len as u128 / f.total as u128) as usize
        };
        let bar = format!("[{}{}]", "=".repeat(count), "-".repeat(len - count));
        if self.color {
            format!("\x1b[{color}m{bar}\x1b[0m")
        } else {
            bar
        }
    }
}
fn columns(left: &str, right: &str, w: usize) -> String {
    format!(
        "{left}{}{right}",
        " ".repeat(w.saturating_sub(left.len() + right.chars().count()).max(1))
    )
}
fn volume(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if v < 1024.0 {
            return if unit == "B" {
                format!("{n} B")
            } else {
                format!("{v:.1} {unit}")
            };
        }
        v /= 1024.0;
    }
    unreachable!()
}
#[cfg(test)]
mod tests {
    impl Stats {
        fn line(&self, total: u64, elapsed: Duration) -> String {
            Frame::new(*self.0.lock().unwrap(), total, elapsed, None).text()
        }
    }
    use super::*;
    #[test]
    fn ac_035_036_out_of_order_and_rates() {
        let stats = Stats::default();
        let elapsed = Duration::from_secs(2);
        stats.scan(100, 2);
        assert!(stats
            .line(100, Duration::ZERO)
            .contains("Estimated remaining —"));
        let (release, wait) = std::sync::mpsc::channel();
        let wait = std::sync::Mutex::new(wait);
        crate::pipeline::execute(
            3,
            |send| {
                send((0, 60))?;
                send((1, 40))
            },
            |(index, size)| {
                if index == 0 {
                    wait.lock().unwrap().recv_timeout(Duration::from_secs(3))?;
                }
                stats.publish(size);
                if index == 1 {
                    let line = stats.line(100, elapsed);
                    release.send(())?;
                    for field in [
                        "Scan 100/100 B",
                        "Publication 40.0%",
                        "Files published 1",
                        "20 B/s",
                        "Estimated remaining 3 s",
                        "2 messages detected",
                    ] {
                        assert!(line.contains(field), "{field}: {line}");
                    }
                }
                Ok(())
            },
        )
        .unwrap();
        let line = stats.line(100, elapsed);
        assert!(
            line.contains("Finalizing")
                && line.contains("Files published 2")
                && !line.contains("Complete")
        );
    }
}
