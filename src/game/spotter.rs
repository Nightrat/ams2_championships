//! The voice spotter: what to say about the session as it runs. How it is said — the queue that
//! decides what is still worth saying, and the speech process — is `game::speech`.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::career::data_store::race_points;
use crate::format::ordinal;
use crate::game::engineer::{self, EngineerAsk};
use crate::game::recorder::ams2::{
    GAME_STATE_IN_GAME, GAME_STATE_MENU_TIME_TICKING, GAME_STATE_PAUSED, RACE_STATE_FINISHED,
    RACE_STATE_NOT_STARTED, RACE_STATE_RACING, SESSION_PRACTICE, SESSION_QUALIFY, SESSION_RACE,
};
#[cfg(windows)]
use crate::game::shared_memory::read_live_session;
use crate::game::shared_memory::{LiveSessionData, ParticipantData};
use crate::roster::custom_ai::name_key;

#[cfg(test)]
#[path = "../tests/game/spotter.rs"]
mod tests;

/// How long a position has to hold before it is announced, so a stack of overtakes (or a spin)
/// collapses into one call for where the car settled. Wall-clock time, not a count of polls:
/// the poll rate is configurable, and counting polls made this 5 s at the default 500 ms.
const POS_SETTLE: Duration = Duration::from_secs(2);

/// A car comes within range of a gap call below this many seconds…
const CLOSE_ENTER: f32 = 1.0;
/// …and only drops out of it above this many. The band between keeps a gap hovering at one
/// threshold from repeating the call on every crossing.
const CLOSE_LEAVE: f32 = 1.5;

/// A blue flag comes and goes while a faster car closes in and gets by; once per this long is
/// enough to know it is there.
const BLUE_REPEAT: Duration = Duration::from_secs(15);

/// How many clean laps the fuel use per lap is averaged over.
const FUEL_SAMPLES: usize = 3;

/// The lap counts to go that are called as a race nears its end. One to go is "Last lap".
const LAPS_TO_GO_CALLS: [u32; 2] = [5, 2];

/// How long, and how many of, the spotter's calls the engineer is told about.
const RADIO_MEMORY: Duration = Duration::from_secs(20);
const RADIO_LINES: usize = 4;

/// The laps to go at which a player in the title fight hears the championship as it stands —
/// besides the last lap.
const TITLE_CALL_AT: u32 = 5;

/// One thing to say.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub text: String,
    pub kind: CallKind,
    /// Said before anything that is not.
    pub urgent: bool,
}

/// What a call is about. A newer call of a kind replaces an older one still waiting to be said,
/// and each kind is only worth saying for so long after it was true.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallKind {
    Position,
    GapAhead,
    GapBehind,
    Laps,
    LapTime,
    Flag,
    Fuel,
    Tyre(usize),
    Finish,
    /// The career's word on the grid: target, rival, championship.
    Briefing,
    /// The championship as it would stand if the race ended now.
    Title,
    /// A line of the race engineer's — said in the engineer's voice, not the spotter's.
    Engineer,
}

impl CallKind {
    /// How long after it was made the call is still worth saying.
    pub fn max_age(self) -> Duration {
        let secs = match self {
            CallKind::GapAhead | CallKind::GapBehind => 3,
            CallKind::Position | CallKind::Flag => 4,
            CallKind::LapTime => 8,
            CallKind::Laps | CallKind::Title => 10,
            CallKind::Finish => 15,
            CallKind::Fuel | CallKind::Tyre(_) | CallKind::Briefing => 30,
            // Counted from the moment it is about, not from when the model answered: a
            // briefing that comes back long after the start is not said.
            CallKind::Engineer => 45,
        };
        Duration::from_secs(secs)
    }
}

/// What the career says about the race being driven: handed in by the service
/// (`App::race_brief`, built from the `Active` season's story) so the spotter never reads the
/// career itself. Names are as the career spells them and are matched to the live field by
/// [`name_key`] — the roster and the telemetry do not always agree ("Allan" / "Allen" Berg).
///
/// It is about the career's own car only: a focus on another driver gets none of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RaceBrief {
    /// The weekend's target as the team words it: "finish 8th or better".
    pub target: Option<String>,
    /// The place the target asks for, when it is a place.
    pub target_place: Option<u32>,
    /// Whether the target is to finish ahead of the teammates.
    pub beat_teammates: bool,
    pub teammates: Vec<String>,
    pub rival: Option<String>,
    /// Set only while the player can still win the title.
    pub title: Option<TitleBrief>,
    /// For the engineer: the season's name, the round ("round 3 of 16"), the player's team and
    /// the points a race pays.
    pub season: Option<String>,
    pub round: Option<String>,
    pub team: Option<String>,
    pub points_system: Vec<i32>,
}

/// The championship going into the race, for a player still in the fight.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TitleBrief {
    pub player_points: i32,
    /// Everyone else who can still win it, with their points.
    pub rivals: Vec<(String, i32)>,
    /// Races still to run after this one.
    pub races_left_after: u32,
    pub points_system: Vec<i32>,
}

pub(crate) fn same_driver(a: &str, b: &str) -> bool {
    name_key(a) == name_key(b)
}

fn points_word(n: i32) -> String {
    if n == 1 {
        "1 point".to_string()
    } else {
        format!("{n} points")
    }
}

impl RaceBrief {
    /// A live driver's name as the spotter says it: "your rival Prost", "your teammate Berg".
    fn label(&self, name: &str) -> String {
        if self.rival.as_deref().is_some_and(|r| same_driver(r, name)) {
            format!("your rival {name}")
        } else if self.teammates.iter().any(|t| same_driver(t, name)) {
            format!("your teammate {name}")
        } else {
            name.to_string()
        }
    }

    /// Whether the player at `pos` runs ahead of every teammate on track; `None` with no
    /// teammate running.
    pub(crate) fn ahead_of_teammates(&self, data: &LiveSessionData, pos: u32) -> Option<bool> {
        let mates: Vec<u32> = data
            .participants
            .iter()
            .filter(|p| p.race_position > 0 && self.teammates.iter().any(|t| same_driver(t, &p.name)))
            .map(|p| p.race_position)
            .collect();
        (!mates.is_empty()).then(|| mates.iter().all(|m| *m > pos))
    }

    /// The grid briefing: the target, where the rival starts, the championship.
    fn briefing(&self, data: &LiveSessionData) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(t) = &self.target {
            parts.push(format!("Target: {t}."));
        }
        let rival = self.rival.as_deref().and_then(|r| {
            data.participants
                .iter()
                .find(|p| p.race_position > 0 && same_driver(r, &p.name))
        });
        if let Some(r) = rival {
            parts.push(format!("Your rival {} starts {}.", r.name, ordinal(r.race_position)));
        }
        if let Some(t) = &self.title {
            if let Some((leader, best)) = t.leading_rival(|_, p| p) {
                let lead = t.player_points - best;
                parts.push(match lead {
                    l if l > 0 => format!("You lead the championship by {}.", points_word(l)),
                    0 => format!("You are level on points with {leader}."),
                    l => format!("{leader} leads the championship, {} ahead of you.", points_word(-l)),
                });
            }
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

impl TitleBrief {
    /// The rival with the most points after `score` (name, points) — ties to the first listed,
    /// which is the standings' order.
    fn leading_rival(&self, score: impl Fn(&str, i32) -> i32) -> Option<(String, i32)> {
        self.rivals.iter().fold(None, |best: Option<(String, i32)>, (name, pts)| {
            let p = score(name, *pts);
            match best {
                Some((_, b)) if b >= p => best,
                _ => Some((name.clone(), p)),
            }
        })
    }

    /// The championship if the race finished as it runs now. A countback is never guessed at:
    /// "clinch" and "champion" need a strict lead.
    /// The player's lead over the best-placed other contender if the race finished as it runs
    /// now — negative when behind — with that contender's name as the field spells it.
    pub(crate) fn lead_as_it_stands(&self, data: &LiveSessionData, player: &ParticipantData) -> Option<(String, i32)> {
        let pts = |pos: u32| race_points(&self.points_system, pos, false);
        let live = |name: &str| data.participants.iter().find(|p| same_driver(name, &p.name));
        let me = self.player_points + pts(player.race_position);
        let (rival, best) =
            self.leading_rival(|name, p| p + live(name).map_or(0, |q| pts(q.race_position)))?;
        let name = live(&rival).map_or(rival.clone(), |q| q.name.clone());
        Some((name, me - best))
    }

    pub(crate) fn as_it_stands(&self, data: &LiveSessionData, player: &ParticipantData) -> Option<String> {
        let (name, lead) = self.lead_as_it_stands(data, player)?;
        let per_race = self.points_system.first().copied().unwrap_or(0);
        let last = self.races_left_after == 0;
        Some(match lead {
            l if l > 0 && last => "As it stands, you are the champion".to_string(),
            l if l > 0 && l > self.races_left_after as i32 * per_race => {
                "As it stands, you would clinch the title".to_string()
            }
            l if l > 0 => format!("As it stands, you would lead the championship by {}", points_word(l)),
            0 => format!("As it stands, you would be level on points with {name}"),
            _ if last => format!("As it stands, {name} takes the title"),
            l => format!("As it stands, {name} would lead you by {}", points_word(-l)),
        })
    }
}

fn call(kind: CallKind, text: impl Into<String>) -> Call {
    Call { text: text.into(), kind, urgent: false }
}

fn urgent(kind: CallKind, text: impl Into<String>) -> Call {
    Call { text: text.into(), kind, urgent: true }
}

/// The participant's interval to the car directly ahead, when it is a real same-lap gap.
///
/// The reader's interval is only the part of the gap past whole laps, so a car a lap and
/// 0.4 s up the road reads 0.4 — that one is not close. And until the leader has a lap time
/// to convert distance with, every interval reads 0.0; a real gap is never exactly zero.
fn same_lap_gap(p: &ParticipantData) -> Option<f32> {
    (p.interval_gap_laps == 0 && p.interval_gap_secs > 0.0).then_some(p.interval_gap_secs)
}

/// One side's gap call. `tracked` names the car this side last called close; `neighbour` is
/// the car on that side now, with its same-lap gap when there is one. Returns what to say.
///
/// A new close car is called as soon as it is the neighbour — including when the neighbour
/// changes while one was already close (an overtake), which a change of distance band alone
/// never noticed. Clear is called once, when the tracked car pulls out of range or nobody in
/// range takes its place.
fn gap_call(
    tracked: &mut Option<String>,
    neighbour: Option<(&str, Option<f32>)>,
    close: impl Fn(&str, f32) -> String,
    clear: &str,
) -> Option<String> {
    let (name, gap) = match neighbour {
        Some((n, g)) => (Some(n), g),
        None => (None, None),
    };
    if tracked.is_some() && tracked.as_deref() == name {
        // Same car: an unknown gap holds the call rather than clearing it.
        if gap.is_some_and(|g| g > CLOSE_LEAVE) {
            *tracked = None;
            return Some(clear.to_string());
        }
        return None;
    }
    // Nobody tracked, or the car on this side changed. A replacement inside the band is still
    // close — we never left close running — so it only has to be under the leave threshold.
    let threshold = if tracked.is_some() { CLOSE_LEAVE } else { CLOSE_ENTER };
    if let (Some(n), Some(g)) = (name, gap) {
        if g < threshold {
            *tracked = Some(n.to_string());
            return Some(close(n, g));
        }
    }
    tracked.take().map(|_| clear.to_string())
}

fn laps_word(n: u32) -> String {
    if n == 1 {
        "1 lap".to_string()
    } else {
        format!("{n} laps")
    }
}

/// The flag the car is under, as far as the spotter tells them apart.
#[derive(PartialEq, Clone, Copy)]
enum FlagState {
    None,
    Blue,
    Yellow,
    DoubleYellow,
    SafetyCar,
    Red,
}

/// Fuel warnings only ever escalate within a stint: the estimate wobbles from lap to lap, and a
/// warning that came and went with it would be said again and again. A refuel starts over.
#[derive(PartialEq, PartialOrd, Clone, Copy)]
enum FuelWarning {
    Ok,
    Low,
    Critical,
}

#[derive(PartialEq, Clone, Copy)]
enum TyreWarning {
    Ok,
    Worn,
    Critical,
}

/// Fuel used per lap, measured lap by lap at the line.
///
/// Only a clean lap counts: one started at the line (a lap the spotter joined halfway through
/// is not a lap's worth), with no time in the pit lane (an in- or out-lap, a refuel) and none
/// behind the safety car — each would pull the average away from what a racing lap uses. The
/// last [`FUEL_SAMPLES`] clean laps are averaged.
#[derive(Default)]
pub(crate) struct FuelTracker {
    /// The level at the last line crossing; `None` until the first one.
    line_level: Option<f32>,
    /// Whether the lap since then is disqualified.
    lap_dirty: bool,
    samples: VecDeque<f32>,
    last_level: f32,
}

impl FuelTracker {
    /// Every frame. `off_pace`: in the pit lane or behind the safety car. Returns whether the
    /// level went up since the last frame — a refuel.
    pub(crate) fn frame(&mut self, level: f32, capacity: f32, off_pace: bool) -> bool {
        let refuelled = self.last_level > 0.0 && level > self.last_level + (capacity * 0.01).max(0.1);
        self.last_level = level;
        if off_pace || refuelled {
            self.lap_dirty = true;
        }
        refuelled
    }

    /// At each line crossing, after [`Self::frame`] for the same frame.
    pub(crate) fn crossed_line(&mut self, level: f32, off_pace: bool) {
        if let Some(start) = self.line_level {
            let used = start - level;
            if !self.lap_dirty && used > 0.0 {
                if self.samples.len() == FUEL_SAMPLES {
                    self.samples.pop_front();
                }
                self.samples.push_back(used);
            }
        }
        self.line_level = Some(level);
        self.lap_dirty = off_pace;
    }

    /// The average use of the last clean laps; `None` before the first.
    pub(crate) fn per_lap(&self) -> Option<f32> {
        if self.samples.is_empty() {
            return None;
        }
        Some(self.samples.iter().sum::<f32>() / self.samples.len() as f32)
    }
}

pub struct SpotterState {
    prev_position: u32,    // last announced position
    pending_position: u32, // real-time position; may differ while debouncing
    pending_since: Option<Instant>, // when pending_position last changed, while unannounced
    prev_laps: Option<u32>, // laps completed at the last race frame; None before the first
    last_lap_called: bool,
    prev_race_state: u32,
    close_ahead: Option<String>,  // the car ahead last called close
    close_behind: Option<String>, // the car behind last called close
    prev_flag: FlagState,
    last_blue: Option<Instant>,
    fuel: FuelTracker,
    prev_fuel: FuelWarning,
    prev_tyre: [TyreWarning; 4],
    prev_best_lap: f32,
    track_key: String,
    /// Whether the session `track_key` names is practice, qualifying or a race — the ones a brief
    /// is asked for (for the engineer's facts; the spotter's calls use it in a race only).
    brief_session: bool,
    brief: Option<RaceBrief>,
    brief_asked: bool,
    /// Whether the grid briefing has been given (or the moment for it has passed).
    briefed: bool,
    /// Ahead of every teammate at the last position call, for a beat-the-teammate target.
    ahead_of_mates: Option<bool>,
    /// Whether the race engineer is on: then the grid briefing and the debrief are asked of it
    /// ([`Self::take_asks`]) instead of the briefing being called here. Set by the caller.
    pub(crate) engineer: bool,
    asks: Vec<EngineerAsk>,
    /// Where the player started, as the grid briefing saw it — for the debrief.
    grid_position: Option<u32>,
    /// The last frame of the qualifying session with the player in it, and the career's brief
    /// then — what the engineer's qualifying debrief is given once the session moves on.
    last_qualifying: Option<(LiveSessionData, Option<RaceBrief>)>,
    /// The engineer's watch on the race: phase 2.
    race_watch: engineer::race::RaceWatch,
    /// The player's car, lap by lap: setup advice after a run, the car's state in the race.
    car_log: engineer::car::CarLog,
    /// The places lost in qualifying while the player is in the garage.
    garage_watch: engineer::garage::GarageWatch,
    /// What the spotter said lately, so the engineer neither repeats nor contradicts it.
    radio: VecDeque<(Instant, String)>,
}

fn fmt_lap_tts(secs: f32) -> String {
    let mins = secs as u32 / 60;
    let s = secs - mins as f32 * 60.0;
    if mins > 0 {
        format!("{mins} {s:.1}")
    } else {
        format!("{s:.1}")
    }
}

impl Default for SpotterState {
    fn default() -> Self {
        Self::new()
    }
}

impl SpotterState {
    pub fn new() -> Self {
        Self {
            prev_position: 0,
            pending_position: 0,
            pending_since: None,
            prev_laps: None,
            last_lap_called: false,
            prev_race_state: 0,
            close_ahead: None,
            close_behind: None,
            prev_flag: FlagState::None,
            last_blue: None,
            fuel: FuelTracker::default(),
            prev_fuel: FuelWarning::Ok,
            prev_tyre: [TyreWarning::Ok; 4],
            prev_best_lap: 0.0,
            track_key: String::new(),
            brief_session: false,
            brief: None,
            brief_asked: false,
            briefed: false,
            ahead_of_mates: None,
            engineer: false,
            asks: Vec::new(),
            grid_position: None,
            last_qualifying: None,
            race_watch: Default::default(),
            car_log: Default::default(),
            garage_watch: Default::default(),
            radio: VecDeque::new(),
        }
    }

    /// Forgets everything said this session. The next frame re-reads the car silently, so
    /// nothing that changed while the spotter was not listening is announced as news. The brief
    /// goes too and is asked for again: a replay after the flag comes back to a career that now
    /// holds this race.
    fn reset_session(&mut self) {
        let track_key = std::mem::take(&mut self.track_key);
        let brief_session = self.brief_session;
        let engineer = self.engineer;
        // Kept: the end of qualifying is seen only when the session has moved on, and loading
        // the race may pass through states that forget everything else.
        let last_qualifying = self.last_qualifying.take();
        // Asked already, not yet taken: what was asked stands.
        let asks = std::mem::take(&mut self.asks);
        *self = Self { track_key, brief_session, engineer, last_qualifying, asks, ..Self::new() };
    }

    /// The qualifying debrief (engineer only). AMS2 runs qualifying largely with the game in a
    /// menu with the clock ticking and the car never turning to finished, so its end is the
    /// session moving on to the race — as the recorder sees it too. Each qualifying frame with
    /// the player in it is kept, whatever the game state (a replay aside: its rows are another
    /// session's), and the debrief is asked from the last one when a race frame follows. No
    /// qualifying seen, no debrief.
    fn watch_qualifying(&mut self, data: &LiveSessionData, now: Instant) {
        if !matches!(
            data.game_state,
            GAME_STATE_IN_GAME | GAME_STATE_PAUSED | GAME_STATE_MENU_TIME_TICKING
        ) {
            return;
        }
        match data.session_state {
            SESSION_QUALIFY => {
                if data.participants.iter().any(|p| p.is_player) {
                    let brief = self.brief.clone().filter(|_| self.brief_session);
                    self.last_qualifying = Some((data.clone(), brief));
                }
            }
            SESSION_RACE => {
                if let Some((q, brief)) = self.last_qualifying.take() {
                    if self.engineer {
                        if let Some(player) = q.participants.iter().find(|p| p.is_player) {
                            self.asks.push(engineer::qualifying_debrief(brief.as_ref(), &q, player, now));
                        }
                    }
                }
            }
            _ => self.last_qualifying = None,
        }
    }

    /// What the race engineer has been asked to speak about since the last call, oldest first.
    pub(crate) fn take_asks(&mut self) -> Vec<EngineerAsk> {
        std::mem::take(&mut self.asks)
    }

    /// Whether the spotter wants the career's brief: once per practice, qualifying or race
    /// session, and again after a reset. The caller answers with [`Self::set_brief`].
    pub(crate) fn wants_brief(&self) -> bool {
        self.brief_session && !self.brief_asked
    }

    /// The career's brief for this race; `None` when the career has nothing to say about it.
    pub(crate) fn set_brief(&mut self, brief: Option<RaceBrief>) {
        self.brief = brief;
        self.brief_asked = true;
    }

    /// What a position call adds about the weekend target, when the move from `was` to `pos`
    /// changed how the target stands: across the target's place, or past a teammate when the
    /// target is to beat them.
    fn target_note(&mut self, b: &RaceBrief, data: &LiveSessionData, was: u32, pos: u32) -> String {
        let mut note = String::new();
        if let Some(place) = b.target_place {
            match (was <= place, pos <= place) {
                (false, true) => note.push_str(", inside the target"),
                (true, false) => note.push_str(", outside the target"),
                _ => {}
            }
        }
        if b.beat_teammates {
            let ahead = b.ahead_of_teammates(data, pos);
            if let (Some(now), Some(before)) = (ahead, self.ahead_of_mates) {
                if now != before {
                    let mate = if b.teammates.len() == 1 { "teammate" } else { "teammates" };
                    let side = if now { "ahead of" } else { "behind" };
                    note.push_str(&format!(", {side} your {mate}"));
                }
            }
            if ahead.is_some() {
                self.ahead_of_mates = ahead;
            }
        }
        note
    }

    /// `focus`: if `Some(name)`, track that participant by name; otherwise track the viewed player.
    pub fn update(&mut self, data: &LiveSessionData, focus: &Option<String>) -> Vec<Call> {
        self.update_at(data, focus, Instant::now())
    }

    /// [`Self::update`] at a given moment, so tests can step time.
    pub(crate) fn update_at(
        &mut self,
        data: &LiveSessionData,
        focus: &Option<String>,
        now: Instant,
    ) -> Vec<Call> {
        let mut events = Vec::new();

        if !data.connected {
            self.reset_session();
            self.last_qualifying = None;
            return events;
        }
        self.watch_qualifying(data, now);

        // Only a session being driven is spoken about — and, in a menu with the clock running,
        // the briefing in the race's lobby. Paused or in a menu, nothing else is said and nothing
        // is forgotten: what changed meanwhile is real and is called on return. Anything else —
        // a replay (which refills the live rows with a race already run), a restart, the front
        // end — is not this session's state at all, so it is forgotten and the car re-read
        // silently when driving resumes.
        match data.game_state {
            GAME_STATE_IN_GAME | GAME_STATE_PAUSED | GAME_STATE_MENU_TIME_TICKING => {}
            _ => {
                self.reset_session();
                return events;
            }
        }
        let driving = data.game_state == GAME_STATE_IN_GAME;

        // Reset on track, session, or focus change
        let focus_key = focus.as_deref().unwrap_or("");
        let key = format!(
            "{}|{}|{}|{}",
            data.track_location, data.track_variation, data.session_state, focus_key
        );
        if key != self.track_key {
            self.track_key = key;
            self.brief_session = matches!(data.session_state, SESSION_RACE | SESSION_QUALIFY | SESSION_PRACTICE);
            self.reset_session();
            return events;
        }

        let player = match focus {
            Some(name) => data.participants.iter().find(|p| p.name == *name),
            None => data.participants.iter().find(|p| p.is_player),
        };
        let Some(player) = player else {
            return events;
        };

        let is_race = data.session_state == 5;

        // ── Restart ───────────────────────────────────────────────────────────
        // A restarted race keeps the track, session and focus, so the key above does not
        // change; a lap count going backwards is what gives it away (as in the recorder).
        if is_race && self.prev_laps.is_some_and(|p| player.laps_completed < p) {
            self.reset_session();
            return events;
        }

        // The career's brief speaks only about the career's own car.
        let career = self.brief.clone().filter(|_| is_race && player.is_player);

        // ── Race briefing (race only) ─────────────────────────────────────────
        // Once, in the race's lobby — the menu before the player starts the race — once the
        // career has answered what it says about it. Never on the grid or later: said during the
        // start it only distracts, so a lobby the spotter missed leaves it unsaid. With the
        // engineer on, the engineer gives it, with the spotter's words to fall back on.
        if is_race && player.is_player && data.race_state == RACE_STATE_NOT_STARTED && player.race_position > 0 {
            self.grid_position = Some(player.race_position);
        }
        if is_race && player.is_player && self.brief_asked && !self.briefed {
            if data.game_state == GAME_STATE_MENU_TIME_TICKING && data.race_state == RACE_STATE_NOT_STARTED {
                self.briefed = true;
                let text = career.as_ref().and_then(|b| b.briefing(data));
                if self.engineer {
                    self.asks.push(engineer::briefing(career.as_ref(), data, player, now, text));
                } else if let Some(text) = text {
                    events.push(call(CallKind::Briefing, text));
                }
            } else if driving {
                self.briefed = true;
            }
        }
        // ── The car, for the engineer ─────────────────────────────────────────
        // Read through every session; a practice or qualifying run that ends with flying laps
        // enough is the engineer's to give setup advice on — in the garage, so before the
        // return below.
        if self.engineer {
            if let Some(run) = self.car_log.frame(data, player) {
                let kind = match data.session_state {
                    SESSION_PRACTICE => Some("practice"),
                    SESSION_QUALIFY => Some("qualifying"),
                    _ => None,
                };
                if let Some(kind) = kind {
                    let brief = self.brief.as_ref().filter(|_| player.is_player);
                    self.asks.push(engineer::car::setup_advice(kind, brief, data, player, &run, self.car_log.run_before(), now));
                }
            }
            let lost = self.garage_watch.frame(self.brief.as_ref(), data, player, now);
            self.asks.extend(lost);
        }

        if !driving {
            return events;
        }

        // ── Position change (debounced) ───────────────────────────────────────
        let real_pos = player.race_position;
        if real_pos > 0 {
            if self.prev_position == 0 {
                // First reading of the session: initialise silently.
                self.prev_position = real_pos;
                self.pending_position = real_pos;
                self.pending_since = None;
            } else if real_pos != self.pending_position {
                // Position moved — (re)start the settle timer.
                self.pending_position = real_pos;
                self.pending_since = Some(now);
            }
            // Where the player stood against the teammates is first read silently, like the
            // position itself; only a change is news.
            if let Some(b) = career.as_ref().filter(|b| b.beat_teammates) {
                if self.ahead_of_mates.is_none() {
                    self.ahead_of_mates = b.ahead_of_teammates(data, self.prev_position);
                }
            }
            if let Some(since) = self.pending_since {
                if now.saturating_duration_since(since) >= POS_SETTLE {
                    self.pending_since = None;
                    if self.pending_position != self.prev_position {
                        let (was, pos) = (self.prev_position, self.pending_position);
                        let mut text = format!("Position {pos}");
                        if let Some(b) = &career {
                            text.push_str(&self.target_note(b, data, was, pos));
                        }
                        events.push(call(CallKind::Position, text));
                        self.prev_position = pos;
                    }
                }
            }
        }

        // ── Laps to go (race only) ────────────────────────────────────────────
        // Not every lap — that is noise — but the run-in: 5 and 2 to go, and the last lap.
        // A timed race has no lap count, so its last lap is the white flag.
        let crossed_line =
            is_race && self.prev_laps.is_some_and(|p| player.laps_completed > p);
        if is_race {
            self.prev_laps = Some(player.laps_completed);
        }
        // With 5 to go and on the last lap, a player in the title fight also hears where the
        // championship would stand if the race ended now.
        let mut run_in = false;
        if crossed_line && data.laps_in_event > 0 {
            let to_go = data.laps_in_event.saturating_sub(player.laps_completed);
            if to_go == 1 {
                self.last_lap_called = true;
                run_in = true;
                events.push(call(CallKind::Laps, "Last lap"));
            } else if LAPS_TO_GO_CALLS.contains(&to_go) {
                run_in = to_go == TITLE_CALL_AT;
                events.push(call(CallKind::Laps, format!("{to_go} laps to go")));
            }
        }
        if is_race
            && data.laps_in_event == 0
            && data.race_flag_colour == 4
            && !self.last_lap_called
        {
            self.last_lap_called = true;
            run_in = true;
            events.push(call(CallKind::Laps, "Last lap"));
        }
        if run_in {
            if let Some(text) = career
                .as_ref()
                .and_then(|b| b.title.as_ref())
                .and_then(|t| t.as_it_stands(data, player))
            {
                events.push(call(CallKind::Title, text));
            }
        }

        // ── Chequered flag (race only) ────────────────────────────────────────
        if is_race
            && data.race_state == RACE_STATE_FINISHED
            && self.prev_race_state == RACE_STATE_RACING
        {
            let text = if player.race_position > 0 {
                format!("Chequered flag, position {}", player.race_position)
            } else {
                "Chequered flag".to_string()
            };
            if self.engineer && player.is_player {
                let brief = career.as_ref();
                self.asks.push(engineer::debrief(brief, data, player, self.grid_position, &text, now));
            }
            events.push(call(CallKind::Finish, text));
        }

        self.prev_race_state = data.race_state;

        // ── Fastest / personal-best lap ──────────────────────────────────────
        let best = player.fastest_lap_time;
        if best > 0.0 && best != self.prev_best_lap {
            if self.prev_best_lap > 0.0 {
                let overall_best = data
                    .participants
                    .iter()
                    .filter(|p| p.fastest_lap_time > 0.0)
                    .map(|p| p.fastest_lap_time)
                    .fold(f32::MAX, f32::min);
                let text = if best <= overall_best {
                    format!("Fastest lap, {}", fmt_lap_tts(best))
                } else {
                    format!("Personal best, {}", fmt_lap_tts(best))
                };
                events.push(call(CallKind::LapTime, text));
            }
            self.prev_best_lap = best;
        }

        // ── Gap ahead / behind (race only) ────────────────────────────────────
        // The player's own interval is its gap to the car ahead; the car behind's interval is
        // its gap to us. Neighbours are found by race position, which needs one.
        if is_race && player.race_position > 0 {
            let pos = player.race_position;
            let at = |p: u32| data.participants.iter().find(|q| q.race_position == p);
            let label = |name: &str| match &career {
                Some(b) => b.label(name),
                None => name.to_string(),
            };

            let ahead = pos
                .checked_sub(1)
                .and_then(at)
                .map(|a| (a.name.as_str(), same_lap_gap(player)));
            if let Some(text) = gap_call(
                &mut self.close_ahead,
                ahead,
                |name, gap| format!("{gap:.1} seconds to {}", label(name)),
                "Clear ahead",
            ) {
                events.push(call(CallKind::GapAhead, text));
            }

            let behind = at(pos + 1).map(|b| (b.name.as_str(), same_lap_gap(b)));
            if let Some(text) = gap_call(
                &mut self.close_behind,
                behind,
                |name, gap| format!("{gap:.1} seconds to {} behind", label(name)),
                "Clear behind",
            ) {
                events.push(call(CallKind::GapBehind, text));
            }
        }

        // ── Flag status ───────────────────────────────────────────────────────
        // The flag is the car's own highest flag, so a yellow comes and goes with every local
        // incident passed; its end is not news. Green is called only after a race-wide
        // neutralisation — the safety car or a red flag.
        let flag = match data.race_flag_reason {
            6 => FlagState::SafetyCar,
            7 => FlagState::SafetyCar, // returning — keep SC state until green
            _ => match data.race_flag_colour {
                2 => FlagState::Blue,
                5 => FlagState::Red,
                6 => FlagState::Yellow,
                7 => FlagState::DoubleYellow,
                _ => FlagState::None,
            },
        };

        if flag != self.prev_flag {
            match flag {
                FlagState::Blue => {
                    let recent = self
                        .last_blue
                        .is_some_and(|t| now.saturating_duration_since(t) < BLUE_REPEAT);
                    if !recent {
                        self.last_blue = Some(now);
                        events.push(urgent(CallKind::Flag, "Blue flag"));
                    }
                }
                FlagState::Yellow => events.push(urgent(CallKind::Flag, "Yellow flag")),
                FlagState::DoubleYellow => events.push(urgent(CallKind::Flag, "Double yellow")),
                FlagState::SafetyCar => {
                    let text = if data.race_flag_reason == 7 {
                        "Safety Car returning"
                    } else {
                        "Safety Car deployed"
                    };
                    events.push(urgent(CallKind::Flag, text));
                }
                FlagState::Red => events.push(urgent(CallKind::Flag, "Red flag")),
                FlagState::None => {
                    if matches!(self.prev_flag, FlagState::SafetyCar | FlagState::Red) {
                        events.push(urgent(CallKind::Flag, "Green flag"));
                    }
                }
            }
            self.prev_flag = flag;
        }

        // Fuel and tyres come from the telemetry of the car being viewed, the only car AMS2
        // describes that closely. With the focus on another driver they would be the wrong
        // car's, so they are left unsaid.
        let viewed_car = player.is_player;

        // What the engineer is told when the fuel warning escalates: level, use a lap, laps to run.
        let mut fuel_short: Option<(f32, f32, f32)> = None;

        // ── Fuel (race only) ──────────────────────────────────────────────────
        // Measured per clean lap (`FuelTracker`) and set against what is left of the race: a
        // tank that lasts to the flag is fine however few laps it holds.
        if is_race && viewed_car {
            let tel = &data.player_telemetry;
            let lvl = tel.fuel_level;
            let cap = tel.fuel_capacity;
            let off_pace =
                player.in_pits || data.pit_mode != 0 || flag == FlagState::SafetyCar;
            if self.fuel.frame(lvl, cap, off_pace) {
                self.prev_fuel = FuelWarning::Ok;
            }
            if crossed_line {
                self.fuel.crossed_line(lvl, off_pace);
            }

            let laps_to_go = (data.laps_in_event > 0)
                .then(|| data.laps_in_event.saturating_sub(player.laps_completed));
            // Laps of fuel still needed: the laps to go, less the part of this one done.
            let needed = laps_to_go.map(|to_go| {
                let done = if data.track_length > 0.0 {
                    (player.current_lap_distance / data.track_length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (to_go as f32 - done).max(0.0)
            });
            let fuel_laps = self.fuel.per_lap().filter(|p| *p > 0.0).map(|p| lvl / p);

            let (warning, text) = match fuel_laps {
                Some(f) => {
                    let short = needed.is_none_or(|n| f < n);
                    let whole = f.floor() as u32;
                    if short && f < 2.0 {
                        let left = if whole == 0 {
                            "less than a lap".to_string()
                        } else {
                            laps_word(whole)
                        };
                        (FuelWarning::Critical, format!("Fuel critical, {left} left"))
                    } else if short && f < 5.0 {
                        let text = match laps_to_go {
                            Some(t) => format!("Fuel for {}, {t} to go", laps_word(whole)),
                            None => format!("Fuel for {}", laps_word(whole)),
                        };
                        (FuelWarning::Low, text)
                    } else {
                        (FuelWarning::Ok, String::new())
                    }
                }
                // No clean lap measured yet: fall back to how full the tank is.
                None if cap > 0.0 => {
                    let pct = lvl / cap;
                    if pct < 0.05 {
                        (FuelWarning::Critical, format!("Fuel critical, {lvl:.0} litres"))
                    } else if pct < 0.15 {
                        (FuelWarning::Low, format!("Low fuel, {lvl:.0} litres"))
                    } else {
                        (FuelWarning::Ok, String::new())
                    }
                }
                None => (FuelWarning::Ok, String::new()),
            };

            if warning > self.prev_fuel {
                self.prev_fuel = warning;
                if let (Some(per_lap), Some(needed)) = (self.fuel.per_lap(), needed) {
                    fuel_short = Some((lvl, per_lap, needed));
                }
                events.push(Call {
                    text,
                    kind: CallKind::Fuel,
                    urgent: warning == FuelWarning::Critical,
                });
            }
        }

        // ── Tyre wear warning (race only) ─────────────────────────────────────
        if is_race && viewed_car {
            const TYRE_NAMES: [&str; 4] = ["front left", "front right", "rear left", "rear right"];
            for (i, tyre) in TYRE_NAMES.iter().enumerate() {
                let wear = data.player_telemetry.tyre_wear[i];
                if wear <= 0.0 {
                    continue;
                }
                let tw = if wear >= 0.9 {
                    TyreWarning::Critical
                } else if wear >= 0.7 {
                    TyreWarning::Worn
                } else {
                    TyreWarning::Ok
                };
                if tw != self.prev_tyre[i] {
                    match tw {
                        TyreWarning::Worn => {
                            events.push(call(CallKind::Tyre(i), format!("{tyre} tyre worn")))
                        }
                        TyreWarning::Critical => {
                            events.push(call(CallKind::Tyre(i), format!("{tyre} tyre critical")))
                        }
                        TyreWarning::Ok => {}
                    }
                    self.prev_tyre[i] = tw;
                }
            }
        }

        // ── The race engineer, during the race (phase 2) ──────────────────────
        // Asked here, once the spotter's calls for the frame are known: the engineer adds what
        // they mean, and is told them.
        self.remember_radio(&events, now);
        if self.engineer && is_race && player.is_player {
            let laps_to_go = (data.laps_in_event > 0).then(|| data.laps_in_event.saturating_sub(player.laps_completed));
            let race = engineer::race::Now {
                brief: career.as_ref(),
                data,
                player,
                at: now,
                laps_to_go,
                radio: self.radio_lines(),
                car: self.car_log.recent(),
            };
            if let Some((level, per_lap, needed)) = fuel_short {
                self.asks.extend(engineer::race::fuel_short(&race, level, per_lap, needed));
            }
            let news = self.race_watch.cars(&race);
            self.asks.extend(news);
            if events.iter().any(|c| c.kind == CallKind::Position) {
                let news = self.race_watch.settled(&race);
                self.asks.extend(news);
            }
            if run_in {
                self.asks.extend(engineer::race::title_run_in(&race));
            }
            if crossed_line {
                let clean = !(player.in_pits || data.pit_mode != 0 || flag == FlagState::SafetyCar);
                let strategy = self.race_watch.line(&race, clean);
                self.asks.extend(strategy);
            }
        }

        events
    }

    /// Keeps the spotter's calls of the last [`RADIO_MEMORY`], at most [`RADIO_LINES`].
    fn remember_radio(&mut self, calls: &[Call], now: Instant) {
        for c in calls {
            self.radio.push_back((now, c.text.clone()));
        }
        while self.radio.front().is_some_and(|(t, _)| now.saturating_duration_since(*t) > RADIO_MEMORY)
            || self.radio.len() > RADIO_LINES
        {
            self.radio.pop_front();
        }
    }

    /// The spotter's recent calls as the engineer's prompt gives them.
    fn radio_lines(&self) -> Vec<serde_json::Value> {
        self.radio
            .iter()
            .map(|(_, said)| serde_json::json!({ "who": "spotter", "said": said }))
            .collect()
    }
}

#[derive(Clone, Default)]
pub struct SpotterConfig {
    pub enabled: bool,
    pub name: Option<String>,
    pub voice: Option<String>,
    /// The race engineer on the radio (Config → AI), and its voice. Kept here, beside the
    /// spotter's, because both speak through the one speaker thread.
    pub engineer: bool,
    pub engineer_voice: Option<String>,
}

/// Shared radio configuration: the spotter (enabled flag, focused player name, TTS voice) and
/// the race engineer.
pub type Focus = std::sync::Arc<std::sync::Mutex<SpotterConfig>>;

/// What the race engineer answers an ask with: the words to say, `None` to stay silent, or why
/// it could not answer — and then the ask's fallback is said.
pub type EngineerAnswer = Result<Option<String>, String>;

/// Start the radio: a thread that reads the game every `poll_ms` and queues what the spotter
/// says, a thread that asks the race engineer and queues its answer, and the speaker thread that
/// says both (`game::speech`). `brief` is asked once per race session for what the career says
/// about it (the service's `App::race_brief`); it runs on the spotter thread with no lock held.
/// `engineer` answers the engineer's asks (the service's `App::engineer_line`) on its own
/// thread, so a slow model never holds up the spotter. Returns immediately; the threads run for
/// the lifetime of the process.
///
/// The engineer works with the spotter switched off: the game is read while either is on, and
/// the spotter's own calls are queued only while it is.
#[cfg(windows)]
pub fn start(
    poll_ms: u64,
    focus: Focus,
    brief: impl Fn() -> Option<RaceBrief> + Send + 'static,
    engineer: impl Fn(&EngineerAsk) -> EngineerAnswer + Send + 'static,
) {
    let queue = crate::game::speech::Queue::default();
    crate::game::speech::start(queue.clone(), focus.clone());
    let (asks, asked) = std::sync::mpsc::channel::<EngineerAsk>();
    {
        let (queue, focus) = (queue.clone(), focus.clone());
        std::thread::spawn(move || {
            // The engineer's own last lines, told back to it so it does not repeat itself.
            let mut said: VecDeque<String> = VecDeque::new();
            for mut ask in asked {
                if !focus.lock().unwrap().engineer {
                    continue;
                }
                if ask.moment.starts_session() {
                    said.clear();
                }
                // Asks pile up while the model answers: one already stale is not worth a call.
                if ask.at.elapsed() > ask.moment.fresh_for() {
                    continue;
                }
                ask.prompt = engineer::with_own_lines(&ask.prompt, said.make_contiguous());
                let text = match engineer(&ask) {
                    Ok(text) => text,
                    Err(e) => {
                        eprintln!("Engineer: {e}");
                        ask.fallback.clone()
                    }
                };
                if ask.at.elapsed() > ask.moment.fresh_for() {
                    continue;
                }
                if let Some(text) = text {
                    said.push_back(text.clone());
                    if said.len() > 3 {
                        said.pop_front();
                    }
                    queue.push_all(vec![call(CallKind::Engineer, text)], ask.at);
                }
            }
        });
    }
    std::thread::spawn(move || {
        let mut state = SpotterState::new();
        loop {
            let cfg = focus.lock().unwrap().clone();
            if cfg.enabled || cfg.engineer {
                let data = read_live_session();
                let now = Instant::now();
                state.engineer = cfg.engineer;
                // The engineer alone follows the player: a spotter focus is the spotter's.
                let follow = if cfg.enabled { cfg.name.clone() } else { None };
                let calls = state.update_at(&data, &follow, now);
                if cfg.enabled {
                    queue.push_all(calls, now);
                }
                for ask in state.take_asks() {
                    let _ = asks.send(ask);
                }
                if state.wants_brief() {
                    state.set_brief(brief());
                }
            } else {
                // Off means silent now, and on again means starting fresh: a state kept from
                // before would announce everything that changed in between as news.
                state = SpotterState::new();
                queue.clear();
            }
            std::thread::sleep(std::time::Duration::from_millis(poll_ms));
        }
    });
}

#[cfg(not(windows))]
pub fn start(
    _poll_ms: u64,
    _focus: Focus,
    _brief: impl Fn() -> Option<RaceBrief> + Send + 'static,
    _engineer: impl Fn(&EngineerAsk) -> EngineerAnswer + Send + 'static,
) {
}
