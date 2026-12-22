//! Runs an external program with a deadline, without deadlocking on full pipes.

use std::io::{self, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    NotFound,
    TimedOut,
    Failed,
}

pub(crate) struct Output {
    pub stdout: String,
    pub stderr: String,
}

/// `input` goes to stdin. The child leads its own process group, so a timeout also kills what it started.
pub(crate) fn run(mut command: Command, input: &str, timeout: Duration) -> Result<Output, Failure> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);

    let deadline = Instant::now() + timeout;
    let mut child = spawn(&mut command)?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let input = input.to_owned();
    // A child that exits without reading breaks the pipe; its exit status reports that.
    thread::spawn(move || stdin.write_all(input.as_bytes()));
    let stdout = Capture::start(child.stdout.take().expect("stdout is piped"));
    let stderr = Capture::start(child.stderr.take().expect("stderr is piped"));

    let status = wait(&mut child, deadline)?;
    if !status.success() {
        return Err(Failure::Failed);
    }
    Ok(Output {
        stdout: stdout.finish(deadline),
        stderr: stderr.finish(deadline),
    })
}

fn spawn(command: &mut Command) -> Result<Child, Failure> {
    let mut attempts = 0;
    loop {
        match command.spawn() {
            Ok(child) => return Ok(child),
            // Another thread forked while the executable was still open for writing.
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy && attempts < 50 => {
                attempts += 1;
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Failure::NotFound),
            Err(_) => return Err(Failure::Failed),
        }
    }
}

fn wait(child: &mut Child, deadline: Instant) -> Result<ExitStatus, Failure> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            outcome => {
                kill(child);
                return Err(if outcome.is_ok() { Failure::TimedOut } else { Failure::Failed });
            }
        }
    }
}

fn kill(child: &mut Child) {
    // The group first, while the unreaped child still reserves its id.
    #[cfg(unix)]
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

struct Capture {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: Receiver<()>,
}

impl Capture {
    fn start(mut pipe: impl Read + Send + 'static) -> Self {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let (sender, done) = mpsc::channel();
        let sink = Arc::clone(&bytes);
        thread::spawn(move || {
            let mut chunk = [0; 8192];
            while let Ok(read @ 1..) = pipe.read(&mut chunk) {
                let mut sink = sink.lock().expect("no panic while holding the lock");
                let room = OUTPUT_LIMIT.saturating_sub(sink.len());
                sink.extend_from_slice(&chunk[..read.min(room)]);
            }
            let _ = sender.send(());
        });
        Self { bytes, done }
    }

    /// What arrived by the deadline. A background process of the child may keep the pipe open forever.
    fn finish(self, deadline: Instant) -> String {
        let left = deadline.saturating_duration_since(Instant::now()).min(Duration::from_secs(2));
        let _ = self.done.recv_timeout(left);
        let bytes = self.bytes.lock().expect("no panic while holding the lock");
        String::from_utf8_lossy(&bytes).into_owned()
    }
}
