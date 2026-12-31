//! Sequential black-box benchmark. See docs/benchmarks/F002.md.

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    linux::run()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("This benchmark requires Linux and GNU time.");
    std::process::ExitCode::FAILURE
}
