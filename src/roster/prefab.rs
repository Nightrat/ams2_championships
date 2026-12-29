//! Season rosters shipped inside the binary: a historically prepared Custom AI file for one F1
//! season, ready to be installed into the game when a singleplayer season is created on it.
//!
//! Each lives in its own folder of `custom_ai_files_with_perf_scalars/` (`F1_1985/`, …) and is
//! compiled in with `include_bytes!`, so the program carries every grid it offers and nothing has
//! to be found on disk. The folder is the source; [`PREFABS`] is the list, kept by hand, and
//! `test_every_season_folder_is_shipped` fails when the two disagree.
//!
//! **A roster cannot create a car** (see [`crate::roster::liveries`]): it binds a name, skills and
//! scalars to a livery the game already owns. So a prefab works only on top of the livery mod it
//! was written for. That mod is not ours to ship, which is why [`Prefab::missing_liveries`] says
//! how much of the grid the install can actually field before the user commits to it.
//!
//! A few grids also need an edit to the livery mod's own manifest: the 1984 RAM cars race the
//! BT52's stock white liveries, which a roster can only bind to once the manifest names them (see
//! `dev-notes/rosters.md`). Such an edit is a [`Manifest`], and it is applied only over the
//! mod's file exactly as shipped — any other version is left alone, and its cars are then counted
//! as missing like any other livery. An edit can bring its own textures ([`Manifest::files`]):
//! the 1985 RAM cars are painted onto the Lotus 98T's stock liveries. (The 1985 grid has since
//! dropped RAM to fit Monaco's 26 slots; the edit and paint still install, unused.) Or it can
//! name textures the mod ships but its main manifest does not use ([`Manifest::mod_files`]):
//! the 1990 Leyton House #16, which the pack only fields from its per-round manifests.
//!
//! A season can also need **no mod at all**: 1989 races the game's own liveries, every entry
//! marked `<!-- livery: stock <model> -->` (see [`liveries::stock_names`]).
//!
//! A pack can also carry **one manifest per season** and a selector script that copies the
//! chosen one over its main manifest — the F1 1961-1965 pack for the Formula Junior. A season on
//! such a pack names its manifest ([`Selection`]) and installing does what the script does, with
//! the pack's own file: nothing of the pack ships here.

use std::fs;
use std::path::{Path, PathBuf};

use crate::roster::{custom_ai, liveries};

/// An edit a prefab needs in a livery mod's manifest, `Overrides/<model>/<model>.xml`.
pub struct Manifest {
    /// The car model folder under `Overrides`.
    pub model: &'static str,
    /// The manifest as the prefab needs it.
    pub edited: &'static [u8],
    /// The mod's own manifest, the only one the edit may replace.
    pub original: &'static [u8],
    /// Files the edited manifest refers to, by their path under the model folder (`/`-separated),
    /// written whenever the edit is or will be in place.
    pub files: &'static [(&'static str, &'static [u8])],
    /// Files the edited manifest refers to that the **mod itself** ships, by the same kind of
    /// path — the 1990 pack's Leyton House #16 paint, which its main manifest does not name but
    /// its per-round ones do. Nothing is written for them: the edit is only ever applied over
    /// the mod's own manifest, so the mod, and with it these files, is installed. Listed so that
    /// every texture an edit adds is accounted for, shipped or the mod's.
    pub mod_files: &'static [&'static str],
}

/// One of a livery pack's own manifests that a season makes the main one,
/// `Overrides/<model>/<model>.xml` — what the pack's selector script does.
///
/// The F1 1961-1965 pack declares 20 cars per season in `formula_junior1961.xml` …
/// `formula_junior1965.xml` (plus per-round and what-if variants), all in the same slots, and AMS2
/// reads only `formula_junior.xml`. Its one roster binds every season's names, and only the
/// season whose manifest is the main one has liveries. Copying the pack's file rather than
/// shipping a copy keeps the pack's work out of this program and follows the pack's updates.
pub struct Selection {
    /// The car model folder under `Overrides`.
    pub model: &'static str,
    /// The pack's manifest for this season, beside the main one (`formula_junior1962.xml`).
    pub source: &'static str,
}

/// One shipped season.
pub struct Prefab {
    /// The season folder's name, which is also what a request names it by (`F1_1985`).
    pub id: &'static str,
    pub year: u16,
    /// The AMS2 class the roster is for; it is installed as `<class>.xml`.
    pub class: &'static str,
    /// Races in the real season — the calendar a new season is offered.
    pub rounds: u32,
    pub roster: &'static [u8],
    pub manifests: &'static [Manifest],
    /// The pack manifest this season makes the main one, for a pack that keeps one per season.
    pub selection: Option<Selection>,
}

macro_rules! season_file {
    ($dir:literal, $($file:literal),+) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/",
            $dir,
            "/",
            $($file),+
        ))
    };
}

macro_rules! prefab {
    ($dir:literal, $year:literal, $class:literal, $rounds:literal $(, $manifests:expr)?) => {
        Prefab {
            id: $dir,
            year: $year,
            class: $class,
            rounds: $rounds,
            roster: season_file!($dir, $class, ".xml"),
            manifests: prefab!(@manifests $($manifests)?),
            selection: None,
        }
    };
    (@manifests) => { &[] };
    (@manifests $m:expr) => { $m };
}

/// A season of the F1 1961-1965 pack for the Formula Junior: its manifest made the main one.
/// The pack lifts every car's `power_scalar` above 1.00 (1.04 in 1962 up to 1.10 in 1965) so the
/// Junior car runs near 1.5-litre Formula One pace; its rosters keep that, the one class that
/// does — see `dev-notes/rosters.md`.
macro_rules! junior {
    ($dir:literal, $year:literal, $rounds:literal) => {
        Prefab {
            id: $dir,
            year: $year,
            class: "F-Junior",
            rounds: $rounds,
            roster: season_file!($dir, "F-Junior.xml"),
            manifests: &[],
            selection: Some(Selection {
                model: "formula_junior",
                source: concat!("formula_junior", $year, ".xml"),
            }),
        }
    };
}

/// The 1990 pack's g3m4 car has eleven entries for the ten slots the pack uses, so its main
/// manifest leaves Capelli's Leyton House #16 out; the edit puts it in slot 61. Kept in `F1_1990/`.
///
/// The pack was made for `formula_classic_g3m4`, which AMS2 V1.7 turned into a **1989** car (the
/// new F-Classic_Gen3); the 1990 car became `formula_classic_g4m4` (F-Classic_Gen4), where the
/// pack has to be copied for the 1990 cars to wear it — hence the model argument. The manifest's
/// texture paths are relative to its own folder, so the bytes are the same in any.
const fn leyton_house_16(model: &'static str) -> Manifest {
    Manifest {
        model,
        edited: season_file!("F1_1990", "formula_classic_g3m4.xml"),
        original: season_file!("F1_1990", "formula_classic_g3m4.original.xml"),
        files: &[],
        mod_files: &[
            "F1_Season_1990/body16.dds",
            "F1_Season_1990/preview16.dds",
            "F1_Season_1990/Helmets/90_Capelli_helmet.dds",
        ],
    }
}

/// Every shipped season, oldest first.
pub const PREFABS: &[Prefab] = &[
    // The pack's base grid for each season. Its per-round grids (1961 Monaco, Spa, Nürburgring,
    // Monza; 1964 Watkins Glen) need their own manifest each round, which nothing switches, so
    // those rounds run the base grid.
    junior!("F1_1961", 1961, 8),
    junior!("F1_1962", 1962, 9),
    junior!("F1_1963", 1963, 10),
    junior!("F1_1964", 1964, 10),
    junior!("F1_1965", 1965, 10),
    prefab!("F1_1967", 1967, "F-Vintage_Gen1", 11),
    prefab!("F1_1969", 1969, "F-Vintage_Gen2", 11),
    prefab!("F1_1974", 1974, "F-Retro_Gen1", 15),
    prefab!("F1_1978", 1978, "F-Retro_Gen2", 16),
    prefab!("F1_1983", 1983, "F-Retro_Gen3", 15),
    prefab!(
        "F1_1984",
        1984,
        "F-Retro_Gen3",
        16,
        &[Manifest {
            model: "brabham_bt52",
            edited: season_file!("F1_1984", "brabham_bt52.xml"),
            original: season_file!("F1_1984", "brabham_bt52.original.xml"),
            files: &[],
            mod_files: &[],
        }]
    ),
    prefab!(
        "F1_1985",
        1985,
        "F-Classic_Gen1",
        16,
        &[Manifest {
            model: "lotus_98t",
            edited: season_file!("F1_1985", "lotus_98t.xml"),
            original: season_file!("F1_1985", "lotus_98t.original.xml"),
            // The RAM-Hart's Skoal Bandit livery, painted by `liveries/paint_ram.py`.
            files: &[
                ("F1_1985/1985_RAM9.dds", season_file!("F1_1985", "liveries/1985_RAM9.dds")),
                ("F1_1985/1985_RAM10.dds", season_file!("F1_1985", "liveries/1985_RAM10.dds")),
                // Their picture in the game's car picker (and the performance tabs), made by
                // `liveries/preview_ram.py`.
                (
                    "F1_1985/1985_RAM_preview.dds",
                    season_file!("F1_1985", "liveries/1985_RAM_preview.dds"),
                ),
            ],
            mod_files: &[],
        }]
    ),
    prefab!("F1_1986", 1986, "F-Classic_Gen1", 16),
    // No 1987 livery pack exists: the season races the 1986 pack's cars, as 1985 does.
    prefab!("F1_1987", 1987, "F-Classic_Gen1", 16),
    prefab!("F1_1988", 1988, "F-Classic_Gen2", 16),
    // On the game's own liveries: Reiza gave the 1989 cars (AMS2 V1.7) one livery per car of the
    // real grid, under made-up team names but the real numbers, and every entry is marked
    // `livery: stock`. No livery mod, so no manifest edit.
    prefab!("F1_1989", 1989, "F-Classic_Gen3", 16),
    prefab!("F1_1990", 1990, "F-Classic_Gen4", 16, &[leyton_house_16("formula_classic_g4m4")]),
    prefab!("F1_1991", 1991, "F-Classic_Gen5", 16),
    prefab!("F1_1992", 1992, "F-Hitech_Gen1", 16),
    prefab!("F1_1993", 1993, "F-Hitech_Gen2", 16),
    prefab!("F1_1995", 1995, "FE-G1", 17),
];

/// The calendars shipped beside a season's roster (`<folder>/calendar.txt`), by season id: which
/// circuit each round is raced at — see [`crate::career::calendar`]. A season without one takes
/// any circuit in any round. `test_every_calendar_file_is_shipped` keeps this list and the
/// folders in step.
const CALENDARS: &[(&str, &str)] = &[
    (
        "F1_1961",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1961/calendar.txt"
        )),
    ),
    (
        "F1_1962",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1962/calendar.txt"
        )),
    ),
    (
        "F1_1963",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1963/calendar.txt"
        )),
    ),
    (
        "F1_1964",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1964/calendar.txt"
        )),
    ),
    (
        "F1_1965",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1965/calendar.txt"
        )),
    ),
    (
        "F1_1985",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1985/calendar.txt"
        )),
    ),
    (
        "F1_1986",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1986/calendar.txt"
        )),
    ),
    (
        "F1_1987",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/custom_ai_files_with_perf_scalars/F1_1987/calendar.txt"
        )),
    ),
];

/// The shipped season a request names, if there is one.
pub fn find(id: &str) -> Option<&'static Prefab> {
    PREFABS.iter().find(|p| p.id == id)
}

/// The shipped season a roster is, unedited, for the game file `file` (`F-Classic_Gen1.xml`) —
/// how a season created before [`crate::career::data_store::Championship::prefab`] was recorded
/// is still recognised. Compared as text, like everything else here; a roster tuned since does
/// not match.
pub fn matching(file: &str, roster: &[u8]) -> Option<&'static Prefab> {
    PREFABS
        .iter()
        .find(|p| p.file_name() == file && same_text(roster, p.roster))
}

/// Where a manifest stands in this install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestState {
    /// Already the edited one.
    Applied,
    /// The mod's own, which installing replaces.
    Original,
    /// Absent, or a version this prefab was not written against — left alone.
    Foreign,
}

/// Bytes compared as text, ignoring a BOM and line endings: a mod's files reach an install by
/// unzipping and a repository's by git, and neither is a difference the game would notice.
///
/// A `<!-- season: … -->` line is ignored too. The shipped rosters gained it after seasons had
/// been signed on them, and a signed copy taken before is still that prepared season.
fn same_text(a: &[u8], b: &[u8]) -> bool {
    fn norm(bytes: &[u8]) -> Vec<u8> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let text: Vec<u8> = bytes.iter().copied().filter(|&c| c != b'\r').collect();
        text.split_inclusive(|&c| c == b'\n')
            .filter(|line| !is_season_line(line))
            .flatten()
            .copied()
            .collect()
    }
    fn is_season_line(line: &[u8]) -> bool {
        let line = String::from_utf8_lossy(line);
        let line = line.trim();
        line.starts_with("<!--")
            && line.ends_with("-->")
            && line[4..].trim_start().starts_with("season:")
    }
    norm(a) == norm(b)
}

/// One way the livery files an installed prefab relies on no longer match the ones it ships —
/// see [`Prefab::livery_drift`]. Paths are relative to the `Overrides` folder, `/`-separated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveryDrift {
    /// The livery mod's own manifest is back (an update or a reinstall of the mod): installing
    /// again re-applies the edit.
    Reverted { path: String },
    /// The manifest is gone, or a version the prefab was not written against. Left alone, like
    /// at install, so only the user can put it right.
    Replaced { path: String, missing: bool },
    /// The edit is in place, but a file it names is missing or not the one shipped.
    File { path: String, missing: bool },
    /// The pack's main manifest is another of its own seasons (its selector was run, or the pack
    /// reinstalled): selecting this season's again puts it right. See [`Selection`].
    Unselected { path: String, season: String },
}

impl LiveryDrift {
    /// Whether [`Prefab::restore_liveries`] puts this right.
    pub fn restorable(&self) -> bool {
        !matches!(self, LiveryDrift::Replaced { .. })
    }
}

impl Manifest {
    fn rel(&self, file: &str) -> String {
        format!("{}/{}", self.model, file)
    }

    fn path(&self, overrides: &Path) -> PathBuf {
        overrides.join(self.model).join(format!("{}.xml", self.model))
    }

    pub fn state(&self, overrides: &Path) -> ManifestState {
        match fs::read(self.path(overrides)) {
            Ok(have) if same_text(&have, self.edited) => ManifestState::Applied,
            Ok(have) if same_text(&have, self.original) => ManifestState::Original,
            _ => ManifestState::Foreign,
        }
    }
}

impl Selection {
    fn main_path(&self, overrides: &Path) -> PathBuf {
        overrides.join(self.model).join(format!("{}.xml", self.model))
    }

    fn source_path(&self, overrides: &Path) -> PathBuf {
        overrides.join(self.model).join(self.source)
    }

    /// The source manifest, when the pack is installed with it.
    fn source_bytes(&self, overrides: &Path) -> Option<Vec<u8>> {
        fs::read(self.source_path(overrides)).ok()
    }

    /// Where the pack's main manifest stands: already this season's ([`ManifestState::Applied`]);
    /// another of the pack's own manifests, or gone, with this season's there to copy
    /// ([`ManifestState::Original`]); or anything else — no source to copy, or a main manifest
    /// that is none of the pack's (edited by hand, another pack) — left alone
    /// ([`ManifestState::Foreign`]). The pack's manifests are the `<model>*.xml` files beside the
    /// main one, compared as text.
    pub fn state(&self, overrides: &Path) -> ManifestState {
        let Some(source) = self.source_bytes(overrides) else {
            return ManifestState::Foreign;
        };
        let main_path = self.main_path(overrides);
        let Ok(main) = fs::read(&main_path) else {
            return ManifestState::Original;
        };
        if same_text(&main, &source) {
            return ManifestState::Applied;
        }
        let Ok(entries) = fs::read_dir(overrides.join(self.model)) else {
            return ManifestState::Foreign;
        };
        let is_the_packs = entries.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            e.path() != main_path
                && name.starts_with(&self.model.to_lowercase())
                && name.ends_with(".xml")
                && fs::read(e.path()).is_ok_and(|b| same_text(&main, &b))
        });
        if is_the_packs {
            ManifestState::Original
        } else {
            ManifestState::Foreign
        }
    }
}

impl Prefab {
    /// The file AMS2 reads it from, in the Custom AI Drivers folder.
    pub fn file_name(&self) -> String {
        format!("{}.xml", self.class)
    }

    /// The season's calendar file, when it ships one — see [`CALENDARS`].
    pub fn calendar_text(&self) -> Option<&'static str> {
        CALENDARS.iter().find(|(id, _)| *id == self.id).map(|(_, text)| *text)
    }

    /// The roster as text, for the parsers.
    pub fn roster_text(&self) -> &'static str {
        let text = std::str::from_utf8(self.roster).unwrap_or("");
        text.strip_prefix('\u{feff}').unwrap_or(text)
    }

    /// Cars the roster fields — distinct seats, as everywhere else ([`custom_ai::car_count`]).
    pub fn cars(&self) -> usize {
        custom_ai::car_count(&custom_ai::parse_seats_str(self.roster_text()))
    }

    /// How many of the roster's cars this install has no livery for — once installing has made
    /// the manifest edits it is able to make. `None` when that cannot be told: not one of its
    /// liveries is there (the mod it needs is not installed), or the manifests are unreadable —
    /// the same "cannot verify" [`liveries::phantom_liveries`] answers.
    pub fn missing_liveries(&self, ai_dir: &Path) -> Option<usize> {
        let mut installed = liveries::installed_livery_names(ai_dir)?;
        if let Some(overrides) = liveries::overrides_dir(ai_dir) {
            // Not installed yet, so the Custom AI folder cannot vouch for its stock liveries.
            installed.extend(liveries::stock_names(&overrides, self.roster_text()));
            for m in self.manifests {
                if m.state(&overrides) == ManifestState::Original {
                    let text = String::from_utf8_lossy(m.edited);
                    installed.extend(
                        liveries::parse_manifest_entries(&text).into_iter().map(|e| e.name),
                    );
                }
            }
            if let Some(s) = &self.selection {
                if s.state(&overrides) == ManifestState::Original {
                    if let Some(bytes) = s.source_bytes(&overrides) {
                        let text = String::from_utf8_lossy(&bytes);
                        installed.extend(
                            liveries::parse_manifest_entries(&text).into_iter().map(|e| e.name),
                        );
                    }
                }
            }
        }
        let seats = custom_ai::parse_seats_str(self.roster_text());
        let names: Vec<String> = seats.iter().map(|s| s.livery.clone()).collect();
        let phantoms = liveries::phantom_liveries(Some(&installed), &names)?;
        let missing: Vec<_> = seats
            .into_iter()
            .filter(|s| phantoms.contains(&s.livery))
            .collect();
        Some(custom_ai::car_count(&missing))
    }

    /// Puts this season into the game: the roster over `<ai_dir>/<class>.xml`, and every manifest
    /// edit whose target is still the mod's own file.
    ///
    /// The file it replaces is kept as `<class>.xml.prev` unless it is itself a shipped season
    /// (nothing to lose then), so a hand-tuned roster survives one install. The installed season
    /// becomes the class's **baseline** ([`custom_ai::set_baseline`]): it is what the season is
    /// developed from, so Reset to baseline must come back to it rather than to whatever the
    /// folder held before.
    pub fn install(&self, ai_dir: &Path) -> Result<(), String> {
        if !ai_dir.is_dir() {
            return Err(format!(
                "the Custom AI Drivers folder {} does not exist",
                ai_dir.display()
            ));
        }
        self.restore_liveries(ai_dir)?;
        let target = ai_dir.join(self.file_name());
        if let Ok(current) = fs::read(&target) {
            let shipped = PREFABS.iter().any(|p| same_text(&current, p.roster));
            if !shipped {
                let prev = target.with_extension("xml.prev");
                fs::write(&prev, &current)
                    .map_err(|e| format!("cannot keep a copy as {}: {e}", prev.display()))?;
            }
        }
        fs::write(&target, self.roster)
            .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
        custom_ai::set_baseline(&target)
    }

    /// Writes the livery side of this season into the game: every file a manifest edit names,
    /// then the edit itself wherever the manifest is still the mod's own. A manifest in any other
    /// state is left alone ([`ManifestState::Foreign`]). Installing does this; the live tab offers
    /// it again when [`Self::livery_drift`] finds the files changed since.
    pub fn restore_liveries(&self, ai_dir: &Path) -> Result<(), String> {
        if let Some(overrides) = liveries::overrides_dir(ai_dir) {
            for m in self.manifests {
                let state = m.state(&overrides);
                if state == ManifestState::Foreign {
                    continue;
                }
                // The textures first, so the edited manifest never names a file not yet there.
                // Written even over an edit already applied: it may have been copied by hand
                // without them.
                for (rel, bytes) in m.files {
                    let path = overrides.join(m.model).join(rel);
                    if let Some(dir) = path.parent() {
                        fs::create_dir_all(dir)
                            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
                    }
                    fs::write(&path, bytes)
                        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                }
                if state == ManifestState::Original {
                    let path = m.path(&overrides);
                    fs::write(&path, m.edited)
                        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                }
            }
            if let Some(s) = &self.selection {
                if s.state(&overrides) == ManifestState::Original {
                    if let Some(bytes) = s.source_bytes(&overrides) {
                        let path = s.main_path(&overrides);
                        fs::write(&path, bytes)
                            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                    }
                }
            }
        }
        Ok(())
    }

    /// How the livery files this season ships differ from the ones the game reads: every manifest
    /// that is not the edited one, and, where the edit is in place, every file it names that is
    /// missing or changed. Empty when they all match; `None` when the install has no `Overrides`
    /// folder to compare with.
    pub fn livery_drift(&self, ai_dir: &Path) -> Option<Vec<LiveryDrift>> {
        let overrides = liveries::overrides_dir(ai_dir)?;
        let mut drift = Vec::new();
        for m in self.manifests {
            let path = m.rel(&format!("{}.xml", m.model));
            match m.state(&overrides) {
                ManifestState::Original => drift.push(LiveryDrift::Reverted { path }),
                ManifestState::Foreign => drift.push(LiveryDrift::Replaced {
                    missing: !m.path(&overrides).is_file(),
                    path,
                }),
                ManifestState::Applied => {
                    for (rel, bytes) in m.files {
                        match fs::read(overrides.join(m.model).join(rel)) {
                            Ok(have) if have == *bytes => {}
                            have => drift.push(LiveryDrift::File {
                                path: m.rel(rel),
                                missing: have.is_err(),
                            }),
                        }
                    }
                }
            }
        }
        if let Some(s) = &self.selection {
            let main = format!("{0}/{0}.xml", s.model);
            match s.state(&overrides) {
                ManifestState::Applied => {}
                ManifestState::Original => drift.push(LiveryDrift::Unselected {
                    path: main,
                    season: format!("{}/{}", s.model, s.source),
                }),
                // The season's own manifest gone means the pack is; otherwise the main one is
                // none of the pack's.
                ManifestState::Foreign => drift.push(if s.source_bytes(&overrides).is_none() {
                    LiveryDrift::Replaced {
                        path: format!("{}/{}", s.model, s.source),
                        missing: true,
                    }
                } else {
                    LiveryDrift::Replaced { path: main, missing: false }
                }),
            }
        }
        Some(drift)
    }
}

#[cfg(test)]
#[path = "../tests/roster/prefab.rs"]
mod tests;
