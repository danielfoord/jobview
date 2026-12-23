//! Running other programs.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Runs it to the end, but not for longer than `limit`.
pub fn finish(mut command: Command, limit: Duration) -> Result<Output, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    let mut child = command.spawn().map_err(|e| format!("Can't start {name}: {e}"))?;
    // While it runs, or it would wait for somebody to read.
    fn all(from: Option<impl Read + Send + 'static>) -> JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = from.map(|mut f| f.read_to_end(&mut text));
            text
        })
    }
    let (out, err) = (all(child.stdout.take()), all(child.stderr.take()));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name} didn't answer."));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    Ok(Output { status, stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default() })
}

/// An app doesn't get the PATH of the terminal. This puts `first` and the usual folders in front of what there is.
pub fn add_path(command: &mut Command, first: Option<PathBuf>) {
    let near = first.into_iter().chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Ok(path) = std::env::join_paths(near.chain(std::env::split_paths(&path))) {
        command.env("PATH", path);
    }
}
