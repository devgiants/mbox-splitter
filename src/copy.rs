//! Copy a bounded source range without disturbing the scanner.
use std::{
    fs::File,
    io::{self, Read},
};

pub fn range(source: &File, start: u64, len: u64, output: &mut File) -> io::Result<u64> {
    #[cfg(target_os = "linux")]
    {
        use std::{
            io::{Seek, SeekFrom},
            os::fd::AsRawFd,
        };
        // Reopening the pinned descriptor creates an independent open file
        // description. try_clone would share its offset with the scanner.
        if let Ok(mut input) = File::open(format!("/proc/self/fd/{}", source.as_raw_fd())) {
            input.seek(SeekFrom::Start(start))?;
            return io::copy(&mut input.take(len), output);
        }
    }
    io::copy(&mut Positioned(source, start).take(len), output)
}

// Fallback for files that cannot be reopened and for non-Linux platforms.
pub struct Positioned<'a>(pub &'a File, pub u64);

impl Read for Positioned<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(self.0, buf, self.1)?;
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(self.0, buf, self.1)?;
        self.1 += n as u64;
        Ok(n)
    }
}
