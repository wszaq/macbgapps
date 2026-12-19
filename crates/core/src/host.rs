//! The Host adapter: every side effect of the core goes through it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CmdOutput {
    pub status: i32,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
}

pub trait Host {
    /// Runs a program. A program that cannot start gives status 127.
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> CmdOutput;
    fn home(&self) -> PathBuf;
    fn uid(&self) -> u32;
    /// The root of the system files: `/` on a real Mac. `/Library` is under it.
    fn system_root(&self) -> PathBuf {
        PathBuf::from("/")
    }
}

/// The real Mac.
pub struct RealHost;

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

impl Host for RealHost {
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> CmdOutput {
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
            Err(e) => {
                return CmdOutput {
                    status: 127,
                    stdout: String::new(),
                    stderr: format!("{program}: {e}"),
                }
            }
        };
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            let _ = pipe.write_all(text.as_bytes());
        }
        match child.wait_with_output() {
            Ok(out) => CmdOutput {
                status: out.status.code().unwrap_or(-1),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            },
            Err(e) => CmdOutput {
                status: 127,
                stdout: String::new(),
                stderr: format!("{program}: {e}"),
            },
        }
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
