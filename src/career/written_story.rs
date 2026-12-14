//! The story a language model wrote, kept beside a career: `story_ai.json` in its folder.
//!
//! **The one part of the story that is stored.** Everything else the story says is worked out
//! from results on every request. A model's text cannot be: it is slow, it costs money, and it
//! comes out different every time. So each piece is saved with a fingerprint of the facts it was
//! written from. A piece is shown only while its facts still match — a session reassigned to
//! another round changes them, and the piece is written again — and it is kept however the
//! model setting changes afterwards. The facts, not the text, remain the truth: the template
//! story is always there beside it.
//!
//! Legacy flat saves have no folder to keep it in, and get no written story.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The file, inside the career's folder.
pub const FILE: &str = "story_ai.json";

/// Every piece written for one career, by key (`round:<season>:<n>`, `review:<season>`,
/// `career`).
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
pub struct WrittenStory {
    #[serde(default)]
    pub pieces: BTreeMap<String, WrittenPiece>,
}

/// One piece of text and what it was written from.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct WrittenPiece {
    /// [`fingerprint`] of the facts it was written from.
    pub facts: String,
    pub text: String,
    /// The model that wrote it — a record only; a different model does not rewrite it.
    #[serde(default)]
    pub model: String,
}

impl WrittenStory {
    /// The text of `key`, if one was written from these very facts.
    pub fn text(&self, key: &str, facts: &str) -> Option<&str> {
        self.pieces
            .get(key)
            .filter(|p| p.facts == facts)
            .map(|p| p.text.as_str())
    }
}

/// What identifies the facts a piece is written from: the prompt it is written from, hashed by
/// the pinned [`crate::career::seed::hash64`] so a toolchain change cannot rewrite a story.
pub fn fingerprint(input: &str) -> String {
    format!("{:016x}", crate::career::seed::hash64(&[input]))
}

/// Where a career keeps its written story, or `None` for a legacy flat save.
pub fn path(career_file: &Path) -> Option<PathBuf> {
    crate::career::saves::career_dir(career_file).map(|dir| dir.join(FILE))
}

/// The written story of a career; empty when there is none, or none that can be read. Text is a
/// display detail, so an unreadable file shows the template story rather than failing anything
/// — and [`write_piece`] then refuses to write over it.
pub fn read(career_file: &Path) -> WrittenStory {
    path(career_file)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

/// Stores one piece, replacing what the key held.
///
/// Whoever calls this holds the save lock and has checked that `career_file` is still the
/// active career: the file lives in that career's folder, which a switch or rename moves.
/// A file that exists but will not parse is never written over — it may hold text somebody
/// paid for.
pub fn write_piece(career_file: &Path, key: &str, piece: WrittenPiece) -> Result<(), String> {
    let path = path(career_file).ok_or("this save has nowhere to keep a written story")?;
    let mut story = match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<WrittenStory>(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{} cannot be read, so it is not written over: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => WrittenStory::default(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    story.pieces.insert(key.to_string(), piece);
    let json = serde_json::to_string_pretty(&story).map_err(|e| e.to_string())?;
    crate::career::data_store::replace_file(&path, json.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Forgets every written piece, so the model writes the story again. Returns how many there
/// were. The same caller duties as [`write_piece`]; an unreadable file is left alone.
pub fn clear(career_file: &Path) -> Result<usize, String> {
    let Some(path) = path(career_file) else {
        return Ok(0);
    };
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let story: WrittenStory = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{} cannot be read, so it is left alone: {e}", path.display()))?;
    fs::remove_file(&path).map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
    Ok(story.pieces.len())
}

#[cfg(test)]
#[path = "../tests/career/written_story.rs"]
mod tests;
