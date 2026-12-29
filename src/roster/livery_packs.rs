//! The livery mods the prepared seasons race on, carried from one AMS2 install to another.
//!
//! A prepared season ([`crate::roster::prefab`]) cannot create a car: it binds names to liveries
//! a livery mod installs under `Vehicles/Textures/CustomLiveries/Overrides/<model>/`. Those mods
//! are not ours to ship, so a new install has to get them again, from wherever they came from,
//! and put each where AMS2 V1.7 wants it (see `dev-notes/rosters.md`). An **export** writes every
//! model folder a prepared season uses into one zip file ([`crate::zip`]); an **import** unpacks
//! such a zip into another install's `Overrides`.
//!
//! A model folder is wanted when its main manifest (`<model>/<model>.xml`, the only one AMS2
//! reads) declares a livery any shipped roster names, or when a season edits its manifest
//! ([`crate::roster::prefab::Manifest`]) or selects one of its manifests
//! ([`crate::roster::prefab::Selection`]). The whole folder goes — the per-round and season
//! manifests beside the main one included, which is what a selection copies from — except Reiza's
//! own `<model>_dist.xml` template, which every install has in its own version.
//!
//! Every pack keeps its textures inside its model folder (the manifests' paths are relative to
//! it), so the folders are the whole of a pack. The zip holds them under `Overrides/`, as in the
//! game, with [`INDEX_FILE`] first, saying what it holds.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::roster::{custom_ai, liveries, prefab::PREFABS};
use crate::zip;

/// The entry of an export saying what it holds, by which an import knows one.
pub const INDEX_FILE: &str = "livery_packs.json";
/// The folder of an export holding the model folders, laid out as the game's `Overrides`.
const OVERRIDES_DIR: &str = "Overrides";
/// The index's format; an import refuses any other.
const FORMAT: u32 = 1;
/// More than any index could need: an entry claiming more is not one.
const INDEX_MAX: u64 = 4 << 20;

/// One model folder under `Overrides` the prepared seasons need, and the seasons needing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needed {
    pub model: String,
    pub seasons: Vec<u16>,
}

/// What an export holds — its [`INDEX_FILE`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Index {
    pub format: u32,
    pub models: Vec<IndexedModel>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct IndexedModel {
    pub model: String,
    pub seasons: Vec<u16>,
    pub files: usize,
    pub bytes: u64,
}

/// One file of a model folder, by its path under the `Overrides` root (`model/…`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanFile {
    pub rel: PathBuf,
    pub len: u64,
}

/// Where an export or import has got to — and, at the end, what it did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub files_done: usize,
    pub bytes_done: u64,
    /// Written: into the zip, or into the game where it had no such file.
    pub copied: usize,
    /// Already in the game with the same contents.
    pub same: usize,
    /// Already in the game with other contents and left alone, by their path under `Overrides`.
    pub kept: Vec<String>,
}

/// Every model folder under `overrides` a shipped season uses, by name — see the module doc.
/// Seasons a folder serves are listed oldest first. An `Overrides` folder that cannot be read is
/// the error.
pub fn needed(overrides: &Path) -> io::Result<Vec<Needed>> {
    let mut declared: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for entry in fs::read_dir(overrides)?.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let model = entry.file_name().to_string_lossy().into_owned();
        let Ok(bytes) = fs::read(entry.path().join(format!("{model}.xml"))) else {
            continue;
        };
        let names = liveries::parse_manifest_str(&String::from_utf8_lossy(&bytes));
        if !names.is_empty() {
            declared.insert(model, names.into_iter().collect());
        }
    }
    let mut wanted: BTreeMap<String, BTreeSet<u16>> = BTreeMap::new();
    for p in PREFABS {
        let names: HashSet<String> = custom_ai::parse_seats_str(p.roster_text())
            .into_iter()
            .map(|s| s.livery)
            .collect();
        for (model, has) in &declared {
            if !has.is_disjoint(&names) {
                wanted.entry(model.clone()).or_default().insert(p.year);
            }
        }
        let named = p
            .manifests
            .iter()
            .map(|m| m.model)
            .chain(p.selection.as_ref().map(|s| s.model));
        for model in named {
            if overrides.join(model).is_dir() {
                wanted.entry(model.to_string()).or_default().insert(p.year);
            }
        }
    }
    Ok(wanted
        .into_iter()
        .map(|(model, seasons)| Needed { model, seasons: seasons.into_iter().collect() })
        .collect())
}

/// Every file of a model folder that belongs to its pack, by path under the `Overrides` root,
/// sorted: all of it but Reiza's `<model>_dist.xml` beside the main manifest. Links are skipped,
/// so nothing outside the folder is ever reached.
pub fn files_of(root: &Path, model: &str) -> io::Result<Vec<PlanFile>> {
    fn walk(root: &Path, dir: &Path, top: bool, dist: &str, out: &mut Vec<PlanFile>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                walk(root, &path, false, dist, out)?;
            } else if kind.is_file() {
                if top && entry.file_name().to_string_lossy().eq_ignore_ascii_case(dist) {
                    continue;
                }
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                out.push(PlanFile { rel, len: entry.metadata()?.len() });
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, &root.join(model), true, &format!("{model}_dist.xml"), &mut out)?;
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

/// One part of a path from an archive: a plain name, so an import never writes outside
/// `Overrides` whatever the zip says.
pub fn plain_name(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && !part.contains(['/', '\\', ':'])
        && !part.chars().any(char::is_control)
}

/// A new index for the folders being exported.
pub fn index_of(needed: &[Needed], files: &BTreeMap<String, Vec<PlanFile>>) -> Index {
    Index {
        format: FORMAT,
        models: needed
            .iter()
            .map(|n| {
                let f = files.get(&n.model).map(Vec::as_slice).unwrap_or(&[]);
                IndexedModel {
                    model: n.model.clone(),
                    seasons: n.seasons.clone(),
                    files: f.len(),
                    bytes: f.iter().map(|p| p.len).sum(),
                }
            })
            .collect(),
    }
}

/// `path` with `.partial` on the end: where a file is written before it is renamed into place,
/// so nothing ever finds half of one under its real name.
fn partial(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".partial");
    PathBuf::from(p)
}

/// Writes the export: the index, then every file of `files` from under `overrides`, into
/// `target`, calling `step` after each file. The zip is written beside `target` and renamed over
/// it only once complete, so an export cut short never leaves a zip that looks whole.
pub fn write_zip(
    overrides: &Path,
    files: &[PlanFile],
    index: &Index,
    target: &Path,
    mut step: impl FnMut(&Progress),
) -> Result<Progress, String> {
    let part = partial(target);
    let result = (|| {
        let mut w = zip::Writer::create(&part).map_err(|e| format!("cannot create {}: {e}", part.display()))?;
        let json = serde_json::to_vec_pretty(index).map_err(|e| e.to_string())?;
        w.add(INDEX_FILE, Some(std::time::SystemTime::now()), &mut json.as_slice(), json.len() as u64)
            .map_err(|e| format!("cannot write {}: {e}", part.display()))?;
        let mut progress = Progress::default();
        for f in files {
            let src = overrides.join(&f.rel);
            let name = format!("{OVERRIDES_DIR}/{}", f.rel.to_string_lossy().replace('\\', "/"));
            let mut file = fs::File::open(&src).map_err(|e| format!("cannot read {}: {e}", src.display()))?;
            let modified = file.metadata().and_then(|m| m.modified()).ok();
            w.add(&name, modified, &mut file, f.len).map_err(|e| {
                if e.kind() == io::ErrorKind::InvalidData {
                    format!("{} changed while it was being exported", src.display())
                } else {
                    format!("cannot write {}: {e}", part.display())
                }
            })?;
            progress.copied += 1;
            progress.files_done += 1;
            progress.bytes_done += f.len;
            step(&progress);
        }
        w.finish().map_err(|e| format!("cannot write {}: {e}", part.display()))?;
        fs::rename(&part, target).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
        Ok(progress)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// Whether `path` is a zip this app exported, which an export may write over.
pub fn is_export(path: &Path) -> bool {
    zip::Archive::open(path).is_ok_and(|a| a.find(INDEX_FILE).is_some())
}

/// An export opened for importing: its index, and each file with where it goes under `Overrides`.
pub struct Export {
    archive: zip::Archive,
    pub index: Index,
    files: Vec<(zip::Entry, PathBuf)>,
}

impl Export {
    pub fn files(&self) -> usize {
        self.files.len()
    }

    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|(e, _)| e.size).sum()
    }
}

/// Opens a zip as an export, or says why it is not one this app can import: not a zip, no index
/// (or one of another format), a file outside `Overrides/<a folder the index names>/`, or —
/// re-zipped by another tool — compressed entries.
pub fn open_export(path: &Path) -> Result<Export, String> {
    let shown = path.display();
    let mut archive = zip::Archive::open(path).map_err(|e| format!("{shown} cannot be read: {e}"))?;
    let entry = archive
        .find(INDEX_FILE)
        .cloned()
        .filter(|e| e.size <= INDEX_MAX)
        .ok_or_else(|| format!("{shown} holds no {INDEX_FILE}, so it is not a livery export made by this app."))?;
    let mut bytes = Vec::new();
    archive
        .read(&entry)
        .and_then(|mut r| r.read_to_end(&mut bytes))
        .map_err(|e| unreadable(path, e))?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let index: Index = serde_json::from_slice(bytes).map_err(|e| format!("{INDEX_FILE} in {shown} cannot be read: {e}"))?;
    if index.format != FORMAT {
        return Err(format!("{shown} is from another version of this app (format {}).", index.format));
    }
    if let Some(m) = index.models.iter().find(|m| !plain_name(&m.model)) {
        return Err(format!("{shown} names a folder that cannot be one: {}", m.model));
    }
    let models: HashSet<&str> = index.models.iter().map(|m| m.model.as_str()).collect();
    let mut files = Vec::new();
    for e in &archive.entries {
        if e.is_dir() || e.name == INDEX_FILE {
            continue;
        }
        let parts: Vec<&str> = e.name.split('/').collect();
        let fits = parts.len() >= 3
            && parts[0] == OVERRIDES_DIR
            && models.contains(parts[1])
            && parts.iter().all(|p| plain_name(p));
        if !fits {
            return Err(format!("{shown} holds {}, which is not part of a livery pack it lists.", e.name));
        }
        files.push((e.clone(), parts[1..].iter().collect()));
    }
    Ok(Export { archive, index, files })
}

fn unreadable(path: &Path, e: io::Error) -> String {
    if e.kind() == io::ErrorKind::Unsupported {
        format!(
            "{} was packed again by another program ({e}). Import the zip this app exported.",
            path.display()
        )
    } else {
        format!("{} cannot be read: {e}", path.display())
    }
}

/// Whether the file at `path` holds exactly what `data` gives.
fn same_as(path: &Path, data: &mut impl Read) -> io::Result<bool> {
    let mut file = fs::File::open(path)?;
    let (mut a, mut b) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let n = data.read(&mut a)?;
        if n == 0 {
            return Ok(file.read(&mut b[..1])? == 0);
        }
        let mut got = 0;
        while got < n {
            let m = file.read(&mut b[got..n])?;
            if m == 0 {
                return Ok(false);
            }
            got += m;
        }
        if a[..n] != b[..n] {
            return Ok(false);
        }
    }
}

/// Unpacks an export into `overrides`, calling `step` after each file.
///
/// A file the game has with the same bytes is left as it is; one with **other** bytes is left
/// alone too and listed in [`Progress::kept`] — an import never replaces what an install has.
/// Each file is written beside its target and renamed into place once its CRC has checked out,
/// so the game never finds half a texture. Stops at the first file that cannot be read or
/// written.
pub fn unpack(export: &mut Export, overrides: &Path, mut step: impl FnMut(&Progress)) -> Result<Progress, String> {
    let mut progress = Progress::default();
    let Export { archive, files, .. } = export;
    for (entry, rel) in files.iter() {
        let dst = overrides.join(rel);
        let shown = rel.to_string_lossy().replace('\\', "/");
        let bad = |e: io::Error| format!("{}: {e}", entry.name);
        if dst.is_file() {
            let same = fs::metadata(&dst).is_ok_and(|m| m.len() == entry.size)
                && same_as(&dst, &mut archive.read(entry).map_err(bad)?)
                    .map_err(|e| format!("cannot compare {}: {e}", dst.display()))?;
            if same {
                progress.same += 1;
            } else {
                progress.kept.push(shown);
            }
        } else {
            if let Some(dir) = dst.parent() {
                fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            }
            let part = partial(&dst);
            let written = (|| {
                let mut out = fs::File::create(&part)?;
                io::copy(&mut archive.read(entry)?, &mut out)?;
                out.sync_all()?;
                drop(out);
                fs::rename(&part, &dst)
            })();
            if let Err(e) = written {
                let _ = fs::remove_file(&part);
                return Err(format!("cannot unpack {} to {}: {e}", entry.name, dst.display()));
            }
            progress.copied += 1;
        }
        progress.files_done += 1;
        progress.bytes_done += entry.size;
        step(&progress);
    }
    Ok(progress)
}

#[cfg(test)]
#[path = "../tests/roster/livery_packs.rs"]
mod tests;
