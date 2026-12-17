//! Post-scene coaching through the Claude Code CLI (`claude -p`), so it runs on the user's
//! existing Claude subscription login instead of separately billed API usage.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::games::{self, Game};
use crate::store::{Session, Speaker};

/// How many earlier sessions' notes the coach sees, so feedback builds on itself.
const HISTORY_SESSIONS: usize = 5;
const COACH_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Yes,
    Partly,
    No,
}

/// One of the coach's checks, with the player's own line as evidence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub verdict: Verdict,
    pub quote: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checks {
    /// Accepted the offer, or blocked it?
    pub accepted: Check,
    /// Added something, or only reacted?
    pub added: Check,
    pub specific: Check,
    /// Stayed playful rather than trying to be clever?
    pub playful: Check,
    /// Built on something specific the partner just said? (Reports before 2026-11-03 lack the
    /// last three checks.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listened: Option<Check>,
    /// Gave the partner something, rather than a question that leaves them the work?
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gave: Option<Check>,
    /// Committed to a feeling and a relationship, not just the plot?
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed: Option<Check>,
}

/// The game's own skill (its `coach_focus`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Focus {
    pub verdict: Verdict,
    pub quote: String,
    pub why: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MomentKind {
    Worked,
    Missed,
    Dropped,
}

/// A key moment: the player's line, what it did, and a stronger line they could have said.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Moment {
    pub kind: MomentKind,
    pub quote: String,
    pub note: String,
    pub stronger: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NextGame {
    /// A game id (games/<id>.toml).
    pub game: String,
    pub why: String,
}

/// Where the next round of a drill should go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NextLevel {
    Increase,
    Repeat,
    Decrease,
}

/// A missed opportunity: the user's line and what it could have done.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Missed {
    pub quote: String,
    pub note: String,
}

/// The coach's assessment of a Skillz Drillz drill, scored on the drill's objective only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillAssessment {
    /// The target skill, e.g. "idea_generation".
    pub skill: String,
    /// 1 not demonstrated, 2 emerging, 3 inconsistent, 4 consistent, 5 strong and independent.
    /// For drills rated per rep, counted by code from the reps (see `score_from_reps`).
    #[serde(default)]
    pub score: u8,
    /// The user's exact words that the score rests on.
    pub evidence: String,
    pub missed: Missed,
    pub recommendation: String,
    pub next: NextLevel,
    /// Drills rated per rep: one row per card, or per partner opener, the user had a line for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reps: Vec<Rep>,
}

/// One rep of a drill rated per rep: a secret card, or a partner opener.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rep {
    /// The card, or the partner's opener.
    pub card: String,
    /// The user's line for it.
    pub line: String,
    /// Whether the line got it right (yes or no; reports before 2026-11-04 may say partly).
    pub landed: Verdict,
    /// Whether the user said the card outright instead of showing it.
    pub named: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoachReport {
    pub checks: Checks,
    /// One thing that worked (quotes a line).
    pub worked: String,
    /// One thing to try next time.
    pub try_next: String,
    // The detail section ("More from the coach"); absent in reports made before 2026-10-19.
    #[serde(default)]
    pub focus: Option<Focus>,
    #[serde(default)]
    pub moments: Vec<Moment>,
    /// Was it clear who and where, did the scene find its game, heighten or drift.
    #[serde(default)]
    pub shape: Option<String>,
    /// Compared with recent sessions.
    #[serde(default)]
    pub progress: Option<String>,
    #[serde(default)]
    pub next_game: Option<NextGame>,
    /// Only for drills (games with `[skill]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<DrillAssessment>,
}

impl CoachReport {
    pub fn feedback_words(&self) -> usize {
        self.worked.split_whitespace().count() + self.try_next.split_whitespace().count()
    }
}

fn report_schema(game_ids: &[&str], drill: bool, reps: bool) -> Value {
    let obj = |props: Value, required: &[&str]| json!({"type": "object", "properties": props, "required": required, "additionalProperties": false});
    let check = obj(
        json!({"verdict": {"type": "string", "enum": ["yes", "partly", "no"]}, "quote": {"type": "string"}}),
        &["verdict", "quote"],
    );
    let focus = obj(
        json!({"verdict": {"type": "string", "enum": ["yes", "partly", "no"]},
               "quote": {"type": "string"}, "why": {"type": "string"}}),
        &["verdict", "quote", "why"],
    );
    let moment = obj(
        json!({"kind": {"type": "string", "enum": ["worked", "missed", "dropped"]},
               "quote": {"type": "string"}, "note": {"type": "string"},
               "stronger": {"type": "string"}}),
        &["kind", "quote", "note", "stronger"],
    );
    let next_game = obj(
        json!({"game": {"type": "string", "enum": game_ids}, "why": {"type": "string"}}),
        &["game", "why"],
    );
    let mut props = json!({
            "checks": obj(
                json!({"accepted": check, "added": check, "specific": check, "playful": check,
                       "listened": check, "gave": check, "committed": check}),
                &["accepted", "added", "specific", "playful", "listened", "gave", "committed"]),
            "worked": {"type": "string"},
            "try_next": {"type": "string"},
            "focus": focus,
            "moments": {"type": "array", "items": moment},
            "shape": {"type": "string"},
            "progress": {"type": "string"},
            "next_game": next_game,
    });
    let mut required = vec![
        "checks",
        "worked",
        "try_next",
        "focus",
        "moments",
        "shape",
        "progress",
        "next_game",
    ];
    if drill {
        props["drill"] = obj(
            json!({
                "skill": {"type": "string"},
                "score": {"type": "integer", "enum": [1, 2, 3, 4, 5]},
                "evidence": {"type": "string"},
                "missed": obj(json!({"quote": {"type": "string"}, "note": {"type": "string"}}),
                              &["quote", "note"]),
                "recommendation": {"type": "string"},
                "next": {"type": "string", "enum": ["increase", "repeat", "decrease"]},
            }),
            &[
                "skill",
                "score",
                "evidence",
                "missed",
                "recommendation",
                "next",
            ],
        );
        if reps {
            props["drill"]["properties"]["reps"] = json!({"type": "array", "items": obj(
                json!({
                    "card": {"type": "string"},
                    "line": {"type": "string"},
                    "landed": {"type": "string", "enum": ["yes", "no"]},
                    "named": {"type": "boolean"},
                }),
                &["card", "line", "landed", "named"],
            )});
            // the score is counted by code from the reps
            props["drill"]["properties"]
                .as_object_mut()
                .expect("properties is an object")
                .remove("score");
            let req = props["drill"]["required"]
                .as_array_mut()
                .expect("required is a list");
            req.retain(|r| r != "score");
            req.push(json!("reps"));
        }
        required.push("drill");
    }
    obj(props, &required)
}

/// The coach's rules (edit prompts/coach-rules.md, not code), plus how the report is delivered.
const COACH_RULES: &str = include_str!("../prompts/coach-rules.md");

fn system_prompt() -> String {
    format!(
        "{COACH_RULES}\nYou are giving feedback after one scene. The transcript comes from speech \
         recognition, so ignore small transcription errors and filler words. Coach the user only, \
         never the partner.\n\nFill in the report:\n\
         - checks: for each of the seven checks in rule 5, a verdict (yes, partly or no) and the user's exact \
         words that show it.\n\
         - worked: the one thing that worked, quoting their line.\n\
         - try_next: the one thing to try next time.\n\
         worked + try_next together stay under 80 words, written the way you would say them.\n\
         Then the detail section (rules 9-12):\n\
         - focus: the game's own skill: verdict, the user's line, and why in one sentence.\n\
         - moments: two or three key moments (kind worked, missed or dropped; at least one \
         missed): the user's exact line, what it did or missed in one sentence, and a stronger \
         line they could have said, as the bare line without quotation marks (for a moment that \
         worked, a line that pushes it further).\n\
         - shape: two or three sentences on the scene's shape.\n\
         - progress: one or two sentences against their recent sessions (say so if there are \
         none yet).\n\
         - next_game: the game to play next and why."
    )
}

pub fn build_prompt(
    game: &Game,
    session: &Session,
    history: &[Session],
    all_games: &[&Game],
) -> String {
    let mut p = format!(
        "Game: {} - {}\nHow to play: {}\nSuggestion: {}\n\nTranscript:\n",
        game.name, game.description, game.how_to_play, session.suggestion
    );
    for line in &session.transcript {
        let who = match line.speaker {
            Speaker::Player => "USER",
            Speaker::Partner => "PARTNER",
            Speaker::Host => "HOST CUE",
        };
        let cut = if line.interrupted {
            " [interrupted by the user]"
        } else {
            ""
        };
        let broke = match &line.broke_rule {
            Some(why) => format!(" [broke the game's rule: {why}]"),
            None => String::new(),
        };
        p.push_str(&format!("{who}: {}{cut}{broke}\n", line.text));
    }
    p.push_str(&format!(
        "\nGame focus (the skill this game trains): {}\n",
        game.coach_focus.trim()
    ));
    p.push_str(&format!(
        "Counted by code: {}.\n",
        crate::stats::scene_stats(session).for_coach()
    ));
    if let Some(skill) = &game.skill {
        let target = serde_json::to_value(skill.target).unwrap_or_default();
        let scale = if skill.rubric.is_empty() {
            "1 not demonstrated, 2 emerging, 3 demonstrated inconsistently, 4 consistently, 5 \
             strongly and independently"
                .to_string()
        } else {
            skill
                .rubric
                .iter()
                .enumerate()
                .map(|(i, r)| format!("{} {}", i + 1, r.trim()))
                .collect::<Vec<_>>()
                .join("; ")
        };
        p.push_str(&format!(
            "\nThis is a Skillz Drillz drill, not an ordinary game.\nTarget skill: {}\nObjective: {}\n\
             Difficulty level: {} of 5\n\
             Also fill in drill: the target skill; a score from 1 to 5 against the objective only \
             ({scale}), never for being funny or entertaining; the user's exact \
             words the score rests on; one missed opportunity, quoting the user's line and saying \
             what it could have done; one actionable recommendation; and next: increase, repeat or \
             decrease the difficulty.\n",
            target.as_str().unwrap_or_default(),
            skill.objective.trim(),
            skill.level
        ));
    }
    if !session.cards.is_empty() {
        let what = game.card.as_deref().map_or("thing", games::card_word);
        p.push_str(&format!(
            "\nSecret cards: before each of the user's lines the screen showed the user a card \
             with a {what} (the partner never saw it), to get across without naming it. In order, \
             card 1 before the user's first line:\n"
        ));
        for (i, c) in session.cards.iter().enumerate() {
            p.push_str(&format!("{}. {c}\n", i + 1));
        }
        p.push_str(&format!(
            "Cards after the user's last line were never used. Each card is a separate scene. \
             Fill in drill.reps with one row per card the user had a line for: the card, the \
             user's line, landed (would someone hearing only that line know the {what}? yes or \
             no: yes only if it is clear, not a guess; the partner's reply, if any, shows what it \
             understood) and named (did the user say the card outright instead of showing it?). \
             The score is the number of rows that landed without naming it, counted by code.\n"
        ));
    }
    if game.skill.as_ref().is_some_and(|s| s.reps) && session.cards.is_empty() {
        p.push_str(
            "\nReps: each of the partner's lines is the opener of a separate scene (after the \
             first, it starts \"New scene\"), and the user's next line replies to it. Fill in \
             drill.reps with one row per opener the user replied to: card (the partner's opener, \
             without \"New scene\"), line (the user's reply), landed (does the reply on its own \
             do what the objective asks? yes or no: yes only if it is clear, not a guess) and \
             named (did the user announce it outright instead of showing it?). The score is the \
             number of rows that landed without naming it, counted by code.\n",
        );
    }
    let earlier: Vec<&Session> = history
        .iter()
        .filter(|s| s.coach.is_some())
        .take(HISTORY_SESSIONS)
        .collect();
    if !earlier.is_empty() {
        p.push_str("\nTheir recent sessions, newest first (mention a note only if this scene shows progress or the same habit):\n");
        for s in earlier {
            let r = s.coach.as_ref().expect("filtered");
            let c = &r.checks;
            let v = |x: &Check| format!("{:?}", x.verdict).to_lowercase();
            let newer = [("listened", &c.listened), ("gave", &c.gave), ("committed", &c.committed)]
                .iter()
                .filter_map(|(k, x)| x.as_ref().map(|x| format!(", {k} {}", v(x))))
                .collect::<String>();
            p.push_str(&format!(
                "- {} ({}): accepted {}, added {}, specific {}, playful {}{newer}. Told to try: {}\n",
                s.game_name,
                s.started_at.format("%-d %b"),
                v(&c.accepted),
                v(&c.added),
                v(&c.specific),
                v(&c.playful),
                r.try_next
            ));
        }
    }
    if !all_games.is_empty() {
        p.push_str("\nGames they can play next (id: what it trains):\n");
        for g in all_games {
            p.push_str(&format!("- {}: {}\n", g.id, g.coach_focus.trim()));
        }
    }
    p
}

/// One scene as a Markdown file to paste into any AI chat for judging (so friends can be judged
/// on their own AI account, not the user's Claude plan): the coach's rules and the scene, the same
/// as the in-app coach sees them, minus the player's history, asking for a readable report
/// instead of the app's JSON.
/// What was played, for a judge who has never seen the app: the format, what the player was
/// practising, and what is out of scope (a drill's short scenes are not a failure to build).
fn judging_scope(game: &Game) -> String {
    let mut p = format!("**Game:** {}. {}\n\n", game.name, game.description.trim());
    if let Some(skill) = &game.skill {
        let step = skill
            .step
            .as_deref()
            .map_or(String::new(), |s| format!(" ({s})"));
        p.push_str(&format!(
            "**Type:** a drill, level {} of 5{step}: quick repetitions of one skill, not a full \
             scene.\n\n**What the player was practising:** {}\n\n",
            skill.level,
            skill.objective.trim()
        ));
    } else {
        p.push_str(&format!(
            "**Type:** one continuous improvised scene, up to {} minutes.\n\n\
             **What the game trains:** {}\n\n",
            game.minutes,
            game.coach_focus.trim()
        ));
    }
    let format = if let Some(cat) = &game.card {
        let what = games::card_word(cat);
        format!(
            "a set of separate two-line scenes. Before each one the player was shown a secret \
             {what} (the cards are listed under the transcript) that the partner never saw. The \
             player spoke first, with one line meant to get the {what} across without naming it; \
             the partner, not knowing the card, answered once inside that scene; then a new card \
             started a new, unrelated scene. Judge each of the player's lines on its own."
        )
    } else if game.partner_starts && game.suggestion_is_opener() {
        "a set of separate one-line scenes. The partner said an opening line that deliberately \
         gave nothing away; the player replied; the partner did not answer but said \"New scene\" \
         and gave the next, unrelated opener. Judge each of the player's replies on its own."
            .to_string()
    } else if game.partner_starts {
        "the partner spoke first, then the two took turns.".to_string()
    } else {
        "the player spoke first, then the two took turns.".to_string()
    };
    p.push_str(&format!("**Format:** {format}\n\n"));
    p.push_str(&format!(
        "**How it was explained to the player:** {}\n\n",
        game.how_to_play.trim()
    ));
    if !game.cues.is_empty() {
        p.push_str(&format!(
            "**Host cues:** lines marked HOST CUE are prompts the app called out during the scene \
             ({}); the player was meant to follow them.\n\n",
            game.cue_label
        ));
    }
    let mut out = String::from(
        "**Out of scope:** the partner is an AI and is not being judged. The lines come from \
         speech recognition, so ignore small transcription errors and filler words.",
    );
    if game.skill.is_some() {
        out.push_str(
            " The scenes are short on purpose: do not mark the player down for not building a \
             story or an ending. Where one of the checks does not fit this format (such as \
             accepting an offer when the player starts every scene), say so in a few words \
             instead of forcing a verdict.",
        );
    }
    p.push_str(&out);
    p.push('\n');
    p
}

pub fn export_for_judging(game: &Game, session: &Session) -> String {
    let scene = build_prompt(game, session, &[], &[])
        // the in-app wording names fields of the JSON report
        .replace("Also fill in drill:", "Also give a drill assessment:")
        .replace(
            "Fill in drill.reps with one row per",
            "Give a table with one row per",
        );
    let drill = if game.skill.is_some() {
        "\n## Drill assessment\nThe drill assessment asked for at the end of the scene below \
         (with the card table, if there were secret cards).\n"
    } else {
        ""
    };
    format!(
        "# {name}: judge this improv scene\n\n\
         *Played {when} in Improv Coach. Paste this whole file into any AI chat (Claude, ChatGPT, \
         Gemini...) and send it: it holds the instructions and the scene.*\n\n\
         ---\n\n\
         ## What was played\n\n{scope}\n\
         ---\n\n\
         Judge the scene at the end of this message by these rules.\n\n\
         {rules}\n\
         Coach the user (the player) only, never the partner. You have no earlier sessions and \
         no list of games, so skip the comparison and the game pick in rule 12.\n\n\
         Write your report under these headings, quoting the user's exact words:\n\n\
         ## Checks\nFor each of accepted, added, specific, playful, listened, gave and committed (rule \
         5's checks, in order): yes, partly or no, and the \
         line that shows it.\n\n\
         ## What worked\nOne thing, quoting their line.\n\n\
         ## Try next\nOne thing to try next time. What worked and Try next together stay under \
         80 words, written the way you would say them.\n\n\
         ## The game's skill\nyes, partly or no, their line, and why in one sentence.\n\n\
         ## Key moments\nTwo or three (worked, missed or dropped; at least one missed): their \
         line, what it did or missed in one sentence, and a stronger line they could have said.\n\n\
         ## Shape\nTwo or three sentences on the scene's shape.\n{drill}\n\
         ---\n\n\
         # The scene\n\n{scene}",
        name = game.name,
        when = session.started_at.format("%-d %b %Y"),
        rules = COACH_RULES.trim(),
        scope = judging_scope(game),
    )
}

/// Coaches one scene through the Claude Code CLI (see `run_claude`). Never uses `--bare`: that
/// mode ignores the subscription login and requires an API key.
pub async fn coach(
    claude_bin: &Path,
    model: &str,
    effort: &str,
    game: &Game,
    session: &Session,
    history: &[Session],
    all_games: &[&Game],
) -> Result<(CoachReport, CoachUsage)> {
    if !session
        .transcript
        .iter()
        .any(|l| l.speaker == Speaker::Player)
    {
        bail!("nothing to coach: the scene has no lines from you");
    }
    let schema = report_schema(
        &all_games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(),
        game.skill.is_some(),
        !session.cards.is_empty() || game.rated_per_rep(),
    );
    let prompt = build_prompt(game, session, history, all_games);
    let v = run_claude(
        claude_bin,
        model,
        effort,
        &system_prompt(),
        &schema,
        &prompt,
        COACH_TIMEOUT,
    )
    .await
    .map_err(|e| e.context("the coach could not run"))?;
    let mut report = parse_response(&v)?;
    score_from_reps(&mut report);
    Ok((report, parse_usage(&v)))
}

/// Coaches one scene with the local model (llama-server, free, on this machine): the same
/// prompt, rules and report schema as the Claude coach, with the schema enforced as a grammar.
pub async fn coach_local(
    svc: &crate::scene::Services,
    game: &Game,
    session: &Session,
    history: &[Session],
    all_games: &[&Game],
) -> Result<CoachReport> {
    let schema = report_schema(
        &all_games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(),
        game.skill.is_some(),
        !session.cards.is_empty() || game.rated_per_rep(),
    );
    let body = json!({
        "model": svc.llm_model,
        "messages": [
            {"role": "system", "content": system_prompt()},
            {"role": "user", "content": build_prompt(game, session, history, all_games)},
        ],
        "max_tokens": 4000,
        "temperature": 0.3,
        "chat_template_kwargs": {"enable_thinking": false},
        "response_format": {"type": "json_schema", "json_schema": {"name": "report", "schema": schema}},
    });
    let v: Value = svc
        .http
        .post(format!("{}/chat/completions", svc.llm_url))
        .json(&body)
        .timeout(COACH_TIMEOUT)
        .send()
        .await
        .context("local LLM server unreachable")?
        .error_for_status()?
        .json()
        .await?;
    let text = v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default();
    let mut report: CoachReport =
        serde_json::from_str(text).context("local coach report did not match the schema")?;
    score_from_reps(&mut report);
    Ok(report)
}

/// The reps that got it right: landed, and not named outright.
pub fn reps_right(reps: &[Rep]) -> usize {
    reps.iter()
        .filter(|r| r.landed == Verdict::Yes && !r.named)
        .count()
}

/// For drills rated per rep, the 1-5 score (kept for history) is counted from the reps: all
/// right 5, three quarters 4, half 3, a quarter 2, none 1.
fn score_from_reps(report: &mut CoachReport) {
    if let Some(d) = report.drill.as_mut().filter(|d| !d.reps.is_empty()) {
        let share = reps_right(&d.reps) as f64 / d.reps.len() as f64;
        d.score = 1 + (share * 4.0).round() as u8;
    }
}

/// Coaches saved sessions again through the Claude coach at a given model and effort, for timing
/// and comparing efforts: `improv-coach coach-try <model> <effort> <session-id>...`. Writes each
/// report to drills/coach-try/; saves nothing to the sessions. Uses the subscription allowance.
pub async fn try_cli(root: &Path, appdata: &Path, claude_bin: &Path, args: &[String]) -> Result<()> {
    let [model, effort, ids @ ..] = args else {
        bail!("usage: improv-coach coach-try <model> <effort> <session-id>...");
    };
    if ids.is_empty() {
        bail!("usage: improv-coach coach-try <model> <effort> <session-id>...");
    }
    let games = games::load_all(&root.join("games"))?;
    let all: Vec<&Game> = games.iter().collect();
    let store = crate::store::Store::new(appdata.join("sessions"))?;
    let out = appdata.join("drills").join("coach-try");
    std::fs::create_dir_all(&out)?;
    for id in ids {
        let session = store.load(id)?;
        let game = all
            .iter()
            .find(|g| g.id == session.game_id)
            .ok_or_else(|| anyhow::anyhow!("no game {}", session.game_id))?;
        let history: Vec<Session> = store
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|x| x.id < session.id)
            .collect();
        let t = std::time::Instant::now();
        let got = coach(claude_bin, model, effort, game, &session, &history, &all).await;
        let ms = t.elapsed().as_millis();
        let (report, usage) = match got {
            Ok((r, u)) => (Some(r), Some(u)),
            Err(e) => {
                println!("{id}: FAILED in {ms} ms: {e:#}");
                (None, None)
            }
        };
        let row = json!({
            "id": id, "game": session.game_id, "model": model, "effort": effort, "ms": ms,
            "usage": usage, "report": report, "stored": session.coach,
        });
        let path = out.join(format!("{id}-{model}-{effort}.json"));
        std::fs::write(&path, serde_json::to_vec_pretty(&row)?)?;
        if let Some(u) = usage {
            println!("{id}: {ms} ms, {} tokens -> {}", u.total_tokens(), path.display());
        }
    }
    Ok(())
}

/// Coaches saved sessions with the local model and writes each report next to the stored Claude
/// one, for comparing the two: `improv-coach coach-compare <session-id>...`. Saves nothing to
/// the sessions.
pub async fn compare_cli(
    root: &Path,
    appdata: &Path,
    svc: crate::scene::Services,
    ids: &[String],
) -> Result<()> {
    if ids.is_empty() {
        bail!("usage: improv-coach coach-compare <session-id>...");
    }
    let games = games::load_all(&root.join("games"))?;
    let all: Vec<&Game> = games.iter().collect();
    let store = crate::store::Store::new(appdata.join("sessions"))?;
    let out = appdata.join("drills").join("coach-compare");
    std::fs::create_dir_all(&out)?;
    for id in ids {
        let session = store.load(id)?;
        let game = all
            .iter()
            .find(|g| g.id == session.game_id)
            .ok_or_else(|| anyhow::anyhow!("no game {}", session.game_id))?;
        // the history the coach saw then: sessions before this one
        let history: Vec<Session> = store
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|x| x.id < session.id)
            .collect();
        let t = std::time::Instant::now();
        let local = coach_local(&svc, game, &session, &history, &all).await;
        let ms = t.elapsed().as_millis();
        let row = json!({
            "id": id,
            "game": session.game_id,
            "transcript": session.transcript.iter().map(|l| format!("{:?}: {}", l.speaker, l.text)).collect::<Vec<_>>(),
            "cards": session.cards,
            "claude": session.coach,
            "gemma": local.as_ref().map_err(|e| format!("{e:#}")),
            "gemma_ms": ms,
        });
        let path = out.join(format!("{id}.json"));
        std::fs::write(&path, serde_json::to_vec_pretty(&row)?)?;
        println!(
            "{id}: {} in {ms} ms -> {}",
            if local.is_ok() { "ok" } else { "FAILED" },
            path.display()
        );
    }
    Ok(())
}

/// One non-interactive Claude Code turn with structured output (`--json-schema`): no tools, no
/// saved session, an empty working directory and a clean environment. Returns the CLI's JSON
/// (`structured_output`, `modelUsage`...). Shared by the coach and the judge.
pub async fn run_claude(
    claude_bin: &Path,
    model: &str,
    effort: &str,
    system: &str,
    schema: &Value,
    prompt: &str,
    timeout: Duration,
) -> Result<Value> {
    // An empty working directory, so no project CLAUDE.md or settings are picked up.
    let workdir = std::env::temp_dir().join("improv-coach-claude");
    std::fs::create_dir_all(&workdir)?;
    let mut child = tokio::process::Command::new(claude_bin)
        .args([
            "-p",
            "--output-format",
            "json",
            "--tools",
            "",
            "--no-session-persistence",
        ])
        .args([
            "--model",
            model,
            "--effort",
            effort,
            "--system-prompt",
            system,
        ])
        .args(["--json-schema", &schema.to_string()])
        .current_dir(&workdir)
        // A clean environment: an API key would switch the CLI to separately billed API usage, and
        // variables inherited from whatever started the server (e.g. a Claude Code or VS Code
        // session: CLAUDE_CODE_SESSION_ID, CLAUDE_CODE_CHILD_SESSION...) made one run send ~31k
        // input tokens instead of ~2.5k. The login lives in ~/.claude, so HOME is enough.
        .env_clear()
        .envs(
            ["HOME", "PATH", "USER", "LANG", "XDG_RUNTIME_DIR"]
                .iter()
                .filter_map(|k| std::env::var_os(k).map(|v| (*k, v))),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("could not run Claude Code at {}", claude_bin.display()))?;
    let mut stdin = child.stdin.take().context("no stdin")?;
    stdin.write_all(prompt.as_bytes()).await?;
    drop(stdin);
    let out = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .with_context(|| format!("Claude Code took more than {} s", timeout.as_secs()))??;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() && stdout.trim().is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("Claude Code failed ({}): {}", out.status, err.trim());
    }
    serde_json::from_str(&stdout).context("Claude Code returned non-JSON")
}

fn parse_response(v: &Value) -> Result<CoachReport> {
    if v["is_error"].as_bool().unwrap_or(false) || v["subtype"] != "success" {
        bail!(
            "the coach could not finish: {}",
            v["result"].as_str().unwrap_or("unknown error")
        );
    }
    let report: CoachReport = serde_json::from_value(v["structured_output"].clone())
        .context("coach report did not match the schema")?;
    tracing::info!("coach feedback: {} words", report.feedback_words());
    Ok(report)
}

/// Tokens one coaching run used, per model, as reported by `claude -p --output-format json`.
/// On a Claude subscription nothing is billed per token: this counts against plan usage limits.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CoachUsage {
    pub models: Vec<ModelUsage>,
    pub duration_ms: u64,
    /// What the same tokens would cost on the paid API (not charged on a subscription).
    pub api_equivalent_usd: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelUsage {
    pub model: String,
    pub input_tokens: u64,
    pub cache_write_tokens: u64,
    pub cache_read_tokens: u64,
    pub output_tokens: u64,
    pub thinking_tokens: u64,
}

impl CoachUsage {
    pub fn total_tokens(&self) -> u64 {
        self.models
            .iter()
            .map(|m| m.input_tokens + m.cache_write_tokens + m.cache_read_tokens + m.output_tokens)
            .sum()
    }
}

pub fn parse_usage(v: &Value) -> CoachUsage {
    let n = |m: &Value, k: &str| m[k].as_u64().unwrap_or(0);
    let mut models: Vec<ModelUsage> = v["modelUsage"]
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(model, m)| ModelUsage {
                    model: model.clone(),
                    input_tokens: n(m, "inputTokens"),
                    cache_write_tokens: n(m, "cacheCreationInputTokens"),
                    cache_read_tokens: n(m, "cacheReadInputTokens"),
                    output_tokens: n(m, "outputTokens"),
                    thinking_tokens: n(m, "thinkingTokens"),
                })
                .collect()
        })
        .unwrap_or_default();
    models.sort_by(|a, b| a.model.cmp(&b.model));
    CoachUsage {
        models,
        duration_ms: v["duration_ms"].as_u64().unwrap_or(0),
        api_equivalent_usd: v["total_cost_usd"].as_f64().unwrap_or(0.0),
    }
}

#[cfg(test)]
mod rep_tests {
    use super::*;
    use crate::store::Line;

    fn rep(landed: Verdict, named: bool) -> Rep {
        Rep {
            card: "c".into(),
            line: "l".into(),
            landed,
            named,
        }
    }

    #[test]
    fn a_drill_rated_per_rep_is_scored_by_counting_the_right_ones() {
        let report = |reps: Vec<Rep>| CoachReport {
            drill: Some(DrillAssessment {
                skill: "initiation".into(),
                score: 0,
                evidence: String::new(),
                missed: Missed {
                    quote: String::new(),
                    note: String::new(),
                },
                recommendation: String::new(),
                next: NextLevel::Repeat,
                reps,
            }),
            ..serde_json::from_value(json!({"checks": {
                "accepted": {"verdict": "yes", "quote": "a"}, "added": {"verdict": "yes", "quote": "a"},
                "specific": {"verdict": "yes", "quote": "a"}, "playful": {"verdict": "yes", "quote": "a"}},
                "worked": "w", "try_next": "t"}))
            .unwrap()
        };
        let score = |reps| {
            let mut r = report(reps);
            score_from_reps(&mut r);
            r.drill.unwrap().score
        };
        let yes = || rep(Verdict::Yes, false);
        let no = || rep(Verdict::No, false);
        assert_eq!(score(vec![yes(), yes(), yes(), yes()]), 5);
        assert_eq!(score(vec![yes(), yes(), yes(), no()]), 4);
        assert_eq!(score(vec![yes(), yes(), no(), no()]), 3);
        assert_eq!(score(vec![no(), no(), no(), no()]), 1);
        // named outright is not right, even when it landed
        assert_eq!(reps_right(&[rep(Verdict::Yes, true), yes()]), 1);
    }

    #[test]
    fn partner_starts_drills_rate_each_reply_and_drop_the_one_to_five_score() {
        let games =
            games::load_all(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("games"))
                .unwrap();
        for id in ["who-are-we", "where-are-we", "what-are-we-doing", "who-card"] {
            let g = games.iter().find(|g| g.id == id).unwrap();
            assert!(g.rated_per_rep(), "{id}");
        }
        let plain = games.iter().find(|g| g.id == "character-intro").unwrap();
        assert!(!plain.rated_per_rep());
        let schema = report_schema(&["who-are-we"], true, true);
        let drill = &schema["properties"]["drill"];
        assert!(drill["properties"].get("score").is_none());
        assert!(!drill["required"].as_array().unwrap().contains(&json!("score")));
        assert_eq!(
            drill["properties"]["reps"]["items"]["properties"]["landed"]["enum"],
            json!(["yes", "no"])
        );
        let g = games.iter().find(|g| g.id == "who-are-we").unwrap();
        let mut s = Session::new(&g.id, &g.name, "cascaded", "Did you bring it?", 500);
        s.transcript.push(Line {
            speaker: Speaker::Player,
            text: "Of course, Mum.".into(),
            at_ms: 10,
            interrupted: false,
            broke_rule: None,
        });
        let p = build_prompt(g, &s, &[], &[g]);
        assert!(p.contains("one row per opener the user replied to"), "{p}");
        assert!(p.contains("counted by code"));
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    use crate::store::Line;

    #[test]
    fn the_judging_file_has_the_rules_and_scene_but_no_history_or_json_fields() {
        let games =
            games::load_all(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("games"))
                .unwrap();
        let game = games.iter().find(|g| g.id == "where-card").unwrap();
        let mut s = Session::new(&game.id, &game.name, "cascaded", "your secret cards", 500);
        s.cards = vec!["a bakery".into(), "a canal lock".into()];
        s.transcript.push(Line {
            speaker: Speaker::Player,
            text: "Mind the flour on the counter.".into(),
            at_ms: 10,
            interrupted: false,
            broke_rule: None,
        });
        let md = export_for_judging(game, &s);
        assert!(md.contains(COACH_RULES.trim()));
        assert!(md.contains("USER: Mind the flour on the counter."));
        assert!(md.contains("1. a bakery"));
        assert!(md.contains("## What was played"));
        assert!(md.contains("secret place"));
        assert!(md.contains("level 1 of 5"));
        assert!(md.contains("Give a table with one row per card"));
        assert!(!md.contains("drill.reps"));
        assert!(!md.contains("Their recent sessions"));
        assert!(md.is_ascii());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Line;

    #[test]
    fn parses_claude_code_structured_output() {
        // shape of `claude -p --output-format json --json-schema ...` (checked against CLI 2.1.301)
        let v = json!({
            "type": "result", "subtype": "success", "is_error": false,
            "result": "{...}",
            "structured_output": {
                "checks": {
                    "accepted": {"verdict": "yes", "quote": "Yes, the opera ones."},
                    "added": {"verdict": "partly", "quote": "but only the opera ones"},
                    "specific": {"verdict": "yes", "quote": "early 90s"},
                    "playful": {"verdict": "no", "quote": "I can't stand the rap ones."}
                },
                "worked": "Grabbing the marbles straight away kept it moving.",
                "try_next": "Swap 'but' for 'and'.",
                "focus": {"verdict": "partly", "quote": "but only the opera ones", "why": "Half a yes."},
                "moments": [{"kind": "missed", "quote": "I can't stand the rap ones.",
                             "note": "A block.", "stronger": "Yes, and the rap ones are upstairs."}],
                "shape": "Clear where, unclear who.",
                "progress": "First session.",
                "next_game": {"game": "i-know", "why": "Shared history."}
            }
        });
        let r = parse_response(&v).unwrap();
        assert_eq!(r.checks.added.verdict, Verdict::Partly);
        assert_eq!(r.feedback_words(), 12);
        assert_eq!(r.moments[0].kind, MomentKind::Missed);
        assert_eq!(r.next_game.unwrap().game, "i-know");
    }

    #[test]
    fn reports_from_before_the_detail_section_still_load() {
        let v = json!({"checks": {
            "accepted": {"verdict": "yes", "quote": "a"}, "added": {"verdict": "yes", "quote": "b"},
            "specific": {"verdict": "no", "quote": "c"}, "playful": {"verdict": "yes", "quote": "d"}},
            "worked": "w", "try_next": "t"});
        let r: CoachReport = serde_json::from_value(v).unwrap();
        assert!(r.focus.is_none() && r.moments.is_empty());
    }

    #[test]
    fn usage_is_read_per_model_from_claude_code_output() {
        let v = json!({"duration_ms": 1798, "total_cost_usd": 0.0129665, "modelUsage": {
            "claude-opus-5-5": {"inputTokens": 2, "outputTokens": 78, "cacheReadInputTokens": 0,
                                "cacheCreationInputTokens": 1409, "thinkingTokens": 0},
            "claude-haiku-5-5": {"inputTokens": 1180, "outputTokens": 17, "cacheReadInputTokens": 0,
                                 "cacheCreationInputTokens": 0, "thinkingTokens": 0}}});
        let u = parse_usage(&v);
        assert_eq!(u.models.len(), 2);
        assert_eq!(u.models[1].model, "claude-opus-5-5");
        assert_eq!(u.models[1].cache_write_tokens, 1409);
        assert_eq!(u.total_tokens(), 2 + 78 + 1409 + 1180 + 17);
        assert_eq!(u.duration_ms, 1798);
    }

    #[test]
    fn cli_errors_and_usage_limits_are_errors_not_reports() {
        let v = json!({"type": "result", "subtype": "success", "is_error": true,
                       "result": "Claude usage limit reached"});
        let e = parse_response(&v).unwrap_err().to_string();
        assert!(e.contains("usage limit"), "{e}");
        let v = json!({"type": "result", "subtype": "error_max_turns", "is_error": false});
        assert!(parse_response(&v).is_err());
    }

    #[test]
    fn prompt_has_transcript_and_rules_and_marks_interruptions() {
        let characters =
            crate::characters::load_dir(&crate::characters::builtin_dir(), true).unwrap();
        let game = crate::games::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("games/yes-and.toml"),
            &characters,
        )
        .unwrap();
        let mut s = Session::new("yes-and", "Yes, And", "cascaded", "a lighthouse", 500);
        s.transcript.push(Line {
            speaker: Speaker::Player,
            text: "The lamp is my mum.".into(),
            at_ms: 0,
            interrupted: false,
            broke_rule: Some("did not start with \"Yes, and\"".into()),
        });
        s.transcript.push(Line {
            speaker: Speaker::Partner,
            text: "Then she".into(),
            at_ms: 900,
            interrupted: true,
            broke_rule: None,
        });
        let p = build_prompt(&game, &s, &[], &[&game]);
        assert!(p.contains("Game focus (the skill this game trains): "));
        assert!(p.contains("Counted by code: 1 lines from the user"));
        assert!(p.contains("- yes-and: "), "the games to suggest next");
        assert!(
            report_schema(&["yes-and"], false, false)
                .to_string()
                .contains("\"enum\":[\"yes-and\"]")
        );
        assert!(
            !report_schema(&["yes-and"], false, false)
                .to_string()
                .contains("\"drill\"")
        );
        assert!(
            !p.contains("Skillz Drillz"),
            "an ordinary game is not scored as a drill"
        );
        assert!(p.contains(
            "USER: The lamp is my mum. [broke the game's rule: did not start with \"Yes, and\"]"
        ));
        assert!(p.contains("PARTNER: Then she [interrupted by the user]"));
        assert!(!p.contains("last sessions"));
        assert!(system_prompt().contains("Did they accept the offer or block it?"));
        assert!(system_prompt().contains("under 80 words"));
        assert!(system_prompt().contains("9. Judge the game's own skill"));
    }

    #[test]
    fn a_drill_asks_for_the_assessment_and_old_reports_still_load() {
        assert!(system_prompt().contains("Did they give, or ask?"));
        let schema = report_schema(&["yes-and"], false, false).to_string();
        assert!(schema.contains("\"gave\"") && schema.contains("\"committed\""));
        let game = crate::games::tests::game("first-second-third-idea");
        let mut s = Session::new(&game.id, &game.name, "cascaded", "a horse", 500);
        s.transcript.push(Line {
            speaker: Speaker::Player,
            text: "He's training it for the Grand National.".into(),
            at_ms: 0,
            interrupted: false,
            broke_rule: None,
        });
        let p = build_prompt(&game, &s, &[], &[&game]);
        assert!(p.contains("Target skill: idea_generation"), "{p}");
        assert!(p.contains("never for being funny"));
        assert!(p.contains("(1 not demonstrated, 2 emerging"), "the general scale");
        let heighten = crate::games::tests::game("heightening-game");
        let p = build_prompt(&heighten, &s, &[], &[&heighten]);
        assert!(p.contains("(1 no heightening: "), "the drill's own rubric: {p}");
        assert!(p.contains("; 5 a clear curve") && !p.contains("2 emerging"));
        let schema = report_schema(&[&game.id], true, false).to_string();
        assert!(schema.contains("\"drill\"") && schema.contains("\"increase\""));
        let v = json!({"checks": {
            "accepted": {"verdict": "yes", "quote": "a"}, "added": {"verdict": "yes", "quote": "a"},
            "specific": {"verdict": "yes", "quote": "a"}, "playful": {"verdict": "yes", "quote": "a"}},
            "worked": "w", "try_next": "t",
            "drill": {"skill": "idea_generation", "score": 3, "evidence": "e",
                      "missed": {"quote": "q", "note": "n"}, "recommendation": "r", "next": "repeat"}});
        let r: CoachReport = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(r.drill.unwrap().next, NextLevel::Repeat);
        let mut old = v;
        old.as_object_mut().unwrap().remove("drill");
        assert!(
            serde_json::from_value::<CoachReport>(old)
                .unwrap()
                .drill
                .is_none()
        );
    }
}
