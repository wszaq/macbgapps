//! The Host adapter: every side effect of the core goes through it.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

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

/// One command that a `FixtureHost` answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Call {
    /// Program and args joined by single spaces, e.g. `launchctl list`.
    pub command: String,
    pub stdin: Option<String>,
}

/// A recorded answer: one output, or a sequence (the last one repeats).
#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    One(CmdOutput),
    Seq(Vec<CmdOutput>),
}

#[derive(Deserialize)]
struct Fixture {
    uid: u32,
    commands: HashMap<String, Answer>,
}

/// A test Host. It reads `<dir>/commands.json` (keys are `program arg1 arg2`;
/// `$HOME` in a key stands for the temp HOME) and copies `<dir>/home` into a fresh temp HOME
/// and `<dir>/root` into a fresh system root (for `/Library`). It records each call in order.
/// A command with no recording gives status 127.
pub struct FixtureHost {
    fixture: Fixture,
    home: tempfile::TempDir,
    root: tempfile::TempDir,
    calls: Mutex<Vec<Call>>,
    calls_log: Option<PathBuf>,
}

impl FixtureHost {
    pub fn new(dir: &Path) -> std::io::Result<FixtureHost> {
        let text = std::fs::read_to_string(dir.join("commands.json"))?;
        let mut fixture: Fixture = serde_json::from_str(&text)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let home = tempfile::tempdir()?;
        let home_text = home.path().to_string_lossy().into_owned();
        fixture.commands = fixture
            .commands
            .into_iter()
            .map(|(key, answer)| (key.replace("$HOME", &home_text), answer))
            .collect();
        let src = dir.join("home");
        if src.is_dir() {
            copy_dir(&src, home.path())?;
        }
        let root = tempfile::tempdir()?;
        let src = dir.join("root");
        if src.is_dir() {
            copy_dir(&src, root.path())?;
        }
        Ok(FixtureHost {
            fixture,
            home,
            root,
            calls: Mutex::new(Vec::new()),
            calls_log: None,
        })
    }

    /// Also appends each call as a JSON line (`{"command":..,"stdin":..}`) to
    /// this file, so a test can read the calls of a CLI process.
    pub fn log_calls_to(mut self, path: PathBuf) -> FixtureHost {
        self.calls_log = Some(path);
        self
    }

    /// The commands run so far, in order.
    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
}

impl Host for FixtureHost {
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> CmdOutput {
        let command = std::iter::once(program)
            .chain(args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        let mut calls = self.calls.lock().unwrap();
        let seen = calls.iter().filter(|c| c.command == command).count();
        let call = Call {
            command: command.clone(),
            stdin: stdin.map(str::to_string),
        };
        if let Some(path) = &self.calls_log {
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "{}", serde_json::to_string(&call).unwrap());
            }
        }
        calls.push(call);
        match self.fixture.commands.get(&command) {
            Some(Answer::One(out)) => out.clone(),
            Some(Answer::Seq(outs)) if !outs.is_empty() => outs[seen.min(outs.len() - 1)].clone(),
            _ => CmdOutput {
                status: 127,
                stdout: String::new(),
                stderr: format!("fixture: no recording for `{command}`"),
            },
        }
    }

    fn home(&self) -> PathBuf {
        self.home.path().to_path_buf()
    }

    fn uid(&self) -> u32 {
        self.fixture.uid
    }

    fn system_root(&self) -> PathBuf {
        self.root.path().to_path_buf()
    }
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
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
