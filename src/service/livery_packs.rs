//! Config → Livery packs: the livery mods the prepared seasons race on, exported from this AMS2
//! install into one zip file and imported into another ([`crate::roster::livery_packs`]).
//!
//! Gigabytes are copied, so both run on a thread of their own and the page asks for
//! [`App::livery_job`] until it is done. One at a time, shared by every clone of the app like the
//! dedicated server. Nothing here touches a career.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::{bad, cfg_custom_ai_dir, conflict, internal, App, AppResult};
use crate::roster::livery_packs::{self as packs, Needed, PlanFile, Progress};
use crate::roster::{liveries, prefab::PREFABS};

/// The name an export is given when the user names only a folder.
const ZIP_NAME: &str = "ams2_liveries.zip";

/// The page's view of what an export would hold.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct LiveryPacksView {
    /// What exporting and importing do here, or why they cannot.
    pub note: String,
    pub can_export: bool,
    pub can_import: bool,
    /// The model folders an export holds.
    pub packs: Vec<LiveryPackRow>,
    /// "41 folders, 7.9 GB".
    pub total: String,
    /// Prepared seasons this install cannot field in full, so an export from it cannot either.
    pub missing: Vec<String>,
    /// Offered in the export box until the user types another.
    pub default_file: String,
    pub job: Option<LiveryJobView>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct LiveryPackRow {
    pub model: String,
    /// "1989, 1990".
    pub seasons: String,
    pub files: usize,
    pub size: String,
}

/// The zip an export writes, or an import reads.
#[derive(Deserialize, Debug, Clone, Default)]
pub struct LiveryPackFile {
    pub file: String,
}

/// The export or import running, or the last one.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct LiveryJobView {
    pub running: bool,
    pub failed: bool,
    pub percent: u32,
    pub says: String,
}

/// The one export or import of this app, shared by every clone of [`App`].
#[derive(Default)]
pub(crate) struct LiveryJobs {
    job: Mutex<Option<Job>>,
}

struct Job {
    export: bool,
    file: PathBuf,
    models: usize,
    files: usize,
    bytes: u64,
    progress: Progress,
    /// The closing sentence, or why it stopped. `None` while running.
    outcome: Option<Result<String, String>>,
}

impl Job {
    fn view(&self) -> LiveryJobView {
        let percent = if self.bytes == 0 {
            100
        } else {
            (self.progress.bytes_done.saturating_mul(100) / self.bytes) as u32
        };
        let (running, failed, says) = match &self.outcome {
            None => (
                true,
                false,
                format!(
                    "{} {} of {} ({} of {} files)…",
                    if self.export { "Exporting" } else { "Importing" },
                    size(self.progress.bytes_done),
                    size(self.bytes),
                    self.progress.files_done,
                    self.files
                ),
            ),
            Some(Ok(text)) => (false, false, text.clone()),
            Some(Err(text)) => (false, true, text.clone()),
        };
        LiveryJobView { running, failed, percent, says }
    }

    fn running(&self) -> bool {
        self.outcome.is_none()
    }

    /// What a finished export or import says.
    fn closing(&self) -> String {
        let p = &self.progress;
        let what = format!("{} folders ({}, {} files)", self.models, size(self.bytes), self.files);
        if self.export {
            return format!("Exported {what} to {}.", self.file.display());
        }
        let mut text = format!("Imported {what} into the game's Overrides folder: {} copied", p.copied);
        if p.same > 0 {
            text.push_str(&format!(", {} already there", p.same));
        }
        text.push('.');
        if !p.kept.is_empty() {
            let shown: Vec<&str> = p.kept.iter().take(5).map(String::as_str).collect();
            text.push_str(&format!(
                " {} files were already there with other contents and were left as they are: {}{}.",
                p.kept.len(),
                shown.join(", "),
                if p.kept.len() > shown.len() { ", …" } else { "" }
            ));
        }
        text.push_str(" Restart AMS2: it reads liveries when it starts.");
        text
    }
}

/// A size as Explorer writes it.
fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 && unit > 0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// The path a request names: quotes from Explorer's "Copy as path" removed, and only a whole
/// path — a relative one would land beside wherever the app happened to start.
fn path_of(req: &LiveryPackFile) -> AppResult<PathBuf> {
    let text = req.file.trim().trim_matches('"').trim();
    if text.is_empty() {
        return Err(bad("Type the zip file's path first."));
    }
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(bad("Give the whole path, starting with its drive (E:\\…)."));
    }
    Ok(path)
}

fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// `path` resolved as far as it exists: the nearest existing folder made canonical, the rest put
/// back on — so a file still to be created can be compared with a folder that exists.
fn resolved(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(real) = at.canonicalize() {
            return rest.iter().rev().fold(real, |p, part| p.join(part));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn inside(path: &Path, root: &Path) -> bool {
    resolved(path).starts_with(resolved(root))
}

/// The AMS2 install the Custom AI Drivers folder is in: two levels up, as
/// [`liveries::overrides_dir`] climbs.
fn install_root(ai_dir: &Path) -> Option<&Path> {
    ai_dir.parent()?.parent()
}

/// The configured install's `Overrides` folder, and the Custom AI Drivers folder it came from.
fn game_overrides(config_path: &Path) -> AppResult<(PathBuf, PathBuf)> {
    let ai_dir = cfg_custom_ai_dir(config_path).ok_or_else(|| {
        bad("Set the Custom AI Drivers folder under General first: the game's livery folder is \
             found from it.")
    })?;
    let overrides = liveries::overrides_dir(&ai_dir)
        .ok_or_else(|| bad("The Custom AI Drivers folder is not inside an AMS2 install."))?;
    Ok((overrides, ai_dir))
}

/// The folders an export takes, and each one's files.
type Plan = (Vec<Needed>, BTreeMap<String, Vec<PlanFile>>);

/// The folders an export takes from `overrides`, each with its files.
fn plan(overrides: &Path) -> AppResult<Plan> {
    let needed = packs::needed(overrides)
        .map_err(|e| internal(format!("cannot read {}: {e}", overrides.display())))?;
    let mut files = BTreeMap::new();
    for n in &needed {
        let f = packs::files_of(overrides, &n.model)
            .map_err(|e| internal(format!("cannot read {}: {e}", overrides.join(&n.model).display())))?;
        files.insert(n.model.clone(), f);
    }
    Ok((needed, files))
}

fn seasons_label(seasons: &[u16]) -> String {
    seasons.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
}

impl App {
    /// What an export from this install holds, and the export or import running.
    pub fn livery_packs(&self) -> LiveryPacksView {
        let default_file = super::exe_dir().join(ZIP_NAME).display().to_string();
        let job = self.livery_job();
        let mut view = LiveryPacksView {
            note: String::new(),
            can_export: false,
            can_import: false,
            packs: Vec::new(),
            total: String::new(),
            missing: Vec::new(),
            default_file,
            job,
        };
        let (overrides, ai_dir) = match game_overrides(&self.config_path) {
            Ok(found) => found,
            Err(e) => {
                view.note = e.message().to_string();
                return view;
            }
        };
        view.can_import = install_root(&ai_dir).is_some_and(|r| r.join("Vehicles").is_dir());
        if !overrides.is_dir() {
            view.note = format!(
                "This install has no livery mods ({} does not exist), so there is nothing to \
                 export. An export from another install can be imported into it.",
                overrides.display()
            );
            return view;
        }
        let (needed, files) = match plan(&overrides) {
            Ok(p) => p,
            Err(e) => {
                view.note = e.message().to_string();
                return view;
            }
        };
        for p in PREFABS {
            match p.missing_liveries(&ai_dir) {
                Some(0) => {}
                Some(n) => view.missing.push(format!(
                    "F1 {}: {n} of its {} cars have no livery here.",
                    p.year,
                    p.cars()
                )),
                None => view.missing.push(format!(
                    "F1 {}: none of its liveries are installed here.",
                    p.year
                )),
            }
        }
        let mut total = 0;
        for n in &needed {
            let f = files.get(&n.model).map(Vec::as_slice).unwrap_or(&[]);
            let bytes: u64 = f.iter().map(|p| p.len).sum();
            total += bytes;
            view.packs.push(LiveryPackRow {
                model: n.model.clone(),
                seasons: seasons_label(&n.seasons),
                files: f.len(),
                size: size(bytes),
            });
        }
        view.can_export = !needed.is_empty();
        view.total = format!("{} folders, {}", needed.len(), size(total));
        view.note = if needed.is_empty() {
            format!(
                "None of the livery mods the prepared seasons race on is installed in {}, so \
                 there is nothing to export.",
                overrides.display()
            )
        } else {
            format!(
                "Export writes these folders of {} into one zip file, uncompressed — the textures \
                 are compressed already — so it is as large as they are and needs a drive that \
                 takes files over 4 GB (NTFS or exFAT, not FAT32). Import unpacks such a zip into \
                 the Overrides folder of the install the Custom AI Drivers folder points at, and \
                 never writes over a file that is already there with other contents.",
                overrides.display()
            )
        };
        view
    }

    /// The export or import running, or the last one this run of the app made.
    pub fn livery_job(&self) -> Option<LiveryJobView> {
        self.livery_jobs.job.lock().unwrap().as_ref().map(Job::view)
    }

    /// Starts writing every livery folder a prepared season uses into one zip file, `req.file` —
    /// or `ams2_liveries.zip` in it when it names a folder. An existing file is written over only
    /// when it is an earlier export; never one inside the AMS2 install.
    pub fn export_livery_packs(&self, req: &LiveryPackFile) -> AppResult<LiveryJobView> {
        let mut file = path_of(req)?;
        if file.is_dir() {
            file = file.join(ZIP_NAME);
        } else if !is_zip(&file) {
            return Err(bad("End the file name with .zip, or give a folder to put ams2_liveries.zip in."));
        }
        let (overrides, ai_dir) = game_overrides(&self.config_path)?;
        if !overrides.is_dir() {
            return Err(conflict("This install has no livery mods to export."));
        }
        if install_root(&ai_dir).is_some_and(|root| inside(&file, root)) {
            return Err(bad("Choose a place outside the AMS2 install."));
        }
        if file.exists() && !packs::is_export(&file) {
            return Err(conflict(format!(
                "{} already exists and is not a livery export, so it is not written over. Choose \
                 another name.",
                file.display()
            )));
        }
        let (needed, files) = plan(&overrides)?;
        if needed.is_empty() {
            return Err(conflict(
                "None of the livery mods the prepared seasons race on is installed here.",
            ));
        }
        let index = packs::index_of(&needed, &files);
        let all: Vec<PlanFile> = files.into_values().flatten().collect();
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| internal(format!("cannot create {}: {e}", dir.display())))?;
        }
        let (count, bytes) = (all.len(), all.iter().map(|f| f.len).sum());
        let target = file.clone();
        self.start_livery_job(true, file, needed.len(), count, bytes, move |step| {
            packs::write_zip(&overrides, &all, &index, &target, step)
        })
    }

    /// Starts unpacking an export, `req.file`, into the configured install's `Overrides` folder.
    /// A file already there with other contents is left as it is and named afterwards.
    pub fn import_livery_packs(&self, req: &LiveryPackFile) -> AppResult<LiveryJobView> {
        let file = path_of(req)?;
        let (overrides, ai_dir) = game_overrides(&self.config_path)?;
        let root = install_root(&ai_dir).filter(|r| r.join("Vehicles").is_dir()).ok_or_else(|| {
            conflict(format!(
                "{} is not in an AMS2 install (no Vehicles folder two levels up), so there is \
                 nowhere to import into.",
                ai_dir.display()
            ))
        })?;
        if !file.is_file() {
            return Err(bad(format!("There is no file {}.", file.display())));
        }
        if inside(&file, root) {
            return Err(bad("Import from a zip outside the AMS2 install."));
        }
        let mut export = packs::open_export(&file).map_err(conflict)?;
        std::fs::create_dir_all(&overrides)
            .map_err(|e| internal(format!("cannot create {}: {e}", overrides.display())))?;
        let (models, count, bytes) = (export.index.models.len(), export.files(), export.bytes());
        self.start_livery_job(false, file, models, count, bytes, move |step| {
            packs::unpack(&mut export, &overrides, step)
        })
    }

    /// Runs one export or import on a thread of its own; refused while another is running.
    fn start_livery_job(
        &self,
        export: bool,
        file: PathBuf,
        models: usize,
        files: usize,
        bytes: u64,
        work: impl FnOnce(&mut dyn FnMut(&Progress)) -> Result<Progress, String> + Send + 'static,
    ) -> AppResult<LiveryJobView> {
        let jobs: Arc<LiveryJobs> = Arc::clone(&self.livery_jobs);
        let view = {
            let mut slot = jobs.job.lock().unwrap();
            if slot.as_ref().is_some_and(Job::running) {
                return Err(conflict("An export or import is already running."));
            }
            let job = Job { export, file, models, files, bytes, progress: Progress::default(), outcome: None };
            let view = job.view();
            *slot = Some(job);
            view
        };
        std::thread::spawn(move || {
            let mut set = |progress: &Progress| {
                if let Some(job) = jobs.job.lock().unwrap().as_mut() {
                    job.progress = progress.clone();
                }
            };
            let result = work(&mut set);
            if let Some(job) = jobs.job.lock().unwrap().as_mut() {
                job.outcome = Some(match result {
                    Ok(p) => {
                        job.progress = p;
                        Ok(job.closing())
                    }
                    Err(e) => Err(format!(
                        "{} stopped: {e}",
                        if job.export { "The export" } else { "The import" }
                    )),
                });
            }
        });
        Ok(view)
    }
}
