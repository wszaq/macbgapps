//! The Host adapter: every side effect of the core goes through it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CmdOutput {
    pub status: i32,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
}

/// The status of a query that gave no answer in time, as `timeout(1)` uses it.
pub(crate) const TIMED_OUT: i32 = 124;

pub trait Host {
    /// Runs a program. A program that cannot start gives status 127.
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> CmdOutput;
    /// Runs a program that only reads. On a real Mac it is stopped with status 124 when it
    /// takes too long, so that one source that hangs does not hold up the others.
    fn query(&self, program: &str, args: &[&str]) -> CmdOutput {
        self.run(program, args, None)
    }
    fn home(&self) -> PathBuf;
    fn uid(&self) -> u32;
    /// The root of the system files: `/` on a real Mac. `/Library` is under it.
    fn system_root(&self) -> PathBuf {
        PathBuf::from("/")
    }
}

/// The real Mac.
pub struct RealHost;

/// Long enough to answer the macOS question for the Automation permission.
const QUERY_LIMIT: Duration = Duration::from_secs(30);

/// The dirs that Homebrew uses. An app that starts from Finder or at login has a short PATH
/// without them, so `docker` and `colima` would not be found.
const EXTRA_PATH_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

/// `path` plus the Homebrew dirs that it does not have yet (added at the end).
fn path_with_homebrew(path: Option<&std::ffi::OsStr>) -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = path
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    for extra in EXTRA_PATH_DIRS {
        if !dirs.iter().any(|d| d == Path::new(extra)) {
            dirs.push(PathBuf::from(extra));
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// Runs a program. With a `limit`, a program that takes longer is stopped.
fn run_with_limit(
    program: &str,
    args: &[&str],
    stdin: Option<&str>,
    limit: Option<Duration>,
) -> CmdOutput {
    let failed = |status: i32, text: String| CmdOutput {
        status,
        stdout: String::new(),
        stderr: format!("{program}: {text}"),
    };
    let child = Command::new(program)
        .args(args)
        .env(
            "PATH",
            path_with_homebrew(std::env::var_os("PATH").as_deref()),
        )
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return failed(127, e.to_string()),
    };
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(text.as_bytes());
    }
    let result = match limit {
        None => child.wait_with_output(),
        Some(limit) => {
            let pid = child.id();
            let (done, wait) = mpsc::channel();
            std::thread::spawn(move || done.send(child.wait_with_output()));
            match wait.recv_timeout(limit) {
                Ok(result) => result,
                Err(_) => {
                    // SAFETY: kill has no memory preconditions. The thread above has not
                    // reported the end of this child, so the pid is still its own.
                    unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
                    return failed(TIMED_OUT, format!("no answer in {} s", limit.as_secs()));
                }
            }
        }
    };
    match result {
        Ok(out) => CmdOutput {
            status: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        },
        Err(e) => failed(127, e.to_string()),
    }
}

impl Host for RealHost {
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> CmdOutput {
        run_with_limit(program, args, stdin, None)
    }

    fn query(&self, program: &str, args: &[&str]) -> CmdOutput {
        run_with_limit(program, args, None, Some(QUERY_LIMIT))
    }

    fn home(&self) -> PathBuf {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
    }

    fn uid(&self) -> u32 {
        // SAFETY: getuid has no preconditions and cannot fail.
        unsafe { libc::getuid() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn dirs(path: &std::ffi::OsString) -> Vec<String> {
        std::env::split_paths(path)
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_program_that_hangs_is_stopped_at_the_limit() {
        let start = std::time::Instant::now();
        let out = run_with_limit("sleep", &["20"], None, Some(Duration::from_millis(100)));
        assert_eq!(out.status, TIMED_OUT);
        assert_eq!(out.stderr, "sleep: no answer in 0 s");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_program_that_answers_in_time_keeps_its_output_and_status() {
        let args = ["-c", "echo out; echo err >&2; exit 3"];
        let out = RealHost.query("sh", &args);
        assert_eq!(
            (out.status, out.stdout.as_str(), out.stderr.as_str()),
            (3, "out\n", "err\n")
        );
    }

    #[test]
    fn path_gets_the_homebrew_dirs_once() {
        let short = path_with_homebrew(Some(OsStr::new("/usr/bin:/bin")));
        assert_eq!(
            dirs(&short),
            ["/usr/bin", "/bin", "/opt/homebrew/bin", "/usr/local/bin"]
        );
        let full = path_with_homebrew(Some(OsStr::new("/usr/local/bin:/usr/bin")));
        assert_eq!(
            dirs(&full),
            ["/usr/local/bin", "/usr/bin", "/opt/homebrew/bin"]
        );
        assert_eq!(
            dirs(&path_with_homebrew(None)),
            ["/opt/homebrew/bin", "/usr/local/bin"]
        );
    }
}
