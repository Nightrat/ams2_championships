//! The car as the engineer reads it: the player's telemetry condensed into measurements per
//! corner — tyre temperatures across the tread, hot pressures, brake temperatures, the lowest
//! ride height, wear a lap — over whole laps at racing speed.
//!
//! In practice and qualifying a **run** ends when the car leaves the track (pit lane, garage,
//! Return to pits) and, with flying laps enough ([`run_laps`]), its readings go to the engineer
//! for setup advice ([`setup_advice`]). In the race the last laps' readings ride along with every in-race
//! moment ([`CarLog::recent`]), so the model can weigh the car when it judges the race. The
//! model is given measurements, never raw frames.
//!
//! The out-lap and the in-lap never count — cold tyres and a slow lap would skew every
//! average — and nor does a frame below walking pace.

use std::collections::VecDeque;
use std::time::Instant;

use serde_json::{json, Value};

use super::{document, qualifying_standing, session, EngineerAsk, Moment};
use crate::game::recorder::ams2::{GAME_STATE_IN_GAME, GAME_STATE_PAUSED, SESSION_QUALIFY, SESSION_RACE};
use crate::game::shared_memory::{LiveSessionData, ParticipantData, PlayerTelemetry};
use crate::game::spotter::RaceBrief;

#[cfg(test)]
#[path = "../../tests/game/engineer/car.rs"]
mod tests;

/// FL, FR, RL, RR — the order of every per-wheel array.
const CORNERS: [&str; 4] = ["front_left", "front_right", "rear_left", "rear_right"];
/// Flying laps a run needs before the engineer speaks about it. A qualifying run is often an
/// out-lap, one flying lap and back to the garage, and where that lap stands is worth hearing;
/// practice is about the setup, which one lap says too little of.
fn run_laps(session_state: u32) -> u32 {
    if session_state == SESSION_QUALIFY {
        1
    } else {
        2
    }
}
/// The race's readings are the last this many laps.
const RECENT_LAPS: usize = 2;
/// Below this (m/s) a frame is the car crawling — leaving the box, or stopped — not driving.
const MOVING: f32 = 5.0;

/// The readings summed over the frames of one or more laps.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Readings {
    frames: u32,
    laps: u32,
    inner: [f32; 4],
    middle: [f32; 4],
    outer: [f32; 4],
    pressure: [f32; 4],
    brake: [f32; 4],
    brake_peak: [f32; 4],
    /// The lowest ride height seen per corner, cm; zero is unset and never counts.
    ride_low: [Option<f32>; 4],
    /// Wear at the first and the last frame, per corner.
    wear_first: Option<[f32; 4]>,
    wear_last: [f32; 4],
}

impl Readings {
    /// One frame. The inner edge of a left wheel is its right edge, and of a right wheel its
    /// left edge.
    fn add(&mut self, t: &PlayerTelemetry) {
        self.frames += 1;
        for i in 0..4 {
            let (inner, outer) = if i % 2 == 0 {
                (t.tyre_temp_right[i], t.tyre_temp_left[i])
            } else {
                (t.tyre_temp_left[i], t.tyre_temp_right[i])
            };
            self.inner[i] += inner;
            self.middle[i] += t.tyre_temp_center[i];
            self.outer[i] += outer;
            self.pressure[i] += t.tyre_pressure[i];
            self.brake[i] += t.brake_temp[i];
            self.brake_peak[i] = self.brake_peak[i].max(t.brake_temp[i]);
            if t.ride_height[i] > 0.0 {
                let low = self.ride_low[i].get_or_insert(t.ride_height[i]);
                *low = low.min(t.ride_height[i]);
            }
        }
        self.wear_first.get_or_insert(t.tyre_wear);
        self.wear_last = t.tyre_wear;
    }

    /// Another lap's readings added to these, `other` being the later.
    fn merge(&mut self, other: &Readings) {
        if other.frames == 0 {
            return;
        }
        self.frames += other.frames;
        self.laps += other.laps;
        for i in 0..4 {
            self.inner[i] += other.inner[i];
            self.middle[i] += other.middle[i];
            self.outer[i] += other.outer[i];
            self.pressure[i] += other.pressure[i];
            self.brake[i] += other.brake[i];
            self.brake_peak[i] = self.brake_peak[i].max(other.brake_peak[i]);
            self.ride_low[i] = match (self.ride_low[i], other.ride_low[i]) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        if self.wear_first.is_none() {
            self.wear_first = other.wear_first;
        }
        self.wear_last = other.wear_last;
    }

    /// The readings as the model is given them: averages per corner, with the spreads across
    /// each tread worked out — inner minus outer (camber), middle minus the edges (pressure).
    pub(crate) fn summary(&self, compound: &str) -> Option<Value> {
        if self.frames == 0 {
            return None;
        }
        let n = self.frames as f32;
        let laps = self.laps.max(1) as f32;
        let wear_first = self.wear_first.unwrap_or(self.wear_last);
        let signed = |v: f32| format!("{v:+.0}");
        let mut tyres = serde_json::Map::new();
        let mut brakes = serde_json::Map::new();
        let mut ride = serde_json::Map::new();
        for (i, corner) in CORNERS.iter().enumerate() {
            let (inner, middle, outer) = (self.inner[i] / n, self.middle[i] / n, self.outer[i] / n);
            tyres.insert(
                corner.to_string(),
                json!({
                    "inner_c": format!("{inner:.0}"),
                    "middle_c": format!("{middle:.0}"),
                    "outer_c": format!("{outer:.0}"),
                    "inner_minus_outer_c": signed(inner - outer),
                    "middle_minus_edges_c": signed(middle - (inner + outer) / 2.0),
                    "pressure_psi": format!("{:.1}", self.pressure[i] / n),
                    "wear_per_lap_percent": format!("{:.2}", (self.wear_last[i] - wear_first[i]).max(0.0) / laps * 100.0),
                }),
            );
            brakes.insert(
                corner.to_string(),
                json!({ "average_c": format!("{:.0}", self.brake[i] / n), "peak_c": format!("{:.0}", self.brake_peak[i]) }),
            );
            ride.insert(corner.to_string(), self.ride_low[i].map(|h| format!("{h:.1}")).into());
        }
        let mut out = json!({
            "laps": self.laps,
            "tyres": tyres,
            "brakes": brakes,
            "ride_height_lowest_cm": ride,
        });
        if !compound.is_empty() {
            out["compound"] = compound.into();
        }
        Some(out)
    }
}

/// A run that ended with flying laps enough to judge the setup by.
#[derive(Debug, Clone)]
pub(crate) struct Run {
    pub readings: Readings,
    pub lap_times: Vec<f32>,
    pub compound: String,
}

/// The player's car, lap by lap, through a session.
#[derive(Default)]
pub(crate) struct CarLog {
    on_track: bool,
    /// The player's completed laps at the last frame on track.
    laps_seen: u32,
    /// Past the out-lap: the laps from here are flying laps.
    flying: bool,
    /// The distance into the lap at the last frame on track, metres.
    distance: f32,
    /// The furthest into the lap the car has been since it last started one.
    furthest: f32,
    lap: Readings,
    run: Readings,
    lap_times: Vec<f32>,
    recent: VecDeque<Readings>,
    compound: String,
    /// The runs of this session that ended with laps enough: the latest, and the one before it
    /// — what the latest is compared with, to tell whether a change between them worked.
    last_run: Option<Run>,
    run_before: Option<Run>,
}

impl CarLog {
    /// One frame of `player`, whose car the telemetry describes. Returns the run that just ended,
    /// when the car left the track with [`run_laps`] flying laps or more. A pause changes
    /// nothing.
    ///
    /// AMS2 does not count the out-lap of practice and qualifying in the completed laps, so there
    /// the first flying lap starts where the lap distance falls back to the line; a rise of the
    /// count would come a lap late and throw that lap away as the out-lap. The race's first lap
    /// starts behind the line and stays out of the readings.
    pub(crate) fn frame(&mut self, data: &LiveSessionData, player: &ParticipantData) -> Option<Run> {
        if data.game_state == GAME_STATE_PAUSED || !player.is_player {
            return None;
        }
        let on = data.game_state == GAME_STATE_IN_GAME && !player.in_pits && data.pit_mode == 0;
        if !on {
            if !self.on_track {
                return None;
            }
            self.on_track = false;
            let run = std::mem::take(&mut self.run);
            let lap_times = std::mem::take(&mut self.lap_times);
            self.lap = Readings::default();
            if run.laps < run_laps(data.session_state) {
                return None;
            }
            let run = Run { readings: run, lap_times, compound: self.compound.clone() };
            self.run_before = self.last_run.replace(run.clone());
            return Some(run);
        }
        if !self.on_track {
            // Out of the pits: a new run, starting with an out-lap.
            self.on_track = true;
            self.flying = false;
            self.laps_seen = player.laps_completed;
            self.lap = Readings::default();
            self.recent.clear();
            self.distance = player.current_lap_distance;
            self.furthest = 0.0;
        }
        let half = data.track_length / 2.0;
        let crossed = half > 0.0 && self.distance - player.current_lap_distance > half;
        self.distance = player.current_lap_distance;
        if crossed && !self.flying && data.session_state != SESSION_RACE {
            self.flying = true;
            self.furthest = 0.0;
        }
        if player.laps_completed > self.laps_seen {
            self.laps_seen = player.laps_completed;
            // Should the count rise for the out-lap after all, a poll behind the distance, the
            // lap it ends has only just begun and is none.
            let driven = self.furthest >= half;
            self.furthest = 0.0;
            if self.flying && driven {
                let mut lap = std::mem::take(&mut self.lap);
                lap.laps = 1;
                self.run.merge(&lap);
                if player.last_lap_time > 0.0 {
                    self.lap_times.push(player.last_lap_time);
                }
                self.recent.push_back(lap);
                while self.recent.len() > RECENT_LAPS {
                    self.recent.pop_front();
                }
            }
            self.flying = true;
            self.lap = Readings::default();
        }
        self.furthest = self.furthest.max(player.current_lap_distance);
        let t = &data.player_telemetry;
        if self.flying && t.speed >= MOVING && t.tyre_temp_center.iter().all(|c| *c > 0.0) {
            self.lap.add(t);
            self.compound = compound(t);
        }
        None
    }

    /// The run before the one that just ended, in this session: `None` for the first.
    pub(crate) fn run_before(&self) -> Option<&Run> {
        self.run_before.as_ref()
    }

    /// The last laps' readings, for the race: `None` before a flying lap is complete.
    pub(crate) fn recent(&self) -> Option<Value> {
        let mut all = Readings::default();
        for lap in &self.recent {
            all.merge(lap);
        }
        all.summary(&self.compound)
    }
}

/// The compound as the model is told it: one name, or front and rear when they differ.
fn compound(t: &PlayerTelemetry) -> String {
    let (front, rear) = (t.tyre_compound[0].trim(), t.tyre_compound[2].trim());
    if front == rear {
        front.to_string()
    } else {
        format!("{front} front, {rear} rear")
    }
}

/// Setup advice after a run in practice or qualifying: its lap times and the car's readings, and
/// the run before it in the session (`previous`) to compare them with — and in qualifying, where
/// the player stands on the timing screen.
pub(crate) fn setup_advice(
    kind: &str,
    brief: Option<&RaceBrief>,
    data: &LiveSessionData,
    player: &ParticipantData,
    run: &Run,
    previous: Option<&Run>,
    at: Instant,
) -> EngineerAsk {
    let mut facts = run_facts(run);
    if let Some(previous) = previous {
        facts["previous_run"] = run_facts(previous);
    }
    if data.session_state == SESSION_QUALIFY {
        facts["standing"] = qualifying_standing(brief, data, player);
    }
    EngineerAsk {
        moment: Moment::SetupAdvice,
        at,
        prompt: document(Moment::SetupAdvice, session(kind, brief, data, player), facts, Vec::new()),
        fallback: None,
    }
}

fn run_facts(run: &Run) -> Value {
    let times: Vec<String> = run.lap_times.iter().map(|t| crate::format::lap_time(*t)).collect();
    let best = run.lap_times.iter().copied().reduce(f32::min).map(crate::format::lap_time);
    json!({
        "flying_laps": run.readings.laps,
        "lap_times": times,
        "best_lap": best,
        "car": run.readings.summary(&run.compound),
    })
}
