//! The race engineer's moments: when the engineer speaks, and the facts it speaks from.
//!
//! Phase 1 is three moments a weekend: the **qualifying debrief** when the player's qualifying
//! ends, the **briefing** on the grid and the **debrief** at the chequered flag. Every fact and verdict is worked out here, from the career's brief
//! ([`RaceBrief`]) and the live session; the language model (`service::engineer`) only picks the
//! words. Nothing here talks to the model or the voice: an [`EngineerAsk`] is plain data the
//! spotter thread hands on, so the facts can be tested without either.
//!
//! Phase 2 — the engineer during the race (fuel, rival news, the title run-in, strategy) — is
//! [`race`]; the car's telemetry, condensed for setup advice after a practice or qualifying run
//! and for the race's moments, is [`car`]; the places lost while parked in qualifying are
//! [`garage`].

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::career::data_store::race_points;
use crate::game::shared_memory::{LiveSessionData, ParticipantData};
use crate::game::spotter::{same_driver, RaceBrief};

pub(crate) mod car;
pub(crate) mod garage;
pub(crate) mod race;

/// How the engineer sounds, as the model is told it.
const TONE: &str = "calm, direct, economical";

/// When the engineer is asked to speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// On the grid, before the start.
    Briefing,
    /// After the player takes the chequered flag.
    Debrief,
    /// When the player's qualifying is over.
    QualifyingDebrief,
    /// During the race: fuel short of the flag.
    FuelShort,
    /// During the race: the rival or a teammate retired, pitted, or swapped places with the player.
    RivalNews,
    /// During the race: five to go or the last lap, in a title fight.
    TitleRunIn,
    /// During the race: what the race asks of the player now ([`race::Stance`]).
    Strategy,
    /// After a run in practice or qualifying: setup advice from the car's readings.
    SetupAdvice,
    /// In qualifying, in the garage: others' laps have pushed the player down the order.
    PlacesLost,
}

impl Moment {
    /// The trigger the model is told, as in its prompt.
    pub fn trigger(self) -> &'static str {
        match self {
            Moment::Briefing => "grid_briefing",
            Moment::Debrief => "debrief",
            Moment::QualifyingDebrief => "qualifying_debrief",
            Moment::FuelShort => "fuel_short",
            Moment::RivalNews => "rival_news",
            Moment::TitleRunIn => "title_run_in",
            Moment::Strategy => "strategy",
            Moment::SetupAdvice => "setup_advice",
            Moment::PlacesLost => "places_lost",
        }
    }

    /// How long after the moment its line is still worth saying. A briefing has the lobby; a
    /// line during the race is about the race as it was, and soon wrong.
    pub fn fresh_for(self) -> Duration {
        match self {
            Moment::Briefing | Moment::Debrief | Moment::QualifyingDebrief => Duration::from_secs(45),
            // Said in the garage, where there is time.
            Moment::SetupAdvice => Duration::from_secs(60),
            // The order goes on changing.
            Moment::PlacesLost => Duration::from_secs(30),
            Moment::FuelShort | Moment::RivalNews | Moment::TitleRunIn | Moment::Strategy => Duration::from_secs(15),
        }
    }

    /// Whether the moment starts a session's radio — what the engineer said before is another
    /// session's.
    pub fn starts_session(self) -> bool {
        matches!(self, Moment::Briefing | Moment::QualifyingDebrief)
    }
}

/// One thing the engineer is asked to speak about.
#[derive(Debug, Clone)]
pub struct EngineerAsk {
    pub moment: Moment,
    /// When the moment came: what is said is only worth saying for so long after it.
    pub at: Instant,
    /// The JSON document the model is given.
    pub prompt: String,
    /// Said instead when the model cannot answer: the spotter's own template briefing. `None`
    /// says nothing — the spotter has already called the flag.
    pub fallback: Option<String>,
}

/// The participant of the field `name` names, however the roster spells it.
fn find<'a>(data: &'a LiveSessionData, name: &str) -> Option<&'a ParticipantData> {
    data.participants.iter().find(|p| same_driver(name, &p.name))
}

/// A place, or `null` when the car has none (not running, not classified).
fn place(p: Option<&ParticipantData>) -> Value {
    match p.map(|p| p.race_position).filter(|n| *n > 0) {
        Some(n) => n.into(),
        None => Value::Null,
    }
}

/// Who, where and what: the part every moment shares. `kind` is the session: "race" or
/// "qualifying".
fn session(kind: &str, brief: Option<&RaceBrief>, data: &LiveSessionData, player: &ParticipantData) -> Value {
    let track = crate::format::track(&data.track_location, &data.track_variation);
    let race_length = if data.laps_in_event > 0 {
        format!("{} laps", data.laps_in_event)
    } else {
        "timed".to_string()
    };
    let address_as = player.name.split_whitespace().next().unwrap_or(&player.name);
    json!({
        "type": kind,
        "series": brief.and_then(|b| b.season.clone()),
        "track": track,
        "round": brief.and_then(|b| b.round.clone()),
        "race_length": race_length,
        "driver": { "name": player.name, "address_as": address_as },
        "team": brief.and_then(|b| b.team.clone()),
        "engineer": { "tone": TONE },
    })
}

/// The title fight going into the race, while the player can still win it; `null` otherwise.
fn title(brief: Option<&RaceBrief>) -> Value {
    let Some(t) = brief.and_then(|b| b.title.as_ref()) else {
        return Value::Null;
    };
    json!({
        "your_points": t.player_points,
        "still_in_it": t.rivals.iter().map(|(n, p)| json!({ "name": n, "points": p })).collect::<Vec<_>>(),
        "races_left_after_this_one": t.races_left_after,
    })
}

fn document(moment: Moment, session: Value, facts: Value, radio: Vec<Value>) -> String {
    json!({
        "session": session,
        "event": { "trigger": moment.trigger() },
        "facts": facts,
        "recent_radio": radio,
    })
    .to_string()
}

/// The briefing on the grid: where the player, the teammates and the rival start, the target,
/// the title fight. `fallback` is the spotter's template briefing.
pub(crate) fn briefing(
    brief: Option<&RaceBrief>,
    data: &LiveSessionData,
    player: &ParticipantData,
    at: Instant,
    fallback: Option<String>,
) -> EngineerAsk {
    let mut facts = json!({ "grid_position": place(Some(player)), "title": title(brief) });
    if let Some(b) = brief {
        if let Some(text) = &b.target {
            facts["target"] = json!({ "text": text, "place": b.target_place });
        }
        if !b.teammates.is_empty() {
            facts["teammates"] = b
                .teammates
                .iter()
                .map(|t| json!({ "name": t, "grid_position": place(find(data, t)) }))
                .collect::<Vec<_>>()
                .into();
        }
        if let Some(r) = &b.rival {
            facts["rival"] = json!({ "name": r, "grid_position": place(find(data, r)) });
        }
    }
    EngineerAsk {
        moment: Moment::Briefing,
        at,
        prompt: document(Moment::Briefing, session("race", brief, data, player), facts, Vec::new()),
        fallback,
    }
}

/// The debrief at the flag: the result against the grid and the target, the points, the
/// teammates and the rival, the best lap, and the championship as it now stands. `grid` is where
/// the player started, when the briefing saw it; `flag_call` what the spotter just said.
pub(crate) fn debrief(
    brief: Option<&RaceBrief>,
    data: &LiveSessionData,
    player: &ParticipantData,
    grid: Option<u32>,
    flag_call: &str,
    at: Instant,
) -> EngineerAsk {
    let finish = player.race_position;
    let mut facts = json!({ "finish_position": place(Some(player)), "grid_position": grid });
    if let (Some(g), true) = (grid, finish > 0) {
        facts["places_gained"] = (g as i64 - finish as i64).into();
    }
    if player.fastest_lap_time > 0.0 {
        let quicker = data
            .participants
            .iter()
            .filter(|p| p.fastest_lap_time > 0.0 && p.fastest_lap_time < player.fastest_lap_time)
            .count();
        facts["best_lap"] = json!({
            "time": crate::format::lap_time(player.fastest_lap_time),
            "rank_in_race": quicker + 1,
        });
    }
    if let Some(b) = brief {
        if let Some(text) = &b.target {
            let verdict = if b.beat_teammates {
                b.ahead_of_teammates(data, finish)
            } else {
                b.target_place.map(|p| finish > 0 && finish <= p)
            };
            facts["target"] = json!({
                "text": text,
                "verdict": verdict.map(|met| if met { "met" } else { "missed" }),
            });
        }
        if !b.points_system.is_empty() && finish > 0 {
            facts["points_scored"] = race_points(&b.points_system, finish, false).into();
        }
        if !b.teammates.is_empty() {
            facts["teammates"] = b
                .teammates
                .iter()
                .map(|t| json!({ "name": t, "finish_position": place(find(data, t)) }))
                .collect::<Vec<_>>()
                .into();
        }
        if let Some(r) = &b.rival {
            facts["rival"] = json!({ "name": r, "finish_position": place(find(data, r)) });
        }
        if let Some(t) = &b.title {
            // As the race finished for the player; a car still running can change it.
            facts["title_verdict"] = t.as_it_stands(data, player).into();
        }
    }
    let radio = vec![json!({ "who": "spotter", "said": flag_call })];
    EngineerAsk {
        moment: Moment::Debrief,
        at,
        prompt: document(Moment::Debrief, session("race", brief, data, player), facts, radio),
        fallback: None,
    }
}

/// Seconds, as the gap between two lap times: to the thousandth, the way a timing screen shows it.
fn gap(secs: f32) -> String {
    format!("{secs:.3}")
}

/// Where the player's qualifying pace goes: per sector, the player's best against the best of the
/// others, the sector that costs most, and what a lap of the player's own best sectors would gain.
/// `None` until the player has a best in all three sectors.
fn sectors(data: &LiveSessionData, player: &ParticipantData) -> Option<Value> {
    let bests = |p: &ParticipantData| [p.best_s1, p.best_s2, p.best_s3];
    let own = bests(player);
    if own.iter().any(|t| *t <= 0.0) {
        return None;
    }
    let mut out = json!({});
    let mut most: Option<(usize, f32)> = None;
    for (i, mine) in own.iter().enumerate() {
        let others = data.participants.iter().filter(|p| p.name != player.name).map(|p| bests(p)[i]);
        let Some(best) = others.filter(|t| *t > 0.0).reduce(f32::min) else {
            continue;
        };
        let lost = mine - best;
        out[format!("sector_{}", i + 1)] = if lost > 0.0 {
            json!({ "slower_than_best_by": gap(lost) })
        } else {
            json!({ "fastest_of_all": true })
        };
        if lost > 0.0 && most.is_none_or(|(_, l)| lost > l) {
            most = Some((i + 1, lost));
        }
    }
    if let Some((sector, _)) = most {
        out["most_time_lost_in_sector"] = sector.into();
    }
    let gain = player.fastest_lap_time - own.iter().sum::<f32>();
    if player.fastest_lap_time > 0.0 && gain >= 0.05 {
        out["own_best_sectors_in_one_lap_would_gain"] = gap(gain).into();
    }
    Some(out)
}

/// The debrief when the player's qualifying is over, from [`qualifying_standing`] at its end.
pub(crate) fn qualifying_debrief(
    brief: Option<&RaceBrief>,
    data: &LiveSessionData,
    player: &ParticipantData,
    at: Instant,
) -> EngineerAsk {
    EngineerAsk {
        moment: Moment::QualifyingDebrief,
        at,
        prompt: document(
            Moment::QualifyingDebrief,
            session("qualifying", brief, data, player),
            qualifying_standing(brief, data, player),
            Vec::new(),
        ),
        fallback: None,
    }
}

/// Qualifying as it stands for the player: the grid slot against the weekend's target, the gaps
/// to pole and to the car ahead, the sectors, and where the teammates and the rival are.
fn qualifying_standing(brief: Option<&RaceBrief>, data: &LiveSessionData, player: &ParticipantData) -> Value {
    let pos = player.race_position;
    let mut facts = json!({ "qualified": place(Some(player)) });
    let best = player.fastest_lap_time;
    if best > 0.0 {
        facts["best_lap"] = crate::format::lap_time(best).into();
        let timed = |p: &&ParticipantData| p.fastest_lap_time > 0.0;
        if let Some(pole) = data.participants.iter().filter(timed).map(|p| p.fastest_lap_time).reduce(f32::min) {
            if pos > 1 && pole < best {
                facts["gap_to_pole"] = gap(best - pole).into();
            }
        }
        let ahead = pos
            .checked_sub(1)
            .and_then(|a| data.participants.iter().find(|p| p.race_position == a))
            .filter(timed);
        if let Some(a) = ahead {
            facts["car_ahead"] = json!({
                "name": a.name,
                "gap": gap((best - a.fastest_lap_time).max(0.0)),
            });
        }
        facts["sectors"] = sectors(data, player).into();
    } else {
        facts["best_lap"] = Value::Null;
    }
    if let Some(b) = brief {
        if let Some(text) = &b.target {
            let mut target = json!({ "text": text, "place": b.target_place });
            // The target is for the race; how the grid slot stands against it is the verdict.
            if let (Some(p), true) = (b.target_place, pos > 0) {
                target["starts_inside_it"] = (pos <= p).into();
            }
            if b.beat_teammates {
                target["starts_ahead_of_teammates"] = b.ahead_of_teammates(data, pos).into();
            }
            facts["race_target"] = target;
        }
        if !b.teammates.is_empty() {
            facts["teammates"] = b
                .teammates
                .iter()
                .map(|t| json!({ "name": t, "qualified": place(find(data, t)) }))
                .collect::<Vec<_>>()
                .into();
        }
        if let Some(r) = &b.rival {
            facts["rival"] = json!({ "name": r, "qualified": place(find(data, r)) });
        }
    }
    facts
}

/// `prompt` with the engineer's own last lines (oldest first) put at the front of its
/// `recent_radio`, so the model does not say again what it just said. A prompt that is not the
/// expected JSON is left as it is.
pub(crate) fn with_own_lines(prompt: &str, lines: &[String]) -> String {
    if lines.is_empty() {
        return prompt.to_string();
    }
    let Ok(mut doc) = serde_json::from_str::<Value>(prompt) else {
        return prompt.to_string();
    };
    let mut radio: Vec<Value> = lines.iter().map(|l| json!({ "who": "engineer", "said": l })).collect();
    if let Some(Value::Array(rest)) = doc.get_mut("recent_radio").map(Value::take) {
        radio.extend(rest);
    }
    doc["recent_radio"] = radio.into();
    doc.to_string()
}
