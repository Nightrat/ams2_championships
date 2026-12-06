use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::game::shared_memory::{read_live_session, LiveSessionData};
use crate::career::data_store::{
    saving, LapChartEntry, RecordedSession, SavePath, SessionResult, SharedStore,
};

/// AMS2's state codes, shared with the spotter so the two read the game the same way.
#[allow(dead_code)]
pub(crate) mod ams2 {
    /// session_state values
    pub const SESSION_PRACTICE: u32 = 1;
    pub const SESSION_QUALIFY: u32 = 3;
    pub const SESSION_RACE: u32 = 5;

    /// race_state values
    pub const RACE_STATE_NOT_STARTED: u32 = 1;
    pub const RACE_STATE_RACING: u32 = 2;
    pub const RACE_STATE_FINISHED: u32 = 3;
    pub const RACE_STATE_RETIRED: u32 = 5;
    pub const RACE_STATE_DNF: u32 = 6;

    /// game_state values, in the PCars2 header's declaration order. The values this recorder
    /// has actually observed fit that order exactly — 2 while driving, 4 in the garage during
    /// practice and on the results screen, both menus with the session clock still running —
    /// so the two replay values below follow from the same counting the struct offsets do.
    pub const GAME_STATE_EXITED: u32 = 0;
    pub const GAME_STATE_FRONT_END: u32 = 1;
    pub const GAME_STATE_IN_GAME: u32 = 2;
    pub const GAME_STATE_PAUSED: u32 = 3;
    pub const GAME_STATE_MENU_TIME_TICKING: u32 = 4;
    pub const GAME_STATE_RESTARTING: u32 = 5;
    /// Watching a replay from the pause or results screen.
    pub const GAME_STATE_REPLAY: u32 = 6;
    /// Watching a replay loaded from the main menu.
    pub const GAME_STATE_FRONT_END_REPLAY: u32 = 7;
}

use ams2::{
    GAME_STATE_FRONT_END_REPLAY, GAME_STATE_REPLAY, SESSION_PRACTICE, SESSION_QUALIFY,
    SESSION_RACE,
};

/// True while AMS2 is playing a replay back rather than running the session.
///
/// A replay refills the very same participant rows the live session uses, stepping
/// *backwards* through a race that has already been decided: positions, lap counts and lap
/// times all come back as they were mid-race. Nothing read during one describes the session's
/// current state, so the recorder must not let any of it reach a result.
pub(crate) fn is_replay(game_state: u32) -> bool {
    matches!(game_state, GAME_STATE_REPLAY | GAME_STATE_FRONT_END_REPLAY)
}

#[cfg(test)]
#[path = "../tests/game/recorder.rs"]
mod tests;

/// `player_name`, when given, names the participant known to be the human player from an
/// earlier poll in this session. AMS2 often stops reporting `mViewedParticipantIndex` as the
/// player's own car during the post-race results/podium screen, so the *last* cached snapshot
/// before capture — the one actually persisted — can have every participant's `is_player`
/// read back as false even though it was correctly true earlier in the same session.
///
/// Returns why the session did not reach the career's file, when it did not. A session that was
/// taken but could not be saved is still in the store, and the save has recorded why on the
/// career — the Live tab shows that until a save succeeds.
///
/// `active` is the shared handle to the active career's path, not a path read from it: the
/// whole capture runs under the save lock, which switching careers and renaming the active one
/// also take, and the path is read only once that lock is held. The career read as active is
/// therefore the one the session is pushed into, the one its lap chart is written beside and the
/// one saved. A path read before waiting on the lock could name a career the user has since
/// switched away from, and the save would write the career it found — the new one — into that
/// career's file.
pub(crate) fn capture(
    store: &SharedStore,
    active: &SavePath,
    session: &LiveSessionData,
    lap_chart: Vec<LapChartEntry>,
    player_name: Option<&str>,
) -> Result<(), String> {
    let saving = saving();
    let path = active.read().map(|p| p.clone()).unwrap_or_default();
    // No active career — the saves folder was empty at startup. Pushing the session into the
    // store would look like it had been recorded, but creating the first career replaces the
    // store's contents, so it would vanish the moment the user did the thing they are being
    // asked to do. Say so instead.
    if path.as_os_str().is_empty() {
        let msg = format!(
            "No active career — the session at {} was NOT recorded. \
             Create a career in the app first.",
            session.track_location
        );
        eprintln!("{msg}");
        return Err(msg);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let max_laps = session
        .participants
        .iter()
        .map(|p| p.laps_completed)
        .max()
        .unwrap_or(0);

    let results: Vec<SessionResult> = session
        .participants
        .iter()
        .map(|p| SessionResult {
            name: p.name.clone(),
            car_name: p.car_name.clone(),
            car_class: p.car_class.clone(),
            race_position: p.race_position,
            laps_completed: p.laps_completed,
            fastest_lap: p.fastest_lap_time,
            last_lap: p.last_lap_time,
            dnf: max_laps > 0 && p.laps_completed < max_laps,
            is_player: p.is_player || player_name == Some(p.name.as_str()),
        })
        .collect();

    let mut recorded = RecordedSession {
        id: now.to_string(),
        recorded_at: now,
        track: session.track_location.clone(),
        track_variation: session.track_variation.clone(),
        car_name: session.car_name.clone(),
        car_class: session.car_class.clone(),
        session_type: session.session_state,
        results,
        lap_chart,
    };

    let type_name = match session.session_state {
        SESSION_PRACTICE => "Practice",
        SESSION_QUALIFY => "Qualify",
        SESSION_RACE => "Race",
        _ => "Session",
    };

    println!(
        "[recorder] {} at {} recorded — {} participants",
        type_name,
        recorded.track,
        recorded.results.len()
    );

    // The chart goes beside the career rather than into it — it is the bulk of a session and
    // nothing but its own view reads it. A save that cannot take one keeps it inline.
    crate::career::lap_charts::externalize(&path, std::slice::from_mut(&mut recorded));

    {
        let mut data = store.write().unwrap();
        data.sessions.push(recorded);
    }
    // A save that fails leaves the session in memory, nothing lost until the server closes.
    // The save says why on the console and records it on the career, which is how the Live tab
    // can tell the user in time.
    saving.persist(store, &path)
}

/// Whether the live session is one `App::record_current_session` would record, and why not when
/// it is not.
///
/// Its own function so the live tab's Record button is enabled on exactly this test: a button
/// judged by a looser one is a button that offers a click the route then refuses.
pub fn recordable(session: &LiveSessionData) -> Result<(), String> {
    if !session.connected {
        return Err("AMS2 is not connected".into());
    }
    // The rows a replay fills are a moment in a race that is already over, so recording them
    // would file a mid-race snapshot as the result. Refuse rather than take the picture.
    if is_replay(session.game_state) {
        return Err("AMS2 is playing a replay — stop it first, then record".into());
    }
    if session.num_participants == 0 {
        return Err("No active participants".into());
    }
    if !matches!(
        session.session_state,
        SESSION_PRACTICE | SESSION_QUALIFY | SESSION_RACE
    ) {
        return Err("No active session".into());
    }
    Ok(())
}

/// Records every participant's position each time the leader completes a lap.
///
/// `leader_laps` is a high-water mark, so a *falling* lap count is the only signal available
/// that the race was restarted: AMS2 keeps `session_state` at RACE across a restart and never
/// disconnects, so neither of the loop's other reset points fires. Without this the mark would
/// stay at the abandoned run's maximum and every lap of the new run below it would be dropped,
/// leaving a chart that begins partway through — or, if the restart got no further than before,
/// a single final-lap column.
pub(crate) fn accumulate_lap_chart(
    lap_chart: &mut Vec<LapChartEntry>,
    leader_laps: &mut u32,
    session: &LiveSessionData,
) {
    if session.num_participants == 0 {
        return;
    }
    let max_laps = session
        .participants
        .iter()
        .map(|p| p.laps_completed)
        .max()
        .unwrap_or(0);
    if max_laps < *leader_laps {
        lap_chart.clear();
        *leader_laps = 0;
    }
    if max_laps > *leader_laps {
        *leader_laps = max_laps;
        for p in &session.participants {
            lap_chart.push(LapChartEntry {
                lap: max_laps,
                driver: p.name.clone(),
                position: p.race_position,
            });
        }
    }
}

pub(crate) fn should_capture(cached: &LiveSessionData) -> bool {
    if cached.num_participants == 0 {
        return false;
    }
    if cached.session_state == SESSION_RACE {
        let max_laps = cached
            .participants
            .iter()
            .map(|p| p.laps_completed)
            .max()
            .unwrap_or(0);
        return max_laps > 0;
    }
    true
}

/// Starts a background thread that polls AMS2 shared memory once per second.
///
/// Observed AMS2 state transitions:
///   Practice:            game=4  session=1  race=1
///   Qualifying:          game=4  session=3  race=1
///   Race lobby (grid):   game=4  session=5  race=1
///   Race lights red:     game=2  session=5  race=1
///   Race lights green:   game=2  session=5  race=2
///   Race end:            game=4  session=5  race=5
///
/// Capture triggers:
///   Race   — when the race is finished the user can only leave session which leads to a disconnect (in SP he can also restart the session, meaning he throws away the current cached result).
///   P / Q  — session_state changes (P→Q, Q→Race lobby)
///   Any    — disconnect while session was active
///
/// Held (nothing read, nothing captured): game=6 or 7, a replay — see `is_replay`.
pub fn start(
    store: SharedStore,
    path: SavePath,
    record_practice: bool,
    record_qualify: bool,
    record_race: bool,
) {
    std::thread::spawn(move || {
        // The shared path goes to each capture as it is, not read here: the active save can be
        // switched at runtime via POST /api/saves/activate, and `capture` reads it only once it
        // holds the save lock that a switch takes too.
        let mut state = RecorderState::new(record_practice, record_qualify, record_race);

        loop {
            std::thread::sleep(Duration::from_secs(1));

            if let Some(taken) = state.poll(&read_live_session()) {
                // There is no one to answer here. A failure is already on the console and, for
                // a session held in memory, on the career for the Live tab to show.
                let _ = capture(
                    &store,
                    &path,
                    &taken.session,
                    taken.lap_chart,
                    taken.player_name.as_deref(),
                );
            }
        }
    });
}

/// Everything the polling thread carries between polls.
///
/// It is a type rather than a handful of locals so the decisions — what is cached, what a
/// session change captures, what a replay freezes — can be driven a poll at a time in tests,
/// which cannot run AMS2.
pub(crate) struct RecorderState {
    record_practice: bool,
    record_qualify: bool,
    record_race: bool,
    prev_session_state: u32,
    /// Rolling snapshot — updated whenever in a capturable session with participants,
    /// regardless of game_state (P/Q use game=4, not game=2).
    session_cache: Option<LiveSessionData>,
    /// Lap-by-lap position chart accumulated during a race session.
    lap_chart: Vec<LapChartEntry>,
    leader_laps: u32,
    /// Name of the human player, learned from any poll in the current session where
    /// AMS2 correctly reported mViewedParticipantIndex — see the comment on `capture()`.
    player_name: Option<String>,
    /// Whether the previous poll was a replay, so the freeze is announced once rather than
    /// once a second for as long as the user watches.
    was_replay: bool,
}

/// A session the recorder has decided to write, handed back to the polling thread because
/// only it holds the store and the active save path.
pub(crate) struct Taken {
    pub session: LiveSessionData,
    pub lap_chart: Vec<LapChartEntry>,
    pub player_name: Option<String>,
}

impl RecorderState {
    pub(crate) fn new(record_practice: bool, record_qualify: bool, record_race: bool) -> Self {
        Self {
            record_practice,
            record_qualify,
            record_race,
            prev_session_state: 0,
            session_cache: None,
            lap_chart: vec![],
            leader_laps: 0,
            player_name: None,
            was_replay: false,
        }
    }

    fn should_record(&self, state: u32) -> bool {
        match state {
            SESSION_PRACTICE => self.record_practice,
            SESSION_QUALIFY => self.record_qualify,
            SESSION_RACE => self.record_race,
            _ => false,
        }
    }

    /// The cached session, if it is one worth writing. Takes the lap chart with it.
    fn take_cached(&mut self) -> Option<Taken> {
        let cached = self.session_cache.as_ref()?;
        if !(should_capture(cached) && self.should_record(cached.session_state)) {
            return None;
        }
        Some(Taken {
            session: cached.clone(),
            lap_chart: std::mem::take(&mut self.lap_chart),
            player_name: self.player_name.clone(),
        })
    }

    /// Forgets the session in hand — used when one ends, and when AMS2 goes away.
    fn clear_session(&mut self) {
        self.session_cache = None;
        self.lap_chart.clear();
        self.leader_laps = 0;
        self.player_name = None;
    }

    /// One poll of shared memory. Returns the session to write, if this poll ended one.
    pub(crate) fn poll(&mut self, session: &LiveSessionData) -> Option<Taken> {
        if !session.connected {
            let taken = self.take_cached();
            self.clear_session();
            self.prev_session_state = 0;
            self.was_replay = false;
            return taken;
        }

        // ── A replay freezes the recorder ────────────────────────────────────
        // Watching one rewinds every participant row to a mid-race moment, and the user
        // usually watches from the results screen and then leaves — so the snapshot in hand
        // when AMS2 disconnects would be a lap-20-of-30 picture filed as the final result,
        // with the standings computed off it. Nothing is read and nothing is stepped
        // forward, including `prev_session_state`: a session change that happens while the
        // replay plays is acted on when the game comes back, against the same held snapshot.
        if is_replay(session.game_state) {
            if !self.was_replay {
                self.was_replay = true;
                println!("[recorder] replay playing — paused, holding the session result");
            }
            return None;
        }
        self.was_replay = false;

        let session_state = session.session_state;
        if self.prev_session_state == 0 {
            self.prev_session_state = session_state;
        }

        let mut taken = None;
        if self.prev_session_state != session_state {
            taken = self.take_cached();
            self.clear_session();
            self.prev_session_state = session_state;
        }

        // ── Accumulate per-lap positions during a race ────────────────────
        if session_state == SESSION_RACE {
            accumulate_lap_chart(&mut self.lap_chart, &mut self.leader_laps, session);
        }

        // ── Always refresh the rolling cache ─────────────────────────────
        // P/Q run at game_state=4 so we must not gate the cache on game_state.
        let capturable = matches!(
            session_state,
            SESSION_PRACTICE | SESSION_QUALIFY | SESSION_RACE
        );
        if capturable && session.num_participants > 0 {
            if let Some(p) = session.participants.iter().find(|p| p.is_player) {
                self.player_name = Some(p.name.clone());
            }
            self.session_cache = Some(session.clone());
        } else if !capturable {
            self.session_cache = None;
        }

        taken
    }
}
