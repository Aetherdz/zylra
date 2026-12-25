use super::*;

/// Probe and version commands print a line or two, but a misbehaving child
/// could emit megabytes before exiting. Keep a bounded prefix in memory while
/// still draining the pipe so the child can never block on a full OS buffer.
pub(super) const MAX_DRAIN_BYTES: usize = 1024 * 1024;

pub(super) fn drain_pipe<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => {
                        let room = MAX_DRAIN_BYTES.saturating_sub(buffer.len());
                        if room > 0 {
                            let keep = read.min(room);
                            buffer.extend_from_slice(&chunk[..keep]);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }
        buffer
    })
}

pub(crate) fn run_with_timeout(
    binary: &Path,
    args: &[String],
    timeout: Duration,
) -> Option<Output> {
    let mut child = hidden_command(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    // Drain both pipes while the child runs. Waiting first deadlocks when a
    // verbose child fills the OS pipe buffer and blocks before it can exit.
    let stdout = drain_pipe(child.stdout.take());
    let stderr = drain_pipe(child.stderr.take());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    // Do not join the pipe readers here: a grandchild that
                    // inherited the pipes could keep them open past the kill.
                    return None;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let stdout = stdout.join().ok()?;
    let stderr = stderr.join().ok()?;
    Some(Output {
        status,
        stdout,
        stderr,
    })
}

pub fn version_of(binary: &Path, args: &[&str]) -> Option<String> {
    let owned: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let output = run_with_timeout(binary, &owned, Duration::from_secs(5))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().find(|line| !line.trim().is_empty())?.trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(180).collect())
}
