use super::*;
use std::fs;

fn tmp_dir(tag: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_dedicated_server_{tag}_{ns}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

// ── Reading the output ───────────────────────────────────────────────────────────────────────

#[test]
fn test_output_lines_mark_the_servers_progress() {
    let mut m = Marks::default();
    assert!(!classify("Loading lua addons", &mut m));
    assert_eq!(m, Marks::default());
    classify("[2026-12-12 20:00:01] Server startup finished.", &mut m);
    assert!(m.started);
    classify("Disconnected from Steam", &mut m);
    assert!(m.steam_lost);
    classify("Connection to Steam established", &mut m);
    assert!(!m.steam_lost);
    classify("Dedicated Server startup failed", &mut m);
    assert!(m.startup_failed);
}

#[test]
fn test_an_unread_config_asks_for_a_stop_once() {
    let mut m = Marks::default();
    assert!(classify("Failed to read server config, using the defaults", &mut m));
    assert!(m.config_rejected);
    assert!(!classify("Failed to read server config, using the defaults", &mut m));
}

#[test]
fn test_tasklist_csv_gives_the_servers_pids_only() {
    let text = "\"DedicatedServerCmd.exe\",\"4242\",\"Console\",\"1\",\"60.512 K\"\r\n\
                \"dedicatedservercmd.EXE\",\"77\",\"Console\",\"1\",\"1 K\"\r\n\
                \"explorer.exe\",\"10\",\"Console\",\"1\",\"9 K\"\r\n";
    assert_eq!(parse_tasklist(text), vec![4242, 77]);
    // The "no tasks" line, in whatever language Windows speaks.
    assert!(parse_tasklist("INFO: Es werden keine Aufgaben mit den angegebenen Kriterien ausgeführt.").is_empty());
    assert!(parse_tasklist("").is_empty());
}

#[test]
fn test_steam_library_folders_are_read_from_the_vdf() {
    let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
	}
	"1"
	{
		"path"		"F:\\SteamLibrary"
		"apps" { "1066890" "123" }
	}
}"#;
    assert_eq!(
        library_paths(vdf),
        vec![PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"F:\SteamLibrary")]
    );
    assert!(library_paths("").is_empty());
}

#[test]
fn test_only_the_newest_logs_are_kept() {
    let dir = tmp_dir("prune");
    for name in [
        "2026-12-10_20-00-00.log",
        "2026-12-11_20-00-00.log",
        "2026-12-12_19-00-00.log",
        "2026-12-12_20-00-00.log",
        "notes.txt",
    ] {
        fs::write(dir.join(name), name).unwrap();
    }
    prune_logs(&dir, 2);
    let mut left: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["2026-12-12_19-00-00.log", "2026-12-12_20-00-00.log", "notes.txt"]);
    prune_logs(&dir.join("missing"), 2);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_ctrl_break_is_never_sent_to_group_zero() {
    // Group 0 is every process on the console — the app and the test runner included.
    assert!(!ask_to_stop(0));
}

// ── Running a process ────────────────────────────────────────────────────────────────────────
// Stand-ins for the server: `cmd /C` prints and exits; `ping` runs for a minute but ends on a
// Ctrl-Break, as the server does; an interactive `cmd /K` reading the pipe the app never writes
// shrugs a Ctrl-Break off, as a hung server would.

/// Whether the tests have a console — the Ctrl-Break travels through it, so without one every
/// stop is a kill.
#[cfg(windows)]
fn has_console() -> bool {
    // SAFETY: plain FFI call with no arguments.
    unsafe { windows_sys::Win32::System::Console::GetConsoleCP() != 0 }
}

#[cfg(windows)]
fn launch(args: &[&str], log_file: Option<PathBuf>) -> Launch {
    let system = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()))
        .join("System32");
    Launch {
        exe: system.join(args[0]),
        cwd: std::env::temp_dir(),
        args: args[1..].iter().map(OsString::from).collect(),
        log_file,
        setup: "Test setup".into(),
        cfg: "cfg".into(),
        http_api_port: 9000,
    }
}

#[cfg(windows)]
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(windows)]
#[test]
fn test_a_server_that_ends_by_itself_is_recorded_with_its_output() {
    let dir = tmp_dir("run");
    let log = dir.join("run.log");
    let sup = Supervisor::new();
    let run = sup
        .start(launch(&["cmd.exe", "/C", "echo Server startup finished & exit 3"], Some(log.clone())))
        .unwrap();
    assert_eq!(run.id, 1);
    assert_eq!(run.setup, "Test setup");
    wait_until("the process to end", || sup.snapshot().run.is_none());
    let snap = sup.snapshot();
    let exit = snap.last_exit.expect("its end is recorded");
    assert_eq!(exit.why, ExitWhy::ByItself);
    assert_eq!(exit.code, Some(3));
    assert_eq!(exit.setup, "Test setup");

    wait_until("its output", || {
        sup.log_since(0).0.iter().any(|l| l.text.contains("Server startup finished"))
    });
    let (lines, next) = sup.log_since(0);
    assert!(lines[0].text.starts_with(APP_PREFIX), "{lines:?}");
    assert!(lines.iter().any(|l| l.text.contains("exit code 3")), "{lines:?}");
    assert_eq!(next, lines.last().unwrap().seq + 1);
    // Asking from the end gives nothing new.
    assert!(sup.log_since(next).0.is_empty());

    wait_until("the log file", || {
        fs::read_to_string(&log).is_ok_and(|t| t.contains("Server startup finished"))
    });
    // The app's own lines go to the file too — how a run ended, above all.
    let text = fs::read_to_string(&log).unwrap();
    assert!(text.starts_with(APP_PREFIX), "{text}");
    assert!(text.contains("The server has ended by itself (exit code 3)."), "{text}");
    // Nothing to stop now.
    assert!(!sup.stop(Duration::from_millis(100)));
    fs::remove_dir_all(&dir).ok();
}

#[cfg(windows)]
#[test]
fn test_a_server_asked_to_stop_stops_and_one_runs_at_a_time() {
    let sup = Supervisor::new();
    let run = sup.start(launch(&["PING.EXE", "-n", "60", "127.0.0.1"], None)).unwrap();
    let snap = sup.snapshot();
    assert_eq!(snap.run.as_ref().map(|r| r.pid), Some(run.pid));
    assert!(!snap.stopping);

    let second = sup.start(launch(&["PING.EXE", "-n", "60", "127.0.0.1"], None));
    assert!(second.is_err(), "a second server would only fight the first for its ports");

    assert!(sup.stop(Duration::from_secs(5)));
    let snap = sup.snapshot();
    assert!(snap.run.is_none());
    let why = snap.last_exit.map(|e| e.why);
    if has_console() {
        assert_eq!(why, Some(ExitWhy::Stopped), "the Ctrl-Break did not reach it");
    } else {
        assert_eq!(why, Some(ExitWhy::Killed));
    }

    // And the next start is a new run, whose marks start clean.
    let again = sup.start(launch(&["cmd.exe", "/C", "exit 0"], None)).unwrap();
    assert_eq!(again.id, 2);
    assert_eq!(sup.snapshot().marks, Marks::default());
    wait_until("the second run to end", || sup.snapshot().run.is_none());
}

/// Passed to the test binary when it is started as [`helper_that_ignores_ctrl_break`]: a filter
/// that matches no test, and the helper's sign that it is the stand-in rather than a test run.
#[cfg(windows)]
const HELPER_MARK: &str = "ams2-ctrl-break-helper";

/// Not a test: the stand-in for a server that ignores Ctrl-Break, which no Windows tool will be
/// (`ping`, `cmd` and the rest all quit on one). Does nothing unless started by the test below.
#[cfg(windows)]
#[test]
#[ignore = "the stand-in process for the kill test, which starts it"]
fn helper_that_ignores_ctrl_break() {
    if !std::env::args().any(|a| a == HELPER_MARK) {
        return;
    }
    unsafe extern "system" fn swallow(_event: u32) -> windows_sys::Win32::Foundation::BOOL {
        1
    }
    // SAFETY: registers a handler that touches nothing.
    unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(swallow), 1);
    }
    println!("ctrl-break helper ready");
    std::thread::sleep(Duration::from_secs(60));
}

#[cfg(windows)]
#[test]
fn test_a_server_that_will_not_stop_is_killed_after_the_grace() {
    let sup = Supervisor::new();
    let exe = std::env::current_exe().unwrap();
    let name = "game::dedicated_server::tests::helper_that_ignores_ctrl_break";
    sup.start(Launch {
        exe,
        cwd: std::env::temp_dir(),
        args: ["--exact", name, HELPER_MARK, "--ignored", "--nocapture", "--test-threads=1"]
            .map(OsString::from)
            .to_vec(),
        log_file: None,
        setup: "Hung".into(),
        cfg: String::new(),
        http_api_port: 9000,
    })
    .unwrap();
    // Only once its handler is in: a Ctrl-Break that arrives first simply ends it.
    wait_until("the helper to be ready", || {
        sup.log_since(0).0.iter().any(|l| l.text.contains("ctrl-break helper ready"))
    });
    let started = Instant::now();
    assert!(sup.stop(Duration::from_millis(600)));
    assert!(started.elapsed() < Duration::from_secs(5));
    let snap = sup.snapshot();
    assert!(snap.run.is_none());
    assert!(!snap.stopping);
    assert_eq!(snap.last_exit.map(|e| e.why), Some(ExitWhy::Killed));
}

#[cfg(windows)]
#[test]
fn test_a_server_running_without_its_config_is_stopped_at_once() {
    let sup = Supervisor::new();
    // Says what the real server says when its config will not parse, then keeps running.
    sup.start(launch(
        &["cmd.exe", "/C", "echo Failed to read server config, using the defaults & ping -n 60 127.0.0.1 > nul"],
        None,
    ))
    .unwrap();
    wait_until("the app to stop it", || sup.snapshot().run.is_none());
    let exit = sup.snapshot().last_exit.unwrap();
    assert_eq!(exit.why, ExitWhy::ConfigRejected);
    assert!(sup
        .log_since(0)
        .0
        .iter()
        .any(|l| l.text.contains("without the password")));
}

#[cfg(windows)]
#[test]
fn test_a_missing_exe_is_refused_with_a_sentence() {
    let sup = Supervisor::new();
    let mut l = launch(&["cmd.exe"], None);
    l.exe = std::env::temp_dir().join("no_such_dir_ams2").join(EXE);
    let e = sup.start(l).unwrap_err();
    assert!(e.contains("could not be started"), "{e}");
    assert!(sup.snapshot().run.is_none());
}
