//! Config → Calendars: the round-by-round circuits of every prepared F1 season, as shipped or as
//! the user corrected them (see [`crate::career::calendar`]). A correction belongs to no career —
//! it is kept beside `config.json` — but it is checked against the seasons of the career that is
//! open, so it can never contradict what has been raced there.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{conflict, internal, not_found, App, AppResult};
use crate::career::calendar::{self, CalendarRound};
use crate::career::data_store::ChampionshipStatus;
use crate::roster::custom_ai;
use crate::roster::prefab::{self, Prefab, PREFABS};

/// Everything the Calendars sub-tab shows.
#[derive(Serialize, Debug)]
pub struct CalendarsView {
    /// Every prepared season, oldest first.
    pub seasons: Vec<SeasonCalendarView>,
    /// The circuit AMS2 has loaded right now, to fill a round from; `None` in the menu or with
    /// the game closed.
    pub loaded: Option<TrackSeen>,
    /// Every circuit and layout recorded in the open career, to pick from.
    pub known: Vec<TrackSeen>,
}

/// One prepared season's calendar.
#[derive(Serialize, Debug)]
pub struct SeasonCalendarView {
    pub id: String,
    /// `F1 1985`.
    pub title: String,
    /// Races in the real season — what a new season on it is offered.
    pub races: u32,
    /// Whether the season ships a calendar of its own.
    pub ships_one: bool,
    /// Whether the user's calendar is the one in force.
    pub edited: bool,
    /// The calendar in force; empty when there is none, and a season on it then takes any
    /// circuit in any round.
    pub rounds: Vec<CalendarRound>,
    /// What the user should know: which calendar applies, or that their file cannot be read.
    pub note: String,
    /// Which roster the stand-ins were checked in, when any might not appear.
    pub stand_ins_note: Option<String>,
    /// One sentence per stand-in this calendar might keep off the track — see
    /// [`calendar::stand_in_warnings`].
    pub stand_in_warnings: Vec<String>,
}

/// A circuit as AMS2 reports it.
#[derive(Serialize, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TrackSeen {
    pub location: String,
    pub layout: String,
    /// `Monza (Monza_1991)`.
    pub label: String,
}

impl TrackSeen {
    fn of(location: &str, layout: &str) -> Option<Self> {
        (!location.trim().is_empty()).then(|| Self {
            location: location.trim().to_string(),
            layout: layout.trim().to_string(),
            label: calendar::reported(location, layout),
        })
    }
}

/// A calendar as the user saves it.
#[derive(Deserialize, Debug, Clone)]
pub struct CalendarEdit {
    pub rounds: Vec<CalendarRound>,
}

impl App {
    /// The folder the user's calendars are kept in, beside `config.json`.
    pub(crate) fn calendars_folder(&self) -> PathBuf {
        calendar::folder(&self.config_path)
    }

    fn season_calendar_view(&self, p: &Prefab) -> SeasonCalendarView {
        let folder = self.calendars_folder();
        let shipped = calendar::shipped(p.id);
        let (rounds, edited, note) = match calendar::read_override(&folder, p.id) {
            Ok(Some(rounds)) => (
                rounds,
                true,
                if shipped.is_empty() {
                    "Your calendar — this season ships none.".to_string()
                } else {
                    "Your corrected calendar. Reset goes back to the one the season ships.".to_string()
                },
            ),
            Ok(None) if shipped.is_empty() => (
                shipped,
                false,
                "This season ships no calendar, so its rounds take any circuit. Add rounds to \
                 give it one."
                    .to_string(),
            ),
            Ok(None) => (shipped, false, "The calendar the season ships.".to_string()),
            Err(e) => (
                shipped,
                false,
                format!(
                    "{e}. The calendar the season ships applies until the file is fixed or \
                     deleted; it will not be written over."
                ),
            ),
        };
        let note = format!(
            "{note} The real season ran {} races, and this calendar has {} round{}.",
            p.rounds,
            rounds.len(),
            if rounds.len() == 1 { "" } else { "s" }
        );
        let (roster_name, roster) = self.stand_in_roster(p);
        let stand_in_warnings =
            calendar::stand_in_warnings(&rounds, &custom_ai::stand_ins_str(&roster));
        let stand_ins_note = (!stand_in_warnings.is_empty()).then(|| {
            format!(
                "Checked against {roster_name}. A stand-in appears only at the tracks its \
                 tracks=\"…\" names, so these might not race. The roster's track ids are not \
                 always the names AMS2 reports, so check before changing the roster — in the \
                 season's copy and the game's file alike."
            )
        });
        SeasonCalendarView {
            stand_ins_note,
            stand_in_warnings,
            id: p.id.to_string(),
            title: format!("F1 {}", p.year),
            races: p.rounds,
            ships_one: p.calendar_text().is_some(),
            edited,
            rounds,
            note,
        }
    }

    /// The roster whose stand-ins a calendar is checked against: the open career's unfinished
    /// season on this prepared season — its own copy once signed, which may have been edited —
    /// else the prepared roster as shipped. Returned with how to name it.
    fn stand_in_roster(&self, p: &Prefab) -> (String, String) {
        let data = self.data();
        let season = data.championships.iter().find(|c| {
            c.prefab.as_deref() == Some(p.id) && c.status != ChampionshipStatus::Final
        });
        if let Some(champ) = season {
            if let Some(text) = super::champ_roster_file(&self.config_path, &self.active_path(), champ)
                .and_then(|f| std::fs::read_to_string(f).ok())
            {
                return (format!("the roster of “{}”", champ.name), text);
            }
        }
        (format!("the prepared F1 {} roster", p.year), p.roster_text().to_string())
    }

    /// Every prepared season's calendar, the circuit AMS2 has loaded, and the circuits the open
    /// career has recorded.
    pub fn calendars(&self) -> CalendarsView {
        let live = crate::game::shared_memory::read_live_session();
        let mut known: Vec<TrackSeen> = self
            .data()
            .sessions
            .iter()
            .filter_map(|s| TrackSeen::of(&s.track, &s.track_variation))
            .collect();
        known.sort();
        known.dedup();
        CalendarsView {
            seasons: PREFABS.iter().map(|p| self.season_calendar_view(p)).collect(),
            loaded: TrackSeen::of(&live.track_location, &live.track_variation),
            known,
        }
    }

    /// Refuses a calendar for prepared season `id` that a season of the open career raced to it
    /// would contradict.
    fn check_raced(&self, id: &str, rounds: &[CalendarRound]) -> AppResult<()> {
        // No calendar takes any circuit in any round, so it contradicts nothing.
        if rounds.is_empty() {
            return Ok(());
        }
        let data = self.data();
        for champ in data.championships.iter().filter(|c| c.prefab.as_deref() == Some(id)) {
            if let Some(why) = calendar::contradiction(champ, rounds, &data.sessions) {
                return Err(conflict(format!(
                    "{why}. Change that round back, or take the session out of it on the Manage \
                     tab first."
                )));
            }
        }
        Ok(())
    }

    fn prefab(id: &str) -> AppResult<&'static Prefab> {
        prefab::find(id).ok_or_else(|| not_found(format!("there is no prepared season called {id}")))
    }

    /// Saves the user's calendar for prepared season `id`, which from then on is the one its
    /// seasons are raced to.
    pub fn set_calendar(&self, id: &str, edit: CalendarEdit) -> AppResult<SeasonCalendarView> {
        let p = Self::prefab(id)?;
        let rounds = calendar::tidy(edit.rounds).map_err(super::bad)?;
        self.check_raced(id, &rounds)?;
        if let Err(e) = calendar::read_override(&self.calendars_folder(), id) {
            return Err(conflict(format!("{e}. Fix or delete it — it has not been changed.")));
        }
        calendar::write_override(&self.calendars_folder(), id, &rounds).map_err(internal)?;
        Ok(self.season_calendar_view(p))
    }

    /// Drops the user's calendar for prepared season `id`, so the shipped one applies again —
    /// or none, for a season that ships none.
    pub fn reset_calendar(&self, id: &str) -> AppResult<SeasonCalendarView> {
        let p = Self::prefab(id)?;
        self.check_raced(id, &calendar::shipped(id))?;
        calendar::remove_override(&self.calendars_folder(), id).map_err(conflict)?;
        Ok(self.season_calendar_view(p))
    }
}
