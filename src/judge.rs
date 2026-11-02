//! The judge: reviews the partner (not the player) after a scene or a drill scene, through the
//! Claude Code CLI on the user's subscription (never the paid API). It sees what the partner was
//! told (system prompt, each per-turn note) and what it said, rates each partner line on
//! listening, and names the likely cause of each problem and a fix. Every review is appended to
//! ~/AI/AppData/improv-coach/insights/reviews.jsonl, so recurring problems can be counted across
//! scenes; proposed fixes are tested with `drill` before anything changes.

use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::coach::{CoachUsage, Verdict, parse_usage, run_claude};
use crate::games::Game;
use crate::store::{Session, Speaker};

const JUDGE_TIMEOUT: Duration = Duration::from_secs(300);

/// Where a problem most likely came from: the pieces the partner's prompt is built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    None,
    /// The per-turn note (the game's move for that line, or the note template).
    Note,
    /// The game's goal or rules as written in the game file.
    Game,
    /// The partner character's personality or backstory.
    Character,
    /// The player's partner rules (prompts/partner-rules.md).
    Rules,
    /// The "what makes it funny" list (prompts/partner-funny.md).
    FunnyList,
    /// The format and wrapper text around the rules (length, delivery direction...).
    Format,
    /// The partner only sees recent lines and lost something said earlier.
    History,
    /// None of the instructions explain it: the model's own limits.
    Model,
}

pub const CAUSES: &[&str] = &[
    "none",
    "note",
    "game",
    "character",
    "rules",
    "funny_list",
    "format",
    "history",
    "model",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineReview {
    /// The partner's line number in the scene (1 = its first line).
    pub n: usize,
    /// Did it answer something specific in the line before it?
    pub listened: Verdict,
    /// The detail of the previous line it picked up ("" when none).
    pub heard: String,
    /// It added one new thing that follows from what was said.
    pub added: bool,
    /// It took the scene somewhere of its own (new topic, several new ideas, a twist that ignores
    /// the player).
    pub hijacked: bool,
    /// Narration, stepping out of the scene, coaching, or inventing the player's actions/name.
    pub broke_character: bool,
    pub cause: Cause,
    pub why: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    /// A short label that stays the same across scenes, e.g. "names the player unprompted".
    pub issue: String,
    pub lines: Vec<usize>,
    pub cause: Cause,
    /// The file to change, e.g. "games/first-line-last-line.toml".
    pub target: String,
    pub fix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Review {
    pub lines: Vec<LineReview>,
    pub issues: Vec<Issue>,
    pub summary: String,
}

impl Review {
    /// Share of partner lines that answered the line before them (partly counts half).
    pub fn listened(&self) -> Option<f64> {
        if self.lines.is_empty() {
            return None;
        }
        let points: f64 = self
            .lines
            .iter()
            .map(|l| match l.listened {
                Verdict::Yes => 1.0,
                Verdict::Partly => 0.5,
                Verdict::No => 0.0,
            })
            .sum();
        Some(points / self.lines.len() as f64)
    }

    pub fn count(&self, f: impl Fn(&LineReview) -> bool) -> usize {
        self.lines.iter().filter(|l| f(l)).count()
    }
}

/// One line of the scene as the judge sees it.
pub struct Turn {
    pub speaker: Speaker,
    pub text: String,
    /// For partner lines: the note it was given.
    pub note: Option<String>,
}

pub struct Input<'a> {
    pub game: &'a Game,
    pub suggestion: &'a str,
    pub system_prompt: &'a str,
    pub turns: Vec<Turn>,
}

fn system_prompt() -> String {
    "You review an AI improv scene partner, not the human player. The partner is a small local \
     language model playing a short-form improv game out loud with a human; the human's lines come \
     through speech recognition, so odd words there are not the partner's fault.\n\n\
     You get exactly what the partner was told (its system prompt and, before each of its lines, a \
     note in round brackets) and the scene. Judge each partner line:\n\
     - listened: did it answer something specific in the line just before it (yes), only loosely \
       or generically (partly), or not at all (no)? A line that would fit after almost anything \
       is partly at best.\n\
     - heard: the detail it picked up, quoted from that line; empty if none.\n\
     - added: did it add one new thing that follows from what was said?\n\
     - hijacked: did it take the scene somewhere of its own: a new topic, several new ideas, or a \
       twist that ignores the player?\n\
     - broke_character: narration, stepping out of the scene, coaching, or inventing the \
       player's actions, feelings or name.\n\
     - cause: the most likely source of a problem in the instructions it got (\"none\" if the \
       line is fine): note, game (the game's goal), character (personality or backstory), rules \
       (the partner rules), funny_list (the \"what makes the scene funny\" list), format (the \
       wrapper text: length, delivery direction), history (it only sees recent lines and lost \
       something said earlier), or model (nothing in the instructions explains it).\n\
     - why: one sentence.\n\n\
     Then list the issues: recurring or important problems, each with a short label that would \
     stay the same in other scenes (e.g. \"names the player unprompted\"), the partner line \
     numbers, the cause, the file to change and the smallest fix. Files: \
     games/<game id>.toml (the game's goal and its moves, which become the notes), \
     prompts/partner-turn-reminder.md (the note for games without moves), \
     prompts/partner-funny.md, characters/<id>.toml, src/games.rs (the wrapper text), \
     src/rules.rs (how notes are put together). prompts/partner-rules.md is the player's own \
     wording: you may name it as a cause, but phrase its fix as a suggestion to the player. \
     Prefer rewording or removing text to adding it: a small model gets worse with longer \
     prompts. Judge listening and scene craft, not how funny the lines are. No issues is a valid \
     answer.\n\nsummary: two sentences on how the partner played and the single most useful \
     change."
        .to_string()
}

fn schema() -> Value {
    let verdict = json!({"type": "string", "enum": ["yes", "partly", "no"]});
    let cause = json!({"type": "string", "enum": CAUSES});
    json!({
        "type": "object",
        "properties": {
            "lines": {"type": "array", "items": {
                "type": "object",
                "properties": {
                    "n": {"type": "integer"},
                    "listened": verdict,
                    "heard": {"type": "string"},
                    "added": {"type": "boolean"},
                    "hijacked": {"type": "boolean"},
                    "broke_character": {"type": "boolean"},
                    "cause": cause,
                    "why": {"type": "string"},
                },
                "required": ["n", "listened", "heard", "added", "hijacked", "broke_character",
                             "cause", "why"],
                "additionalProperties": false,
            }},
            "issues": {"type": "array", "items": {
                "type": "object",
                "properties": {
                    "issue": {"type": "string"},
                    "lines": {"type": "array", "items": {"type": "integer"}},
                    "cause": cause,
                    "target": {"type": "string"},
                    "fix": {"type": "string"},
                },
                "required": ["issue", "lines", "cause", "target", "fix"],
                "additionalProperties": false,
            }},
            "summary": {"type": "string"},
        },
        "required": ["lines", "issues", "summary"],
        "additionalProperties": false,
    })
}

pub fn build_prompt(input: &Input) -> String {
    let mut p = format!(
        "Game: {} (id {})\nGoal: {}\nSuggestion: {}\n\n=== The partner's system prompt ===\n{}\n\
         === End of system prompt ===\n\nThe scene:\n",
        input.game.name,
        input.game.id,
        input.game.goal.trim(),
        input.suggestion,
        input.system_prompt.trim()
    );
    let mut n = 0;
    for t in &input.turns {
        match t.speaker {
            Speaker::Player => p.push_str(&format!("Player: {}\n", t.text)),
            Speaker::Host => p.push_str(&format!("Host cue: {}\n", t.text)),
            Speaker::Partner => {
                n += 1;
                if let Some(note) = &t.note {
                    p.push_str(&format!("  [note before partner line {n}: {note}]\n"));
                }
                p.push_str(&format!("Partner line {n}: {}\n", t.text));
            }
        }
    }
    p
}

/// Reviews one scene. Fails if the partner never spoke.
pub async fn review(
    claude_bin: &Path,
    model: &str,
    input: &Input<'_>,
) -> Result<(Review, CoachUsage)> {
    if !input.turns.iter().any(|t| t.speaker == Speaker::Partner) {
        bail!("nothing to judge: the partner never spoke");
    }
    let v = run_claude(
        claude_bin,
        model,
        "medium",
        &system_prompt(),
        &schema(),
        &build_prompt(input),
        JUDGE_TIMEOUT,
    )
    .await?;
    if v["is_error"].as_bool().unwrap_or(false) || v["subtype"] != "success" {
        bail!(
            "the judge could not finish: {}",
            v["result"].as_str().unwrap_or("unknown error")
        );
    }
    let review: Review = serde_json::from_value(v["structured_output"].clone())
        .context("judge review did not match the schema")?;
    Ok((review, parse_usage(&v)))
}

/// The judge's input for a played scene: the transcript, with the system prompt and each partner
/// line's note from the scene's trace. None if the trace has no system prompt (older scenes).
pub fn input_from_trace(session: &Session, trace: &str) -> Option<(String, Vec<Turn>)> {
    let mut system = None;
    let mut notes = std::collections::HashMap::new();
    for e in trace
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        match e["type"].as_str() {
            Some("scene") => system = e["system_prompt"].as_str().map(str::to_string),
            Some("partner_turn") => {
                if let (Some(n), Some(note)) = (e["partner_line"].as_u64(), e["note"].as_str()) {
                    notes.insert(n as usize, note.to_string()); // a retried turn: the latest note
                }
            }
            _ => {}
        }
    }
    let mut n = 0;
    let turns = session
        .transcript
        .iter()
        .map(|l| Turn {
            speaker: l.speaker,
            text: l.text.clone(),
            note: (l.speaker == Speaker::Partner)
                .then(|| {
                    n += 1;
                    notes.get(&n).cloned()
                })
                .flatten(),
        })
        .collect();
    Some((system?, turns))
}

/// One review, as appended to insights/reviews.jsonl.
#[derive(Debug, Serialize, Deserialize)]
pub struct Record {
    pub at: chrono::DateTime<chrono::Local>,
    /// "scene" (played by the user) or "drill".
    pub source: String,
    /// The session id, or the drill's file stem and scene number.
    pub id: String,
    pub game_id: String,
    pub brain: String,
    pub character: String,
    pub judge_model: String,
    pub partner_lines: usize,
    pub listened: Option<f64>,
    pub hijacked: usize,
    pub broke_character: usize,
    pub review: Review,
}

/// How many played scenes (not drills) have been reviewed so far.
pub fn scene_reviews(insights_dir: &Path) -> usize {
    std::fs::read_to_string(insights_dir.join("reviews.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["source"] == "scene")
        .count()
}

pub fn append(insights_dir: &Path, record: &Record) -> Result<()> {
    std::fs::create_dir_all(insights_dir)?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(insights_dir.join("reviews.jsonl"))?;
    writeln!(f, "{}", serde_json::to_string(record)?)?;
    Ok(())
}

pub fn record(
    source: &str,
    id: &str,
    game: &Game,
    brain: &str,
    character: &str,
    judge_model: &str,
    review: Review,
) -> Record {
    Record {
        at: chrono::Local::now(),
        source: source.into(),
        id: id.into(),
        game_id: game.id.clone(),
        brain: brain.into(),
        character: character.into(),
        judge_model: judge_model.into(),
        partner_lines: review.lines.len(),
        listened: review.listened(),
        hijacked: review.count(|l| l.hijacked),
        broke_character: review.count(|l| l.broke_character),
        review,
    }
}

/// Reviews a played scene from its session and trace, and appends the review to the insights.
pub async fn judge_session(
    claude_bin: &Path,
    model: &str,
    store: &crate::store::Store,
    games: &[std::sync::Arc<Game>],
    insights_dir: &Path,
    id: &str,
) -> Result<Record> {
    let session = store.load(id)?;
    let game = games
        .iter()
        .find(|g| g.id == session.game_id)
        .with_context(|| format!("no game {:?}", session.game_id))?;
    let trace = std::fs::read_to_string(store.trace_path(id))
        .with_context(|| format!("no trace for {id}"))?;
    let (system, turns) =
        input_from_trace(&session, &trace).context("the trace has no system prompt")?;
    let input = Input {
        game,
        suggestion: &session.suggestion,
        system_prompt: &system,
        turns,
    };
    let (review, usage) = review(claude_bin, model, &input).await?;
    let character = session
        .partner
        .character
        .clone()
        .unwrap_or_else(|| game.character.clone());
    let brain = session.brain.clone().unwrap_or_else(|| "local".into());
    let rec = record("scene", id, game, &brain, &character, model, review);
    append(insights_dir, &rec)?;
    tracing::info!(
        "judge: {id} ({}) listened {:.0}%, {} issues, {} tokens in {} ms",
        game.id,
        rec.listened.unwrap_or_default() * 100.0,
        rec.review.issues.len(),
        usage.total_tokens(),
        usage.duration_ms
    );
    Ok(rec)
}

/// `improv-coach judge [session-id ...] [--last N] [--model M]`: reviews played scenes (by default
/// the most recent one) and prints the result. Reviews are appended to insights/reviews.jsonl.
pub async fn run_cli(root: &Path, args: &[String]) -> Result<()> {
    let mut ids: Vec<String> = Vec::new();
    let mut last = 0usize;
    let mut model = crate::judge_model();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--last" => last = it.next().context("--last N")?.parse()?,
            "--model" => model = it.next().context("--model M")?.clone(),
            s if s.starts_with("--") => bail!("unknown option {s}"),
            s => ids.push(s.to_string()),
        }
    }
    let appdata = crate::appdata_dir();
    let store = crate::store::Store::new(appdata.join("sessions"))?;
    if ids.is_empty() {
        ids = store
            .list()?
            .into_iter()
            .filter(|s| store.trace_path(&s.id).exists())
            .take(last.max(1))
            .map(|s| s.id)
            .collect();
    }
    let games: Vec<_> = crate::games::load_all(&root.join("games"))?
        .into_iter()
        .map(std::sync::Arc::new)
        .collect();
    let claude = crate::claude_bin();
    for id in ids {
        match judge_session(
            &claude,
            &model,
            &store,
            &games,
            &appdata.join("insights"),
            &id,
        )
        .await
        {
            Ok(rec) => print!("{}", describe(&rec)),
            Err(e) => println!("{id}: {e:#}\n"),
        }
    }
    Ok(())
}

/// A review as readable text.
pub fn describe(rec: &Record) -> String {
    let mut out = format!(
        "== {} {} ({}, {}): listened {:.0}% over {} partner lines, {} hijacked, {} out of character\n",
        rec.id,
        rec.game_id,
        rec.brain,
        rec.character,
        rec.listened.unwrap_or_default() * 100.0,
        rec.partner_lines,
        rec.hijacked,
        rec.broke_character
    );
    for l in &rec.review.lines {
        out.push_str(&format!(
            "  line {}: listened {:?}{}{} [{:?}] {}\n",
            l.n,
            l.listened,
            if l.hijacked { ", hijacked" } else { "" },
            if l.broke_character {
                ", out of character"
            } else {
                ""
            },
            l.cause,
            l.why
        ));
    }
    for i in &rec.review.issues {
        out.push_str(&format!(
            "  ISSUE {} (lines {:?}, {:?}) -> {}: {}\n",
            i.issue, i.lines, i.cause, i.target, i.fix
        ));
    }
    out.push_str(&format!("  {}\n\n", rec.review.summary));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize, listened: Verdict) -> LineReview {
        LineReview {
            n,
            listened,
            heard: String::new(),
            added: true,
            hijacked: false,
            broke_character: false,
            cause: Cause::None,
            why: String::new(),
        }
    }

    #[test]
    fn listened_score_counts_partly_as_half() {
        let r = Review {
            lines: vec![
                line(1, Verdict::Yes),
                line(2, Verdict::Partly),
                line(3, Verdict::No),
                line(4, Verdict::Yes),
            ],
            issues: vec![],
            summary: String::new(),
        };
        assert_eq!(r.listened(), Some(0.625));
        let empty = Review {
            lines: vec![],
            issues: vec![],
            summary: String::new(),
        };
        assert_eq!(empty.listened(), None);
    }

    #[test]
    fn schema_causes_match_the_enum() {
        for c in CAUSES {
            let parsed: Cause = serde_json::from_value(json!(c)).unwrap();
            assert_eq!(serde_json::to_value(parsed).unwrap(), json!(c));
        }
    }

    #[test]
    fn trace_notes_attach_to_partner_lines_and_retries_keep_the_latest() {
        let game = crate::games::tests::game("first-line-last-line");
        let mut s = Session::new(&game.id, &game.name, "cascaded", "x", 500);
        for (who, text) in [
            (Speaker::Player, "Watch your step."),
            (Speaker::Partner, "That's quicksand."),
            (Speaker::Player, "Hold on!"),
            (Speaker::Partner, "Grab the rope."),
        ] {
            s.transcript.push(crate::store::Line {
                speaker: who,
                text: text.into(),
                at_ms: 0,
                interrupted: false,
                broke_rule: None,
            });
        }
        let trace = [
            json!({"type": "scene", "system_prompt": "SYSTEM"}),
            json!({"type": "partner_turn", "partner_line": 1, "note": "(first)"}),
            json!({"type": "partner_turn", "partner_line": 2, "note": "(cancelled)"}),
            json!({"type": "partner_turn", "partner_line": 2, "note": "(second)"}),
        ]
        .map(|v| v.to_string())
        .join("\n");
        let (system, turns) = input_from_trace(&s, &trace).unwrap();
        assert_eq!(system, "SYSTEM");
        let notes: Vec<_> = turns.iter().map(|t| t.note.as_deref()).collect();
        assert_eq!(notes, [None, Some("(first)"), None, Some("(second)")]);
        let prompt = build_prompt(&Input {
            game: &game,
            suggestion: "x",
            system_prompt: &system,
            turns,
        });
        assert!(
            prompt
                .contains("[note before partner line 2: (second)]\nPartner line 2: Grab the rope.")
        );
        assert!(input_from_trace(&s, "").is_none());
    }
}
