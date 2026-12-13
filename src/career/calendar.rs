//! A season's calendar: which circuit each round is raced at.
//!
//! Only a season created on a prepared F1 season has one. A prepared season may ship it beside
//! its roster (`custom_ai_files_with_perf_scalars/<season>/calendar.txt`, see
//! [`crate::roster::prefab`]), and the user may correct it, or write one for a season that ships
//! none, on the Config tab: that is kept as `calendars/<season>.json` beside `config.json`,
//! belongs to no career, and wins over the shipped one ([`of_prefab`]). Either is read each time,
//! by the season's [`Championship::prefab`] id. It is never copied into the save: like the rating
//! and the standings it is derived, and a fixed circuit id reaches the seasons already running.
//!
//! A correction may not contradict what has been raced: a session already in a round must still
//! be at that round's circuit, and a round holding sessions must still exist ([`contradiction`]).
//!
//! A calendar makes the circuit part of the round. A session joins round *n* only when it was
//! recorded at round *n*'s circuit, because the season's roster is built for it: its per-track
//! stand-ins (`tracks="…"`) are the drivers who raced that weekend, and they appear only at that
//! circuit. The rounds therefore stay in calendar order — none past the last, and none removed
//! from the middle while later ones hold sessions, which would move those onto other circuits.
//!
//! Circuits are matched on what AMS2 reports in shared memory while the session runs — the
//! track location and its layout (`RecordedSession::track` / `track_variation`) — not on the ids a
//! Custom AI file uses: they differ (Zandvoort reports the layout `GP`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::career::data_store::{Championship, RecordedSession, SESSION_RACE};

/// One round of a calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarRound {
    /// The event, `Italian GP`.
    pub name: String,
    /// The circuit as the user knows it, `Monza` — or the stand-in circuit, `Tarumã (for Paul
    /// Ricard)`, where AMS2 lacks the real one.
    pub circuit: String,
    /// What the reported track location must contain, compared without case or punctuation:
    /// `Imola` accepts `ImolaAMS2`.
    pub location: String,
    /// The layouts accepted, as reported; empty accepts any layout of the circuit.
    #[serde(default)]
    pub layouts: Vec<String>,
}

/// Letters and digits only, lower-cased: `Zandvoort_Netherlands` → `zandvoortnetherlands`.
fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl CalendarRound {
    /// Whether a session at `location`, layout `layout`, is raced at this round's circuit.
    pub fn matches(&self, location: &str, layout: &str) -> bool {
        let key = squash(&self.location);
        !key.is_empty()
            && squash(location).contains(&key)
            && (self.layouts.is_empty()
                || self.layouts.iter().any(|l| l.eq_ignore_ascii_case(layout.trim())))
    }

    /// `Italian GP at Monza`.
    pub fn label(&self) -> String {
        format!("{} at {}", self.name, self.circuit)
    }

    /// The circuit with the layouts it takes, as a refusal names it: `Monza (layout
    /// Monza_1991)`.
    fn wanted(&self) -> String {
        match self.layouts.as_slice() {
            [] => self.circuit.clone(),
            [one] => format!("{} (layout {one})", self.circuit),
            many => format!("{} (layout {})", self.circuit, many.join(" or ")),
        }
    }
}

/// Where a session was recorded, as the game reported it: `SpaFrancorchamps
/// (Spa_Francorchamps_1993)`.
pub fn reported(location: &str, layout: &str) -> String {
    match (location.trim(), layout.trim()) {
        ("", "") => "an unknown circuit".to_string(),
        (loc, "") => loc.to_string(),
        ("", lay) => lay.to_string(),
        (loc, lay) => format!("{loc} ({lay})"),
    }
}

/// Reads a calendar file: one round per line, `round | circuit | location | layouts`, layouts
/// comma-separated and possibly blank. `#` starts a comment line; blank lines are skipped.
pub fn parse(text: &str) -> Result<Vec<CalendarRound>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rounds = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('|').map(str::trim).collect();
        let [name, circuit, location, layouts] = fields.as_slice() else {
            return Err(format!(
                "line {}: expected `round | circuit | location | layouts`, found {} field(s)",
                i + 1,
                fields.len()
            ));
        };
        if name.is_empty() || circuit.is_empty() || squash(location).is_empty() {
            return Err(format!("line {}: the round, circuit and location are required", i + 1));
        }
        rounds.push(CalendarRound {
            name: name.to_string(),
            circuit: circuit.to_string(),
            location: location.to_string(),
            layouts: layouts
                .split(',')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect(),
        });
    }
    Ok(rounds)
}

/// The folder the user's calendars are kept in, beside the `config.json` at `config_path`.
pub fn folder(config_path: &Path) -> PathBuf {
    config_path.with_file_name("calendars")
}

/// The user's calendar file for prepared season `id`.
fn override_path(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.json"))
}

#[derive(Serialize, Deserialize)]
struct CalendarFile {
    rounds: Vec<CalendarRound>,
}

/// The calendar shipped with prepared season `id`; empty when it ships none.
pub fn shipped(id: &str) -> Vec<CalendarRound> {
    crate::roster::prefab::find(id)
        .and_then(|p| p.calendar_text())
        .and_then(|text| parse(text).ok())
        .unwrap_or_default()
}

/// The user's calendar for prepared season `id`: `Ok(None)` when there is none, `Err` when the
/// file is there but cannot be read — it is then never written over, and the shipped calendar
/// applies until it is fixed or deleted.
pub fn read_override(folder: &Path, id: &str) -> Result<Option<Vec<CalendarRound>>, String> {
    let path = override_path(folder, id);
    match std::fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} cannot be read: {e}", path.display())),
        Ok(text) => serde_json::from_str::<CalendarFile>(text.strip_prefix('\u{feff}').unwrap_or(&text))
            .map(|f| Some(f.rounds))
            .map_err(|e| format!("{} cannot be read: {e}", path.display())),
    }
}

/// Writes the user's calendar for `id`, through a temp file renamed into place — unless a file
/// is there that cannot be read, which is refused rather than written over.
pub fn write_override(folder: &Path, id: &str, rounds: &[CalendarRound]) -> Result<(), String> {
    if let Err(e) = read_override(folder, id) {
        return Err(format!("{e}. Fix or delete it — it has not been changed."));
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let path = override_path(folder, id);
    let text = serde_json::to_string_pretty(&CalendarFile { rounds: rounds.to_vec() })
        .map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Deletes the user's calendar for `id`, so the shipped one applies again. A file that cannot
/// be read is left for the user to look at, like everywhere else.
pub fn remove_override(folder: &Path, id: &str) -> Result<(), String> {
    match read_override(folder, id) {
        Err(e) => Err(format!("{e}. Fix or delete it by hand — it has not been changed.")),
        Ok(None) => Ok(()),
        Ok(Some(_)) => std::fs::remove_file(override_path(folder, id)).map_err(|e| e.to_string()),
    }
}

/// The calendar prepared season `id` is raced to: the user's, else the shipped one.
pub fn of_prefab(folder: &Path, id: &str) -> Vec<CalendarRound> {
    match read_override(folder, id) {
        Ok(Some(rounds)) => rounds,
        _ => shipped(id),
    }
}

/// The calendar a season is raced to — its prepared season's, by the id recorded when it was
/// created ([`of_prefab`]). Empty for every other season, which then takes any circuit in any
/// round, as always.
pub fn of_season(champ: &Championship, folder: &Path) -> Vec<CalendarRound> {
    champ
        .prefab
        .as_deref()
        .map(|id| of_prefab(folder, id))
        .unwrap_or_default()
}

/// Whether round `round` is raced at the Custom AI track id `id` — what decides whether a
/// stand-in set for `id` appears in it. With layouts, the id must be one of them; without, it must
/// contain the round's location. An approximation: the ids a roster uses are not always the
/// names AMS2 reports (Zandvoort reports the layout `GP`), so a warning built on it says "might".
fn takes_track_id(round: &CalendarRound, id: &str) -> bool {
    if round.layouts.is_empty() {
        let key = squash(&round.location);
        !key.is_empty() && squash(id).contains(&key)
    } else {
        round.layouts.iter().any(|l| l.eq_ignore_ascii_case(id))
    }
}

/// The circuit part of a Custom AI track id, for grouping its versions: `Monza_1991` and
/// `Monza_2005` are both `monza`.
fn circuit_of_id(id: &str) -> String {
    squash(id.split('_').next().unwrap_or(id))
}

/// One sentence per stand-in that `calendar` might keep off the track: a circuit the stand-in is
/// set for (all versions of it in its `tracks=` taken together) that no round is raced at, so
/// the regular driver races there instead. Empty with no calendar, which takes any circuit.
pub fn stand_in_warnings(
    calendar: &[CalendarRound],
    stand_ins: &[crate::roster::custom_ai::StandIn],
) -> Vec<String> {
    if calendar.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for s in stand_ins {
        let mut circuits: Vec<(String, Vec<&str>)> = Vec::new();
        for id in &s.tracks {
            let key = circuit_of_id(id);
            match circuits.iter_mut().find(|(k, _)| *k == key) {
                Some((_, ids)) => ids.push(id),
                None => circuits.push((key, vec![id])),
            }
        }
        let missed: Vec<String> = circuits
            .into_iter()
            .filter(|(_, ids)| !ids.iter().any(|id| calendar.iter().any(|r| takes_track_id(r, id))))
            .map(|(_, ids)| ids.join(", "))
            .collect();
        if !missed.is_empty() {
            out.push(format!(
                "{} (stand-in in {}) is set for {}, and no round of this calendar is raced there \
                 under that name — the stand-in might not appear, and the regular driver races \
                 instead.",
                s.driver,
                s.seat,
                missed.join("; ")
            ));
        }
    }
    out
}

/// The most rounds a calendar may hold — the Manage tab's race count goes no higher.
pub const MAX_ROUNDS: usize = 99;

/// A calendar as the user typed it, tidied (fields trimmed, empty and repeated layouts dropped),
/// or why it cannot be one.
pub fn tidy(rounds: Vec<CalendarRound>) -> Result<Vec<CalendarRound>, String> {
    if rounds.is_empty() {
        return Err("a calendar needs at least one round — reset it to go back to the shipped one".into());
    }
    if rounds.len() > MAX_ROUNDS {
        return Err(format!("a calendar holds at most {MAX_ROUNDS} rounds"));
    }
    rounds
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let n = i + 1;
            let name = r.name.trim().to_string();
            let circuit = r.circuit.trim().to_string();
            let location = r.location.trim().to_string();
            if name.is_empty() {
                return Err(format!("round {n} needs a name"));
            }
            if circuit.is_empty() {
                return Err(format!("round {n} needs a circuit"));
            }
            if squash(&location).is_empty() {
                return Err(format!(
                    "round {n} needs the track location AMS2 reports — load the track in AMS2 and \
                     use it"
                ));
            }
            let mut layouts: Vec<String> = Vec::new();
            for l in r.layouts.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
                if !layouts.iter().any(|k| k.eq_ignore_ascii_case(l)) {
                    layouts.push(l.to_string());
                }
            }
            Ok(CalendarRound { name, circuit, location, layouts })
        })
        .collect()
}

/// Why `calendar` cannot be the calendar of `champ`, a season already raced to it: a session in
/// a round the calendar no longer has, or at another circuit than the round now names. `None`
/// when everything raced still fits.
pub fn contradiction(
    champ: &Championship,
    calendar: &[CalendarRound],
    sessions: &[RecordedSession],
) -> Option<String> {
    for (i, round) in champ.rounds.iter().enumerate() {
        for sid in &round.session_ids {
            let Some(s) = sessions.iter().find(|s| s.id == *sid) else {
                continue;
            };
            let Some(planned) = calendar.get(i) else {
                return Some(format!(
                    "round {} of “{}” already holds sessions, and this calendar has only {} \
                     round{}",
                    i + 1,
                    champ.name,
                    calendar.len(),
                    if calendar.len() == 1 { "" } else { "s" }
                ));
            };
            if !planned.matches(&s.track, &s.track_variation) {
                return Some(format!(
                    "round {} of “{}” already holds a session recorded at {}, which is not {}",
                    i + 1,
                    champ.name,
                    reported(&s.track, &s.track_variation),
                    planned.wanted()
                ));
            }
        }
    }
    None
}

/// The round still to be raced: the first of the calendar whose round holds no race yet, as an
/// index. `None` once every round has its race, and for a season with no calendar.
pub fn next_round(
    champ: &Championship,
    calendar: &[CalendarRound],
    sessions: &[RecordedSession],
) -> Option<usize> {
    (0..calendar.len()).find(|&i| {
        !champ.rounds.get(i).is_some_and(|r| {
            r.session_ids.iter().any(|sid| {
                sessions
                    .iter()
                    .any(|s| s.id == *sid && s.session_type == SESSION_RACE)
            })
        })
    })
}

/// Why `session` may not join round `ridx` (0-based) of a season raced to `calendar`, or `None`
/// when it may. Every session type is held to it, practice included: a round is one weekend at
/// one circuit.
pub fn refusal(
    champ: &Championship,
    calendar: &[CalendarRound],
    ridx: usize,
    session: &RecordedSession,
) -> Option<String> {
    if calendar.is_empty() {
        return None;
    }
    let Some(round) = calendar.get(ridx) else {
        return Some(beyond(champ, calendar));
    };
    (!round.matches(&session.track, &session.track_variation)).then(|| {
        format!(
            "round {} of “{}” is the {}, so its sessions must be raced at {} — this one was \
             recorded at {}. The season's roster is built for each round's circuit (its stand-in \
             drivers appear only there), so a session from anywhere else cannot count for it.",
            ridx + 1,
            champ.name,
            round.name,
            round.wanted(),
            reported(&session.track, &session.track_variation),
        )
    })
}

/// The refusal for a round past the end of the calendar.
pub fn beyond(champ: &Championship, calendar: &[CalendarRound]) -> String {
    format!(
        "“{}” has {} rounds, the calendar of the season it is built on.",
        champ.name,
        calendar.len()
    )
}

/// What the live tab says about the circuit AMS2 has loaded: the next round's, or not. `None`
/// with no calendar, once every round has its race, or while AMS2 reports no circuit (the menu).
/// Returned as `(ok, sentence)`, the shape of the live tab's other banners.
pub fn live_status(
    champ: &Championship,
    calendar: &[CalendarRound],
    sessions: &[RecordedSession],
    location: &str,
    layout: &str,
) -> Option<(bool, String)> {
    if location.trim().is_empty() && layout.trim().is_empty() {
        return None;
    }
    let i = next_round(champ, calendar, sessions)?;
    let round = &calendar[i];
    Some(if round.matches(location, layout) {
        (
            true,
            format!(
                "Right circuit: round {} of “{}” is the {}.",
                i + 1,
                champ.name,
                round.label()
            ),
        )
    } else {
        (
            false,
            format!(
                "WRONG CIRCUIT — round {} of “{}” is the {}, raced at {}, but AMS2 has {} loaded. \
                 A session here cannot be added to that round. Quit to the menu and pick {}.",
                i + 1,
                champ.name,
                round.name,
                round.wanted(),
                reported(location, layout),
                round.circuit
            ),
        )
    })
}

#[cfg(test)]
#[path = "../tests/career/calendar.rs"]
mod tests;
