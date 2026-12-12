//! The dedicated server's settings, kept in their own folder beside `config.json`
//! (`server_settings/`) and belonging to no career:
//!
//! - `server.json` — this computer: where the server is installed, its ports, and which setup the
//!   Start button runs.
//! - `setups/<name>.json` — one per named setup: what players see and race (the server's name,
//!   its password, and — when the server decides the session — track, cars, lengths, rules).
//! - `server.cfg` — built from the two on every start and handed to the server with `--config`.
//!   Never edited by hand; anything written into it is replaced next time.
//! - `lists.json` — the tracks, cars and setting values the running server lists, cached so a
//!   setup can be edited while it is stopped. See [`super::server_api`].
//! - `lua_config/`, `lua_output/`, `logs/` — the server's own addon data, and its output.
//!
//! The user's files follow the rules `config.json` does: reading never writes, a leading BOM is
//! stripped, a file that exists but cannot be read is never written over, and every write goes
//! to a temp file renamed into place.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::server_api::ServerLists;

pub const FOLDER: &str = "server_settings";
pub const EXE: &str = "DedicatedServerCmd.exe";
pub const CFG_FILE: &str = "server.cfg";
pub const LOGS_DIR: &str = "logs";
pub const LUA_CONFIG_DIR: &str = "lua_config";
pub const LUA_OUTPUT_DIR: &str = "lua_output";
const MACHINE_FILE: &str = "server.json";
const SETUPS_DIR: &str = "setups";
const LISTS_FILE: &str = "lists.json";

/// The most cars, and so the most players, AMS2 puts in an online session.
pub const MAX_GRID: u32 = 32;

/// Session flags the app sets itself from other fields — never taken from a setup's flag list,
/// and never offered as a checkbox: the race length unit, the car rule, and the password.
pub const APP_FLAGS: [&str; 5] = [
    "TIMED_RACE",
    "FORCE_SAME_VEHICLE_CLASS",
    "FORCE_IDENTICAL_VEHICLES",
    "FORCE_MULTI_VEHICLE_CLASS",
    "PASSWORD_PROTECTED",
];

/// The settings folder for the `config.json` at `config_path` — beside it, so a test's
/// temporary config gets its own folder too.
pub fn folder(config_path: &Path) -> PathBuf {
    config_path.with_file_name(FOLDER)
}

// ── This computer ────────────────────────────────────────────────────────────────────────────

/// `server.json`: what is the same whichever setup is raced — the install, and the ports this
/// computer's firewall and router are set up for. Only one server runs at a time, so one set of
/// ports is enough.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct MachineSettings {
    /// The `Automobilista 2 - Dedicated Server` folder, holding [`EXE`].
    pub install_dir: Option<String>,
    /// The setup Start runs. Set by loading a setup, never by the settings form.
    pub selected: Option<String>,
    /// The address the game ports bind to; empty is every network card.
    pub bind_ip: String,
    pub steam_port: u16,
    pub host_port: u16,
    pub query_port: u16,
    /// The server's HTTP API, which the app reads status and lists from. Always bound to
    /// `127.0.0.1`, so nothing outside this computer can reach it.
    pub http_api_port: u16,
}

impl Default for MachineSettings {
    /// The ports of the server's own sample configs.
    fn default() -> Self {
        Self {
            install_dir: None,
            selected: None,
            bind_ip: String::new(),
            steam_port: 8766,
            host_port: 27015,
            query_port: 27016,
            http_api_port: 9000,
        }
    }
}

impl MachineSettings {
    pub fn install(&self) -> Option<PathBuf> {
        self.install_dir
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
    }

    /// The server's executable, if the install folder holds one.
    pub fn exe(&self) -> Option<PathBuf> {
        self.install().map(|d| d.join(EXE)).filter(|p| p.is_file())
    }
}

/// A typed install folder, tidied: trimmed, unquoted, and the folder rather than the exe when
/// the exe's own path was pasted. `None` for nothing.
pub fn normalize_install(dir: &str) -> Option<String> {
    let dir = dir.trim().trim_matches('"').trim();
    if dir.is_empty() {
        return None;
    }
    let path = Path::new(dir);
    let is_exe = path
        .file_name()
        .and_then(|f| f.to_str())
        .is_some_and(|f| f.eq_ignore_ascii_case(EXE));
    if is_exe {
        if let Some(parent) = path.parent() {
            return Some(parent.to_string_lossy().into_owned());
        }
    }
    Some(dir.trim_end_matches(['\\', '/']).to_string())
}

/// Why these machine settings cannot be used, if they cannot. `app_port` is the port this app
/// listens on, which the HTTP API must not take.
pub fn check_machine(m: &MachineSettings, app_port: u16) -> Result<(), String> {
    if let Some(dir) = m.install() {
        if !dir.join(EXE).is_file() {
            return Err(format!(
                "There is no {EXE} in {} — point this at the \"Automobilista 2 - Dedicated \
                 Server\" folder Steam installed (Library → Tools).",
                dir.display()
            ));
        }
    }
    let ip = m.bind_ip.trim();
    if !ip.is_empty() && ip.parse::<std::net::IpAddr>().is_err() {
        return Err(
            "The bind address must be empty (every network card) or an IP address such as \
             192.168.1.10."
                .into(),
        );
    }
    let ports = [m.steam_port, m.host_port, m.query_port, m.http_api_port];
    if ports.contains(&0) {
        return Err("Ports run from 1 to 65535.".into());
    }
    for (i, p) in ports.iter().enumerate() {
        if ports[i + 1..].contains(p) {
            return Err(format!(
                "Port {p} is used twice — the Steam, host, query and HTTP API ports must all \
                 be different."
            ));
        }
    }
    if m.http_api_port == app_port {
        return Err(format!(
            "Port {app_port} is the one this app already listens on — give the HTTP API \
             another, such as 9000."
        ));
    }
    Ok(())
}

// ── A named setup ────────────────────────────────────────────────────────────────────────────

/// A track, class or car, by the id the server matches and the name it had when chosen — kept
/// so a setup still says what it meant when the lists have changed under it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Pick {
    pub id: i64,
    #[serde(default)]
    pub name: String,
}

/// Which cars may be raced.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cars {
    /// Any car the players pick.
    #[default]
    Any,
    /// Any car of one class.
    Class(Pick),
    /// Any car of several classes racing together — the first is the main class, then up to
    /// [`MAX_EXTRA_CLASSES`] more.
    Classes { classes: Vec<Pick> },
    /// Everyone in the same car.
    Car(Pick),
}

/// Classes a multi-class grid may add to its main one — the server's own limit.
pub const MAX_EXTRA_CLASSES: usize = 3;

/// One `setups/<name>.json`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct ServerSetup {
    /// The name players see in the server browser.
    pub server_name: String,
    /// Empty for none.
    pub password: String,
    /// The most players who may join.
    pub max_players: u32,
    /// Check joining players with Steam (VAC bans).
    pub secure: bool,
    /// Whether this setup decides the session (`true`) or the first player to join sets up the
    /// lobby in the game (`false`).
    pub server_controls_setup: bool,
    /// Used only when [`Self::server_controls_setup`] is on.
    pub session: SessionSetup,
    /// Ballast, power and drag per driver — whoever sets up the session.
    pub handicaps: Handicaps,
}

/// The server's per-driver success ballast and performance scalars (`ballastFile`,
/// `powerScalarFile`, `dragScalarFile`), matched on each player's Steam ID. Everyone not listed
/// gets the defaults.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Handicaps {
    pub default_ballast_kg: u32,
    pub default_power: f64,
    pub default_drag: f64,
    pub drivers: Vec<DriverHandicap>,
}

impl Default for Handicaps {
    fn default() -> Self {
        Self {
            default_ballast_kg: 0,
            default_power: 1.0,
            default_drag: 1.0,
            drivers: Vec::new(),
        }
    }
}

impl Handicaps {
    /// Whether anything differs from no handicap at all — else the files are left out.
    pub fn in_use(&self) -> bool {
        !self.drivers.is_empty() || *self != Self::default()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct DriverHandicap {
    /// The 64-bit Steam ID the server matches, as digits.
    pub steam_id: String,
    /// For the form only; the server never sees it.
    pub name: String,
    pub ballast_kg: u32,
    pub power: f64,
    pub drag: f64,
}

impl Default for DriverHandicap {
    fn default() -> Self {
        Self {
            steam_id: String::new(),
            name: String::new(),
            ballast_kg: 0,
            power: 1.0,
            drag: 1.0,
        }
    }
}

/// The most ballast a driver may carry. The server sets no limit; this one catches a typo.
pub const MAX_BALLAST_KG: u32 = 500;
/// The range the server clamps power and drag scalars to — refused outside it, so the form
/// never shows a number the race does not use.
pub const SCALAR_RANGE: std::ops::RangeInclusive<f64> = 0.9..=1.1;

fn check_handicaps(h: &Handicaps) -> Result<(), String> {
    let check = |who: &str, kg: u32, power: f64, drag: f64| {
        if kg > MAX_BALLAST_KG {
            return Err(format!("{who}: ballast runs from 0 to {MAX_BALLAST_KG} kg."));
        }
        for (what, v) in [("power", power), ("drag", drag)] {
            if !SCALAR_RANGE.contains(&v) {
                return Err(format!(
                    "{who}: the {what} scalar runs from 0.9 to 1.1 — the server clamps anything \
                     else to that."
                ));
            }
        }
        Ok(())
    };
    check("Everyone else", h.default_ballast_kg, h.default_power, h.default_drag)?;
    for (i, d) in h.drivers.iter().enumerate() {
        let id = d.steam_id.trim();
        let who = if d.name.trim().is_empty() {
            format!("Driver {}", i + 1)
        } else {
            d.name.trim().to_string()
        };
        if id.is_empty() || id.len() > 20 || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err(format!(
                "{who}: a Steam ID is the long number of the player's Steam account, such as \
                 76561198000000001."
            ));
        }
        if h.drivers[..i].iter().any(|o| o.steam_id.trim() == id) {
            return Err(format!("The Steam ID {id} is listed twice."));
        }
        check_text(&who, &d.name, true)?;
        check(&who, d.ballast_kg, d.power, d.drag)?;
    }
    Ok(())
}

/// The three files the server reads the handicaps from, as (path, contents) — none when no
/// handicap is set. Each has the sample's shape: `enabled`, a default, and `drivers` by Steam ID.
pub fn handicap_files(setup: &ServerSetup, places: &CfgPlaces) -> Vec<(PathBuf, String)> {
    let h = &setup.handicaps;
    if !h.in_use() {
        return Vec::new();
    }
    let file = |default_key: &str, default: Value, value: &dyn Fn(&DriverHandicap) -> Value| {
        let drivers: Map<String, Value> = h
            .drivers
            .iter()
            .map(|d| (d.steam_id.trim().to_string(), value(d)))
            .collect();
        let v = json!({ "enabled": true, default_key: default, "drivers": drivers });
        serde_json::to_string_pretty(&v).unwrap_or_default()
    };
    vec![
        (
            places.ballast.clone(),
            file("defaultBallastKg", json!(h.default_ballast_kg), &|d| json!(d.ballast_kg)),
        ),
        (
            places.power.clone(),
            file("defaultPowerScalar", json!(h.default_power), &|d| json!(d.power)),
        ),
        (
            places.drag.clone(),
            file("defaultDragScalar", json!(h.default_drag), &|d| json!(d.drag)),
        ),
    ]
}

impl Default for ServerSetup {
    fn default() -> Self {
        Self {
            server_name: "AMS2 Career server".into(),
            password: String::new(),
            max_players: 24,
            secure: true,
            server_controls_setup: false,
            session: SessionSetup::default(),
            handicaps: Handicaps::default(),
        }
    }
}

/// One session of the weekend — practice, qualifying or the race — as the server sets it: when
/// it starts, how its clock and weather move, and how much rubber the track starts with.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct StageSetup {
    /// Hour of day the session starts, 0–23.
    pub start_hour: u32,
    /// 0 stops the clock; otherwise how many times faster than real time it runs (1–60 — the
    /// game rounds to the nearest step it offers).
    pub time_progression: u32,
    /// 0 is the real weather at the track; 1–4 blend the slots in [`Self::weather`].
    pub weather_slots: u32,
    pub weather: Vec<String>,
    /// As [`Self::time_progression`], for the forecast.
    pub weather_progression: u32,
    /// A `livetrack_preset` name: how rubbered-in (or wet) the track starts.
    pub live_track: String,
}

impl Default for StageSetup {
    /// What the server holds when nothing is set, bar the weather: one clear slot rather than
    /// the real weather, so a new setup races what it says.
    fn default() -> Self {
        Self {
            start_hour: 14,
            time_progression: 0,
            weather_slots: 1,
            weather: vec!["Clear".into(); 4],
            weather_progression: 0,
            live_track: "Default Progressing".into(),
        }
    }
}

/// The session a setup decides when the server controls the lobby. Enum settings and flags are
/// stored by *name* (`FULL`, `Clear`, `ABS_ALLOWED`) — readable in the file, and the same across
/// server builds — and turned into the server's numbers when `server.cfg` is written.
///
/// Every default is what the server itself holds when the setting is left out (read off a
/// running server), so a setting the user never touches races exactly as before.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct SessionSetup {
    /// `None` lets the host pick the track.
    pub track: Option<Pick>,
    pub cars: Cars,
    /// Cars on the grid, players and AI together.
    pub grid_size: u32,
    /// 0–100, for AI filling the grid.
    pub ai_difficulty: u32,
    /// A `grid_positions` name: where the host starts (`Default`, `Random`, …).
    pub grid_order: String,

    pub practice_minutes: u32,
    pub qualify_minutes: u32,
    /// Laps, or minutes when [`Self::timed_race`].
    pub race_length: u32,
    pub timed_race: bool,
    /// A timed race runs one more full lap after the clock.
    pub extra_lap: bool,
    /// `YYYY-MM-DD`; `None` races on the track's own date.
    pub race_date: Option<String>,
    pub practice: StageSetup,
    pub qualifying: StageSetup,
    pub race: StageSetup,

    /// A `privatesession` name: whether drivers qualify alone.
    pub private_qualifying: String,
    /// Times a driver may leave the pits in qualifying; 0 for no limit, else 1–15.
    pub qualify_stint_limit: u32,
    /// Laps per qualifying run, in- and out-laps included; 0 for no limit, else 3–15.
    pub qualify_lap_limit: u32,

    pub rolling_start: bool,
    /// Counts only with a rolling start; kept as set, so ticking the rolling start back on
    /// brings it back.
    pub formation_lap: bool,
    pub mandatory_pit_stop: bool,
    /// Tyres a mandatory stop must change, 0–4.
    pub mandatory_pit_stop_tyres: u32,
    /// A `scheduledfcy` name: a full-course yellow guaranteed at a point of the race.
    pub scheduled_fcy: String,

    pub damage: String,
    /// A `damage_scale` name: how hard a hit has to be to do damage.
    pub damage_scale: String,
    /// A `random_failures` name.
    pub random_failures: String,
    pub tire_wear: String,
    pub fuel_usage: String,
    pub refuelling: bool,
    pub penalties: String,
    /// Track-limit warnings before a penalty; 0 for no cut penalties, else 1–50.
    pub allowed_cuts: u32,
    pub drive_through_penalty: bool,
    /// Crossing the white line at the pit exit.
    pub pit_exit_penalty: bool,
    pub full_course_yellows: bool,
    /// A `pit_control` name: who drives the car down the pit lane.
    pub pit_control: String,
    /// km/h, 40–200 in steps of 5; 0 keeps the track's own limit.
    pub pit_speed_limit: u32,
    pub allowed_views: String,

    /// The results screen moves on to the next session when the host does nothing.
    pub auto_advance: bool,
    /// An `online_rep` name, `U` (anyone) to `S`.
    pub min_safety_rank: String,
    /// 100–5000; 100 lets anyone in.
    pub min_strength: u32,
    /// Session flag names; [`APP_FLAGS`] are ignored here.
    pub flags: Vec<String>,
}

impl Default for SessionSetup {
    /// Lengths, damage, wear and aids from the server's own `sms_rotate` defaults (ten minutes
    /// each of practice and qualifying, a ten-lap race, full damage, standard wear, real-world
    /// aids); everything else as the server holds it unset.
    fn default() -> Self {
        Self {
            track: None,
            cars: Cars::Any,
            grid_size: 24,
            ai_difficulty: 50,
            grid_order: "Default".into(),
            practice_minutes: 10,
            qualify_minutes: 10,
            race_length: 10,
            timed_race: false,
            extra_lap: false,
            race_date: None,
            practice: StageSetup::default(),
            qualifying: StageSetup::default(),
            race: StageSetup::default(),
            private_qualifying: "Off".into(),
            qualify_stint_limit: 0,
            qualify_lap_limit: 0,
            rolling_start: false,
            formation_lap: false,
            mandatory_pit_stop: false,
            mandatory_pit_stop_tyres: 0,
            scheduled_fcy: "Off".into(),
            damage: "FULL".into(),
            damage_scale: "LOW".into(),
            random_failures: "OFF".into(),
            tire_wear: "STANDARD".into(),
            fuel_usage: "STANDARD".into(),
            refuelling: true,
            penalties: "FULL".into(),
            allowed_cuts: 0,
            drive_through_penalty: false,
            pit_exit_penalty: false,
            full_course_yellows: false,
            pit_control: "Auto".into(),
            pit_speed_limit: 0,
            allowed_views: "Any".into(),
            auto_advance: false,
            min_safety_rank: "U".into(),
            min_strength: 100,
            flags: [
                "ALLOW_CUSTOM_VEHICLE_SETUP",
                "ABS_ALLOWED",
                "SC_ALLOWED",
                "TCS_ALLOWED",
                "FORCE_REALISTIC_DRIVING_AIDS",
                "FILL_SESSION_WITH_AI",
                "AUTO_START_ENGINE",
                "PIT_SPEED_LIMITER",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}

impl SessionSetup {
    /// The three sessions of the weekend, with how a sentence names each and the prefix of
    /// its attributes.
    pub fn stages(&self) -> [(&StageSetup, &'static str, &'static str); 3] {
        [
            (&self.practice, "practice", "Practice"),
            (&self.qualifying, "qualifying", "Qualify"),
            (&self.race, "race", "Race"),
        ]
    }
}

fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A `YYYY-MM-DD` race date as year, month and day, or why it is not one.
pub fn race_date(text: &str) -> Result<(u32, u32, u32), String> {
    let bad = || format!("\u{201c}{text}\u{201d} is not a date — write it as YYYY-MM-DD.");
    let mut parts = text.trim().split('-');
    let (Some(y), Some(m), Some(d), None) = (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(bad());
    };
    let (Ok(y), Ok(m), Ok(d)) = (y.parse::<u32>(), m.parse::<u32>(), d.parse::<u32>()) else {
        return Err(bad());
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(bad()),
    };
    if !(1900..=2100).contains(&y) || d == 0 || d > days {
        return Err(bad());
    }
    Ok((y, m, d))
}

/// Text the server's config cannot hold safely. Its strings are JSON-like but undocumented, so
/// rather than trust an escape it may not read — and fall back to defaults, which means no
/// password — the two characters that would need one are refused.
fn check_text(what: &str, s: &str, may_be_empty: bool) -> Result<(), String> {
    if !may_be_empty && s.trim().is_empty() {
        return Err(format!("{what} cannot be empty."));
    }
    if s.chars().count() > 63 {
        return Err(format!("{what} is longer than 63 characters."));
    }
    if s.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        return Err(format!(
            "{what} cannot contain \" or \\ — the server's config file has no safe way to \
             write them."
        ));
    }
    Ok(())
}

/// Why `setup` cannot be raced, if it cannot. With `lists`, also that every track, car and
/// setting it names is one the server knows; without them only the ranges are checked, and
/// [`build_cfg`] refuses at start instead.
pub fn check_setup(setup: &ServerSetup, lists: Option<&ServerLists>) -> Result<(), String> {
    check_text("The server name", &setup.server_name, false)?;
    check_text("The password", &setup.password, true)?;
    if !(1..=MAX_GRID).contains(&setup.max_players) {
        return Err(format!(
            "Max players must be between 1 and {MAX_GRID} — the most AMS2 races online."
        ));
    }
    check_handicaps(&setup.handicaps)?;
    if !setup.server_controls_setup {
        return Ok(());
    }
    let s = &setup.session;
    if s.grid_size < setup.max_players || s.grid_size > MAX_GRID {
        return Err(format!(
            "The grid holds the players and any AI, so it must be between {} (the max players) \
             and {MAX_GRID}.",
            setup.max_players
        ));
    }
    if s.practice_minutes > 600 || s.qualify_minutes > 600 {
        return Err("Practice and qualifying run for at most 600 minutes.".into());
    }
    if s.race_length == 0 || s.race_length > 500 {
        return Err("A race runs for 1 to 500 laps or minutes.".into());
    }
    if s.ai_difficulty > 100 {
        return Err("AI difficulty runs from 0 to 100.".into());
    }
    for (stage, what, _) in s.stages() {
        if stage.start_hour > 23 {
            return Err(format!("The {what} start hour runs from 0 to 23."));
        }
        if stage.weather_slots > 4 {
            return Err(format!(
                "{} weather has 0 to 4 slots — 0 uses the real weather at the track.",
                capitalized(what)
            ));
        }
        if stage.time_progression > 60 || stage.weather_progression > 60 {
            return Err(format!(
                "Time and weather in {what} run at most 60 times faster than real time."
            ));
        }
    }
    if let Some(date) = &s.race_date {
        race_date(date)?;
    }
    if s.qualify_stint_limit > 15 {
        return Err("Qualifying allows at most 15 runs from the pits — 0 for no limit.".into());
    }
    if s.qualify_lap_limit != 0 && !(3..=15).contains(&s.qualify_lap_limit) {
        return Err("A qualifying run is limited to 3 to 15 laps — 0 for no limit.".into());
    }
    if s.mandatory_pit_stop_tyres > 4 {
        return Err("A mandatory stop changes 0 to 4 tyres.".into());
    }
    if s.allowed_cuts > 50 {
        return Err("Up to 50 track-limit warnings before a penalty — 0 for none.".into());
    }
    if s.pit_speed_limit != 0 && !(40..=200).contains(&s.pit_speed_limit) {
        return Err("The pit speed limit runs from 40 to 200 km/h — 0 keeps the track's own.".into());
    }
    if !(100..=5000).contains(&s.min_strength) {
        return Err("The minimum online strength runs from 100 (anyone) to 5000.".into());
    }
    if let Cars::Classes { classes } = &s.cars {
        if classes.len() < 2 || classes.len() > 1 + MAX_EXTRA_CLASSES {
            return Err(format!(
                "A multi-class grid races 2 to {} classes.",
                1 + MAX_EXTRA_CLASSES
            ));
        }
        for (i, c) in classes.iter().enumerate() {
            if classes[..i].iter().any(|d| d.id == c.id) {
                return Err(format!("The class {} is picked twice.", c.name));
            }
        }
    }
    if let Some(lists) = lists.filter(|l| l.is_usable()) {
        session_attributes(setup, lists)?;
    }
    Ok(())
}

/// The value of `name` in the server's enum `list`, as a sentence when it has none. `None` when
/// the lists hold no such enum at all — a cache fetched before the app asked for it — so the
/// attribute is left out and the server keeps its own value until the next start refreshes them.
fn enum_value(
    lists: &ServerLists,
    list: &str,
    what: &str,
    name: &str,
) -> Result<Option<i64>, String> {
    if !lists.enums.contains_key(list) {
        return Ok(None);
    }
    lists.enum_value(list, name).map(Some).ok_or_else(|| {
        format!("{what} “{name}” is not a setting this server knows — pick one from the list.")
    })
}

fn bit(on: bool) -> Value {
    json!(i64::from(on))
}

fn flag(lists: &ServerLists, name: &str) -> Result<i64, String> {
    lists
        .flag_value(name)
        .ok_or_else(|| format!("The flag {name} is not one this server knows."))
}

/// The `sessionAttributes` of a setup the server controls, in the server's numbers.
///
/// The `ServerControls…` switches and the `FORCE_…` flags are set from the car rule and the
/// track, never taken from the setup — the server needs both halves to restrict anything, and
/// one without the other is a lobby that looks locked and is not.
pub fn session_attributes(
    setup: &ServerSetup,
    lists: &ServerLists,
) -> Result<Map<String, Value>, String> {
    let s = &setup.session;
    let mut a = Map::new();
    let mut flags: i64 = 0;
    for name in &s.flags {
        if APP_FLAGS.iter().any(|f| f.eq_ignore_ascii_case(name)) {
            continue;
        }
        flags |= flag(lists, name)?;
    }
    if s.timed_race {
        flags |= flag(lists, "TIMED_RACE")?;
    }

    match &s.track {
        Some(pick) => {
            let track = lists.track(pick.id).ok_or_else(|| {
                format!(
                    "The track {} is not one this server lists any more — pick it again.",
                    pick.name
                )
            })?;
            if track.grid_size > 0 && s.grid_size > track.grid_size {
                return Err(format!(
                    "{} has {} grid slots — lower the grid to {} or pick another track.",
                    track.name, track.grid_size, track.grid_size
                ));
            }
            a.insert("ServerControlsTrack".into(), json!(1));
            a.insert("TrackId".into(), json!(pick.id));
        }
        None => {
            a.insert("ServerControlsTrack".into(), json!(0));
        }
    }

    match &s.cars {
        Cars::Any => {
            a.insert("ServerControlsVehicleClass".into(), json!(0));
            a.insert("ServerControlsVehicle".into(), json!(0));
        }
        Cars::Class(pick) => {
            lists.class(pick.id).ok_or_else(|| {
                format!(
                    "The class {} is not one this server lists any more — pick it again.",
                    pick.name
                )
            })?;
            a.insert("ServerControlsVehicleClass".into(), json!(1));
            a.insert("VehicleClassId".into(), json!(pick.id));
            a.insert("ServerControlsVehicle".into(), json!(0));
            flags |= flag(lists, "FORCE_SAME_VEHICLE_CLASS")?;
        }
        Cars::Classes { classes } => {
            for pick in classes {
                lists.class(pick.id).ok_or_else(|| {
                    format!(
                        "The class {} is not one this server lists any more — pick it again.",
                        pick.name
                    )
                })?;
            }
            let (main, extra) = classes
                .split_first()
                .ok_or("A multi-class grid needs its classes picked.")?;
            a.insert("ServerControlsVehicleClass".into(), json!(1));
            a.insert("VehicleClassId".into(), json!(main.id));
            a.insert("ServerControlsVehicle".into(), json!(0));
            a.insert("MultiClassSlots".into(), json!(extra.len()));
            for (i, pick) in extra.iter().enumerate() {
                a.insert(format!("MultiClassSlot{}", i + 1), json!(pick.id));
            }
            flags |= flag(lists, "FORCE_MULTI_VEHICLE_CLASS")?;
        }
        Cars::Car(pick) => {
            lists.vehicle(pick.id).ok_or_else(|| {
                format!(
                    "The car {} is not one this server lists any more — pick it again.",
                    pick.name
                )
            })?;
            a.insert("ServerControlsVehicle".into(), json!(1));
            a.insert("VehicleModelId".into(), json!(pick.id));
            a.insert("ServerControlsVehicleClass".into(), json!(0));
            flags |= flag(lists, "FORCE_IDENTICAL_VEHICLES")?;
        }
    }

    if !matches!(s.cars, Cars::Classes { .. }) {
        a.insert("MultiClassSlots".into(), json!(0));
    }

    a.insert("GridSize".into(), json!(s.grid_size));
    a.insert("MaxPlayers".into(), json!(setup.max_players));
    a.insert("OpponentDifficulty".into(), json!(s.ai_difficulty));
    a.insert("PracticeLength".into(), json!(s.practice_minutes));
    a.insert("QualifyLength".into(), json!(s.qualify_minutes));
    a.insert("RaceLength".into(), json!(s.race_length));
    a.insert("Flags".into(), json!(flags));

    let mut enums: Vec<(&str, &str, String, &str)> = vec![
        ("damage", "Damage", "DamageType".into(), &s.damage),
        ("damage_scale", "Damage scale", "DamageScale".into(), &s.damage_scale),
        ("random_failures", "Random failures", "DamageRandomFailures".into(), &s.random_failures),
        ("tire_wear", "Tyre wear", "TireWearType".into(), &s.tire_wear),
        ("fuel_usage", "Fuel use", "FuelUsageType".into(), &s.fuel_usage),
        ("penalties", "Penalties", "PenaltiesType".into(), &s.penalties),
        ("allowed_view", "Camera views", "AllowedViews".into(), &s.allowed_views),
        ("pit_control", "Pit control", "ManualPitStops".into(), &s.pit_control),
        ("grid_positions", "Grid order", "GridLayout".into(), &s.grid_order),
        ("privatesession", "Private qualifying", "QualifyPrivateSession".into(), &s.private_qualifying),
        ("scheduledfcy", "Scheduled full-course yellow", "RaceScheduledFullCourseYellow".into(), &s.scheduled_fcy),
        ("online_rep", "Minimum safety rank", "MinimumOnlineRank".into(), &s.min_safety_rank),
    ];
    for (stage, _, prefix) in s.stages() {
        a.insert(format!("{prefix}DateHour"), json!(stage.start_hour));
        a.insert(format!("{prefix}DateProgression"), json!(stage.time_progression));
        a.insert(format!("{prefix}WeatherProgression"), json!(stage.weather_progression));
        a.insert(format!("{prefix}WeatherSlots"), json!(stage.weather_slots));
        enums.push((
            "livetrack_preset",
            "Track rubber",
            format!("{prefix}LiveTrackPreset"),
            &stage.live_track,
        ));
        if stage.weather_slots > 0 {
            // Every slot is written, so the server is never sent a gap; one beyond the count,
            // or left empty, repeats the first — the form hides those, so they are not checked.
            let first = stage.weather.first().map(String::as_str).unwrap_or("Clear");
            for slot in 1..=4usize {
                let name = stage
                    .weather
                    .get(slot - 1)
                    .filter(|_| slot <= stage.weather_slots as usize)
                    .map(String::as_str)
                    .filter(|w| !w.is_empty())
                    .unwrap_or(first);
                enums.push(("weather", "Weather", format!("{prefix}WeatherSlot{slot}"), name));
            }
        }
    }
    for (list, what, key, name) in enums {
        if let Some(value) = enum_value(lists, list, what, name)? {
            a.insert(key, json!(value));
        }
    }

    if let Some(date) = &s.race_date {
        let (y, m, d) = race_date(date)?;
        a.insert("RaceDateYear".into(), json!(y));
        a.insert("RaceDateMonth".into(), json!(m));
        a.insert("RaceDateDay".into(), json!(d));
    }
    a.insert("RaceExtraLap".into(), bit(s.extra_lap));
    a.insert("QualifyStintLimit".into(), json!(s.qualify_stint_limit));
    a.insert("QualifyLapLimit".into(), json!(s.qualify_lap_limit));
    a.insert("RaceRollingStart".into(), bit(s.rolling_start));
    a.insert("RaceFormationLap".into(), bit(s.rolling_start && s.formation_lap));
    a.insert("RaceMandatoryPitStops".into(), bit(s.mandatory_pit_stop));
    a.insert(
        "RaceMandatoryPitStopsMinTyres".into(),
        json!(if s.mandatory_pit_stop { s.mandatory_pit_stop_tyres } else { 0 }),
    );
    a.insert("DisablePitstopRefuelling".into(), bit(!s.refuelling));
    a.insert("AllowedCutsBeforePenalty".into(), json!(s.allowed_cuts));
    a.insert("DriveThroughPenalty".into(), bit(s.drive_through_penalty));
    a.insert("PitWhiteLinePenalty".into(), bit(s.pit_exit_penalty));
    a.insert("FullCourseYellows".into(), bit(s.full_course_yellows));
    a.insert("PitSpeedLimit".into(), json!(s.pit_speed_limit));
    a.insert("AutoAdvanceSession".into(), bit(s.auto_advance));
    a.insert("MinimumOnlineStrength".into(), json!(s.min_strength));
    Ok(a)
}

/// Where the server keeps its addon data — inside the settings folder, so the app never writes
/// into the Steam install.
pub struct CfgPlaces {
    pub lua_config: PathBuf,
    pub lua_output: PathBuf,
    /// The handicap files, written beside `server.cfg` when a setup has handicaps.
    pub ballast: PathBuf,
    pub power: PathBuf,
    pub drag: PathBuf,
}

impl CfgPlaces {
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            lua_config: folder.join(LUA_CONFIG_DIR),
            lua_output: folder.join(LUA_OUTPUT_DIR),
            ballast: folder.join("driver_ballast.json"),
            power: folder.join("driver_power_scalar.json"),
            drag: folder.join("driver_drag_scalar.json"),
        }
    }
}

/// What the server says when a setup that controls the session is started with no lists.
pub const NO_LISTS: &str = "This setup decides the session, and the app does not yet know this \
     server's tracks and cars. Start once with \"The first player to join sets up the lobby\" \
     — the app loads the lists from the running server — then switch back.";

/// Who may use each access level of the server's HTTP API: whoever can connect.
///
/// **Written out in full, never left to defaults.** A config without `httpApiAccessFilters` has
/// *no* rules, and the server refuses every `private` request — `/api/session/status` and its
/// own web page included — even from `127.0.0.1`. The sample config's "defaults" are only its
/// own lines.
///
/// **And not filtered by address.** The sample's `ip-accept` for `127.0.0.1/32` never matched on
/// a real server: every `private` request from this computer fell through to the `reject` after
/// it, which drops the connection without an answer. What keeps the API on this computer is
/// [`build_cfg`] binding it to `127.0.0.1` (`httpApiInterface`), so nothing else can connect —
/// the same reach the address rule was meant to give, without depending on its matching.
fn http_api_access_filters() -> Value {
    let anyone_who_connects = json!([{ "type": "accept" }]);
    json!({
        "public": anyone_who_connects.clone(),
        "private": anyone_who_connects.clone(),
        "admin": anyone_who_connects,
    })
}

/// A path as the server's config writes it: forward slashes, which Windows accepts and which
/// need no escaping in its strings.
fn slashed(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// The `server.cfg` that runs `setup` on this computer.
///
/// Written in the plain `key : value` form of the server's own samples, every value serialized
/// as JSON. The HTTP API is always on and always on `127.0.0.1` (the app reads status and lists
/// from it), and the Lua addons are fixed to the three that only greet and count: `sms_rotate`
/// is left out on purpose, because it overwrites the session with its own sample rotation.
pub fn build_cfg(
    setup_name: &str,
    machine: &MachineSettings,
    setup: &ServerSetup,
    lists: Option<&ServerLists>,
    places: &CfgPlaces,
) -> Result<String, String> {
    check_setup(setup, lists)?;
    let attributes = if setup.server_controls_setup {
        let lists = lists.filter(|l| l.is_usable()).ok_or(NO_LISTS)?;
        Some(session_attributes(setup, lists)?)
    } else {
        None
    };
    // The session can never be larger than this, so when the server sets the grid it is the
    // grid; when the host does, it is the most players the host may let in.
    let max_count = if setup.server_controls_setup {
        setup.session.grid_size
    } else {
        setup.max_players
    };
    let entries: [(&str, Value); 31] = [
        ("logLevel", json!("info")),
        ("eventsLogSize", json!(10000)),
        ("name", json!(setup.server_name.trim())),
        ("secure", json!(setup.secure)),
        ("password", json!(setup.password)),
        ("maxPlayerCount", json!(max_count)),
        ("bindIP", json!(machine.bind_ip.trim())),
        ("steamPort", json!(machine.steam_port)),
        ("hostPort", json!(machine.host_port)),
        ("queryPort", json!(machine.query_port)),
        ("sleepWaiting", json!(50)),
        ("sleepActive", json!(10)),
        ("sportsPlay", json!(false)),
        ("enableHttpApi", json!(true)),
        ("httpApiLogLevel", json!("warning")),
        ("httpApiInterface", json!("127.0.0.1")),
        ("httpApiPort", json!(machine.http_api_port)),
        ("httpApiExtraHeaders", json!({})),
        ("httpApiAccessLevels", json!({})),
        ("httpApiAccessFilters", http_api_access_filters()),
        ("httpApiUsers", json!({})),
        ("httpApiGroups", json!({})),
        ("staticWebFiles", json!("web_files")),
        ("enableLuaApi", json!(true)),
        ("luaAddonRoot", json!("lua")),
        ("luaConfigRoot", json!(slashed(&places.lua_config))),
        ("luaOutputRoot", json!(slashed(&places.lua_output))),
        ("luaApiAddons", json!(["sms_base", "sms_motd", "sms_stats"])),
        ("luaAllowedLibraries", json!(["lib_rotate"])),
        ("allowEmptyJoin", json!(true)),
        ("controlGameSetup", json!(setup.server_controls_setup)),
    ];
    let mut out = format!(
        "// Written by AMS2 Career from the server setup \"{setup_name}\" every time it starts \
         the server.\n// Change the setup in the app's Server tab: anything edited here is \
         replaced on the next start.\n\n"
    );
    for (key, value) in entries {
        out.push_str(&format!("{key} : {value}\n"));
    }
    if setup.handicaps.in_use() {
        for (key, path) in [
            ("ballastFile", &places.ballast),
            ("powerScalarFile", &places.power),
            ("dragScalarFile", &places.drag),
        ] {
            out.push_str(&format!("{key} : {}\n", json!(slashed(path))));
        }
    }
    if let Some(attributes) = attributes {
        let text = serde_json::to_string_pretty(&Value::Object(attributes))
            .map_err(|e| e.to_string())?;
        out.push_str(&format!("sessionAttributes : {text}\n"));
    }
    Ok(out)
}

// ── Files ────────────────────────────────────────────────────────────────────────────────────

/// A JSON file as `T`: `None` when there is no such file, an error when it exists but cannot be
/// read. A leading BOM is skipped, as for every JSON file the app reads.
fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
        Ok(text) => serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text))
            .map(Some)
            .map_err(|e| e.to_string()),
    }
}

/// Writes `text` to `path` through a temp file renamed into place, so a reader sees the old file
/// or the new one and never half of one. Creates the folder.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// [`write_atomic`] of `value` as JSON — unless `path` exists and cannot be read as `T`, which
/// would mean overwriting something the user has that the app never loaded.
fn write_json<T: Serialize + DeserializeOwned>(path: &Path, value: &T) -> Result<(), String> {
    if let Err(e) = read_json::<T>(path) {
        return Err(format!(
            "refusing to overwrite {}: it exists but could not be read ({e}). Fix or delete it — \
             nothing in it has been changed.",
            path.display()
        ));
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_atomic(path, &text)
}

/// `server.json`, or the defaults when there is none yet.
pub fn read_machine(folder: &Path) -> Result<MachineSettings, String> {
    read_json(&folder.join(MACHINE_FILE)).map(Option::unwrap_or_default)
}

pub fn write_machine(folder: &Path, machine: &MachineSettings) -> Result<(), String> {
    write_json(&folder.join(MACHINE_FILE), machine)
}

pub fn machine_path(folder: &Path) -> PathBuf {
    folder.join(MACHINE_FILE)
}

fn setup_path(folder: &Path, name: &str) -> PathBuf {
    folder.join(SETUPS_DIR).join(format!("{name}.json"))
}

/// One setup in the list, and why it cannot be loaded if it cannot.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct SetupEntry {
    pub name: String,
    pub error: Option<String>,
}

/// Every setup in the folder, sorted by name in any case. One that will not parse is still
/// listed, with its error, so it is seen rather than silently missing.
pub fn list_setups(folder: &Path) -> Vec<SetupEntry> {
    let Ok(dir) = std::fs::read_dir(folder.join(SETUPS_DIR)) else {
        return Vec::new();
    };
    let mut out: Vec<SetupEntry> = dir
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let is_json = path
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("json"));
            if !is_json || !path.is_file() {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_string();
            Some(SetupEntry {
                error: read_json::<ServerSetup>(&path).err(),
                name,
            })
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// The stored spelling of the setup called `name` in any case — Windows will not hold `GT3` and
/// `gt3` side by side, so neither may the list.
pub fn existing_name(folder: &Path, name: &str) -> Option<String> {
    list_setups(folder)
        .into_iter()
        .map(|e| e.name)
        .find(|n| n.eq_ignore_ascii_case(name))
}

/// The setup called `name`: `None` when there is none, an error when it cannot be read.
pub fn read_setup(folder: &Path, name: &str) -> Result<Option<ServerSetup>, String> {
    let Some(mut v) = read_json::<Value>(&setup_path(folder, name))? else {
        return Ok(None);
    };
    upgrade_setup(&mut v);
    serde_json::from_value(v).map(Some).map_err(|e| e.to_string())
}

/// The first version kept one start hour and one weather — the race's — at the top of the
/// session. They become the race's own, so a setup saved then still races what it said; practice
/// and qualifying start from the defaults. The file itself changes only when the setup is saved.
fn upgrade_setup(v: &mut Value) {
    let Some(session) = v.get_mut("session").and_then(Value::as_object_mut) else {
        return;
    };
    if session.contains_key("race") {
        return;
    }
    let mut race = Map::new();
    for key in ["start_hour", "weather_slots", "weather"] {
        if let Some(value) = session.remove(key) {
            race.insert(key.to_string(), value);
        }
    }
    if !race.is_empty() {
        session.insert("race".into(), Value::Object(race));
    }
}

pub fn write_setup(folder: &Path, name: &str, setup: &ServerSetup) -> Result<(), String> {
    write_json(&setup_path(folder, name), setup)
}

pub fn rename_setup(folder: &Path, from: &str, to: &str) -> Result<(), String> {
    std::fs::rename(setup_path(folder, from), setup_path(folder, to)).map_err(|e| e.to_string())
}

pub fn delete_setup(folder: &Path, name: &str) -> Result<(), String> {
    std::fs::remove_file(setup_path(folder, name)).map_err(|e| e.to_string())
}

/// The cached lists, if there are any that can be read. A cache, not the user's data: one that
/// will not parse is simply fetched again and written over.
pub fn read_lists(folder: &Path) -> Option<ServerLists> {
    read_json(&folder.join(LISTS_FILE)).ok().flatten()
}

pub fn write_lists(folder: &Path, lists: &ServerLists) -> Result<(), String> {
    let text = serde_json::to_string_pretty(lists).map_err(|e| e.to_string())?;
    write_atomic(&folder.join(LISTS_FILE), &text)
}

#[cfg(test)]
#[path = "../tests/game/server_setups.rs"]
mod tests;
