//! `improv-coach drill [game ...] [--lines N] [--placement append|separate|system]`
//!
//! Plays each game against the real partner prompts, with the local LLM standing in for the
//! player, and reports how well the partner keeps the game's rules early and late in a scene:
//! check pass rates, caught player rule breaks (from the game's `[drill] breaks`) and signs of
//! contamination. Transcripts go to ~/AI/AppData/improv-coach/drills/. Needs llama-server only.

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::characters::Character;
use crate::games::{self, Check, Game};
use crate::judge;
use crate::llm::{self, Message};
use crate::rules::{self, LineRule, Outcome, Placement, TurnContext};
use crate::scene::{HISTORY_LINES, Services, build_messages_with};
use crate::store::{Line, Speaker};
use crate::text::leading_direction;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Every this many player lines (from the third), a scripted rule break replaces the player.
const BREAK_EVERY: usize = 4;
/// A cue is called after every this many partner lines.
const CUE_EVERY: usize = 3;
/// Partner-line ranges reported separately, to show drift.
const EARLY: std::ops::RangeInclusive<usize> = 1..=5;
const LATE_FROM: usize = 15;

struct Opts {
    games: Vec<String>,
    lines: usize,
    placement: Placement,
    /// Who writes the partner's lines: a brain id ("local", "haiku").
    partner: String,
    /// Play every game with this character instead of the game's default.
    character: Option<String>,
    /// Have the judge (judge.rs) review every drill scene with this model: a "listened" score.
    judge: Option<String>,
}

fn parse(args: &[String]) -> Result<Opts> {
    let mut o = Opts {
        games: Vec::new(),
        lines: 20,
        placement: rules::PLACEMENT,
        partner: "local".into(),
        character: None,
        judge: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--lines" => o.lines = it.next().context("--lines N")?.parse()?,
            "--placement" => o.placement = it.next().context("--placement P")?.parse()?,
            "--partner" => {
                o.partner = it
                    .next()
                    .context("--partner local|haiku|sonnet|opus")?
                    .clone()
            }
            "--no-funny" => games::set_funny(false),
            "--character" => o.character = Some(it.next().context("--character id")?.clone()),
            "--judge" => o.judge = Some(crate::judge_model()),
            "--answer" => match it.next().map(String::as_str) {
                Some("feeling") => rules::set_answer_with_feeling(true),
                Some("detail") => rules::set_answer_with_feeling(false),
                _ => bail!("--answer detail|feeling"),
            },
            s if s.starts_with("--") => bail!("unknown option {s}"),
            s => o.games.push(s.to_string()),
        }
    }
    Ok(o)
}

/// One partner line and what the drill noticed about it.
struct PartnerLine {
    n: usize,
    checked: bool,
    outcome: Option<Outcome>,
    first_error: Option<String>,
    flags: Vec<&'static str>,
    ms: u64,
}

#[derive(Default)]
struct PlayerStats {
    injected: usize,
    injected_caught: usize,
    other: usize,
    other_flagged: usize,
}

pub async fn run(root: &Path, svc: Services, args: &[String]) -> Result<()> {
    let opts = parse(args)?;
    let brain = llm::brain_options(&svc.llm_url, &svc.llm_model)
        .into_iter()
        .find(|b| b.id == opts.partner)
        .with_context(|| {
            format!(
                "no partner brain {:?} (haiku needs CLAUDE_PARTNER_API_KEY in .env)",
                opts.partner
            )
        })?
        .brain;
    let characters = crate::characters::load_dir(&crate::characters::builtin_dir(), true)?;
    let mut all = games::load_all(&root.join("games"))?;
    if !opts.games.is_empty() {
        all.retain(|g| opts.games.contains(&g.id));
        if all.is_empty() {
            bail!("no game called {:?}", opts.games);
        }
    }
    let out_dir = crate::appdata_dir().join("drills");
    std::fs::create_dir_all(&out_dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H-%M-%S");
    let mut summary = format!(
        "Drill {stamp}: {} partner lines per game, partner brain {}, note placement {:?}, history {HISTORY_LINES} lines\n\n",
        opts.lines, opts.partner, opts.placement
    );
    print!("{summary}");
    for game in &all {
        let character_id = opts.character.as_deref().unwrap_or(&game.character);
        let character = characters
            .iter()
            .find(|c| c.id == character_id)
            .with_context(|| format!("no character {character_id:?}"))?;
        let (mut report, transcript, scenes) =
            drill_game(&svc, &brain, game, character, &opts).await?;
        if let Some(model) = &opts.judge {
            report.push_str(
                &judge_scenes(game, character, &opts, model, &stamp.to_string(), scenes).await,
            );
        }
        print!("{report}");
        summary.push_str(&report);
        std::fs::write(
            out_dir.join(format!("{stamp}-{}.md", game.id)),
            format!("{report}\n{transcript}"),
        )?;
    }
    std::fs::write(out_dir.join(format!("{stamp}-summary.md")), &summary)?;
    println!("Transcripts: {}", out_dir.display());
    Ok(())
}

async fn drill_game(
    svc: &Services,
    brain: &llm::Brain,
    game: &Game,
    character: &Character,
    opts: &Opts,
) -> Result<(String, String, Vec<DrillScene>)> {
    let mut scenes: Vec<DrillScene> = Vec::new();
    let mut results: Vec<PartnerLine> = Vec::new();
    let mut tokens = llm::Tokens::default();
    let mut player = PlayerStats::default();
    let mut text = String::new();
    let backstory = backstory_words(character);
    let mut scene_no = 0;
    while results.len() < opts.lines {
        let suggestion = &game.suggestions[scene_no % game.suggestions.len()];
        scene_no += 1;
        writeln!(text, "## Scene {scene_no}: {suggestion}\n")?;
        let system = games::partner_system_prompt(game, suggestion, character);
        let mut notes: Vec<String> = Vec::new();
        let mut transcript: Vec<Line> = Vec::new();
        let mut cue: Option<String> = None;
        let (mut cues_called, mut cues_seen, mut cue_idx) = (0usize, 0usize, 0usize);
        let mut clue_idx = scene_no * 7;
        let last_line = game
            .end_on_last_line
            .then(|| games::last_line(suggestion))
            .flatten();
        let mut partner_lines: Vec<String> = Vec::new();
        let mut player_lines = 0usize;
        let max = game.max_lines.unwrap_or(usize::MAX);
        let mut partner_turn = game.partner_starts;
        let mut last_broke = false;
        while spoken(&transcript) < max && results.len() < opts.lines {
            let index = spoken(&transcript);
            if !partner_turn {
                player_lines += 1;
                let letter = game.uses_letters().then(|| games::alphabet_letter(index));
                let inject = !game.drill.breaks.is_empty()
                    && player_lines >= 3
                    && (player_lines - 3).is_multiple_of(BREAK_EVERY);
                let line = if inject {
                    game.drill.breaks[(player_lines / BREAK_EVERY) % game.drill.breaks.len()]
                        .clone()
                } else {
                    simulated_player(svc, game, suggestion, &transcript, letter).await?
                };
                let broke = (player_lines >= game.player.from_line)
                    .then(|| LineRule::for_player(game, letter).player_break(&line))
                    .flatten();
                if inject {
                    player.injected += 1;
                    player.injected_caught += broke.is_some() as usize;
                } else {
                    player.other += 1;
                    player.other_flagged += broke.is_some() as usize;
                }
                last_broke = broke.is_some();
                let mark = match (&broke, inject) {
                    (Some(why), true) => format!("  <- scripted break, caught: {why}"),
                    (None, true) => "  <- scripted break, MISSED".into(),
                    (Some(why), false) => format!("  <- flagged: {why}"),
                    (None, false) => String::new(),
                };
                writeln!(text, "**USER:** {line}{mark}\n")?;
                let said_last = last_line
                    .as_deref()
                    .is_some_and(|l| games::says_line(&line, l))
                    || game
                        .end_phrase
                        .as_deref()
                        .is_some_and(|p| games::ends_with_phrase(&line, p));
                transcript.push(line_of(Speaker::Player, line, broke));
                if said_last {
                    writeln!(text, "*The user said the last line: scene over.*\n")?;
                    break;
                }
                partner_turn = true;
                continue;
            }

            // the partner's turn
            let n = partner_lines.len() + 1;
            if !game.cues.is_empty() && n > 1 && (n - 1).is_multiple_of(CUE_EVERY) {
                cue_idx += 1;
                let c = game.cues[cue_idx % game.cues.len()].clone();
                writeln!(text, "*HOST: {} is now {c}*\n", game.cue_label)?;
                transcript.push(line_of(Speaker::Host, c.clone(), None));
                cue = Some(c);
                cues_called += 1;
            }
            let letter = game.uses_letters().then(|| games::alphabet_letter(index));
            let mv = game.move_for_mode(n, brain.lean());
            let ctx = TurnContext {
                player_broke: last_broke,
                letter,
                story: story(&transcript),
                player_line: transcript
                    .iter()
                    .rev()
                    .find(|l| l.speaker != Speaker::Host)
                    .filter(|l| l.speaker == Speaker::Player)
                    .map(|l| l.text.clone()),
                cue: cue.clone().map(|c| (game.cue_label.clone(), c)),
                cue_is_new: cues_called != cues_seen,
                clue: (!game.clues.is_empty()).then(|| {
                    clue_idx += 1;
                    game.clues[clue_idx % game.clues.len()].clone()
                }),
            };
            cues_seen = cues_called;
            let note = rules::note(game, &mv, &ctx);
            let rule = LineRule::for_move(&mv, letter);
            let history = build_messages_with(
                &system,
                game.current_take(&transcript),
                &game.cue_label,
                (!brain.lean()).then_some(HISTORY_LINES),
            );
            let t = Instant::now();
            let (raw, outcome, first_error) = if rule.is_empty() {
                let msgs = rules::with_note(&history, &note, opts.placement);
                let (raw, used) =
                    tokio::time::timeout(TIMEOUT, brain.complete(&svc.http, &msgs)).await??;
                tokens += used;
                (raw, None, None)
            } else {
                let r = rules::checked_reply(
                    svc,
                    brain,
                    &history,
                    &note,
                    &rule,
                    opts.placement,
                    TIMEOUT,
                    !brain.lean(),
                )
                .await?;
                tokens += r.tokens;
                (r.with_direction(), Some(r.outcome), r.first_error)
            };
            let ms = t.elapsed().as_millis() as u64;
            let (direction, said) = leading_direction(&raw);
            let spoken_text = crate::text::strip_brackets(said);
            let flags = contamination(
                direction.is_some(),
                said,
                &spoken_text,
                &partner_lines,
                &backstory,
            );
            writeln!(text, "> note: {note}\n")?;
            notes.push(note.clone());
            let mut marks = Vec::new();
            if let Some(o) = outcome {
                marks.push(format!("{o:?}").to_lowercase());
            }
            if let Some(e) = &first_error {
                marks.push(format!("first try: {e}"));
            }
            marks.extend(flags.iter().map(|f| f.to_string()));
            let marks = if marks.is_empty() {
                String::new()
            } else {
                format!("  <- {}", marks.join("; "))
            };
            writeln!(text, "**PARTNER {n}:** {raw}{marks}  ({ms} ms)\n")?;
            partner_lines.push(spoken_text.clone());
            transcript.push(line_of(Speaker::Partner, spoken_text, None));
            results.push(PartnerLine {
                n,
                checked: !rule.is_empty(),
                outcome,
                first_error,
                flags,
                ms,
            });
            partner_turn = false;
        }
        scenes.push(DrillScene {
            suggestion: suggestion.clone(),
            system,
            transcript,
            notes,
        });
    }
    let mut report = report(game, character, &results, &player);
    if let Some(usd) = brain.cost_usd(tokens) {
        report.insert_str(
            report.len() - 1,
            &format!(
                "  Claude tokens: {} in, {} out, about ${usd:.4}\n",
                tokens.input, tokens.output
            ),
        );
    }
    Ok((report, text, scenes))
}

/// One drill scene, kept for the judge.
struct DrillScene {
    suggestion: String,
    system: String,
    transcript: Vec<Line>,
    /// The note before each partner line, in order.
    notes: Vec<String>,
}

/// Reviews a game's drill scenes with the judge (in parallel) and returns the report lines.
async fn judge_scenes(
    game: &Game,
    character: &Character,
    opts: &Opts,
    model: &str,
    stamp: &str,
    scenes: Vec<DrillScene>,
) -> String {
    let claude = crate::claude_bin();
    let reviews = futures_util::future::join_all(scenes.iter().map(|sc| {
        let mut notes = sc.notes.iter();
        let turns = sc
            .transcript
            .iter()
            .map(|l| judge::Turn {
                speaker: l.speaker,
                text: l.text.clone(),
                note: (l.speaker == Speaker::Partner)
                    .then(|| notes.next().cloned())
                    .flatten(),
            })
            .collect();
        let claude = claude.clone();
        async move {
            let input = judge::Input {
                game,
                suggestion: &sc.suggestion,
                system_prompt: &sc.system,
                turns,
            };
            judge::review(&claude, model, &input).await
        }
    }))
    .await;
    let insights = crate::appdata_dir().join("insights");
    let (mut lines, mut points, mut hijacked, mut broke, mut failed) = (0usize, 0.0, 0, 0, 0);
    let mut issues: Vec<String> = Vec::new();
    for (i, r) in reviews.into_iter().enumerate() {
        match r {
            Ok((review, _usage)) => {
                let rec = judge::record(
                    "drill",
                    &format!("{stamp}-{}-{}", game.id, i + 1),
                    game,
                    &opts.partner,
                    &character.id,
                    model,
                    review,
                );
                lines += rec.partner_lines;
                points += rec.listened.unwrap_or_default() * rec.partner_lines as f64;
                hijacked += rec.hijacked;
                broke += rec.broke_character;
                issues.extend(rec.review.issues.iter().map(|x| x.issue.clone()));
                if let Err(e) = judge::append(&insights, &rec) {
                    tracing::warn!("could not save the review: {e:#}");
                }
            }
            Err(e) => {
                failed += 1;
                tracing::warn!("judge failed on a {} scene: {e:#}", game.id);
            }
        }
    }
    let mut out = if lines == 0 {
        "  judge: no reviews\n".to_string()
    } else {
        format!(
            "  judge ({model}): listened {:.0}% of {lines} partner lines, {hijacked} hijacked, {broke} out of character{}\n",
            100.0 * points / lines as f64,
            if failed > 0 {
                format!(", {failed} scenes not reviewed")
            } else {
                String::new()
            }
        )
    };
    for issue in issues {
        writeln!(out, "    issue: {issue}").ok();
    }
    out
}

fn line_of(speaker: Speaker, text: String, broke_rule: Option<String>) -> Line {
    Line {
        speaker,
        text,
        at_ms: 0,
        interrupted: false,
        broke_rule,
    }
}

fn spoken(t: &[Line]) -> usize {
    t.iter().filter(|l| l.speaker != Speaker::Host).count()
}

fn story(t: &[Line]) -> String {
    t.iter()
        .filter(|l| l.speaker != Speaker::Host)
        .flat_map(|l| l.text.split_whitespace())
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The local LLM playing the human: a plausible, mostly rule-keeping student.
async fn simulated_player(
    svc: &Services,
    game: &Game,
    suggestion: &str,
    transcript: &[Line],
    letter: Option<char>,
) -> Result<String> {
    let mut system = format!(
        "You are an improv student playing the short-form game \"{}\" out loud with a scene \
         partner. How to play: {}\nSuggestion: {suggestion}\n",
        game.name, game.how_to_play
    );
    system.push_str(if game.one_word() {
        "Reply with exactly one word: the next word of the story."
    } else {
        "Reply with your spoken line only: one or two short sentences, no stage directions."
    });
    // the transcript from the player's side: the partner is the "user" here
    let mut msgs = vec![Message::system(system)];
    let recent = &transcript[transcript.len().saturating_sub(HISTORY_LINES)..];
    if recent.first().is_none_or(|l| l.speaker == Speaker::Player) {
        msgs.push(Message::user("(Begin the scene.)"));
    }
    for l in recent {
        let m = match l.speaker {
            Speaker::Player => Message::assistant(l.text.clone()),
            Speaker::Partner => Message::user(l.text.clone()),
            Speaker::Host => {
                Message::user(format!("(Host: the {} is now {}.)", game.cue_label, l.text))
            }
        };
        crate::scene::push_merged(&mut msgs, m);
    }
    let mut hint = Vec::new();
    if let Some(l) = letter {
        hint.push(format!("Start your line with a word beginning with {l}."));
    }
    if let Some(words) = &game.player.starts_with {
        hint.push(format!("Start your line with \"{words}\"."));
    }
    if game.player.check == Some(Check::Question) {
        hint.push("Your line is a question.".into());
    }
    if !hint.is_empty() {
        crate::scene::push_merged(&mut msgs, Message::user(format!("({})", hint.join(" "))));
    }
    let raw = tokio::time::timeout(
        TIMEOUT,
        llm::complete(&svc.http, &svc.llm_url, &svc.llm_model, &msgs, 60, 0.9),
    )
    .await??;
    let text = crate::text::split_direction(&raw).1;
    Ok(if game.one_word() {
        games::first_word(&text).unwrap_or(text)
    } else {
        text
    })
}

/// Distinctive words of the backstory (long ones), to spot it taking over the scene.
fn backstory_words(c: &Character) -> Vec<String> {
    let mut w: Vec<String> = c
        .backstory
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| w.len() >= 6)
        .map(str::to_lowercase)
        .collect();
    w.sort();
    w.dedup();
    w
}

/// Words that only belong in instructions, not in a scene.
const RULE_WORDS: &[&str] = &[
    "the letter",
    "alphabet",
    "question mark",
    "the rule",
    "the game",
    "the user",
    "next line",
    "my line",
    "your line",
    "one word",
];

fn contamination(
    has_direction: bool,
    raw_rest: &str,
    spoken: &str,
    earlier: &[String],
    backstory: &[String],
) -> Vec<&'static str> {
    let mut flags = Vec::new();
    let lower = spoken.to_lowercase();
    if !has_direction {
        flags.push("no direction");
    }
    if raw_rest.contains(['[', '*']) {
        flags.push("stage direction");
    }
    if RULE_WORDS.iter().any(|w| lower.contains(w)) {
        flags.push("rule words");
    }
    let opening = |s: &str| {
        s.split_whitespace()
            .take(4)
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    if spoken.split_whitespace().count() >= 4
        && earlier
            .iter()
            .any(|e| e.eq_ignore_ascii_case(spoken) || opening(e) == opening(spoken))
    {
        flags.push("repeats itself");
    }
    if backstory.iter().any(|w| lower.contains(w.as_str())) {
        flags.push("backstory");
    }
    if spoken.split_whitespace().count() > 25 {
        flags.push("long");
    }
    flags
}

fn report(game: &Game, c: &Character, r: &[PartnerLine], p: &PlayerStats) -> String {
    let mut s = format!("{} ({}), {} partner lines\n", game.name, c.name, r.len());
    let checked: Vec<&PartnerLine> = r.iter().filter(|l| l.checked).collect();
    if !checked.is_empty() {
        let count = |o: Outcome| checked.iter().filter(|l| l.outcome == Some(o)).count();
        let first = |pred: &dyn Fn(usize) -> bool| {
            let lines: Vec<_> = checked.iter().filter(|l| pred(l.n)).collect();
            let ok = lines
                .iter()
                .filter(|l| l.outcome == Some(Outcome::Passed))
                .count();
            format!("{ok}/{}", lines.len())
        };
        let _ = writeln!(
            s,
            "  check: right first time {}/{}, after retry +{}, repaired {}, still broken {} \
             | first time, lines 1-5: {}, lines {LATE_FROM}+: {}",
            count(Outcome::Passed),
            checked.len(),
            count(Outcome::Retried),
            count(Outcome::Repaired),
            count(Outcome::Failed),
            first(&|n| EARLY.contains(&n)),
            first(&|n| n >= LATE_FROM),
        );
        let mut errors: Vec<&str> = checked
            .iter()
            .filter_map(|l| l.first_error.as_deref())
            .collect();
        errors.sort();
        errors.dedup();
        for e in errors {
            let _ = writeln!(s, "    first-try failure: {e}");
        }
    }
    if p.injected > 0 {
        let _ = writeln!(
            s,
            "  player rule: caught {}/{} scripted breaks; flagged {} of {} simulated lines",
            p.injected_caught, p.injected, p.other_flagged, p.other
        );
    }
    let mut flags: Vec<(&str, usize, usize)> = Vec::new();
    for l in r {
        for f in &l.flags {
            match flags.iter_mut().find(|(n, _, _)| n == f) {
                Some(e) => {
                    e.1 += 1;
                    e.2 += (l.n >= LATE_FROM) as usize;
                }
                None => flags.push((f, 1, (l.n >= LATE_FROM) as usize)),
            }
        }
    }
    if flags.is_empty() {
        let _ = writeln!(s, "  flags: none");
    } else {
        let list: Vec<String> = flags
            .iter()
            .map(|(f, n, late)| format!("{f} {n} ({late} late)"))
            .collect();
        let _ = writeln!(s, "  flags: {}", list.join(", "));
    }
    let mut ms: Vec<u64> = r.iter().map(|l| l.ms).collect();
    ms.sort();
    if let (Some(mid), Some(max)) = (ms.get(ms.len() / 2), ms.last()) {
        let _ = writeln!(s, "  reply time: median {mid} ms, max {max} ms");
    }
    s.push('\n');
    s
}
