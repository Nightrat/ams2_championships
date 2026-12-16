//! Phase 2: the engineer during the race. Four kinds of moment, each decided here and never by
//! the model:
//!
//! - **fuel short** — when the spotter's fuel warning escalates: the saving per lap it takes;
//! - **rival news** — the rival or a teammate retires, pits, or swaps places with the player;
//! - **title run-in** — with five to go and on the last lap, in a title fight;
//! - **strategy** — at the line, a [`Stance`] worked out from the tyres, the cars around, the
//!   points and the title fight, spoken when it changes.
//!
//! The spotter thread calls in ([`RaceWatch`]) with what it already knows about the frame; what
//! comes back are [`EngineerAsk`]s like phase 1's.

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use serde_json::{json, Value};

use super::{document, find, place, session, EngineerAsk, Moment};
use crate::career::data_store::race_points;
use crate::game::recorder::ams2::{RACE_STATE_DNF, RACE_STATE_RETIRED};
use crate::game::shared_memory::{LiveSessionData, ParticipantData};
use crate::game::spotter::RaceBrief;

#[cfg(test)]
#[path = "../../tests/game/engineer/race.rs"]
mod tests;

/// A car disqualified is out of the race as much as one retired.
const RACE_STATE_DISQUALIFIED: u32 = 4;
/// No strategy call before this lap: the order is still settling.
const STRATEGY_FROM_LAP: u32 = 3;
/// At most one strategy call per this many laps.
const STRATEGY_EVERY: u32 = 3;
/// Laps the tyre wear and the gaps are measured over.
const PACE_LAPS: usize = 3;
/// The fewest laps a gap is read as a trend over.
const MIN_TREND_LAPS: usize = 2;
/// Tyre wear (0–1) at which the spotter calls a tyre critical — and the engineer does not want
/// to reach before the flag.
const TYRE_CRITICAL: f32 = 0.9;
/// A gap closing slower than this a lap is not closing.
const CLOSING: f32 = 0.05;
/// A wear reading this far below the last one is a fresh set of tyres.
const NEW_TYRES: f32 = 0.05;

/// What the spotter knows about the frame, handed to the engineer's moments.
pub(crate) struct Now<'a> {
    pub brief: Option<&'a RaceBrief>,
    pub data: &'a LiveSessionData,
    pub player: &'a ParticipantData,
    pub at: Instant,
    /// `None` in a timed race.
    pub laps_to_go: Option<u32>,
    /// What the spotter said lately, oldest first.
    pub radio: Vec<Value>,
    /// The car's readings over the last laps ([`super::car::CarLog::recent`]).
    pub car: Option<Value>,
}

impl Now<'_> {
    fn ask(&self, moment: Moment, mut facts: Value) -> EngineerAsk {
        if let Some(car) = &self.car {
            facts["car"] = car.clone();
        }
        EngineerAsk {
            moment,
            at: self.at,
            prompt: document(moment, session("race", self.brief, self.data, self.player), facts, self.radio.clone()),
            fallback: None,
        }
    }

    fn points(&self, pos: u32) -> i32 {
        match self.brief {
            Some(b) if pos > 0 => race_points(&b.points_system, pos, false),
            _ => 0,
        }
    }

    /// The car at `pos`.
    fn at_place(&self, pos: u32) -> Option<&ParticipantData> {
        (pos > 0).then(|| self.data.participants.iter().find(|p| p.race_position == pos)).flatten()
    }

    /// The target's place, when the target is a place.
    fn target_place(&self) -> Option<u32> {
        self.brief.and_then(|b| b.target_place)
    }

    /// The target as the facts give it: its words, and whether the player's place now meets it.
    fn target(&self, pos: u32) -> Value {
        let Some(text) = self.brief.and_then(|b| b.target.as_ref()) else {
            return Value::Null;
        };
        let met = match self.brief {
            Some(b) if b.beat_teammates => b.ahead_of_teammates(self.data, pos),
            _ => self.target_place().map(|p| pos > 0 && pos <= p),
        };
        json!({ "text": text, "met_as_it_stands": met })
    }
}

/// Seconds, as a timing screen shows a gap.
fn secs(s: f32) -> String {
    format!("{s:.1}")
}

/// A car's gap to the one ahead of it, when it is a real same-lap gap.
fn same_lap_gap(p: &ParticipantData) -> Option<f32> {
    (p.interval_gap_laps == 0 && p.interval_gap_secs > 0.0).then_some(p.interval_gap_secs)
}

/// Who `name` is to the player, by the career's brief.
fn roles(brief: &RaceBrief) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = brief.teammates.iter().map(|t| (t.clone(), "teammate")).collect();
    if let Some(r) = &brief.rival {
        out.push((r.clone(), "rival"));
    }
    out
}

fn is_out(p: &ParticipantData) -> bool {
    matches!(p.race_state, RACE_STATE_RETIRED | RACE_STATE_DNF | RACE_STATE_DISQUALIFIED)
}

// ── Fuel ─────────────────────────────────────────────────────────────────────

/// Fuel short of the flag: `level` litres left, `per_lap` used on the last clean laps,
/// `needed` laps of fuel still to run.
pub(crate) fn fuel_short(now: &Now, level: f32, per_lap: f32, needed: f32) -> Option<EngineerAsk> {
    if per_lap <= 0.0 || needed <= 0.0 {
        return None;
    }
    let target = level / needed;
    let save = per_lap - target;
    if save <= 0.0 {
        return None;
    }
    let facts = json!({
        "verdict": "short of fuel for the finish at the current rate",
        "fuel_left_litres": format!("{level:.1}"),
        "use_per_lap_litres": format!("{per_lap:.2}"),
        "laps_of_fuel_left": format!("{:.1}", level / per_lap),
        "laps_to_run": format!("{needed:.1}"),
        "use_per_lap_to_finish_litres": format!("{target:.2}"),
        "save_per_lap_litres": format!("{save:.2}"),
        "save_per_lap_percent": format!("{:.0}", save / per_lap * 100.0),
        "your_position": place(Some(now.player)),
        "laps_to_go": now.laps_to_go,
    });
    Some(now.ask(Moment::FuelShort, facts))
}

// ── The title run-in ─────────────────────────────────────────────────────────

/// With five to go or on the last lap, for a player in the title fight: the title as it stands,
/// where the other contenders run, and the cars around.
pub(crate) fn title_run_in(now: &Now) -> Option<EngineerAsk> {
    let title = now.brief?.title.as_ref()?;
    let (leader, lead) = title.lead_as_it_stands(now.data, now.player)?;
    let pos = now.player.race_position;
    let contenders: Vec<Value> = title
        .rivals
        .iter()
        .map(|(name, points)| {
            let car = find(now.data, name);
            let live = car.map(|c| c.race_position).unwrap_or(0);
            json!({
                "name": name,
                "position": place(car),
                "points_if_it_ended_now": points + now.points(live),
            })
        })
        .collect();
    let mut facts = json!({
        "laps_to_go": now.laps_to_go,
        "your_position": place(Some(now.player)),
        "your_points_if_it_ended_now": title.player_points + now.points(pos),
        "title_verdict": title.as_it_stands(now.data, now.player),
        "lead_as_it_stands": lead,
        "closest_contender": leader,
        "contenders": contenders,
        "races_left_after_this_one": title.races_left_after,
        "decided": false,
    });
    if lead > 0 {
        // What one place lost would cost, against the lead.
        facts["points_lost_by_dropping_one_place"] = (now.points(pos) - now.points(pos + 1)).into();
    } else {
        facts["points_gained_by_one_place_more"] = (now.points(pos.saturating_sub(1)) - now.points(pos)).into();
    }
    if let Some(g) = same_lap_gap(now.player) {
        if let Some(a) = now.at_place(pos.saturating_sub(1)) {
            facts["car_ahead"] = json!({ "name": a.name, "gap": secs(g) });
        }
    }
    if let Some(b) = now.at_place(pos + 1) {
        if let Some(g) = same_lap_gap(b) {
            facts["car_behind"] = json!({ "name": b.name, "gap": secs(g) });
        }
    }
    Some(now.ask(Moment::TitleRunIn, facts))
}

// ── Strategy ─────────────────────────────────────────────────────────────────

/// What the race asks of the player now, as a real engineer would call it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    /// The tyres will not last to the flag at this rate.
    ManageTyres,
    /// As it stands the title goes the wrong way: places are needed, so risk is worth taking.
    MustGain,
    /// What is at stake is safe and nothing is in reach: a mistake costs more than a place gains.
    BringItHome,
    /// The car behind will catch the player before the flag, and the place is worth something.
    Defend,
    /// The car ahead can be caught before the flag, and the place is worth something.
    Attack,
}

impl Stance {
    pub fn key(self) -> &'static str {
        match self {
            Stance::ManageTyres => "manage_tyres",
            Stance::MustGain => "must_gain",
            Stance::BringItHome => "bring_it_home",
            Stance::Defend => "defend",
            Stance::Attack => "attack",
        }
    }

    /// The stance in the team's words, for the model.
    fn meaning(self) -> &'static str {
        match self {
            Stance::ManageTyres => "manage the tyres: at this rate they will not last to the flag",
            Stance::MustGain => "places are needed: as it stands the title goes the wrong way, so risk is worth taking",
            Stance::BringItHome => {
                "bring it home: what is at stake is safe and nothing is in reach, so a mistake would cost more than a place could gain"
            }
            Stance::Defend => "defend: the car behind will catch you before the flag, and the place is worth something",
            Stance::Attack => "attack: the car ahead can be caught before the flag, and the place is worth something",
        }
    }
}

/// A car next to the player at a line crossing: who, and the same-lap gap.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Neighbour {
    pub name: String,
    pub gap: f32,
}

/// The player's lap as the strategy reads it, recorded at each line crossing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LapRecord {
    pub lap: u32,
    /// The most worn tyre, 0–1.
    pub wear: f32,
    pub ahead: Option<Neighbour>,
    pub behind: Option<Neighbour>,
}

/// How fast a neighbour's gap closes, in seconds a lap, over the laps measured: positive is the
/// gap shrinking — the player catching the car ahead, or the car behind catching the player.
/// `None` until the same car has been there for at least [`MIN_TREND_LAPS`] laps: one lap is
/// noise.
fn trend(laps: &VecDeque<LapRecord>, side: impl Fn(&LapRecord) -> Option<&Neighbour>) -> Option<f32> {
    let now = side(laps.back()?)?;
    let (k, then) = laps
        .iter()
        .rev()
        .enumerate()
        .skip(1)
        .take(PACE_LAPS)
        .take_while(|(_, r)| side(r).is_some_and(|n| n.name == now.name))
        .filter_map(|(k, r)| side(r).map(|n| (k, n)))
        .last()?;
    if k < MIN_TREND_LAPS {
        return None;
    }
    Some((then.gap - now.gap) / k as f32)
}

/// The tyre wear a lap, over the laps measured; `None` before two readings.
fn wear_rate(laps: &VecDeque<LapRecord>) -> Option<f32> {
    let now = laps.back()?;
    let k = laps.len().min(PACE_LAPS + 1) - 1;
    if k == 0 {
        return None;
    }
    let then = &laps[laps.len() - 1 - k];
    Some((now.wear - then.wear) / k as f32)
}

/// The stance and the facts behind it; `None` when the race asks nothing in particular.
pub(crate) fn stance(now: &Now, laps: &VecDeque<LapRecord>) -> Option<(Stance, Value)> {
    let to_go = now.laps_to_go?;
    let last = laps.back()?;
    let pos = now.player.race_position;
    if pos == 0 {
        return None;
    }
    let mut why = json!({ "laps_to_go": to_go, "your_position": pos });

    // The tyres, first: everything else assumes the car gets to the flag.
    if let Some(rate) = wear_rate(laps).filter(|r| *r > 0.0) {
        let at_flag = last.wear + rate * to_go as f32;
        why["tyres"] = json!({
            "most_worn_percent": format!("{:.0}", last.wear * 100.0),
            "wear_per_lap_percent": format!("{:.1}", rate * 100.0),
            "at_the_flag_percent": format!("{:.0}", at_flag.min(1.0) * 100.0),
            "will_last": at_flag < TYRE_CRITICAL,
        });
        if at_flag >= TYRE_CRITICAL && to_go >= 3 {
            return Some((Stance::ManageTyres, why));
        }
    }

    let worth_up = now.points(pos.saturating_sub(1)) - now.points(pos);
    let worth_down = now.points(pos) - now.points(pos + 1);
    let target = now.target_place();
    let reaches_target = target.is_some_and(|t| pos > t && pos - 1 <= t);
    let keeps_target = target.is_some_and(|t| pos <= t && pos + 1 > t);
    why["points_now"] = now.points(pos).into();
    why["points_for_one_place_more"] = worth_up.into();
    why["points_lost_by_one_place_less"] = worth_down.into();
    if now.brief.and_then(|b| b.target.as_ref()).is_some() {
        why["target"] = now.target(pos);
    }

    // The cars around: whether either gap closes in time.
    let ahead = last.ahead.as_ref().zip(trend(laps, |r| r.ahead.as_ref()));
    let behind = last.behind.as_ref().zip(trend(laps, |r| r.behind.as_ref()));
    let catches = |gap: f32, closing: f32| closing > CLOSING && gap / closing <= to_go as f32;
    if let Some((n, closing)) = ahead {
        why["car_ahead"] = json!({
            "name": n.name, "gap": secs(n.gap),
            "you_gain_per_lap": format!("{closing:.2}"), "caught_before_the_flag": catches(n.gap, closing),
        });
    }
    if let Some((n, closing)) = behind {
        why["car_behind"] = json!({
            "name": n.name, "gap": secs(n.gap),
            "it_gains_per_lap": format!("{closing:.2}"), "catches_you_before_the_flag": catches(n.gap, closing),
        });
    }
    let attack = ahead.is_some_and(|(n, c)| catches(n.gap, c)) && (worth_up > 0 || reaches_target);
    let defend = behind.is_some_and(|(n, c)| catches(n.gap, c)) && (worth_down > 0 || keeps_target);

    // The title fight decides how much risk is worth it.
    if let Some(title) = now.brief.and_then(|b| b.title.as_ref()) {
        if let Some((leader, lead)) = title.lead_as_it_stands(now.data, now.player) {
            why["title"] = json!({
                "verdict": title.as_it_stands(now.data, now.player),
                "lead_as_it_stands": lead,
                "closest_contender": leader,
                "races_left_after_this_one": title.races_left_after,
            });
            if lead <= 0 {
                return Some((Stance::MustGain, why));
            }
            if defend && worth_down >= lead {
                return Some((Stance::Defend, why));
            }
            return Some((Stance::BringItHome, why));
        }
    }
    if defend {
        return Some((Stance::Defend, why));
    }
    if attack {
        return Some((Stance::Attack, why));
    }
    let something_at_stake = now.points(pos) > 0 || target.is_some_and(|t| pos <= t);
    let nothing_close = ahead.is_none_or(|(n, c)| !catches(n.gap, c)) && behind.is_none_or(|(n, c)| !catches(n.gap, c));
    (something_at_stake && nothing_close).then_some((Stance::BringItHome, why))
}

// ── The watch ────────────────────────────────────────────────────────────────

/// What the engineer remembers through one race: the cars it watches for news, the laps the
/// strategy is read from, and the stance last called.
#[derive(Default)]
pub(crate) struct RaceWatch {
    /// Per watched car (by the brief's spelling): whether the player was ahead, whether it was
    /// out, whether it was in the pits — each first read silently.
    ahead_of: HashMap<String, bool>,
    out: HashMap<String, bool>,
    pitting: HashMap<String, bool>,
    laps: VecDeque<LapRecord>,
    called: Option<(Stance, u32)>,
}

impl RaceWatch {
    /// Every frame of the race: the rival or a teammate retiring or pitting.
    pub(crate) fn cars(&mut self, now: &Now) -> Vec<EngineerAsk> {
        let Some(brief) = now.brief else {
            return Vec::new();
        };
        let mut asks = Vec::new();
        for (name, role) in roles(brief) {
            let Some(car) = find(now.data, &name) else {
                continue;
            };
            // Who runs ahead is first read here, silently, so the first place won or lost
            // after it is news ([`Self::settled`]).
            let pos = now.player.race_position;
            if pos > 0 && car.race_position > 0 {
                self.ahead_of.entry(name.clone()).or_insert(pos < car.race_position);
            }
            let out = is_out(car);
            if let Some(false) = self.out.insert(name.clone(), out) {
                if out {
                    asks.push(news(now, "retired", &name, role, car));
                    continue;
                }
            }
            let pitting = car.in_pits && !out;
            let was = self.pitting.insert(name.clone(), pitting);
            if was == Some(false) && pitting && car.laps_completed > 0 {
                asks.push(news(now, "pitted", &name, role, car));
            }
        }
        asks
    }

    /// When the player's place has settled (the spotter called it): a place won from or lost to
    /// the rival or a teammate.
    pub(crate) fn settled(&mut self, now: &Now) -> Vec<EngineerAsk> {
        let Some(brief) = now.brief else {
            return Vec::new();
        };
        let pos = now.player.race_position;
        let mut asks = Vec::new();
        for (name, role) in roles(brief) {
            let Some(car) = find(now.data, &name).filter(|c| c.race_position > 0 && !is_out(c)) else {
                continue;
            };
            if pos == 0 {
                continue;
            }
            let ahead = pos < car.race_position;
            if self.ahead_of.insert(name.clone(), ahead).is_some_and(|was| was != ahead) {
                asks.push(news(now, if ahead { "passed" } else { "lost_place" }, &name, role, car));
            }
        }
        asks
    }

    /// At each line crossing: the lap recorded, and a strategy call when the stance changed.
    /// `clean`: a lap at racing pace (not in the pits or behind the safety car).
    pub(crate) fn line(&mut self, now: &Now, clean: bool) -> Option<EngineerAsk> {
        let pos = now.player.race_position;
        let wear = now.data.player_telemetry.tyre_wear.iter().copied().fold(0.0, f32::max);
        if self.laps.back().is_some_and(|l| wear < l.wear - NEW_TYRES) {
            // A fresh set: the wear and the gaps start over.
            self.laps.clear();
        }
        if !clean {
            return None;
        }
        let ahead = now
            .at_place(pos.saturating_sub(1))
            .zip(same_lap_gap(now.player))
            .map(|(a, gap)| Neighbour { name: a.name.clone(), gap });
        let behind = now
            .at_place(pos + 1)
            .and_then(|b| same_lap_gap(b).map(|gap| Neighbour { name: b.name.clone(), gap }));
        self.laps.push_back(LapRecord { lap: now.player.laps_completed, wear, ahead, behind });
        while self.laps.len() > PACE_LAPS + 1 {
            self.laps.pop_front();
        }

        let lap = now.player.laps_completed;
        if lap < STRATEGY_FROM_LAP || now.laps_to_go.is_none_or(|t| t < 2) {
            return None;
        }
        let (stance, why) = stance(now, &self.laps)?;
        if let Some((was, at)) = self.called {
            if was == stance || lap < at + STRATEGY_EVERY {
                return None;
            }
        }
        self.called = Some((stance, lap));
        let mut facts = why;
        facts["stance"] = stance.key().into();
        facts["meaning"] = stance.meaning().into();
        Some(now.ask(Moment::Strategy, facts))
    }
}

/// News about the rival or a teammate: `what` happened to `car`, who is `name` to the career.
fn news(now: &Now, what: &str, name: &str, role: &str, car: &ParticipantData) -> EngineerAsk {
    let pos = now.player.race_position;
    let mut facts = json!({
        "what": what,
        "driver": name,
        "role": role,
        "their_position": place(Some(car)),
        "your_position": place(Some(now.player)),
        "laps_to_go": now.laps_to_go,
        "target": now.target(pos),
    });
    match what {
        "retired" => facts["reason_known"] = false.into(),
        "passed" | "lost_place" => {
            let (mine, theirs) = (now.player.last_lap_time, car.last_lap_time);
            if mine > 0.0 && theirs > 0.0 {
                let d = theirs - mine;
                facts["last_lap"] = if d.abs() < 0.0005 {
                    "level on pace last lap".into()
                } else if d > 0.0 {
                    format!("you were {d:.3} seconds quicker last lap").into()
                } else {
                    format!("they were {:.3} seconds quicker last lap", -d).into()
                };
            }
            // The gap, when they are next to each other on the same lap.
            let gap = if car.race_position + 1 == pos {
                same_lap_gap(now.player)
            } else if pos + 1 == car.race_position {
                same_lap_gap(car)
            } else {
                None
            };
            if let Some(g) = gap {
                facts["gap"] = secs(g).into();
            }
        }
        _ => {}
    }
    now.ask(Moment::RivalNews, facts)
}
