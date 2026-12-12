//! The Server tab: this computer's dedicated-server settings, the named setups, and starting and
//! stopping the server.
//!
//! None of it belongs to a career. The files live in `server_settings/` beside `config.json`
//! ([`crate::game::server_setups`]), switching careers leaves the server alone, and nothing here
//! is refused for a career's mode — the career only decides whether the tab is shown
//! ([`ServerStatus::show_tab`]), and a running server keeps it shown so it can always be stopped.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::{bad, conflict, internal, not_found, App, AppResult};
use crate::game::dedicated_server::{self as ds, ExitWhy, Launch, LogLine, Snapshot, Supervisor};
use crate::game::server_api::{self as api, ServerLists, SessionStatus};
use crate::game::server_setups::{self as setups, CfgPlaces, MachineSettings, ServerSetup};

/// Log files kept in `server_settings/logs`, the one about to be written included.
const LOG_FILES_KEPT: usize = 20;

/// The app's hold on the dedicated server: the process, and the lists it has given out.
#[derive(Default)]
pub struct ServerHost {
    supervisor: Supervisor,
    /// The cached lists: `None` until first read from `lists.json`, then whatever that held,
    /// replaced on every fetch.
    lists: Mutex<Option<Option<ServerLists>>>,
    /// The run whose lists have been fetched, so each start fetches them once.
    lists_run: Mutex<u64>,
    /// Held across every change to the settings files and across a start, so two quick clicks
    /// cannot interleave a write with a launch.
    files: Mutex<()>,
}

/// Everything the Server tab shows.
#[derive(Serialize)]
pub struct ServerView {
    /// Where the settings live, for the note at the top.
    pub folder: String,
    pub machine: MachineSettings,
    /// `server.json` exists but cannot be read — shown, and never written over.
    pub machine_error: Option<String>,
    /// Why Start cannot run yet for want of an install, if it cannot.
    pub install_problem: Option<String>,
    /// Where Steam has the server, when the setting does not point at one.
    pub detected_install: Option<String>,
    pub setups: Vec<SetupListing>,
    /// The setup loaded into the form, and run by Start.
    pub selected: Option<String>,
    /// The loaded setup, or the defaults a first setup starts from.
    pub setup: ServerSetup,
    /// The loaded setup's file cannot be read.
    pub setup_error: Option<String>,
    /// The tracks, cars and settings to choose from, once a running server has listed them.
    pub options: Option<SetupOptions>,
    /// Where the choices came from — or, with none yet, how to get them.
    pub lists_note: String,
    pub status: ServerStatus,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct SetupListing {
    pub name: String,
    pub selected: bool,
    pub error: Option<String>,
}

/// The running server, as the tab's status line and log show it. Polled every few seconds.
#[derive(Serialize, Debug, Clone)]
pub struct ServerStatus {
    /// `stopped`, `starting`, `running` or `stopping`.
    pub state: &'static str,
    pub sentence: String,
    pub running_setup: Option<String>,
    /// Why the running server is not what Start would run now, when it is not.
    pub restart_needed: Option<String>,
    pub players: Vec<String>,
    /// The people connected with their Steam IDs, for "Add the connected players".
    pub connected: Vec<api::ConnectedPlayer>,
    /// The server's own web page, while it runs — reachable from this computer only.
    pub web_url: Option<String>,
    /// Whether the Server tab is shown: a multiplayer career is loaded, or a server is running.
    pub show_tab: bool,
    /// Whether the app knows this server's tracks and cars.
    pub lists_loaded: bool,
    /// Output from the asked-for sequence number on.
    pub log: Vec<LogLine>,
    pub log_next: u64,
}

/// A track, class or car to pick.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Item {
    pub id: i64,
    /// The server's name for it — stored with the setup.
    pub name: String,
    /// What the picker shows.
    pub label: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct CarGroup {
    pub class: String,
    pub cars: Vec<Item>,
}

/// One enum value or flag: the name stored, and how it reads.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Choice {
    pub name: String,
    pub label: String,
}

/// What a setup that decides the session can choose from — the running server's own lists, plus
/// the number steps the form offers. Every list of [`Choice`]s is keyed by the name the form's
/// `data-choices` asks for; a number's `name` is its value written out.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct SetupOptions {
    pub tracks: Vec<Item>,
    pub classes: Vec<Item>,
    pub car_groups: Vec<CarGroup>,
    pub damage: Vec<Choice>,
    pub damage_scale: Vec<Choice>,
    pub random_failures: Vec<Choice>,
    pub tire_wear: Vec<Choice>,
    pub fuel_usage: Vec<Choice>,
    pub penalties: Vec<Choice>,
    pub allowed_views: Vec<Choice>,
    pub pit_control: Vec<Choice>,
    pub weather: Vec<Choice>,
    pub live_track: Vec<Choice>,
    pub private_session: Vec<Choice>,
    pub scheduled_fcy: Vec<Choice>,
    pub online_rank: Vec<Choice>,
    pub grid_order: Vec<Choice>,
    /// Hours of the day, 0–23.
    pub hours: Vec<Choice>,
    /// Real weather, or 1–4 blended slots.
    pub weather_slots: Vec<Choice>,
    /// Off, real time, and the multiples the game offers — for both the clock and the weather.
    pub progressions: Vec<Choice>,
    /// The flags a setup may switch — not the ones the app sets from other fields.
    pub flags: Vec<Choice>,
    /// When the lists were read from the server, for the note under the form.
    pub fetched: String,
}

/// The "This computer" form. `selected` is not in it: a setup is selected by loading it.
#[derive(Deserialize, Debug, Clone)]
pub struct ServerMachinePatch {
    #[serde(default)]
    pub install_dir: Option<String>,
    #[serde(default)]
    pub bind_ip: String,
    pub steam_port: u16,
    pub host_port: u16,
    pub query_port: u16,
    pub http_api_port: u16,
}

/// A new setup: from the defaults, or from the form as it stands ("Save as…").
#[derive(Deserialize, Debug, Clone)]
pub struct NewServerSetup {
    pub name: String,
    #[serde(default)]
    pub setup: Option<ServerSetup>,
}

/// What Start is about to run.
struct Prepared {
    launch: Launch,
    folder: PathBuf,
    cfg_path: PathBuf,
    /// The handicap files `server.cfg` names, written with it.
    files: Vec<(PathBuf, String)>,
}

fn setup_name(name: &str) -> AppResult<String> {
    crate::career::saves::sanitize_name(name).ok_or_else(|| {
        bad("A setup's name may use letters, digits, spaces, _ and -, up to 64 characters.")
    })
}

impl App {
    fn server_folder(&self) -> PathBuf {
        setups::folder(&self.config_path)
    }

    /// The lists the last running server gave, if any.
    fn server_lists(&self) -> Option<ServerLists> {
        let mut cache = self.server.lists.lock().unwrap();
        if cache.is_none() {
            *cache = Some(setups::read_lists(&self.server_folder()));
        }
        cache.clone().flatten()
    }

    fn keep_server_lists(&self, lists: ServerLists) {
        if let Err(e) = setups::write_lists(&self.server_folder(), &lists) {
            eprintln!("Could not cache the dedicated server's lists: {e}");
        }
        *self.server.lists.lock().unwrap() = Some(Some(lists));
    }

    /// `server.json`, or a refusal saying it cannot be read.
    fn server_machine(&self) -> AppResult<MachineSettings> {
        let folder = self.server_folder();
        setups::read_machine(&folder).map_err(|e| {
            conflict(format!(
                "{} could not be read ({e}). Fix or delete it — the app will not write over it.",
                setups::machine_path(&folder).display()
            ))
        })
    }

    /// The stored spelling of an existing setup, or "not found".
    fn existing_setup(&self, name: &str) -> AppResult<String> {
        setups::existing_name(&self.server_folder(), name.trim())
            .ok_or_else(|| not_found(format!("There is no setup called \u{201c}{}\u{201d}.", name.trim())))
    }

    fn check_server_setup(&self, setup: &ServerSetup) -> AppResult<()> {
        setups::check_setup(setup, self.server_lists().as_ref()).map_err(bad)
    }

    pub fn server_view(&self) -> ServerView {
        let folder = self.server_folder();
        let (machine, machine_error) = match setups::read_machine(&folder) {
            Ok(m) => (m, None),
            Err(e) => (
                MachineSettings::default(),
                Some(format!(
                    "{} could not be read ({e}). The app will not write over it — fix or delete \
                     it.",
                    setups::machine_path(&folder).display()
                )),
            ),
        };
        let listing = setups::list_setups(&folder);
        let selected = machine.selected.as_deref().and_then(|s| {
            listing
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(s))
                .map(|e| e.name.clone())
        });
        let (setup, setup_error) = match &selected {
            Some(name) => match setups::read_setup(&folder, name) {
                Ok(found) => (found.unwrap_or_default(), None),
                Err(e) => (
                    ServerSetup::default(),
                    Some(format!(
                        "The setup \u{201c}{name}\u{201d} could not be read ({e}). It will not be \
                         written over — fix or delete its file in {}.",
                        folder.join("setups").display()
                    )),
                ),
            },
            None => (ServerSetup::default(), None),
        };
        let install_problem = match machine.install() {
            None => Some("Set the folder the AMS2 Dedicated Server is installed in.".to_string()),
            Some(dir) if machine.exe().is_none() => Some(format!(
                "There is no {} in {}.",
                setups::EXE,
                dir.display()
            )),
            Some(_) => None,
        };
        let detected_install = if machine.exe().is_none() {
            ds::find_install().map(|p| p.display().to_string())
        } else {
            None
        };
        let options = self
            .server_lists()
            .filter(ServerLists::is_usable)
            .map(|l| setup_options(&l));
        let lists_note = match &options {
            Some(o) => format!(
                "Tracks, cars and settings as this server listed them on {}. Every start \
                 reads them again.",
                o.fetched
            ),
            None => setups::NO_LISTS.to_string(),
        };
        ServerView {
            lists_note,
            folder: folder.display().to_string(),
            setups: listing
                .into_iter()
                .map(|e| SetupListing {
                    selected: selected.as_deref() == Some(e.name.as_str()),
                    name: e.name,
                    error: e.error,
                })
                .collect(),
            machine,
            machine_error,
            install_problem,
            detected_install,
            selected,
            setup,
            setup_error,
            options,
            status: self.server_status(0),
        }
    }

    /// The server as it stands, and its output from sequence number `since` on.
    ///
    /// While it runs this also asks the server's HTTP API what it is doing, and the first time
    /// in each run that the API answers, fetches its lists — so a setup can be edited against
    /// them from then on, running or not.
    pub fn server_status(&self, since: u64) -> ServerStatus {
        let snap = self.server.supervisor.snapshot();
        let mut live: Option<SessionStatus> = None;
        let mut api_error: Option<String> = None;
        if let Some(run) = snap.run.as_ref().filter(|_| !snap.stopping) {
            match api::fetch_status(run.http_api_port, self.server_lists().as_ref()) {
                Ok(status) => live = Some(status),
                Err(e) => api_error = Some(e),
            }
            let fetched = *self.server.lists_run.lock().unwrap() == run.id;
            if live.is_some() && !fetched {
                match api::fetch_lists(run.http_api_port) {
                    Ok(lists) => {
                        self.keep_server_lists(lists);
                        *self.server.lists_run.lock().unwrap() = run.id;
                    }
                    Err(e) => eprintln!("Could not read the dedicated server's lists yet: {e}"),
                }
            }
        }
        let (state, sentence) = describe(&snap, live.as_ref(), api_error.as_deref());
        let restart_needed = snap
            .run
            .as_ref()
            .filter(|_| !snap.stopping)
            .and_then(|run| self.restart_reason(run));
        let (log, log_next) = self.server.supervisor.log_since(since);
        ServerStatus {
            state,
            sentence,
            running_setup: snap.run.as_ref().map(|r| r.setup.clone()),
            restart_needed,
            connected: live.as_ref().map(|l| l.connected.clone()).unwrap_or_default(),
            players: live.map(|l| l.players).unwrap_or_default(),
            web_url: snap
                .run
                .as_ref()
                .map(|r| format!("http://127.0.0.1:{}/", r.http_api_port)),
            show_tab: self.data().mode.races_online() || snap.run.is_some(),
            lists_loaded: self.server_lists().is_some_and(|l| l.is_usable()),
            log,
            log_next,
        }
    }

    /// Why the running server is not what Start would run now, if it is not.
    fn restart_reason(&self, run: &ds::Run) -> Option<String> {
        let folder = self.server_folder();
        let machine = setups::read_machine(&folder).ok()?;
        let selected = machine
            .selected
            .as_deref()
            .and_then(|s| setups::existing_name(&folder, s))?;
        if !selected.eq_ignore_ascii_case(&run.setup) {
            return Some(format!(
                "The setup \u{201c}{selected}\u{201d} is loaded, but the server is running \
                 \u{201c}{}\u{201d} — restart it to switch.",
                run.setup
            ));
        }
        let setup = setups::read_setup(&folder, &selected).ok()??;
        let places = CfgPlaces::in_folder(&folder);
        let cfg = setups::build_cfg(
            &selected,
            &machine,
            &setup,
            self.server_lists().as_ref(),
            &places,
        )
        .ok()?;
        // The server reads the handicap files only at start, and they are written only then: one
        // that differs from what Start would write now is a change the server has not seen.
        let files_changed = setups::handicap_files(&setup, &places)
            .iter()
            .any(|(path, text)| std::fs::read_to_string(path).ok().as_deref() != Some(text));
        (cfg != run.cfg || files_changed).then(|| {
            "The settings have changed since the server started — restart it to apply them."
                .to_string()
        })
    }

    /// Saves the "This computer" form.
    pub fn set_server_machine(&self, req: ServerMachinePatch) -> AppResult<ServerView> {
        {
            let _files = self.server.files.lock().unwrap();
            let old = self.server_machine()?;
            let machine = MachineSettings {
                install_dir: req.install_dir.as_deref().and_then(setups::normalize_install),
                selected: old.selected,
                bind_ip: req.bind_ip.trim().to_string(),
                steam_port: req.steam_port,
                host_port: req.host_port,
                query_port: req.query_port,
                http_api_port: req.http_api_port,
            };
            setups::check_machine(&machine, self.config().port).map_err(bad)?;
            setups::write_machine(&self.server_folder(), &machine).map_err(internal)?;
        }
        Ok(self.server_view())
    }

    /// Creates a setup — from the defaults, or from the form ("Save as…") — and loads it.
    pub fn create_server_setup(&self, req: NewServerSetup) -> AppResult<ServerView> {
        let name = setup_name(&req.name)?;
        let setup = req.setup.unwrap_or_default();
        self.check_server_setup(&setup)?;
        {
            let _files = self.server.files.lock().unwrap();
            let folder = self.server_folder();
            // Read before anything is written: the new setup is loaded through it.
            let mut machine = self.server_machine()?;
            if let Some(existing) = setups::existing_name(&folder, &name) {
                return Err(conflict(format!(
                    "There is already a setup called \u{201c}{existing}\u{201d}."
                )));
            }
            setups::write_setup(&folder, &name, &setup).map_err(internal)?;
            machine.selected = Some(name);
            setups::write_machine(&folder, &machine).map_err(internal)?;
        }
        Ok(self.server_view())
    }

    /// Saves the form over the setup called `name`.
    pub fn save_server_setup(&self, name: &str, setup: ServerSetup) -> AppResult<ServerView> {
        {
            let _files = self.server.files.lock().unwrap();
            let folder = self.server_folder();
            let name = self.existing_setup(name)?;
            if let Err(e) = setups::read_setup(&folder, &name) {
                return Err(conflict(format!(
                    "The setup \u{201c}{name}\u{201d} could not be read ({e}), so it will not be \
                     written over. Fix or delete its file, or use Save as\u{2026}"
                )));
            }
            self.check_server_setup(&setup)?;
            setups::write_setup(&folder, &name, &setup).map_err(internal)?;
        }
        Ok(self.server_view())
    }

    /// Loads the setup called `name`: the form shows it, and Start runs it.
    pub fn select_server_setup(&self, name: &str) -> AppResult<ServerView> {
        {
            let _files = self.server.files.lock().unwrap();
            let folder = self.server_folder();
            let name = self.existing_setup(name)?;
            if let Err(e) = setups::read_setup(&folder, &name) {
                return Err(conflict(format!(
                    "The setup \u{201c}{name}\u{201d} could not be read ({e}). Fix or delete its \
                     file in {}.",
                    folder.join("setups").display()
                )));
            }
            let mut machine = self.server_machine()?;
            machine.selected = Some(name);
            setups::write_machine(&folder, &machine).map_err(internal)?;
        }
        Ok(self.server_view())
    }

    pub fn rename_server_setup(&self, name: &str, new_name: &str) -> AppResult<ServerView> {
        {
            let _files = self.server.files.lock().unwrap();
            let folder = self.server_folder();
            let from = self.existing_setup(name)?;
            let to = setup_name(new_name)?;
            if from == to {
                return Ok(self.server_view());
            }
            if let Some(other) = setups::existing_name(&folder, &to) {
                // The same file in another case is a rename of its spelling, not a clash.
                if !other.eq_ignore_ascii_case(&from) {
                    return Err(conflict(format!(
                        "There is already a setup called \u{201c}{other}\u{201d}."
                    )));
                }
            }
            let mut machine = self.server_machine()?;
            setups::rename_setup(&folder, &from, &to).map_err(internal)?;
            if machine
                .selected
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&from))
            {
                machine.selected = Some(to);
                setups::write_machine(&folder, &machine).map_err(internal)?;
            }
        }
        Ok(self.server_view())
    }

    /// Deletes a setup. Deleting the loaded one loads the first readable one left, if any; a
    /// server running it keeps running.
    pub fn delete_server_setup(&self, name: &str) -> AppResult<ServerView> {
        {
            let _files = self.server.files.lock().unwrap();
            let folder = self.server_folder();
            let name = self.existing_setup(name)?;
            // Read before deleting: the loaded setup is unloaded through it.
            let mut machine = self.server_machine()?;
            setups::delete_setup(&folder, &name).map_err(internal)?;
            if machine
                .selected
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&name))
            {
                machine.selected = setups::list_setups(&folder)
                    .into_iter()
                    .find(|e| e.error.is_none())
                    .map(|e| e.name);
                setups::write_machine(&folder, &machine).map_err(internal)?;
            }
        }
        Ok(self.server_view())
    }

    /// Reads the settings and builds the `server.cfg` Start would run, without running anything.
    /// Refuses with the reason when it cannot be built.
    fn prepare_server(&self) -> AppResult<Prepared> {
        let folder = self.server_folder();
        let machine = self.server_machine()?;
        let exe = machine.exe().ok_or_else(|| {
            conflict(
                "Set the folder the AMS2 Dedicated Server is installed in first, under \
                 \u{201c}This computer\u{201d}.",
            )
        })?;
        setups::check_machine(&machine, self.config().port).map_err(conflict)?;
        let name = machine
            .selected
            .as_deref()
            .and_then(|s| setups::existing_name(&folder, s))
            .ok_or_else(|| conflict("Save a setup first — Start runs the setup that is loaded."))?;
        let setup = match setups::read_setup(&folder, &name) {
            Ok(Some(s)) => s,
            Ok(None) => {
                return Err(conflict(format!(
                    "The setup \u{201c}{name}\u{201d} no longer exists."
                )))
            }
            Err(e) => {
                return Err(conflict(format!(
                    "The setup \u{201c}{name}\u{201d} could not be read ({e})."
                )))
            }
        };
        let places = CfgPlaces::in_folder(&folder);
        let cfg = setups::build_cfg(&name, &machine, &setup, self.server_lists().as_ref(), &places)
            .map_err(conflict)?;
        let files = setups::handicap_files(&setup, &places);
        let cfg_path = folder.join(setups::CFG_FILE);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let log_file = folder
            .join(setups::LOGS_DIR)
            .join(format!("{}.log", crate::format::file_stamp(now)));
        Ok(Prepared {
            launch: Launch {
                exe,
                // The server finds `lua` and `web_files` relative to where it runs.
                cwd: machine.install().unwrap_or_default(),
                args: vec!["--config".into(), cfg_path.clone().into_os_string()],
                log_file: Some(log_file),
                setup: name,
                cfg,
                http_api_port: machine.http_api_port,
            },
            folder,
            cfg_path,
            files,
        })
    }

    /// Writes the prepared config and starts the server on it.
    fn launch_server(&self, prepared: Prepared) -> AppResult<()> {
        if let Some(pid) = ds::other_servers(None).first() {
            return Err(conflict(format!(
                "Another AMS2 Dedicated Server is already running (process {pid}), started \
                 outside this app. Close it first — two servers cannot share the ports."
            )));
        }
        let folder = &prepared.folder;
        for dir in [setups::LUA_CONFIG_DIR, setups::LUA_OUTPUT_DIR, setups::LOGS_DIR] {
            std::fs::create_dir_all(folder.join(dir)).map_err(|e| internal(e.to_string()))?;
        }
        for (path, text) in &prepared.files {
            setups::write_atomic(path, text).map_err(internal)?;
        }
        setups::write_atomic(&prepared.cfg_path, &prepared.launch.cfg).map_err(internal)?;
        ds::prune_logs(&folder.join(setups::LOGS_DIR), LOG_FILES_KEPT - 1);
        self.server
            .supervisor
            .start(prepared.launch)
            .map_err(internal)?;
        Ok(())
    }

    /// Starts the loaded setup.
    pub fn start_server(&self) -> AppResult<ServerStatus> {
        {
            let _files = self.server.files.lock().unwrap();
            let prepared = self.prepare_server()?;
            if self.server.supervisor.snapshot().run.is_some() {
                return Err(conflict(
                    "The server is already running — stop it first, or use Restart.",
                ));
            }
            self.launch_server(prepared)?;
        }
        Ok(self.server_status(u64::MAX))
    }

    /// Stops the server, asking first. Waits until it has gone.
    pub fn stop_server(&self) -> ServerStatus {
        self.server.supervisor.stop(ds::STOP_GRACE);
        self.server_status(u64::MAX)
    }

    /// Stops the server and starts the loaded setup — checked before stopping anything, so a
    /// setup that cannot start never takes down one that is running.
    pub fn restart_server(&self) -> AppResult<ServerStatus> {
        {
            let _files = self.server.files.lock().unwrap();
            let prepared = self.prepare_server()?;
            self.server.supervisor.stop(ds::STOP_GRACE);
            self.launch_server(prepared)?;
        }
        Ok(self.server_status(u64::MAX))
    }
}

/// The status line: a state, and the sentence that says it. `api_error` is why the server's
/// HTTP API did not answer the status request, when it did not.
pub(crate) fn describe(
    snap: &Snapshot,
    live: Option<&SessionStatus>,
    api_error: Option<&str>,
) -> (&'static str, String) {
    let Some(run) = &snap.run else {
        let sentence = match &snap.last_exit {
            None => "Not running.".to_string(),
            Some(exit) => match exit.why {
                ExitWhy::Stopped => format!(
                    "Stopped. It last ran the setup \u{201c}{}\u{201d}.",
                    exit.setup
                ),
                ExitWhy::Killed => format!(
                    "Stopped — it did not shut down when asked, so it was ended. It last ran \
                     \u{201c}{}\u{201d}.",
                    exit.setup
                ),
                ExitWhy::ConfigRejected => "Stopped by the app: the server could not read the \
                     config it was given and was running on its defaults, without the password. \
                     See the log below."
                    .to_string(),
                ExitWhy::ByItself => format!(
                    "The server ended by itself{} — see the log below.",
                    exit.code
                        .map(|c| format!(" (exit code {c})"))
                        .unwrap_or_default()
                ),
            },
        };
        return ("stopped", sentence);
    };
    if snap.stopping {
        return ("stopping", "Stopping\u{2026}".to_string());
    }
    if snap.marks.startup_failed {
        return (
            "starting",
            "The server says its startup failed — see the log below.".to_string(),
        );
    }
    let up = snap.marks.started
        || live.is_some_and(|l| l.server_state.eq_ignore_ascii_case("running"));
    if !up {
        return (
            "starting",
            format!(
                "Starting \u{201c}{}\u{201d} — connecting to Steam\u{2026}",
                run.setup
            ),
        );
    }
    let mut s = format!("Running \u{201c}{}\u{201d}", run.setup);
    match live {
        Some(l) if !l.players.is_empty() => {
            let n = l.players.len();
            s.push_str(&format!(
                " — {n} player{} connected",
                if n == 1 { "" } else { "s" }
            ));
            let mut doing: Vec<String> = Vec::new();
            if let Some(phrase) =
                session_phrase(l.session_state.as_deref(), l.session_stage.as_deref())
            {
                doing.push(phrase);
            }
            if let Some(track) = &l.track {
                doing.push(format!("at {}", track_label(track)));
            }
            if !doing.is_empty() {
                s.push_str(&format!(" ({})", doing.join(" ")));
            }
            s.push('.');
        }
        Some(_) => s.push_str(" — waiting for players."),
        None => {
            s.push('.');
            // Up by its own account, yet not answering the app: say so, or the tab looks
            // healthy while the lists, the players and the web page all quietly fail.
            if let Some(e) = api_error {
                s.push_str(&format!(
                    " The app cannot read its status, so players and the track are not shown \
                     ({e})."
                ));
            }
        }
    }
    let steam_lost = snap.marks.steam_lost || live.and_then(|l| l.connected_to_steam) == Some(false);
    if steam_lost {
        s.push_str(" Its Steam connection is lost: players cannot find it until it reconnects.");
    }
    ("running", s)
}

/// How a server-side name reads: the flags and values whose names say little get a phrase, the
/// rest are split into words (`VISUAL_ONLY` → "Visual only", `LightCloud` → "Light cloud").
pub fn label(name: &str) -> String {
    let known = match name {
        "ALLOW_CUSTOM_VEHICLE_SETUP" => "Custom car setups allowed",
        "FORCE_REALISTIC_DRIVING_AIDS" => "Only the aids the real car had",
        "ABS_ALLOWED" => "ABS allowed",
        "SC_ALLOWED" => "Stability control allowed",
        "TCS_ALLOWED" => "Traction control allowed",
        "FORCE_MANUAL" => "Manual gearbox only",
        "DISABLE_TRACKSIDE_OBJECT_COLLISIONS" => "No collisions with trackside objects",
        "FILL_SESSION_WITH_AI" => "Fill empty grid slots with AI",
        "MECHANICAL_FAILURES" => "Mechanical failures",
        "AUTO_START_ENGINE" => "Engines start themselves",
        "ALLOW_VEHICLE_RESET" => "Car reset allowed",
        "ONLINE_REPUTATION_ENABLED" => "Online reputation counts",
        "WAIT_FOR_RACE_READY_INPUT" => "Wait for everyone to be ready",
        "HAS_RACE_DIRECTOR" => "Race director slot",
        "HAS_BROADCASTER" => "Broadcaster slot",
        "PIT_SPEED_LIMITER" => "Pit speed limiter",
        "PIT_STOP_ERRORS_ALLOWED" => "Pit stop errors",
        "DISABLE_DRIVING_LINE" => "No driving line",
        "ANTI_GRIEFING_COLLISIONS" => "Anti-griefing collisions",
        "COOLDOWNLAP" => "Cool-down lap",
        "PERFORMANCEIMPACTING" => "Affects performance",
        "CockpitHelmet" => "Cockpit and helmet only",
        // Tyre wear and fuel use: `X2`…`X5` are multiples of the normal rate.
        _ => {
            return match name.strip_prefix('X').and_then(|n| n.parse::<u32>().ok()) {
                Some(n) => format!("{n}\u{d7} the normal rate"),
                None => words(name),
            }
        }
    };
    known.to_string()
}

/// `SNAKE_CASE` or `CamelCase` as a phrase with a capital first letter.
fn words(name: &str) -> String {
    let shouting = !name.chars().any(|c| c.is_ascii_lowercase());
    let mut out = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if c == '_' || c == ' ' {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            prev_lower = false;
            continue;
        }
        if !shouting && c.is_ascii_uppercase() && prev_lower {
            out.push(' ');
        }
        prev_lower = c.is_ascii_lowercase();
        out.push(c.to_ascii_lowercase());
    }
    let out = out.trim().to_string();
    let mut chars = out.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => name.to_string(),
    }
}

/// How a value of the server's enum `list` reads, where its name alone says too little or
/// would read wrong elsewhere (`Auto`, `Off`); else [`label`].
pub fn choice_label(list: &str, name: &str) -> String {
    let known = match (list, name) {
        ("pit_control", "Auto") => "The game drives the pit lane",
        ("pit_control", "Manual") => "Drivers drive the pit lane themselves",
        ("grid_positions", "Default") => "By qualifying",
        ("grid_positions", "PlayerFirst") => "Host on pole",
        ("grid_positions", "PlayerMiddle") => "Host mid-grid",
        ("grid_positions", "PlayerLast") => "Host at the back",
        ("grid_positions", "Random") => "Random",
        ("privatesession", "Off") => "Everyone on track together",
        ("privatesession", "Solo") => "Each driver alone on track",
        ("privatesession", "SameClass") => "Only with their own class",
        ("scheduledfcy", "Off") => "None",
        ("scheduledfcy", "Random") => "At a random point",
        ("online_rep", "U") => "U — anyone",
        ("random_failures", "SYNC_TO_RACE") => "Timed to the race length",
        ("livetrack_preset", "Default Progressing") => "Default — rubbers in as it runs",
        _ => {
            if list == "scheduledfcy" {
                if let Some(pct) = name.strip_suffix('%') {
                    return format!("At {pct}% of the race");
                }
            }
            if list == "online_rep" && name.len() == 1 {
                return format!("{name} or better");
            }
            return label(name);
        }
    };
    known.to_string()
}

fn choices(lists: &ServerLists, list: &str) -> Vec<Choice> {
    lists
        .enums
        .get(list)
        .map(|values| {
            values
                .iter()
                .map(|v| Choice {
                    name: v.name.clone(),
                    label: choice_label(list, &v.name),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn numbered(values: impl IntoIterator<Item = u32>, label: impl Fn(u32) -> String) -> Vec<Choice> {
    values
        .into_iter()
        .map(|n| Choice {
            name: n.to_string(),
            label: label(n),
        })
        .collect()
}

/// The steps the game offers for how fast a session's clock and weather run; it rounds any other
/// number to the nearest of these.
pub const PROGRESSIONS: [u32; 12] = [0, 1, 2, 5, 10, 15, 20, 25, 30, 40, 50, 60];

/// A track as the server names it (`Adelaide_Historic`), as a person would write it.
pub fn track_label(name: &str) -> String {
    name.replace('_', " ")
}

/// What a session is doing, for the status line: the stage being driven, or the lobby.
pub fn session_phrase(state: Option<&str>, stage: Option<&str>) -> Option<String> {
    match state {
        Some(s) if s.eq_ignore_ascii_case("lobby") => return Some("in the lobby".into()),
        Some(s) if s.eq_ignore_ascii_case("loading") => return Some("loading".into()),
        _ => {}
    }
    let stage = stage.or(state)?;
    let lower = stage.to_ascii_lowercase();
    let word = if lower.starts_with("practice") {
        "practice"
    } else if lower.starts_with("qualif") {
        "qualifying"
    } else if lower.starts_with("warmup") {
        "warm-up"
    } else if lower.starts_with("race") {
        "race"
    } else {
        return Some(words(stage).to_lowercase());
    };
    Some(word.into())
}

/// What the form offers, from the server's lists — sorted for picking, labelled for reading.
pub fn setup_options(lists: &ServerLists) -> SetupOptions {
    let mut tracks: Vec<Item> = lists
        .tracks
        .iter()
        .map(|t| Item {
            id: t.id,
            name: t.name.clone(),
            label: if t.grid_size > 0 {
                format!("{} ({} grid slots)", track_label(&t.name), t.grid_size)
            } else {
                track_label(&t.name)
            },
        })
        .collect();
    tracks.sort_by_key(|t| t.label.to_lowercase());

    let mut classes: Vec<Item> = lists
        .classes
        .iter()
        .map(|c| Item {
            id: c.id,
            name: c.name.clone(),
            label: c.label.clone(),
        })
        .collect();
    classes.sort_by_key(|c| c.label.to_lowercase());

    // A car names its class as the server does; show the group under the class's own label.
    let class_label = |class: &str| {
        lists
            .classes
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(class) || c.label.eq_ignore_ascii_case(class))
            .map(|c| c.label.clone())
            .unwrap_or_else(|| {
                if class.is_empty() {
                    "Other".to_string()
                } else {
                    class.to_string()
                }
            })
    };
    let mut groups: std::collections::BTreeMap<String, Vec<Item>> = Default::default();
    for v in &lists.vehicles {
        groups.entry(class_label(&v.class)).or_default().push(Item {
            id: v.id,
            name: v.name.clone(),
            label: v.name.clone(),
        });
    }
    let mut car_groups: Vec<CarGroup> = groups
        .into_iter()
        .map(|(class, mut cars)| {
            cars.sort_by_key(|c| c.name.to_lowercase());
            CarGroup { class, cars }
        })
        .collect();
    car_groups.sort_by_key(|g| g.class.to_lowercase());

    SetupOptions {
        tracks,
        classes,
        car_groups,
        damage: choices(lists, "damage"),
        damage_scale: choices(lists, "damage_scale"),
        random_failures: choices(lists, "random_failures"),
        tire_wear: choices(lists, "tire_wear"),
        fuel_usage: choices(lists, "fuel_usage"),
        penalties: choices(lists, "penalties"),
        allowed_views: choices(lists, "allowed_view"),
        pit_control: choices(lists, "pit_control"),
        weather: choices(lists, "weather"),
        live_track: choices(lists, "livetrack_preset"),
        private_session: choices(lists, "privatesession"),
        scheduled_fcy: choices(lists, "scheduledfcy"),
        online_rank: choices(lists, "online_rep"),
        grid_order: choices(lists, "grid_positions"),
        hours: numbered(0..24, |h| format!("{h:02}:00")),
        weather_slots: numbered(0..=4, |n| match n {
            0 => "Real weather at the track".into(),
            1 => "1 slot — fixed".into(),
            n => format!("{n} slots, changing from one to the next"),
        }),
        progressions: numbered(PROGRESSIONS, |n| match n {
            0 => "Off".into(),
            1 => "Real time".into(),
            n => format!("{n}\u{d7} real time"),
        }),
        flags: lists
            .flags
            .iter()
            .filter(|f| {
                !setups::APP_FLAGS
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&f.name))
            })
            .map(|f| Choice {
                name: f.name.clone(),
                label: label(&f.name),
            })
            .collect(),
        fetched: crate::format::date_time(lists.fetched_at),
    }
}
