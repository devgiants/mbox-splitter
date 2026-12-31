use crate::common::Workspace;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

pub struct Mailbox {
    workspace: Workspace,
    pub source: PathBuf,
    pub destination: PathBuf,
}

impl Mailbox {
    pub fn new(bytes: &[u8]) -> Self {
        let workspace = Workspace::new();
        let source = workspace.0.join("source");
        fs::write(&source, bytes).unwrap();
        let destination = workspace.0.join("out");
        Self {
            workspace,
            source,
            destination,
        }
    }

    pub fn raw(&self) -> Command {
        self.workspace.cli()
    }

    pub fn split(&self, options: &[&str]) -> Command {
        let mut cmd = self.raw();
        cmd.arg(&self.source).arg(&self.destination).args(options);
        cmd
    }

    pub fn invoke(&self, cmd: &mut Command) -> Output {
        let before = fs::read(&self.source).unwrap();
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("CLI timed out: {cmd:?}");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let output = child.wait_with_output().unwrap();
        assert_eq!(fs::read(&self.source).unwrap(), before, "source changed");
        assert!(
            !String::from_utf8_lossy(&[output.stdout.as_slice(), &output.stderr].concat())
                .contains("private-token")
        );
        output
    }

    pub fn succeeds(&self, cmd: &mut Command) -> String {
        let output = self.invoke(cmd);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn fails(&self, cmd: &mut Command) -> String {
        let output = self.invoke(cmd);
        assert!(matches!(output.status.code(), Some(1..)), "{output:?}");
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(
            !error.trim().is_empty() && !error.contains("panicked"),
            "{error}"
        );
        error
    }

    pub fn files(&self, prefix: &str, expected: &[Vec<u8>]) {
        assert_eq!(
            fs::read_dir(&self.destination).unwrap().count(),
            expected.len()
        );
        for (i, bytes) in expected.iter().enumerate() {
            let file = self.destination.join(format!("{prefix}{i}.mbox"));
            assert_eq!(fs::read(file).unwrap(), *bytes, "output {i}");
        }
    }
}

#[cfg(unix)]
pub fn restrict_file_size(cmd: &mut Command, bytes: libc::rlim_t) {
    use std::os::unix::process::CommandExt;
    // Only change the child. No allocation or locks between fork and exec.
    unsafe {
        cmd.pre_exec(move || {
            let limit = libc::rlimit {
                rlim_cur: bytes,
                rlim_max: bytes,
            };
            if libc::signal(libc::SIGXFSZ, libc::SIG_IGN) == libc::SIG_ERR
                || libc::setrlimit(libc::RLIMIT_FSIZE, &limit) != 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(unix)]
pub fn make_unwritable(m: &mut Mailbox) {
    use std::os::unix::fs::PermissionsExt;
    if unsafe { libc::geteuid() } == 0 {
        m.destination = "/proc".into();
    } else {
        fs::create_dir(&m.destination).unwrap();
        fs::set_permissions(&m.destination, fs::Permissions::from_mode(0o500)).unwrap();
    }
}
#[cfg(unix)]
pub fn permissive_umask(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // Change only the child process before exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::umask(0);
            Ok(())
        });
    }
}
#[cfg(unix)]
pub fn create_fifo(m: &Mailbox) {
    let fifo = std::ffi::CString::new(
        m.source
            .with_file_name("fifo")
            .as_os_str()
            .as_encoded_bytes(),
    )
    .unwrap();
    // The path is NUL-terminated and valid throughout the call.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
}
