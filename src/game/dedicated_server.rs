//! Running the AMS2 Dedicated Server: starting it, stopping it, and keeping what it prints.
//!
//! - **Start** runs `DedicatedServerCmd.exe --config <server_settings/server.cfg>` from the
//!   install folder (its `lua` and `web_files` are found relative to it), in a process group of
//!   its own, with its output piped to the app. Its stdin is a pipe the app holds open and never
//!   writes, so the server's console input sees neither keys nor an end of file.
//! - **Stop** asks first — a Ctrl-Break to that process group, which the server handles by
//!   shutting down properly (it saves its addon data and leaves Steam) — and kills it only if it
//!   has not gone within the grace period.
//! - **The app owns it.** On Windows every server it starts is put in a job object that kills
//!   what is in it when the job's last handle closes — so however the app ends, the server ends
//!   with it, and the app never loses track of a server still holding the ports.
//!
//! What the server prints is kept (the last [`LOG_LINES`] lines) for the Server tab, and written
//! to a log file. A few lines matter to the app: `Server startup finished` (it is up), and
//! `Failed to read server config, using the defaults` — which means a server running **without
//! the password**, so the app stops it at once.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::server_setups::EXE;

/// How much of the server's output is kept in memory for the Server tab.
pub const LOG_LINES: usize = 1000;

/// How long a server asked to stop gets before it is killed.
pub const STOP_GRACE: Duration = Duration::from_secs(10);

/// What the app writes into the log itself, so its own lines read apart from the server's.
const APP_PREFIX: &str = "[AMS2 Career]";

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct LogLine {
    pub seq: u64,
    pub text: String,
}

/// What the server's output has said so far in the current run.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Marks {
    /// `Server startup finished` — it is up and registered with Steam.
    pub started: bool,
    pub startup_failed: bool,
    /// The config would not parse and the server fell back to its defaults.
    pub config_rejected: bool,
    /// Lost its Steam connection and has not got it back yet.
    pub steam_lost: bool,
}

/// Updates `marks` from one line of output. Answers whether the line is the one that means the
/// server must be stopped: its config was not read.
pub fn classify(line: &str, marks: &mut Marks) -> bool {
    if line.contains("Server startup finished") {
        marks.started = true;
        marks.steam_lost = false;
    } else if line.contains("Dedicated Server startup failed") {
        marks.startup_failed = true;
    } else if line.contains("Disconnected from Steam") {
        marks.steam_lost = true;
    } else if line.contains("Connection to Steam established") {
        marks.steam_lost = false;
    } else if line.contains("Failed to read server config") {
        let first = !marks.config_rejected;
        marks.config_rejected = true;
        return first;
    }
    false
}

/// Why the last server ended.
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ExitWhy {
    /// Stopped from the app, and it shut down when asked.
    Stopped,
    /// Stopped from the app, and killed because it did not go in time.
    Killed,
    /// Stopped by the app because it was running without its config.
    ConfigRejected,
    /// Nobody asked — it crashed, failed to start, or was closed outside the app.
    ByItself,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Exit {
    pub setup: String,
    pub code: Option<i32>,
    pub why: ExitWhy,
    pub at: u64,
}

/// The server that is running.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// Counts up across starts, so output from an earlier run is never taken for this one's.
    pub id: u64,
    pub pid: u32,
    /// The setup it was started with.
    pub setup: String,
    /// The `server.cfg` it was started with — what "restart to apply" is measured against.
    pub cfg: String,
    pub started_at: u64,
    pub http_api_port: u16,
}

pub struct Launch {
    pub exe: PathBuf,
    pub cwd: PathBuf,
    pub args: Vec<OsString>,
    /// Where to write its output too. `None` keeps it in memory only.
    pub log_file: Option<PathBuf>,
    pub setup: String,
    pub cfg: String,
    pub http_api_port: u16,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub run: Option<Run>,
    pub stopping: bool,
    /// For the run in progress; default when nothing runs.
    pub marks: Marks,
    pub last_exit: Option<Exit>,
}

struct Inner {
    child: Option<Child>,
    run: Option<Run>,
    stopping: bool,
    /// Why the server is going, when the app is the one ending it.
    ending: Option<ExitWhy>,
    last_exit: Option<Exit>,
    runs: u64,
    /// The running server's log file, for the app's own lines about it.
    log_file: Option<LogFile>,
    #[cfg(windows)]
    job: Option<job::Job>,
}

type LogFile = Arc<Mutex<std::fs::File>>;

struct Output {
    lines: VecDeque<LogLine>,
    next: u64,
    marks: Marks,
    /// The run `marks` describe.
    run: u64,
}

impl Output {
    fn push(&mut self, text: String) {
        if self.lines.len() >= LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(LogLine {
            seq: self.next,
            text,
        });
        self.next += 1;
    }
}

/// The one dedicated server the app runs. Cheap to share; every method locks briefly.
pub struct Supervisor {
    inner: Arc<Mutex<Inner>>,
    output: Arc<Mutex<Output>>,
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl Supervisor {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                child: None,
                run: None,
                stopping: false,
                ending: None,
                last_exit: None,
                runs: 0,
                log_file: None,
                #[cfg(windows)]
                job: None,
            })),
            output: Arc::new(Mutex::new(Output {
                lines: VecDeque::new(),
                next: 0,
                marks: Marks::default(),
                run: 0,
            })),
        }
    }

    /// Starts the server. Refused while one is already running.
    pub fn start(&self, launch: Launch) -> Result<Run, String> {
        let mut inner = self.inner.lock().unwrap();
        self.reap(&mut inner);
        if inner.child.is_some() {
            return Err("The server is already running.".into());
        }

        let mut cmd = Command::new(&launch.exe);
        cmd.args(&launch.args)
            .current_dir(&launch.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Its own process group, so a Ctrl-Break can be sent to it alone.
            cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("The server could not be started: {e}"))?;

        inner.runs += 1;
        let run = Run {
            id: inner.runs,
            pid: child.id(),
            setup: launch.setup.clone(),
            cfg: launch.cfg,
            started_at: now(),
            http_api_port: launch.http_api_port,
        };

        let file: Option<LogFile> = launch
            .log_file
            .as_deref()
            .and_then(|p| std::fs::File::create(p).ok())
            .map(|f| Arc::new(Mutex::new(f)));
        {
            let mut out = self.output.lock().unwrap();
            out.marks = Marks::default();
            out.run = run.id;
        }
        self.note(
            file.as_ref(),
            format!(
                "{APP_PREFIX} Starting the setup \u{201c}{}\u{201d} (process {}).",
                launch.setup, run.pid
            ),
        );

        #[cfg(windows)]
        {
            if inner.job.is_none() {
                inner.job = job::Job::kill_on_close();
            }
            let tied = inner.job.as_ref().is_some_and(|j| j.assign(&child));
            if !tied {
                self.note(
                    file.as_ref(),
                    format!(
                        "{APP_PREFIX} Could not tie the server to the app: it will keep running \
                         if the app is closed without stopping it."
                    ),
                );
            }
        }

        let weak = Arc::downgrade(&self.inner);
        if let Some(stdout) = child.stdout.take() {
            read_output(stdout, run.id, self.output.clone(), weak.clone(), file.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            read_output(stderr, run.id, self.output.clone(), weak, file.clone());
        }

        inner.log_file = file;
        inner.child = Some(child);
        inner.run = Some(run.clone());
        inner.stopping = false;
        inner.ending = None;
        Ok(run)
    }

    /// Stops the server: asks, waits up to `grace`, then kills. Answers whether one was running.
    /// Never holds the lock while waiting, so status can be read meanwhile.
    pub fn stop(&self, grace: Duration) -> bool {
        let pid = {
            let mut inner = self.inner.lock().unwrap();
            self.reap(&mut inner);
            let Some(child) = inner.child.as_ref() else {
                return false;
            };
            let pid = child.id();
            inner.stopping = true;
            inner.ending = Some(ExitWhy::Stopped);
            pid
        };
        let asked = ask_to_stop(pid);
        let deadline = Instant::now() + if asked { grace } else { Duration::ZERO };
        loop {
            {
                let mut inner = self.inner.lock().unwrap();
                self.reap(&mut inner);
                if inner.child.is_none() {
                    return true;
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let mut inner = self.inner.lock().unwrap();
        if inner.child.is_some() {
            inner.ending = Some(ExitWhy::Killed);
        }
        if let Some(child) = inner.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.reap(&mut inner);
        true
    }

    /// The server as it stands, noticing first if it has ended.
    pub fn snapshot(&self) -> Snapshot {
        let mut inner = self.inner.lock().unwrap();
        self.reap(&mut inner);
        let marks = {
            let out = self.output.lock().unwrap();
            match &inner.run {
                Some(run) if out.run == run.id => out.marks,
                _ => Marks::default(),
            }
        };
        Snapshot {
            run: inner.run.clone(),
            stopping: inner.stopping,
            marks,
            last_exit: inner.last_exit.clone(),
        }
    }

    /// The kept output from sequence number `since` on, and the number to ask from next time.
    pub fn log_since(&self, since: u64) -> (Vec<LogLine>, u64) {
        let out = self.output.lock().unwrap();
        let lines = out
            .lines
            .iter()
            .filter(|l| l.seq >= since)
            .cloned()
            .collect();
        (lines, out.next)
    }

    /// Records the server's end, if it has ended.
    fn reap(&self, inner: &mut Inner) {
        let Some(child) = inner.child.as_mut() else {
            return;
        };
        let Ok(Some(status)) = child.try_wait() else {
            return;
        };
        let why = inner.ending.take().unwrap_or(ExitWhy::ByItself);
        let setup = inner.run.as_ref().map(|r| r.setup.clone()).unwrap_or_default();
        let code = status.code();
        inner.last_exit = Some(Exit {
            setup,
            code,
            why,
            at: now(),
        });
        inner.child = None;
        inner.run = None;
        inner.stopping = false;
        let code = code.map(|c| c.to_string()).unwrap_or_else(|| "none".into());
        let how = match why {
            ExitWhy::Stopped => "stopped when asked",
            ExitWhy::Killed => "ended: it did not stop when asked",
            ExitWhy::ConfigRejected => "ended: it could not read its config",
            ExitWhy::ByItself => "ended by itself",
        };
        let file = inner.log_file.take();
        self.note(
            file.as_ref(),
            format!("{APP_PREFIX} The server has {how} (exit code {code})."),
        );
    }

    /// One line of the app's own, in the kept output and in the run's log file.
    fn note(&self, file: Option<&LogFile>, line: String) {
        if let Some(f) = file {
            let _ = writeln!(f.lock().unwrap(), "{line}");
        }
        self.output.lock().unwrap().push(line);
    }
}

/// Copies one of the server's output pipes into the kept log and the log file, line by line,
/// until the pipe closes. Stops the server if it says its config was not read.
fn read_output<R: Read + Send + 'static>(
    pipe: R,
    run: u64,
    output: Arc<Mutex<Output>>,
    inner: Weak<Mutex<Inner>>,
    file: Option<Arc<Mutex<std::fs::File>>>,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let text = String::from_utf8_lossy(&buf)
                .trim_end_matches(['\r', '\n'])
                .to_string();
            if let Some(f) = &file {
                let _ = writeln!(f.lock().unwrap(), "{text}");
            }
            let rejected = {
                let mut out = output.lock().unwrap();
                let rejected = out.run == run && classify(&text, &mut out.marks);
                out.push(text);
                if rejected {
                    out.push(format!(
                        "{APP_PREFIX} The server could not read its config and is running on its \
                         defaults — without the password. Stopping it."
                    ));
                }
                rejected
            };
            if rejected {
                if let Some(inner) = inner.upgrade() {
                    let mut inner = inner.lock().unwrap();
                    if inner.run.as_ref().is_some_and(|r| r.id == run) {
                        inner.ending = Some(ExitWhy::ConfigRejected);
                        if let Some(child) = inner.child.as_mut() {
                            let _ = child.kill();
                        }
                    }
                }
            }
        }
    });
}

/// Sends the server's process group a Ctrl-Break. Answers whether it was sent.
#[cfg(windows)]
fn ask_to_stop(pid: u32) -> bool {
    use windows_sys::Win32::System::Console::{GenerateConsoleCtrlEvent, CTRL_BREAK_EVENT};
    // Group 0 would be every process on this console, the app included. The server is started
    // as the leader of a group of its own, so its pid names that group and nothing else.
    if pid == 0 {
        return false;
    }
    // SAFETY: plain FFI call with no pointers.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) != 0 }
}

#[cfg(not(windows))]
fn ask_to_stop(_pid: u32) -> bool {
    false
}

#[cfg(windows)]
mod job {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// A job object that kills every process in it when its handle closes — which the system
    /// does for the app however it ends.
    pub struct Job(HANDLE);

    // SAFETY: a job handle is a kernel handle, usable from any thread.
    unsafe impl Send for Job {}

    impl Job {
        pub fn kill_on_close() -> Option<Job> {
            // SAFETY: FFI with a zeroed plain-data struct whose size is passed alongside it; the
            // handle is closed on every path that does not hand it out.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle == 0 {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if ok == 0 {
                    CloseHandle(handle);
                    return None;
                }
                Some(Job(handle))
            }
        }

        pub fn assign(&self, child: &std::process::Child) -> bool {
            use std::os::windows::io::AsRawHandle;
            // SAFETY: both handles are live for the duration of the call.
            unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) != 0 }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

// ── Finding servers ──────────────────────────────────────────────────────────────────────────

/// Process ids of every `DedicatedServerCmd.exe` running, except `own` — a server started
/// outside the app (another manager, a batch file) holds the same ports, so a second one would
/// only fail to bind.
pub fn other_servers(own: Option<u32>) -> Vec<u32> {
    #[cfg(windows)]
    {
        let Ok(out) = Command::new("tasklist")
            .args(["/FI", &format!("IMAGENAME eq {EXE}"), "/FO", "CSV", "/NH"])
            .output()
        else {
            return Vec::new();
        };
        parse_tasklist(&String::from_utf8_lossy(&out.stdout))
            .into_iter()
            .filter(|pid| Some(*pid) != own)
            .collect()
    }
    #[cfg(not(windows))]
    {
        let _ = own;
        Vec::new()
    }
}

/// The server's process ids in `tasklist /FO CSV /NH` output. Anything else — the localized
/// "no tasks" line, other images — is skipped.
pub fn parse_tasklist(text: &str) -> Vec<u32> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split("\",\"").map(|f| f.trim().trim_matches('"'));
            let image = fields.next()?;
            if !image.eq_ignore_ascii_case(EXE) {
                return None;
            }
            fields.next()?.parse().ok()
        })
        .collect()
}

/// The Steam library folders listed in a `libraryfolders.vdf`.
pub fn library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("\"path\"")?;
            let value = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
            Some(PathBuf::from(value.replace("\\\\", "\\")))
        })
        .collect()
}

/// Where Steam is installed: the registry's answer, then the usual places.
fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(windows)]
    if let Ok(out) = Command::new("reg")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .output()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(path) = text
            .lines()
            .find(|l| l.contains("SteamPath"))
            .and_then(|l| l.split("REG_SZ").nth(1))
        {
            roots.push(PathBuf::from(path.trim()));
        }
    }
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    roots.push(PathBuf::from(r"C:\Program Files\Steam"));
    roots
}

/// The dedicated server's install folder, if Steam has one in any of its libraries.
pub fn find_install() -> Option<PathBuf> {
    for root in steam_roots() {
        let vdf = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
            .unwrap_or_default();
        let libraries = std::iter::once(root.clone()).chain(library_paths(&vdf));
        for library in libraries {
            let dir = library
                .join("steamapps")
                .join("common")
                .join("Automobilista 2 - Dedicated Server");
            if dir.join(EXE).is_file() {
                return Some(dir);
            }
        }
    }
    None
}

/// Deletes all but the newest `keep` log files in `dir`. Their names start with the time they
/// were written, so the name order is the age order.
pub fn prune_logs(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .collect();
    logs.sort();
    let excess = logs.len().saturating_sub(keep);
    for old in logs.into_iter().take(excess) {
        let _ = std::fs::remove_file(old);
    }
}

#[cfg(test)]
#[path = "../tests/game/dedicated_server.rs"]
mod tests;
