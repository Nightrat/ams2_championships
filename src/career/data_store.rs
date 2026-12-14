use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

/// One driver's position on a specific completed lap.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LapChartEntry {
    pub lap: u32,
    pub driver: String,
    pub position: u32,
}

/// Final result for one participant in a recorded session.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SessionResult {
    pub name: String,
    #[serde(default)]
    pub car_name: String,
    #[serde(default)]
    pub car_class: String,
    pub race_position: u32,
    pub laps_completed: u32,
    pub fastest_lap: f32,
    pub last_lap: f32,
    pub dnf: bool,
    /// True when this result belongs to the human player (mViewedParticipantIndex at capture time).
    #[serde(default)]
    pub is_player: bool,
}
/// A race session captured from the AMS2 shared memory.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RecordedSession {
    /// Unique ID — Unix timestamp in seconds as a string.
    pub id: String,
    /// Unix timestamp (seconds since epoch) when the session was recorded.
    pub recorded_at: u64,
    pub track: String,
    #[serde(default)]
    pub track_variation: String,
    #[serde(default)]
    pub car_name: String,
    #[serde(default)]
    pub car_class: String,
    /// session_state from AMS2: 1=Practice, 3=Qualify, 5=Race — see [`SESSION_RACE`].
    pub session_type: u32,
    pub results: Vec<SessionResult>,
    /// Empty in every folder save: the chart lives in `laps/<id>.json` beside the career, and
    /// is read only when someone opens that session's chart. See [`crate::career::lap_charts`] for why.
    /// Still filled for a legacy flat save, which has nowhere else to put it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lap_chart: Vec<LapChartEntry>,
}

/// A championship round — groups one or more sessions (Practice / Qualify / Race).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Round {
    /// Session IDs that belong to this round, in any order.
    pub session_ids: Vec<String>,
}

/// `session_type` of a race, as AMS2 reports it. The one session type that scores points, and
/// so the one that counts a round as raced.
pub const SESSION_RACE: u32 = 5;

/// `session_type` of a qualifying session.
pub const SESSION_QUALIFY: u32 = 3;

/// Points a race result scores under `points_system`: the entry for its position, nothing for a
/// retirement or a place past the end of the table. The one statement of the scoring rule, so
/// the standings and everything else that reads points off a result cannot disagree.
pub fn race_points(points_system: &[i32], position: u32, dnf: bool) -> i32 {
    if dnf || position == 0 {
        return 0;
    }
    points_system.get(position as usize - 1).copied().unwrap_or(0)
}

/// `session_type` of a practice session. Nothing is derived from practice — it scores no
/// points and feeds no rating — which is why the grid check leaves it alone.
pub const SESSION_PRACTICE: u32 = 1;

/// Lifecycle state of a championship.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "PascalCase")]
pub enum ChampionshipStatus {
    /// The one being raced right now. **At most one championship is `Active`**: setting it via
    /// `PATCH /api/championships/{id}` demotes whichever other one held it to [`Self::Progress`].
    /// That makes it the answer to "which championship is this session part of", which is what
    /// the Manage tab opens on and what the live timing grid reads its team names from.
    #[default]
    Active,
    /// Started, but not the one currently being raced.
    Progress,
    /// All rounds completed — winner determined.
    Final,
}

impl ChampionshipStatus {
    /// Where a season of this status is listed: the one being raced first, then the unfinished,
    /// then the finished.
    fn display_rank(&self) -> u8 {
        match self {
            ChampionshipStatus::Active => 0,
            ChampionshipStatus::Progress => 1,
            ChampionshipStatus::Final => 2,
        }
    }
}

/// The order seasons are listed in everywhere they are listed — status ([`ChampionshipStatus::
/// display_rank`]), then name, ignoring case. Takes the two fields rather than a type so the
/// stored [`Championship`] and the derived [`ChampionshipView`] sort the same way.
pub fn display_order(
    a: (&ChampionshipStatus, &str),
    b: (&ChampionshipStatus, &str),
) -> std::cmp::Ordering {
    a.0.display_rank()
        .cmp(&b.0.display_rank())
        .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        .then_with(|| a.1.cmp(b.1))
}

/// User-created championship grouping a set of rounds.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Championship {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub status: ChampionshipStatus,
    /// Points awarded for positions 1, 2, 3, … (may be shorter than field size).
    pub points_system: Vec<i32>,
    /// Whether to compute and display constructor (manufacturer) standings.
    #[serde(default)]
    pub manufacturer_scoring: bool,
    /// Ordered list of rounds.  Each round groups a Practice / Qualify / Race set.
    #[serde(default)]
    pub rounds: Vec<Round>,
    /// Legacy flat session list — migrated to rounds on load, never written back.
    #[serde(default, skip_serializing)]
    pub session_ids: Vec<String>,
    /// Filename (inside the configured Custom AI Drivers folder) of an AMS2 Custom AI Driver
    /// XML file. When set, driver display names are looked up in this file to show the
    /// team/livery name instead of the generic AMS2 car name/class.
    #[serde(default)]
    pub custom_ai_file: Option<String>,
    /// Manual team/car name override for the human player's result rows. AMS2's shared memory
    /// doesn't expose a livery/team field, and the player's profile name usually won't match
    /// a Custom AI Driver file entry, so this fills the same role for the player as
    /// `custom_ai_file` does for AI drivers.
    #[serde(default)]
    pub player_team: Option<String>,
    /// The one car of [`Self::player_team`] the player drives this season, and the roster driver
    /// they replace in it.
    ///
    /// A team usually runs two cars, and the team name alone accepts either — so a season could
    /// be raced in car #7 one weekend and #8 the next. In singleplayer it is chosen when signing
    /// (`custom_ai::seat_choices`) and kept until the contract is torn up. A season without a
    /// contract stores it the moment its assigned sessions show which car it is
    /// (`custom_ai::settle_seat`), and loses it again only when every session is removed. Either
    /// way, a session in any other car is refused.
    #[serde(default)]
    pub player_seat: Option<SeatLock>,
    /// How many races the season is meant to run, declared when it is created.
    ///
    /// The calendar is the one thing a career could never answer for itself: [`Self::rounds`]
    /// grows as rounds are raced, so after round one there is no way to tell whether a season
    /// is an eighth or a fifteenth of the way through. That is the only reason a salary could
    /// not be paid out across a season rather than in one lump at the end, so declaring it up
    /// front is what makes per-race pay possible — see [`crate::career::contracts::salary_earned`].
    ///
    /// `None` on every season created before this existed, and on any season in a career that
    /// does not use contracts. Those pay exactly as they did: the whole salary, at `Final`.
    #[serde(default)]
    pub planned_rounds: Option<u32>,
    /// Which team of this season continues which team of the previous one, as the player
    /// confirmed or corrected it — see [`crate::career::lineage`]. Only the player's choices are
    /// kept; the proposal is worked out again each time, so an empty list means "as proposed".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team_lineage: Vec<crate::career::lineage::Link>,
    /// The prepared F1 season it was created on (`F1_1985`, see [`crate::roster::prefab`]), so
    /// the live tab can tell when the game's livery files are no longer the ones that season
    /// ships. `None` for a season created on a Custom AI file of the user's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab: Option<String>,
}

/// A season's car, fixed by its recorded sessions — see [`Championship::player_seat`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct SeatLock {
    /// Team plus car number, e.g. "Brabham #7" — the unit seat inference works in.
    pub seat: String,
    /// The roster driver the player takes the place of, so the user can recognise the car by
    /// who they chose to replace in AMS2's car picker.
    pub replaces: String,
}

/// Which kind of career a save holds, and therefore which rules its seasons follow.
///
/// Chosen when the career is created and **never changed afterwards** — the two modes allow
/// different things, so switching would leave a career holding seasons it could not have made.
/// The one exception is [`Self::Unset`], which every save written before careers had a mode
/// deserializes to: it may be set once, and that is the only transition there is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CareerMode {
    /// A save from before this existed. Behaves exactly as the app did then: rosters and teams
    /// may be set by hand, seasons run in parallel, and contracts are dormant.
    #[default]
    Unset,
    /// Racing the AI. A season names a Custom AI roster, the seat is taken by signing a
    /// contract, and only one season runs at a time.
    Singleplayer,
    /// Racing people. No roster, no team, no contracts, and as many seasons at once as the
    /// user likes.
    Multiplayer,
}

impl CareerMode {
    /// Whether a seat is taken by signing a contract rather than picking a team.
    ///
    /// The single source of truth for whether the whole contracts feature is live. It replaced a
    /// `contracts_enabled` config switch: the mode already answers the question, and two ways to
    /// say it could disagree.
    pub fn uses_contracts(self) -> bool {
        self == CareerMode::Singleplayer
    }

    /// Whether a season may name a Custom AI roster and a player team at all.
    pub fn uses_roster(self) -> bool {
        self != CareerMode::Multiplayer
    }

    /// Whether the career is raced against people, online — the one kind that shows the Server
    /// tab. Only the tab: the dedicated server's settings belong to no career, and starting or
    /// stopping it never asks this.
    pub fn races_online(self) -> bool {
        self == CareerMode::Multiplayer
    }

    /// Whether a session must *prove* it was driven in the season's car, rather than merely not
    /// contradict it — see [`crate::roster::custom_ai::SeatProof`].
    ///
    /// Singleplayer only: a contract was signed for that one car and is paid for it. An unset
    /// career keeps the lenient check it always had, which never required a full grid.
    pub fn requires_exact_car(self) -> bool {
        self == CareerMode::Singleplayer
    }

    /// Whether a new season may only be created once every existing one is finished.
    pub fn one_season_at_a_time(self) -> bool {
        self == CareerMode::Singleplayer
    }

    /// Whether [`ChampionshipStatus::Final`] is the end of the road for a season.
    ///
    /// Only in singleplayer, where a finished season has paid out and the next one was created
    /// on the strength of it. Elsewhere a status is just a label.
    pub fn final_is_terminal(self) -> bool {
        self == CareerMode::Singleplayer
    }

    /// Whether a season may sit in [`ChampionshipStatus::Progress`].
    ///
    /// `Progress` means "started, but not the current one". A singleplayer career never has a
    /// second unfinished season for it to distinguish from, so the state cannot mean anything
    /// there — it has only the season being raced and the seasons that are over.
    pub fn uses_progress_state(self) -> bool {
        self != CareerMode::Singleplayer
    }

    /// What a newly created season starts as.
    ///
    /// A singleplayer season is the current one the moment it exists, because it is the only
    /// unfinished season a career may have. Creating it as `Progress` left a fresh career with
    /// *nothing* marked `Active`, which is what `/api/live-teams` looks for — so the live timing
    /// grid showed no team names until the user found the dropdown.
    pub fn new_season_status(self) -> ChampionshipStatus {
        match self {
            CareerMode::Singleplayer => ChampionshipStatus::Active,
            _ => ChampionshipStatus::Progress,
        }
    }

    /// Human-readable, for refusal messages.
    pub fn label(self) -> &'static str {
        match self {
            CareerMode::Unset => "unset",
            CareerMode::Singleplayer => "singleplayer",
            CareerMode::Multiplayer => "multiplayer",
        }
    }
}

/// Root data structure persisted to ams2_career.json.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct CareerData {
    pub sessions: Vec<RecordedSession>,
    pub championships: Vec<Championship>,
    /// Which kind of career this save holds. See [`CareerMode`].
    #[serde(default)]
    pub mode: CareerMode,
    /// Credits the career began with, before it had raced anything.
    ///
    /// Set from `config.starting_balance` when the career is created and then **kept**, rather
    /// than read from config on every request. A career that started with a million still
    /// started with a million after the setting is changed — the same reason a contract stores
    /// the terms that were agreed instead of re-deriving them.
    ///
    /// Zero for a save written before this existed, which is what it had.
    #[serde(default)]
    pub starting_balance: i64,
    /// Terms the player agreed for a championship, keyed to it by `champ_id`. Absent from every
    /// save written before contracts existed, and from every save where the player never signed
    /// anything, which is why it defaults rather than being required.
    ///
    /// This is the *only* persisted part of the contracts feature — see [`crate::career::contracts`].
    #[serde(default)]
    pub contracts: Vec<crate::career::contracts::Contract>,
    /// The rating tuning this career runs on.
    ///
    /// Copied from `config.rating_params()` when the career is created and then **kept**, for the
    /// same reason [`Self::starting_balance`] is: the rating decides which seats a career was
    /// ever allowed to take, so retuning it in Config would retroactively rewrite whether every
    /// contract the career has signed could have been signed at all. The rating itself is still
    /// derived from the assigned sessions on every request — it is only the *tuning* that stops
    /// moving.
    ///
    /// `None` on a save written before this existed, which then falls back to config and behaves
    /// exactly as it did. That is the pre-upgrade state only: stamping happens wherever a career
    /// is loaded, so a career in use has its own copy. `POST /api/career/rating/adopt` is the one
    /// way to replace it afterwards.
    #[serde(default)]
    pub rating_params: Option<crate::career::driver_rating::RatingParams>,

    /// Why the last attempt to save this career failed, or `None` while its file holds what
    /// memory does. Set and cleared by [`persist`] alone, and never written to the file: it
    /// describes this copy *against* the file, so a career just read from disk is saved by
    /// definition — which is also why switching careers clears it without being told to.
    ///
    /// It exists for the recorder, which saves with nobody waiting on an answer. A session it
    /// could not write is still here in memory, and the live frame carries this so the Live tab
    /// can say so while saving it is still possible.
    #[serde(skip)]
    pub save_error: Option<String>,
}

pub type SharedStore = Arc<RwLock<CareerData>>;

/// Path of the *active* career save file. Shared and mutable so that switching saves at
/// runtime repoints both the HTTP handler and the recorder thread, which each hold a clone.
pub type SavePath = Arc<RwLock<PathBuf>>;

/// Read one career save file from disk. A missing or unparsable file yields an empty career.
/// Byte-order mark Windows editors put at the front of a UTF-8 file.
///
/// Notepad and PowerShell both write one by default, and a save file is plain JSON sitting in a
/// folder users are invited to open. `serde_json` rejects it outright, so it is stripped rather
/// than allowed to read as a corrupt career.
const BOM: &str = "\u{feff}";

/// Reads one career save, distinguishing "not there yet" from "there but unreadable".
///
/// A missing file is an empty career — that is how a new save begins. A file that exists but
/// cannot be read or parsed is an error and must stay one: defaulting there would present an
/// empty career as if it were real, and the next [`persist`] would write that emptiness over
/// whatever was actually in the file.
pub fn try_load_data(path: &Path) -> Result<CareerData, String> {
    if !path.exists() {
        return Ok(CareerData::default());
    }
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut data: CareerData = serde_json::from_str(content.strip_prefix(BOM).unwrap_or(&content))
        .map_err(|e| e.to_string())?;
    // Migrate legacy flat session_ids → one round per session.
    for champ in &mut data.championships {
        if champ.rounds.is_empty() && !champ.session_ids.is_empty() {
            champ.rounds = champ
                .session_ids
                .drain(..)
                .map(|sid| Round {
                    session_ids: vec![sid],
                })
                .collect();
        }
    }
    Ok(data)
}

/// [`try_load_data`], reporting a damaged save to the console and yielding an empty career.
///
/// Only for callers that have to produce *something* — the startup path, which must still serve
/// the UI so the problem can be seen and fixed. It is safe to return an empty career here only
/// because [`persist`] independently refuses to overwrite a file it cannot read.
pub fn load_data(path: &Path) -> CareerData {
    match try_load_data(path) {
        Ok(data) => data,
        Err(e) => {
            eprintln!(
                "ERROR: career save {} could not be read: {e}\n\
                 It will NOT be written to, so nothing in it is lost. Fix or move the file, \
                 then restart. (A leading byte-order mark is handled automatically; this is \
                 something else.)",
                path.display()
            );
            CareerData::default()
        }
    }
}

pub fn load_store(path: &Path) -> SharedStore {
    Arc::new(RwLock::new(load_data(path)))
}

// ── Career computation ────────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct StandingsEntry {
    pub name: String,
    /// The driver's team, for the driver standings only. Omitted from the JSON when
    /// absent, which is always the case in the constructor standings — there the
    /// entry *is* the team and a second copy of it under another name would be a
    /// field that can only ever agree with `name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    pub points: i32,
    pub wins: u32,
}

/// Session result enriched with points earned (for display in career view).
#[derive(Serialize)]
pub struct SessionResultView {
    pub name: String,
    pub car_name: String,
    pub car_class: String,
    pub race_position: u32,
    pub laps_completed: u32,
    pub fastest_lap: f32,
    pub last_lap: f32,
    pub dnf: bool,
    pub points_earned: i32,
}

/// Recorded session with results enriched for the career view.
#[derive(Serialize)]
pub struct SessionView {
    pub id: String,
    pub recorded_at: u64,
    pub track: String,
    pub track_variation: String,
    pub session_type: u32,
    pub results: Vec<SessionResultView>,
    /// Why this session's grid was not the roster its championship is raced on, when it was
    /// not. `None` covers both "nothing wrong" and "nothing to check against", which the
    /// Career tab treats alike: it can only flag what it can prove.
    ///
    /// Carried per session rather than per championship because a season can be raced half on
    /// the roster and half not, and the half that counts is the point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_note: Option<String>,
    /// Whoever was classified P1 — see [`RecordedSession::winner`].
    pub winner: Option<String>,
}

/// Round with sessions already resolved from IDs.
#[derive(Serialize)]
pub struct RoundView {
    pub sessions: Vec<SessionView>,
}

#[derive(Serialize)]
pub struct ChampionshipView {
    pub id: String,
    pub name: String,
    pub status: ChampionshipStatus,
    pub points_system: Vec<i32>,
    pub manufacturer_scoring: bool,
    pub driver_standings: Vec<StandingsEntry>,
    pub constructor_standings: Vec<StandingsEntry>,
    pub rounds: Vec<RoundView>,
}

#[derive(Serialize)]
pub struct DriverStat {
    pub name: String,
    pub races: u32,
    pub p1: u32,
    pub p2: u32,
    pub p3: u32,
    pub top10: u32,
    pub dnf: u32,
    pub quali_p1: u32,
    pub quali_p2: u32,
    pub quali_p3: u32,
    pub quali_top10: u32,
    pub champ_wins: u32,
    pub champ_p2: u32,
    pub champ_p3: u32,
    pub avg_pos: f32,
}

#[derive(Serialize)]
pub struct TrackStat {
    pub track: String,
    pub track_variation: String,
    /// Player's car for this group; empty string in the aggregated "all cars" view.
    pub car: String,
    pub races: u32,
    pub qualifyings: u32,
    pub best_lap: f32,
    pub best_lap_driver: String,
    pub best_lap_car: String,
    pub second_lap: f32,
    pub second_lap_driver: String,
    pub second_lap_car: String,
    pub third_lap: f32,
    pub third_lap_driver: String,
    pub third_lap_car: String,
    pub last_visited: u64,
}

#[derive(Serialize)]
pub struct CareerResponse {
    pub championships: Vec<ChampionshipView>,
    pub driver_stats: Vec<DriverStat>,
    /// Grouped by (track, variation, player car) — what the Tracks tab's car filter picks from.
    pub track_stats: Vec<TrackStat>,
    /// The same records across every car (`car` empty) — the Tracks tab's "All cars" view.
    pub track_stats_all: Vec<TrackStat>,
}

fn resolve_sessions<'a>(
    ids: &[String],
    sessions: &'a [RecordedSession],
) -> Vec<&'a RecordedSession> {
    ids.iter()
        .filter_map(|id| sessions.iter().find(|s| s.id == *id))
        .collect()
}

/// Finishing positions, as counts indexed by `position - 1`: `[2, 0, 1]` is two wins and a
/// third. Only classified finishes are recorded — a retirement is not a place, which is the
/// same rule that stops it scoring.
///
/// The derived `Ord` **is** the FIA countback. Lexicographic comparison walks the positions in
/// order and stops at the first that differs, which is exactly "most wins; if equal, most
/// seconds; if equal, most thirds…". That only holds because a trailing zero can never occur:
/// `record` pads with zeros up to the position it is about to increment, so the last element is
/// always at least 1, and an entry that never finished is the empty vec — which sorts below
/// every entry that finished anything, as it should.
///
/// Crate-visible so the story's title maths ranks drivers exactly as the standings do.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Countback(Vec<u32>);

/// Highest position a countback will record. The shared memory's participant array is 64, so
/// anything beyond it is not a grid slot — and a career file is hand-edited often enough that
/// an unbounded `resize` on a parsed number is not worth the risk.
const MAX_GRID: u32 = 64;

impl Countback {
    /// Adds a classified finish at `position`. A retirement is not a place, so callers never
    /// record one.
    pub(crate) fn record(&mut self, position: u32) {
        if position == 0 || position > MAX_GRID {
            return;
        }
        let i = position as usize - 1;
        if self.0.len() <= i {
            self.0.resize(i + 1, 0);
        }
        self.0[i] += 1;
    }

    pub(crate) fn wins(&self) -> u32 {
        self.0.first().copied().unwrap_or(0)
    }
}

/// The order two drivers stand in: points, then the countback, then the name. See [`rank`] for
/// why the name is there at all. The one comparator every standings table sorts through.
pub(crate) fn standing_order(a: (i32, &Countback, &str), b: (i32, &Countback, &str)) -> std::cmp::Ordering {
    b.0.cmp(&a.0).then_with(|| b.1.cmp(a.1)).then_with(|| a.2.cmp(b.2))
}

/// Sorts a scored table into finishing order and drops the countbacks.
///
/// Points, then the FIA countback, then the name. The name is not an FIA rule — the regulations
/// hand a dead heat to the stewards to settle "according to such criteria as it thinks fit",
/// which is not something this can do. It is here so that the answer is at least *stable*:
/// without a total order the tied entries kept whatever order the `HashMap` iterated in, which
/// is seeded per map and so reshuffled on every single request.
///
/// Both tables rank through here so the two cannot drift apart.
fn rank(mut table: Vec<(StandingsEntry, Countback)>) -> Vec<StandingsEntry> {
    table.sort_by(|(a, a_cb), (b, b_cb)| standing_order((a.points, a_cb, &a.name), (b.points, b_cb, &b.name)));
    table.into_iter().map(|(e, _)| e).collect()
}

/// Championship standings, best first. Races only — points come from `champ.points_system`,
/// and a retirement scores nothing. Ties are broken by the FIA countback; see `rank`.
///
/// Team-less: every entry's `team` is `None`. Callers that have a roster to hand want
/// `standings_with`, which is the same table with the names resolved.
pub fn standings(champ: &Championship, sessions: &[RecordedSession]) -> Vec<StandingsEntry> {
    standings_with(champ, sessions, &HashMap::new())
}

/// `standings`, with each driver's team resolved against `team_map` — the roster read off the
/// championship's Custom AI file. Mirrors the `*_with` convention in `driver_rating` and
/// `contracts`: the plain call is this one on an empty map.
///
/// The team falls back the same way a result row's does (`SessionResultView::car_name`):
/// roster, then the player's manual override, then the car itself. A career with no roster
/// still says something useful, which is why the column reads "Team / Car" — the same
/// admission the constructor standings' header already makes.
pub fn standings_with(
    champ: &Championship,
    sessions: &[RecordedSession],
    team_map: &HashMap<String, String>,
) -> Vec<StandingsEntry> {
    let mut pts: HashMap<String, i32> = HashMap::new();
    let mut backs: HashMap<String, Countback> = HashMap::new();
    let mut teams: HashMap<String, String> = HashMap::new();
    for round in &champ.rounds {
        for s in resolve_sessions(&round.session_ids, sessions) {
            if s.session_type != 5 {
                continue;
            }
            for r in &s.results {
                let p = pts.entry(r.name.clone()).or_insert(0);
                let cb = backs.entry(r.name.clone()).or_default();
                if let Some(team) = team_map
                    .get(&r.name)
                    .cloned()
                    .or_else(|| resolve_player_team(r, champ).map(|s| s.to_string()))
                    .or_else(|| Some(r.car_name.clone()).filter(|c| !c.is_empty()))
                {
                    teams.insert(r.name.clone(), team);
                }
                *p += race_points(&champ.points_system, r.race_position, r.dnf);
                if !r.dnf {
                    cb.record(r.race_position);
                }
            }
        }
    }
    rank(
        pts.into_iter()
            .map(|(name, points)| {
                let cb = backs.remove(&name).unwrap_or_default();
                (
                    StandingsEntry {
                        points,
                        wins: cb.wins(),
                        team: teams.get(&name).cloned(),
                        name,
                    },
                    cb,
                )
            })
            .collect(),
    )
}

/// The player's manual team override, if this result is the player's and one is set.
/// AMS2 shared memory has no livery/team field, so this is the only way to give the
/// player's row a team name when their profile name doesn't match a Custom AI Driver entry.
fn resolve_player_team<'a>(r: &SessionResult, champ: &'a Championship) -> Option<&'a str> {
    if !r.is_player {
        return None;
    }
    champ.player_team.as_deref().filter(|t| !t.is_empty())
}

fn constructors(
    champ: &Championship,
    sessions: &[RecordedSession],
    team_map: &HashMap<String, String>,
) -> Vec<StandingsEntry> {
    let mut pts: HashMap<String, i32> = HashMap::new();
    let mut backs: HashMap<String, Countback> = HashMap::new();
    for round in &champ.rounds {
        for s in resolve_sessions(&round.session_ids, sessions) {
            if s.session_type != 5 {
                continue;
            }
            for r in &s.results {
                let key = if let Some(team) = team_map.get(&r.name) {
                    team.to_string()
                } else if let Some(team) = resolve_player_team(r, champ) {
                    team.to_string()
                } else if !r.car_name.is_empty() {
                    r.car_name.clone()
                } else if !r.car_class.is_empty() {
                    r.car_class.clone()
                } else {
                    continue;
                };
                let p = pts.entry(key.clone()).or_insert(0);
                let cb = backs.entry(key.clone()).or_default();
                *p += race_points(&champ.points_system, r.race_position, r.dnf);
                if !r.dnf {
                    cb.record(r.race_position);
                }
            }
        }
    }
    rank(
        pts.into_iter()
            .map(|(name, points)| {
                let cb = backs.remove(&name).unwrap_or_default();
                (
                    StandingsEntry {
                        points,
                        wins: cb.wins(),
                        // The entry is the team here; see `StandingsEntry::team`.
                        team: None,
                        name,
                    },
                    cb,
                )
            })
            .collect(),
    )
}

/// Resolve the driver-name -> team/livery-name map for a championship's assigned
/// Custom AI Driver file, if any. Returns an empty map when no file is assigned,
/// no directory is configured, or the file can't be parsed.
/// Seats a championship's roster can field, or an empty list when there is nothing to check
/// against — no folder configured, no file assigned, or a file that will not parse.
///
/// The roster is the season's own copy when it keeps one (see [`crate::career::signed_rosters`]); the
/// liveries it is checked against are still the install's, since those are what AMS2 can spawn.
fn roster_seats_of(
    champ: &Championship,
    ai_dir: Option<&Path>,
    career_file: &Path,
) -> Vec<crate::roster::custom_ai::SeatEntry> {
    let Some(file) = crate::career::signed_rosters::roster_file(career_file, ai_dir, champ) else {
        return Vec::new();
    };
    let installed = ai_dir.and_then(crate::roster::liveries::installed_livery_names);
    crate::roster::custom_ai::without_phantom_seats(crate::roster::custom_ai::parse_seats(&file), installed.as_ref())
}

/// The grid warning for one recorded session, if it has one.
///
/// Practice is left alone: nothing derives anything from it, so a short practice grid is a
/// choice rather than a mistake and flagging it would be noise on the one session type where it
/// does not matter.
fn grid_note_for(s: &RecordedSession, seats: &[crate::roster::custom_ai::SeatEntry]) -> Option<String> {
    if seats.is_empty() || s.session_type == SESSION_PRACTICE {
        return None;
    }
    crate::roster::custom_ai::GridFit::measure(seats, &s.grid()).note()
}

impl RecordedSession {
    /// The grid as seat inference reads it.
    pub fn grid(&self) -> Vec<crate::roster::custom_ai::GridEntry<'_>> {
        self.results
            .iter()
            .map(|r| crate::roster::custom_ai::GridEntry {
                name: &r.name,
                car_name: &r.car_name,
                is_player: r.is_player,
            })
            .collect()
    }

    /// Whoever was classified P1, if anyone was.
    pub fn winner(&self) -> Option<&str> {
        self.results
            .iter()
            .find(|r| r.race_position == 1)
            .map(|r| r.name.as_str())
    }
}

/// Which car of its declared team a season has been raced in, judged from every session assigned
/// to it plus `adding`, the one about to be. See [`Championship::player_seat`].
///
/// `Unknown` for a season with no declared team or no roster — there is nothing to narrow.
pub fn settle_player_seat(
    champ: &Championship,
    sessions: &[RecordedSession],
    seats: &[crate::roster::custom_ai::SeatEntry],
    adding: Option<&RecordedSession>,
) -> crate::roster::custom_ai::SeatEvidence {
    let Some(team) = champ.player_team.as_deref().filter(|t| !t.trim().is_empty()) else {
        return crate::roster::custom_ai::SeatEvidence::Unknown;
    };
    let assigned: Vec<&RecordedSession> = champ
        .rounds
        .iter()
        .flat_map(|r| r.session_ids.iter())
        .filter_map(|id| sessions.iter().find(|s| &s.id == id))
        .chain(adding)
        .collect();
    let grids: Vec<Vec<crate::roster::custom_ai::GridEntry>> = assigned.iter().map(|s| s.grid()).collect();
    crate::roster::custom_ai::settle_seat(seats, grids.iter().map(|g| g.as_slice()), team)
}

/// The lock a season should carry, re-derived from its assigned sessions: `None` until they
/// agree on one car. Also what removing a session falls back to, so a lock taken from a session
/// assigned by mistake does not outlive it.
pub fn derive_seat_lock(
    champ: &Championship,
    sessions: &[RecordedSession],
    seats: &[crate::roster::custom_ai::SeatEntry],
) -> Option<SeatLock> {
    match settle_player_seat(champ, sessions, seats, None) {
        crate::roster::custom_ai::SeatEvidence::Settled(s) => Some(SeatLock {
            replaces: crate::roster::custom_ai::replaced_driver(seats, &s.seat),
            seat: s.seat,
        }),
        _ => None,
    }
}

fn resolve_team_map(
    champ: &Championship,
    ai_dir: Option<&Path>,
    career_file: &Path,
) -> HashMap<String, String> {
    crate::career::signed_rosters::roster_file(career_file, ai_dir, champ)
        .map(|file| crate::roster::custom_ai::parse_driver_teams(&file))
        .unwrap_or_default()
}

/// Car classes the user is currently racing, used to pre-select the class filter on the
/// performance tabs so a 14-class list opens on the one season that matters.
///
/// `Progress` means rounds are already under way, so those win outright. When nothing is under
/// way the not-yet-started `Active` ones are the next best answer — they are what is being set
/// up. `Final` is never offered: that season is done. A championship with no Custom AI file has
/// no class to contribute.
///
/// Empty means "no preference", which callers should render as everything selected rather than
/// nothing.
pub fn active_classes(champs: &[Championship]) -> Vec<String> {
    fn classes_of(champs: &[Championship], want: ChampionshipStatus) -> Vec<String> {
        let mut out: Vec<String> = champs
            .iter()
            .filter(|c| c.status == want)
            .filter_map(|c| {
                let file = c.custom_ai_file.as_deref()?;
                Path::new(file).file_stem()?.to_str().map(str::to_string)
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }
    let in_progress = classes_of(champs, ChampionshipStatus::Progress);
    if in_progress.is_empty() {
        classes_of(champs, ChampionshipStatus::Active)
    } else {
        in_progress
    }
}

pub fn compute_career(champs: &[Championship], sessions: &[RecordedSession]) -> CareerResponse {
    compute_career_full(champs, sessions, None, Path::new(""))
}

/// Like [`compute_career`], but resolves each championship's assigned Custom AI Driver file
/// (relative to `ai_dir`) to substitute team/livery names for driver car labels. A season that
/// keeps its own roster beside `career_file` is read from that copy instead — see
/// [`crate::career::signed_rosters`].
pub fn compute_career_full(
    champs: &[Championship],
    sessions: &[RecordedSession],
    ai_dir: Option<&Path>,
    career_file: &Path,
) -> CareerResponse {
    #[derive(Default)]
    struct Accum {
        races: u32,
        p1: u32,
        p2: u32,
        p3: u32,
        top10: u32,
        dnf: u32,
        quali_p1: u32,
        quali_p2: u32,
        quali_p3: u32,
        quali_top10: u32,
        champ_wins: u32,
        champ_p2: u32,
        champ_p3: u32,
        total_pos: u32,
    }
    let mut accum: HashMap<String, Accum> = HashMap::new();
    let mut championships: Vec<ChampionshipView> = Vec::new();

    for champ in champs {
        let team_map = resolve_team_map(champ, ai_dir, career_file);
        // The seats this season's roster can actually field, for the grid check below. Phantom
        // liveries are dropped first: a car AMS2 cannot spawn was never going to be on the grid,
        // so counting it would make every full grid look short.
        let seats = roster_seats_of(champ, ai_dir, career_file);
        let driver_standings = standings_with(champ, sessions, &team_map);
        let constructor_standings = constructors(champ, sessions, &team_map);

        if champ.status == ChampionshipStatus::Final {
            if let Some(w) = driver_standings.first() {
                accum.entry(w.name.clone()).or_default().champ_wins += 1;
            }
            if let Some(w) = driver_standings.get(1) {
                accum.entry(w.name.clone()).or_default().champ_p2 += 1;
            }
            if let Some(w) = driver_standings.get(2) {
                accum.entry(w.name.clone()).or_default().champ_p3 += 1;
            }
        }

        let mut rounds: Vec<RoundView> = Vec::new();
        for round in &champ.rounds {
            let mut rsessions: Vec<&RecordedSession> =
                resolve_sessions(&round.session_ids, sessions);
            rsessions.sort_by_key(|s| s.session_type);

            let mut session_views: Vec<SessionView> = Vec::new();
            for s in &rsessions {
                let is_race = s.session_type == 5;
                let mut result_views: Vec<SessionResultView> = Vec::new();
                for r in &s.results {
                    let a = accum.entry(r.name.clone()).or_default();
                    let points_earned = if is_race {
                        race_points(&champ.points_system, r.race_position, r.dnf)
                    } else {
                        0
                    };
                    if is_race {
                        a.races += 1;
                        if r.dnf {
                            a.dnf += 1;
                        } else {
                            if r.race_position == 1 {
                                a.p1 += 1;
                            }
                            if r.race_position == 2 {
                                a.p2 += 1;
                            }
                            if r.race_position == 3 {
                                a.p3 += 1;
                            }
                            if r.race_position <= 10 {
                                a.top10 += 1;
                            }
                        }
                        a.total_pos += r.race_position;
                    } else if s.session_type == 3 {
                        if r.race_position == 1 {
                            a.quali_p1 += 1;
                        }
                        if r.race_position == 2 {
                            a.quali_p2 += 1;
                        }
                        if r.race_position == 3 {
                            a.quali_p3 += 1;
                        }
                        if r.race_position <= 10 {
                            a.quali_top10 += 1;
                        }
                    }
                    let car_name = team_map
                        .get(&r.name)
                        .cloned()
                        .or_else(|| resolve_player_team(r, champ).map(|s| s.to_string()))
                        .unwrap_or_else(|| r.car_name.clone());
                    result_views.push(SessionResultView {
                        name: r.name.clone(),
                        car_name,
                        car_class: r.car_class.clone(),
                        race_position: r.race_position,
                        laps_completed: r.laps_completed,
                        fastest_lap: r.fastest_lap,
                        last_lap: r.last_lap,
                        dnf: r.dnf,
                        points_earned,
                    });
                }
                session_views.push(SessionView {
                    id: s.id.clone(),
                    recorded_at: s.recorded_at,
                    track: s.track.clone(),
                    track_variation: s.track_variation.clone(),
                    session_type: s.session_type,
                    results: result_views,
                    grid_note: grid_note_for(s, &seats),
                    winner: s.winner().map(str::to_string),
                });
            }
            rounds.push(RoundView {
                sessions: session_views,
            });
        }

        championships.push(ChampionshipView {
            id: champ.id.clone(),
            name: champ.name.clone(),
            status: champ.status.clone(),
            points_system: champ.points_system.clone(),
            manufacturer_scoring: champ.manufacturer_scoring,
            driver_standings,
            constructor_standings,
            rounds,
        });
    }

    let mut driver_stats: Vec<DriverStat> = accum
        .into_iter()
        .map(|(name, a)| DriverStat {
            avg_pos: if a.races > 0 {
                a.total_pos as f32 / a.races as f32
            } else {
                0.0
            },
            name,
            races: a.races,
            p1: a.p1,
            p2: a.p2,
            p3: a.p3,
            top10: a.top10,
            dnf: a.dnf,
            quali_p1: a.quali_p1,
            quali_p2: a.quali_p2,
            quali_p3: a.quali_p3,
            quali_top10: a.quali_top10,
            champ_wins: a.champ_wins,
            champ_p2: a.champ_p2,
            champ_p3: a.champ_p3,
        })
        .collect();
    driver_stats.sort_by(|a, b| {
        b.p1.cmp(&a.p1)
            .then(b.p2.cmp(&a.p2))
            .then(b.races.cmp(&a.races))
    });

    // ── Track stats ──────────────────────────────────────────────────────────
    // Twice: once per player car, which is what the Tracks tab's car filter picks from, and once
    // across every car, which is its "All cars" view. Both come from here so the merge is not a
    // second copy of this logic in the browser.
    let track_stats = track_stats_by(sessions, |s| {
        if !s.car_name.is_empty() {
            s.car_name.clone()
        } else {
            s.car_class.clone()
        }
    });
    let track_stats_all = track_stats_by(sessions, |_| String::new());

    CareerResponse {
        championships,
        driver_stats,
        track_stats,
        track_stats_all,
    }
}

/// Track records grouped by (track, variation, `car_of(session)`), most recently visited first.
///
/// A driver's best lap in a group is the fastest they set in any of its sessions, and the three
/// lap columns are the three fastest *drivers*, so one driver cannot hold two of them.
fn track_stats_by(
    sessions: &[RecordedSession],
    car_of: impl Fn(&RecordedSession) -> String,
) -> Vec<TrackStat> {
    #[derive(Default)]
    struct TrackAccum {
        races: u32,
        qualifyings: u32,
        last_visited: u64,
        // driver_name -> (best_lap_time, result_car)
        driver_bests: HashMap<String, (f32, String)>,
    }
    let mut track_accum: HashMap<(String, String, String), TrackAccum> = HashMap::new();
    for s in sessions {
        let key = (s.track.clone(), s.track_variation.clone(), car_of(s));
        let a = track_accum.entry(key).or_default();
        if s.session_type == 5 {
            a.races += 1;
        }
        if s.session_type == 3 {
            a.qualifyings += 1;
        }
        if s.recorded_at > a.last_visited {
            a.last_visited = s.recorded_at;
        }
        for r in &s.results {
            if r.fastest_lap <= 0.0 {
                continue;
            }
            let result_car = if !r.car_name.is_empty() {
                r.car_name.clone()
            } else {
                r.car_class.clone()
            };
            let entry = a
                .driver_bests
                .entry(r.name.clone())
                .or_insert((f32::MAX, String::new()));
            if r.fastest_lap < entry.0 {
                *entry = (r.fastest_lap, result_car);
            }
        }
    }
    fn lap_slot(
        driver_bests: &HashMap<String, (f32, String)>,
        rank: usize,
    ) -> (f32, String, String) {
        let mut sorted: Vec<(&String, &(f32, String))> = driver_bests.iter().collect();
        sorted.sort_by(|a, b| {
            a.1 .0
                .partial_cmp(&b.1 .0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        sorted
            .get(rank)
            .map(|(name, (t, c))| (*t, (*name).clone(), c.clone()))
            .unwrap_or((0.0, String::new(), String::new()))
    }
    let mut track_stats: Vec<TrackStat> = track_accum
        .into_iter()
        .map(|((track, track_variation, car), a)| {
            let (best_lap, best_lap_driver, best_lap_car) = lap_slot(&a.driver_bests, 0);
            let (second_lap, second_lap_driver, second_lap_car) = lap_slot(&a.driver_bests, 1);
            let (third_lap, third_lap_driver, third_lap_car) = lap_slot(&a.driver_bests, 2);
            TrackStat {
                track,
                track_variation,
                car,
                races: a.races,
                qualifyings: a.qualifyings,
                best_lap,
                best_lap_driver,
                best_lap_car,
                second_lap,
                second_lap_driver,
                second_lap_car,
                third_lap,
                third_lap_driver,
                third_lap_car,
                last_visited: a.last_visited,
            }
        })
        .collect();
    track_stats.sort_by(|a, b| b.last_visited.cmp(&a.last_visited));
    track_stats
}

/// The save lock. It has two jobs, and they are one lock because each needs the other.
///
/// **It puts saves in order.** The recorder thread and every request thread save the same career,
/// and the store's own lock cannot order them: a save only *reads* the store, and any number of
/// readers may hold it together. Two saves side by side would write the same temporary file, and
/// the one to finish last could be the one that read the career first — putting an older career
/// back over a newer one. Inside this lock each save reads the career and writes it before the
/// next begins, so the last write is always of the latest career.
///
/// **It fixes which career is active.** Switching careers and renaming the active one happen
/// under it, and a save reads the active path only once it holds it — so the file a save writes
/// always belongs to the career the store holds. A save that read the path *before* taking the
/// lock could wait out a switch and then write the career it found into the file it had read:
/// the incoming career over the outgoing one. The recorder holds it for a whole capture for the
/// same reason, so the session, its lap chart and the save all land in one career.
///
/// One process owns a saves folder (`saves::lock_folder`), so one lock in that process covers
/// every writer there is. Taken through [`saving`]; the order is this lock, then the store's,
/// then the active path's — never this one while holding the store.
static SAVING: Mutex<()> = Mutex::new(());

/// The save lock, held — see [`SAVING`]. While it lives, nothing saves and no other career can
/// become active, so the active path read under it is the career the store holds until it is
/// dropped. Hold it for one operation, and never take it while holding the store's lock.
pub struct Saving {
    _lock: MutexGuard<'static, ()>,
}

/// Takes the save lock, waiting for any save, switch or capture in progress to finish.
pub fn saving() -> Saving {
    // The lock guards no data, only order, so one poisoned by a panic has nothing half-done
    // behind it and is simply taken.
    Saving {
        _lock: SAVING.lock().unwrap_or_else(|e| e.into_inner()),
    }
}

/// What `path` holds now — `None` when there is no file yet, which is how every career begins —
/// or why it must not be written over.
///
/// A file that exists but will not parse was never loaded, so whatever is in memory did not come
/// from it — writing would destroy a career nobody has read. Checked here, at the point of
/// danger, rather than remembered from load time: it is stateless, it cannot desync from a flag
/// somebody forgot to set, and it also catches a file that was damaged *after* startup.
///
/// Only the shape is checked, not the content — `IgnoredAny` walks the JSON without building a
/// `CareerData`. The text itself comes back because [`persist`] needs it twice more: to see
/// whether anything changed, and as the backup.
fn current_save(path: &Path) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str::<serde::de::IgnoredAny>(content.strip_prefix(BOM).unwrap_or(&content))
        .map_err(|e| e.to_string())?;
    Ok(Some(content))
}

/// Where a folder save keeps its career as it was before the last change: `career.json.bak`,
/// beside it. `None` for a legacy flat save, which has no folder to keep one in — the same
/// reason it keeps its lap charts inline.
pub fn backup_path(career_file: &Path) -> Option<PathBuf> {
    crate::career::saves::career_dir(career_file)
        .map(|dir| dir.join(crate::career::saves::BACKUP_FILE))
}

/// Writes the career to `path`, unless that would overwrite a save that could not be read.
///
/// Returns the reason it declined, so a route can report it rather than appearing to succeed, and
/// records the outcome on the career as [`CareerData::save_error`] — set on failure, cleared on
/// success — because the recorder saves with nobody to return a reason to. The console warning
/// is unconditional for the same reason: silently not saving is exactly the failure this guard
/// exists to make loud.
///
/// On the way to the disk:
/// - **The file is replaced in one step** ([`replace_file`]), so a crash, a full disk or a sync
///   client reading mid-write finds the old career or the new one, never part of each.
/// - **A folder save keeps the version it replaces** at [`backup_path`]. A career broken by a
///   hand edit, a sync conflict or a change made by mistake is then one rename away from the
///   version before. A backup is only ever taken of a file that parsed.
/// - **Nothing is written when nothing changed.** That is what keeps the backup meaning "before
///   the last change": rewriting an unchanged career — switching away from it flushes it, for
///   one — would otherwise replace the backup with a copy of the file it is meant to differ from.
///
/// `path` is the caller's word for where the career lives, which is only safe where nothing can
/// switch careers — startup, and tests. Anything that saves *the active career* while the app is
/// running reads its path under the lock and calls [`Saving::persist`] (see [`SAVING`]).
pub fn persist(store: &SharedStore, path: &Path) -> Result<(), String> {
    saving().persist(store, path)
}

impl Saving {
    /// [`persist`], for a caller already holding the lock.
    ///
    /// The career is read under the store's lock and written after it is released: the recorder
    /// needs the write lock to file a session, and a slow disk is no reason to make it wait.
    pub fn persist(&self, store: &SharedStore, path: &Path) -> Result<(), String> {
        let content = serialize(&store.read().unwrap());
        let result = content.and_then(|content| write_career(path, &content));
        report(&result);
        if let Ok(mut data) = store.write() {
            data.save_error = result.as_ref().err().cloned();
        }
        result
    }

    /// [`Self::persist`] from a career the caller already holds for writing.
    ///
    /// For switching careers and renaming the active one: they write the career out and then
    /// repoint the store, and nothing may change it in between — a change landing after the flush
    /// and before the swap would be in neither file. Whoever holds `data` is the only one who
    /// could make one.
    pub fn persist_from(&self, data: &mut CareerData, path: &Path) -> Result<(), String> {
        let result = serialize(data).and_then(|content| write_career(path, &content));
        report(&result);
        data.save_error = result.as_ref().err().cloned();
        result
    }
}

fn serialize(data: &CareerData) -> Result<String, String> {
    serde_json::to_string_pretty(data).map_err(|e| format!("failed to save career data: {e}"))
}

/// The console line for a failed save — unconditional, because the recorder has nobody else
/// to tell.
fn report(result: &Result<(), String>) {
    if let Err(msg) = result {
        eprintln!("ERROR: {msg}");
    }
}

/// The write itself, for a caller holding the lock: the guard, the unchanged check, the backup
/// and the one-step replace.
fn write_career(path: &Path, content: &str) -> Result<(), String> {
    // No active career — the saves folder was empty at startup and none has been created yet.
    // There is nowhere for this to go, and writing it to a path of "" would be worse than
    // saying so.
    if path.as_os_str().is_empty() {
        return Err("no active career — create one before saving".to_string());
    }
    let current = current_save(path).map_err(|e| {
        format!(
            "refusing to overwrite {}: it exists but could not be read ({e}). \
             Fix or move the file — nothing in it has been changed.",
            path.display()
        )
    })?;
    if current.as_deref() == Some(content) {
        return Ok(());
    }
    if let (Some(previous), Some(backup)) = (&current, backup_path(path)) {
        // A backup that cannot be refreshed is no reason to lose the save it was meant to
        // protect, so it is reported and the career is written anyway.
        if let Err(e) = replace_file(&backup, previous.as_bytes()) {
            eprintln!("Could not refresh the backup {}: {e}", backup.display());
        }
    }
    replace_file(path, content.as_bytes()).map_err(|e| format!("failed to save career data: {e}"))
}

/// How many times a finished temporary file is renamed over the career before giving up and
/// writing in place. The pauses between them add up to an eighth of a second.
const REPLACE_ATTEMPTS: u32 = 4;

/// Writes `bytes` to `path` so that whoever reads it — another thread, a sync client, the next
/// start after a crash — finds the old file or the new one, never part of each.
///
/// The bytes go to a sibling `<name>.tmp`, are flushed to disk, and that file is renamed over
/// `path`, which replaces it in one step. Flushing first is what makes this hold across a power
/// cut: a rename can reach the disk before the contents it points at do.
///
/// Windows refuses the rename while something holds `path` open without allowing it to be
/// replaced — a virus scanner, or a sync client reading it. That is usually over in moments, so
/// it is retried briefly, and if it is not, the file is written in place, as every save was
/// before this. Losing the one-step replace is better than losing the save, and for a folder save
/// the backup [`persist`] has just taken covers the gap. Only the rename falls back: a temporary
/// file that could not be *written* — a full disk — returns the error with `path` untouched,
/// which is the whole point; writing in place then could leave it half-written.
pub(crate) fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    let written = fs::File::create(&tmp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let mut last = match fs::rename(&tmp, path) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    for attempt in 1..REPLACE_ATTEMPTS {
        std::thread::sleep(std::time::Duration::from_millis(20 * attempt as u64));
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    let _ = fs::remove_file(&tmp);
    eprintln!(
        "Could not replace {} in one step ({last}) — something is holding it open. \
         Writing it in place instead.",
        path.display()
    );
    fs::write(path, bytes)
}

#[cfg(test)]
#[path = "../tests/career/data_store.rs"]
mod tests;
