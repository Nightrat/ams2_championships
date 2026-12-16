//! The story in a model's words — optional, and only ever *beside* the template story.
//!
//! With story writing switched on (Config → AI), the Paddock gains a report for each round, the
//! season review a written account and the career card a biography. Each piece is written once
//! from the facts the templates already tell, in the background, and kept in the career's folder
//! ([`written_story`]) with a fingerprint of those facts. A page shows what is written and asks
//! again while anything it needs is still being written. Off, nothing here runs and every page is
//! what it always was.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::App;
use crate::career::data_store::SavePath;
use crate::career::story::facts::{DriverResult, RoundFacts, SeasonFacts, SessionFacts};
use crate::career::written_story::{self, WrittenPiece};

/// What the story's model is told it is, whatever piece it writes.
pub(crate) const SYSTEM_PROMPT: &str = "\
You write the story of a driver's career in a motor racing simulation, for the career's paddock \
pages: race reports, season reviews and the career biography.

You are given one JSON document: which piece to write (\"piece\"), how long (\"length\"), and \
the facts.

FACTS
- Write only from the facts given. Never invent incidents, overtakes, crashes, weather, tyres, \
strategy, quotes, team radio, reasons for a retirement, or anything else the facts do not say.
- The headlines are true; retell them in your own words.
- The numbers are correct. Do not recalculate them.
- \"player\" is the driver whose career this is; the story is theirs.
- Always call the player by the name in \"player\", in the third person. Never address the \
reader: no \"you\" or \"your\", even where the summary or the headlines say \"you\" — they mean \
the player.

STYLE
- English, past tense, in the voice of a motorsport journalist: concrete and measured, no hype, \
no clichés.
- Plain prose paragraphs. No headings, lists, markdown or emoji.
- Keep to the length asked.

Reply with the text only.";

/// How long the story's model may take over one piece.
const WRITE_TIMEOUT_SECS: u64 = 120;
/// After a failure nothing is queued again for this long, so a page asking every few seconds
/// does not hammer an endpoint that is down. Saving Config → AI ends it at once.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// How many cars of a session the report is told about, beside the player.
const RESULT_ROWS: usize = 10;

/// One piece the model is to write: where it is kept, and what it is written from.
pub(crate) struct Piece {
    pub key: String,
    pub prompt: String,
    pub max_tokens: u32,
}

/// Whether a page's written pieces are all there, and why not.
#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct WritingStatus {
    /// Pieces of this page still being written; the page asks again while there are any.
    pub pending: usize,
    /// What the page says while pieces are being written: "The model is writing 3 pieces of
    /// this page."
    pub says: Option<String>,
    /// Why the last attempt failed, while that still stands.
    pub note: Option<String>,
}

struct Job {
    id: String,
    key: String,
    facts: String,
    prompt: String,
    max_tokens: u32,
    career: PathBuf,
    endpoint: String,
    api_key: Option<String>,
    model: String,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Job>,
    /// Ids (career and key) queued or being written, so nothing is asked for twice.
    queued: HashSet<String>,
    running: bool,
    last_error: Option<String>,
    failed_at: Option<Instant>,
}

/// The one background writer of an app: a queue and the thread that works it, one piece at a
/// time, started when there is work and ending when there is none.
#[derive(Default)]
pub struct StoryWriter {
    state: Mutex<State>,
    /// Set by tests, which then work the queue themselves with [`StoryWriter::write_queued`].
    pub(crate) manual: AtomicBool,
}

impl StoryWriter {
    /// Ends a pause after a failure — the settings were just changed, so the next page may try.
    pub(crate) fn settings_changed(&self) {
        let mut s = self.state.lock().unwrap();
        s.failed_at = None;
        s.last_error = None;
    }

    /// Forgets everything queued — the story is being rewritten from scratch.
    pub(crate) fn forget_queue(&self) {
        let mut s = self.state.lock().unwrap();
        s.queue.clear();
        s.queued.clear();
    }

    /// Works the queue to the end on this thread. What the background thread runs; tests call it
    /// directly.
    pub(crate) fn write_queued(&self, data_path: &SavePath) {
        loop {
            let job = {
                let mut s = self.state.lock().unwrap();
                match s.queue.pop_front() {
                    Some(job) => job,
                    None => {
                        s.running = false;
                        return;
                    }
                }
            };
            let answer = crate::llm::chat(&crate::llm::Chat {
                endpoint: &job.endpoint,
                key: job.api_key.as_deref(),
                model: &job.model,
                system: SYSTEM_PROMPT,
                user: &job.prompt,
                max_tokens: job.max_tokens,
                timeout_secs: WRITE_TIMEOUT_SECS,
            });
            let stored = answer.and_then(|text| {
                // Under the save lock, and only into the career that asked: a switch or rename
                // in the meantime moved its folder, and the piece is simply asked for again.
                let _saving = crate::career::data_store::saving();
                let active = data_path.read().map(|p| p.clone()).unwrap_or_default();
                if active != job.career {
                    return Ok(());
                }
                written_story::write_piece(
                    &job.career,
                    &job.key,
                    WrittenPiece { facts: job.facts.clone(), text, model: job.model.clone() },
                )
            });
            let mut s = self.state.lock().unwrap();
            match stored {
                Ok(()) => {
                    s.queued.remove(&job.id);
                    s.last_error = None;
                }
                Err(e) => {
                    // Whatever failed will fail for the rest too: stop, say why, and wait.
                    s.queue.clear();
                    s.queued.clear();
                    s.last_error = Some(format!("The story could not be written: {e}"));
                    s.failed_at = Some(Instant::now());
                    s.running = false;
                    return;
                }
            }
        }
    }
}

impl App {
    /// The written text of each of `pieces`, in order, and how the writing stands; pieces not
    /// written yet are queued. `None` for the status when story writing is off — or cannot run
    /// (no model; OpenRouter with no key) — and then every text is `None` too, so the page is
    /// the template story alone. With `queue` false nothing is asked for — what the export reads.
    pub(crate) fn written(&self, pieces: &[Piece], queue: bool) -> (Vec<Option<String>>, Option<WritingStatus>) {
        let ai = self.config().ai;
        let usable = ai.story_enabled && !(ai.needs_key() && ai.api_key().is_none());
        let (Some(model), true) = (ai.story_model.clone(), usable) else {
            return (pieces.iter().map(|_| None).collect(), None);
        };
        let career = self.active_path();
        let stored = written_story::read(&career);
        let mut s = self.story_writer.state.lock().unwrap();
        let paused = s.failed_at.is_some_and(|t| t.elapsed() < RETRY_AFTER);
        let mut pending = 0;
        let texts = pieces
            .iter()
            .map(|p| {
                let facts = written_story::fingerprint(&p.prompt);
                if let Some(text) = stored.text(&p.key, &facts) {
                    return Some(text.to_string());
                }
                // Nowhere to keep it (a flat save): nothing to queue.
                written_story::path(&career)?;
                let id = format!("{}|{}|{facts}", career.display(), p.key);
                if s.queued.contains(&id) {
                    pending += 1;
                } else if queue && !paused {
                    s.queued.insert(id.clone());
                    s.queue.push_back(Job {
                        id,
                        key: p.key.clone(),
                        facts,
                        prompt: p.prompt.clone(),
                        max_tokens: p.max_tokens,
                        career: career.clone(),
                        endpoint: ai.endpoint.clone(),
                        api_key: ai.api_key().map(str::to_string),
                        model: model.clone(),
                    });
                    pending += 1;
                }
                None
            })
            .collect();
        let start = pending > 0 && !s.running && !self.story_writer.manual.load(Ordering::SeqCst);
        if start {
            s.running = true;
        }
        let says = match pending {
            0 => None,
            1 => Some("The model is writing one piece of this page.".to_string()),
            n => Some(format!("The model is writing {n} pieces of this page.")),
        };
        let status = WritingStatus { pending, says, note: s.last_error.clone() };
        drop(s);
        if start {
            let writer = Arc::clone(&self.story_writer);
            let data_path = self.data_path.clone();
            std::thread::spawn(move || writer.write_queued(&data_path));
        }
        (texts, Some(status))
    }

    /// Forgets every text the model has written for the open career, so it is written again —
    /// by the story model as it is set now. Returns how many pieces there were.
    pub fn rewrite_story(&self) -> super::AppResult<usize> {
        let removed = {
            let _saving = crate::career::data_store::saving();
            written_story::clear(&self.active_path()).map_err(super::internal)?
        };
        self.story_writer.forget_queue();
        self.story_writer.settings_changed();
        Ok(removed)
    }
}

// ── The pieces ───────────────────────────────────────────────────────────────

/// The player as the facts know them: the name telemetry recorded, and the team.
/// The player's name as the season's telemetry recorded it — what the story calls them by.
pub(crate) fn player_name(facts: &SeasonFacts) -> Option<String> {
    facts
        .rounds
        .iter()
        .flat_map(|r| &r.sessions)
        .find_map(|s| s.player())
        .map(|p| p.name.clone())
}

fn player(facts: &SeasonFacts) -> serde_json::Value {
    serde_json::json!({ "name": player_name(facts), "team": facts.player_team })
}

/// A session's top [`RESULT_ROWS`] and the player, wherever they finished.
fn result_rows(facts: &SeasonFacts, session: &SessionFacts) -> Vec<serde_json::Value> {
    let row = |r: &DriverResult| {
        let team = if r.is_player {
            facts.player_team.clone()
        } else {
            r.roster.as_ref().map(|d| d.team.clone())
        };
        let mut v = serde_json::json!({ "position": r.position, "driver": r.name });
        if let Some(team) = team {
            v["team"] = team.into();
        }
        if r.dnf {
            v["retired"] = true.into();
        }
        if r.points > 0 {
            v["points"] = r.points.into();
        }
        if r.is_player {
            v["player"] = true.into();
        }
        v
    };
    let mut rows: Vec<&DriverResult> = session.results.iter().collect();
    rows.sort_by_key(|r| r.position);
    rows.iter()
        .enumerate()
        .filter(|(i, r)| *i < RESULT_ROWS || r.is_player)
        .map(|(_, r)| row(r))
        .collect()
}

/// A report of one round, from its qualifying and race and the headlines it made. `None` for a
/// round with no race.
pub(crate) fn round_piece(season: &str, facts: &SeasonFacts, round: &RoundFacts, headlines: &[String]) -> Option<Piece> {
    let race = round.race()?;
    let mut input = serde_json::json!({
        "piece": "race report",
        "length": "80 to 140 words, one or two paragraphs",
        "season": season,
        "round": round.number,
        "track": race.track,
        "player": player(facts),
        "race": result_rows(facts, race),
        "headlines": headlines,
    });
    if let Some(q) = round.qualifying() {
        input["qualifying"] = result_rows(facts, q).into();
    }
    Some(Piece {
        key: format!("round:{}:{}", facts.champ_id, round.number),
        prompt: input.to_string(),
        max_tokens: 1500,
    })
}

/// A finished season's review, from what the template review says about it.
pub(crate) fn review_piece(season: &str, facts: &SeasonFacts, lines: &[String], headlines: &[String]) -> Piece {
    let input = serde_json::json!({
        "piece": "season review",
        "length": "150 to 250 words, two or three paragraphs",
        "season": season,
        "player": player(facts),
        "summary": lines,
        "headlines": headlines,
    });
    Piece {
        key: format!("review:{}", facts.champ_id),
        prompt: input.to_string(),
        max_tokens: 2000,
    }
}

/// The career so far, from its finished seasons and its firsts. `None` before a season is
/// finished — an open season changes with every race, and the biography would be rewritten after
/// each one.
pub(crate) fn career_piece(player: Option<&str>, seasons: &[(String, String)], milestones: &[String]) -> Option<Piece> {
    if seasons.is_empty() {
        return None;
    }
    let input = serde_json::json!({
        "piece": "career biography",
        "player": { "name": player },
        "length": "150 to 250 words, two or three paragraphs",
        "seasons": seasons
            .iter()
            .map(|(name, line)| serde_json::json!({ "season": name, "result": line }))
            .collect::<Vec<_>>(),
        "milestones": milestones,
    });
    Some(Piece {
        key: "career".to_string(),
        prompt: input.to_string(),
        max_tokens: 2000,
    })
}
