//! Session records: one JSON file per scene in ~/AI/AppData/improv-coach/sessions.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::coach::{CoachReport, CoachUsage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    Player,
    Partner,
    /// Cues from the "host", e.g. an emotion switch.
    Host,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Line {
    pub speaker: Speaker,
    pub text: String,
    /// Milliseconds since the scene started.
    pub at_ms: u64,
    /// Partner line cut off by the player (barge-in).
    #[serde(default)]
    pub interrupted: bool,
    /// The player's line broke the game's rule, e.g. "not a question" (checked by code).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broke_rule: Option<String>,
}

/// Latency of one partner turn, measured from the end of the player's speech.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TurnMetrics {
    pub stt_ms: u64,
    pub llm_first_token_ms: Option<u64>,
    pub llm_first_sentence_ms: Option<u64>,
    pub tts_first_audio_ms: Option<u64>,
    /// End of the player's speech (VAD) to the first partner audio sent to the browser.
    pub to_first_audio_ms: Option<u64>,
    /// For games that check the partner's lines: how this one fared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<crate::rules::Outcome>,
    /// Tokens the partner's line used, when Claude wrote it (billed per token).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<crate::llm::Tokens>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub game_id: String,
    pub game_name: String,
    pub backend: String,
    pub suggestion: String,
    pub started_at: DateTime<Local>,
    pub ended_at: Option<DateTime<Local>>,
    /// VAD silence before a turn counts as finished (adds directly to perceived latency).
    pub end_of_turn_silence_ms: u64,
    pub transcript: Vec<Line>,
    pub turns: Vec<TurnMetrics>,
    /// The partner character the scene was played with.
    #[serde(default)]
    pub partner: crate::games::PartnerChoice,
    /// Reports in an older format read as "not coached", so the session can be coached again.
    #[serde(default, deserialize_with = "report_or_none")]
    pub coach: Option<CoachReport>,
    /// Tokens the coaching run used (absent for sessions coached before this was recorded).
    #[serde(default)]
    pub coach_usage: Option<CoachUsage>,
    /// Who wrote the partner's lines ("local", "haiku"); absent: local, before brains existed.
    #[serde(default)]
    pub brain: Option<String>,
    /// Claude API tokens the partner used over the scene, and their estimated cost.
    #[serde(default)]
    pub partner_tokens: Option<crate::llm::Tokens>,
    #[serde(default)]
    pub partner_cost_usd: Option<f64>,
    /// Secret card drills: the cards shown to the player, in order (the first before their
    /// first line).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<String>,
    /// The game's Skillz Drillz metadata when it was played (None for an ordinary game).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<crate::games::Skill>,
}

fn report_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<CoachReport>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

impl Session {
    pub fn new(
        game_id: &str,
        game_name: &str,
        backend: &str,
        suggestion: &str,
        silence_ms: u64,
    ) -> Self {
        let started_at = Local::now();
        Self {
            id: started_at.format("%Y-%m-%dT%H-%M-%S").to_string(),
            game_id: game_id.into(),
            game_name: game_name.into(),
            backend: backend.into(),
            suggestion: suggestion.into(),
            started_at,
            ended_at: None,
            end_of_turn_silence_ms: silence_ms,
            transcript: Vec::new(),
            turns: Vec::new(),
            partner: Default::default(),
            coach: None,
            coach_usage: None,
            brain: None,
            partner_tokens: None,
            partner_cost_usd: None,
            cards: Vec::new(),
            skill: None,
        }
    }
}

/// The user's verdict on a game after playing it: keep it (heart) or cut it (skull).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Heart,
    Skull,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RatingEntry {
    pub game_id: String,
    pub rating: Rating,
    pub at: DateTime<Local>,
}

/// Hearts and skulls for one game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    pub heart: u32,
    pub skull: u32,
}

/// Ratings live in their own file (session id -> entry), not in the session JSON, so rating a
/// scene while the coach is still writing its report cannot be overwritten by the coach's save.
const RATINGS_FILE: &str = "ratings.json";

/// Secret cards the player gave a thumbs down: never dealt again, and the list to prune
/// data/scene-ingredients.json from.
const BAD_CARDS_FILE: &str = "bad-cards.json";

pub struct Store {
    dir: PathBuf,
    /// Guards the read-modify-write of the ratings and bad-cards files.
    files_lock: std::sync::Mutex<()>,
}

impl Store {
    pub fn new(dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        Ok(Self {
            dir,
            files_lock: std::sync::Mutex::new(()),
        })
    }

    /// Every rating, by session id.
    pub fn ratings(&self) -> std::collections::BTreeMap<String, RatingEntry> {
        std::fs::read(self.dir.join(RATINGS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Sets (or with None clears) a session's rating.
    pub fn rate(&self, id: &str, rating: Option<Rating>) -> Result<()> {
        let session = self.load(id)?;
        let _guard = self.files_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.ratings();
        match rating {
            Some(rating) => {
                all.insert(
                    session.id.clone(),
                    RatingEntry {
                        game_id: session.game_id,
                        rating,
                        at: Local::now(),
                    },
                );
            }
            None => {
                all.remove(&session.id);
            }
        }
        let path = self.dir.join(RATINGS_FILE);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&all)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Every card given a thumbs down.
    pub fn bad_cards(&self) -> std::collections::BTreeSet<String> {
        std::fs::read(self.dir.join(BAD_CARDS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Gives a card a thumbs down (or takes it back); returns every bad card.
    pub fn mark_card(&self, card: &str, bad: bool) -> Result<std::collections::BTreeSet<String>> {
        let _guard = self.files_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut all = self.bad_cards();
        if bad {
            all.insert(card.to_string());
        } else {
            all.remove(card);
        }
        let path = self.dir.join(BAD_CARDS_FILE);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&all)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(all)
    }

    /// Hearts and skulls per game id.
    pub fn tally(&self) -> std::collections::BTreeMap<String, Tally> {
        let mut out: std::collections::BTreeMap<String, Tally> = Default::default();
        for e in self.ratings().into_values() {
            let t = out.entry(e.game_id).or_default();
            match e.rating {
                Rating::Heart => t.heart += 1,
                Rating::Skull => t.skull += 1,
            }
        }
        out
    }

    fn path(&self, id: &str) -> PathBuf {
        // ids are timestamps we generate; refuse anything that could escape the directory
        let safe: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == 'T')
            .collect();
        self.dir.join(format!("{safe}.json"))
    }

    /// The scene's full text trace (see trace.rs). Its extension keeps `list` from reading it.
    pub fn trace_path(&self, id: &str) -> PathBuf {
        self.path(id).with_extension("trace.jsonl")
    }

    pub fn save(&self, s: &Session) -> Result<()> {
        let path = self.path(&s.id);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(s)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load(&self, id: &str) -> Result<Session> {
        let path = self.path(id);
        let bytes = std::fs::read(&path).with_context(|| format!("no session {id}"))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// All sessions, newest first.
    pub fn list(&self) -> Result<Vec<Session>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json")
                && !path.ends_with(RATINGS_FILE)
                && let Ok(s) = read(&path)
            {
                out.push(s);
            }
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.started_at));
        Ok(out)
    }
}

fn read(path: &Path) -> Result<Session> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_list_round_trip_and_ids_cannot_escape() {
        let dir = std::env::temp_dir().join(format!("improv-coach-test-{}", std::process::id()));
        let store = Store::new(dir.clone()).unwrap();
        let mut s = Session::new("yes-and", "Yes, And", "cascaded", "a lighthouse", 500);
        s.transcript.push(Line {
            speaker: Speaker::Player,
            text: "Hello".into(),
            at_ms: 10,
            interrupted: false,
            broke_rule: None,
        });
        store.save(&s).unwrap();
        assert_eq!(store.load(&s.id).unwrap().transcript[0].text, "Hello");
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(store.path("../../etc/passwd").starts_with(&dir));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bad_cards_are_kept_and_can_be_taken_back() {
        let dir = std::env::temp_dir().join(format!("improv-coach-cards-{}", std::process::id()));
        let store = Store::new(dir.clone()).unwrap();
        store.mark_card("a petting patch", true).unwrap();
        store.mark_card("a bakery", true).unwrap();
        let left = store.mark_card("a bakery", false).unwrap();
        assert_eq!(left.into_iter().collect::<Vec<_>>(), ["a petting patch"]);
        assert!(store.bad_cards().contains("a petting patch"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ratings_tally_per_game_change_and_clear() {
        let dir = std::env::temp_dir().join(format!("improv-coach-rate-{}", std::process::id()));
        let store = Store::new(dir.clone()).unwrap();
        let a = Session::new("yes-and", "Yes, And", "cascaded", "x", 500);
        let mut b = Session::new("yes-and", "Yes, And", "cascaded", "y", 500);
        b.id.push_str("-2");
        store.save(&a).unwrap();
        store.save(&b).unwrap();
        store.rate(&a.id, Some(Rating::Heart)).unwrap();
        store.rate(&b.id, Some(Rating::Heart)).unwrap();
        store.rate(&b.id, Some(Rating::Skull)).unwrap(); // a second click changes the vote
        assert_eq!(store.tally()["yes-and"], Tally { heart: 1, skull: 1 });
        store.rate(&a.id, None).unwrap();
        assert_eq!(store.tally()["yes-and"], Tally { heart: 0, skull: 1 });
        assert_eq!(store.list().unwrap().len(), 2); // ratings.json is not read as a session
        assert!(store.rate("no-such-session", Some(Rating::Heart)).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn session_with_old_format_report_still_loads_as_uncoached() {
        let mut v = serde_json::to_value(Session::new("yes-and", "Yes, And", "cascaded", "x", 500))
            .unwrap();
        v["coach"] = serde_json::json!({"summary": "old style", "scores": []});
        let s: Session = serde_json::from_value(v).unwrap();
        assert!(s.coach.is_none());
    }
}
