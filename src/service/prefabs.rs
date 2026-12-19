//! The shipped season rosters ([`crate::roster::prefab`]) as the new-season form offers them.

use serde::Serialize;

use std::path::Path;

use super::{bad, cfg_custom_ai_dir, conflict, internal, not_found, App, AppResult};
use crate::career::data_store::Championship;
use crate::roster::prefab::{self, LiveryDrift, Prefab, PREFABS};

/// One shipped season, with what this install can make of it.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct PrefabRosterView {
    /// What `NewChampionship::prefab` names it by.
    pub id: String,
    pub year: u16,
    pub class: String,
    /// The game file creating a season on it replaces.
    pub file: String,
    /// Races in the real season, offered as the calendar.
    pub rounds: u32,
    pub cars: usize,
    /// A name for a season raced on it (`F1 1985`).
    pub title: String,
    /// The line the picker lists it under.
    pub label: String,
    /// What the user should know before picking it: the game file it replaces, and any cars the
    /// install has no livery for.
    pub note: String,
}

impl PrefabRosterView {
    fn of(p: &Prefab, ai_dir: Option<&std::path::Path>) -> Self {
        let cars = p.cars();
        let file = p.file_name();
        let mut note = format!(
            "Installs this grid as the game's {file}. A roster of your own there is kept as \
             {file}.prev."
        );
        if let Some(s) = &p.selection {
            note.push_str(&format!(
                " It also makes the livery pack's {} the main {}.xml, as the pack's selector \
                 does — restart AMS2 afterwards: it reads liveries when it starts.",
                s.source, s.model
            ));
        }
        match ai_dir.map(|d| p.missing_liveries(d)) {
            None => {}
            Some(Some(0)) => {}
            Some(Some(n)) => note.push_str(&format!(
                " {n} of its {cars} cars have no livery in the game and will not race — \
                 check the livery mod it is built on."
            )),
            Some(None) => note.push_str(
                " None of its liveries were found in the game: it needs the livery mod it is \
                 built on, or its cars will not race.",
            ),
        }
        Self {
            id: p.id.to_string(),
            year: p.year,
            class: p.class.to_string(),
            file,
            rounds: p.rounds,
            cars,
            title: format!("F1 {}", p.year),
            label: format!("F1 {} \u{2014} {} ({cars} cars)", p.year, p.class),
            note,
        }
    }
}

/// The prepared season a season is raced on: the one it recorded at creation, or, for a season
/// created before that was recorded, the shipped roster its own roster still is — its signed
/// copy, else the game's file ([`crate::career::signed_rosters::roster_file`]).
fn season_prefab(champ: &Championship, career: &Path, ai_dir: &Path) -> Option<&'static Prefab> {
    if let Some(id) = champ.prefab.as_deref() {
        return prefab::find(id);
    }
    let file = champ.custom_ai_file.as_deref()?;
    let path = crate::career::signed_rosters::roster_file(career, Some(ai_dir), champ)?;
    prefab::matching(file, &std::fs::read(path).ok()?)
}

/// The live tab's "the game's livery files are not the ones this season ships" banner.
#[derive(Serialize, Default, Debug, Clone, PartialEq)]
pub struct LiveryMismatch {
    /// The season to restore them for — see [`App::restore_prefab_liveries`].
    pub champ_id: String,
    pub text: String,
    /// Whether the app can put any of it right. False when every difference is a manifest it
    /// will not write over, which only reinstalling the livery mod can fix.
    pub restorable: bool,
}

impl LiveryMismatch {
    /// The banner for a season created on a prepared season, when the game's livery files have
    /// moved since — the mod updated or reinstalled over the edit, or a texture deleted or
    /// repainted. `None` for any other season, and when everything matches or there is no
    /// `Overrides` folder to compare with.
    ///
    /// The roster is not compared here: once signed, the season's own copy is (see
    /// [`super::RosterMismatch`]); before that the game's file *is* the season's roster, and the
    /// performance tabs are there to change it.
    pub fn of(champ: &Championship, career: &Path, ai_dir: &Path) -> Option<Self> {
        let p = season_prefab(champ, career, ai_dir)?;
        let drift = p.livery_drift(ai_dir)?;
        if drift.is_empty() {
            return None;
        }
        let lines: Vec<String> = drift
            .iter()
            .map(|d| match d {
                LiveryDrift::Reverted { path } => format!(
                    "Overrides/{path} is the livery mod's own again, so the cars the season adds \
                     to it have no livery and will not race"
                ),
                LiveryDrift::Replaced { path, missing: true } => format!(
                    "Overrides/{path} is missing — the livery mod the season is built on is not \
                     installed"
                ),
                LiveryDrift::Replaced { path, missing: false } => format!(
                    "Overrides/{path} is a version the season was not built on; the app does not \
                     write over it, so reinstall the livery mod to bring the season's edit back"
                ),
                LiveryDrift::File { path, missing: true } => {
                    format!("Overrides/{path} is missing, so its car races without its paint")
                }
                LiveryDrift::File { path, missing: false } => {
                    format!("Overrides/{path} is not the one the season ships")
                }
                LiveryDrift::Unselected { path, season } => format!(
                    "Overrides/{path} is another season's grid of the livery pack (its selector \
                     was run, or the pack reinstalled), so this season's cars have no livery and \
                     will not race; putting it back copies Overrides/{season} over it"
                ),
            })
            .collect();
        let restorable = drift.iter().any(LiveryDrift::restorable);
        let mut text = format!(
            "“{}” was created on the prepared F1 {} season, but the livery files AMS2 uses are              no longer the ones it ships: {}.",
            champ.name,
            p.year,
            lines.join("; ")
        );
        if restorable {
            text.push_str(
                " Put the season's files back — this writes over them in the game's Overrides \
                 folder — then restart AMS2: it reads liveries when it starts.",
            );
        }
        Some(Self { champ_id: champ.id.clone(), text, restorable })
    }
}

impl App {
    /// Every shipped season, oldest first, judged against this install's liveries.
    pub fn prefab_rosters(&self) -> Vec<PrefabRosterView> {
        let dir = cfg_custom_ai_dir(&self.config_path);
        PREFABS
            .iter()
            .map(|p| PrefabRosterView::of(p, dir.as_deref()))
            .collect()
    }

    /// Puts a shipped season into the game for a season being created on it.
    ///
    /// The config is not touched. Each shipped roster says which season it is in its own header
    /// (`<!-- season: 1985 -->`, see [`crate::roster::season_years::roster_season`]), so the
    /// performance headings read "1986 cars · 1985 season" from the file, and the class's year
    /// (`config.class_years`) stays what it is about: the car model.
    pub(super) fn install_prefab(&self, p: &Prefab) -> AppResult<()> {
        let dir = cfg_custom_ai_dir(&self.config_path).ok_or_else(|| {
            bad("set the Custom AI Drivers folder on the Config tab first — the season is \
                 installed there.")
        })?;
        p.install(&dir).map_err(internal)
    }

    /// Writes a season's shipped livery files back into the game — the live tab offers it when
    /// they differ ([`LiveryMismatch`]). Only the livery side: the roster is the season's own
    /// business ([`App::restore_roster`]). A manifest the mod has replaced with a version of its
    /// own is still left alone, as at install.
    pub fn restore_prefab_liveries(&self, id: &str) -> AppResult<()> {
        let champ = self
            .data()
            .championships
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .ok_or_else(|| not_found("not found"))?;
        let dir = cfg_custom_ai_dir(&self.config_path)
            .ok_or_else(|| bad("no Custom AI Drivers folder is configured"))?;
        let p = season_prefab(&champ, &self.active_path(), &dir)
            .ok_or_else(|| conflict("This season was not created on a prepared F1 season."))?;
        if !p.livery_drift(&dir).unwrap_or_default().iter().any(LiveryDrift::restorable) {
            return Err(conflict(
                "There is nothing the app can put back: the livery mod's manifest is not one the \
                 season was built on. Reinstall the livery mod.",
            ));
        }
        p.restore_liveries(&dir).map_err(internal)
    }
}
