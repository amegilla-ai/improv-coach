//! `improv-coach replay <session>[:points] ... [--partners local,haiku,sonnet,opus]
//!  [--funny both|on|off]`
//!
//! For chosen points in real saved scenes, asks each partner brain (with and without the "what
//! makes it funny" section) for the line it would say there: the same scene so far, the same note,
//! so the replies can be compared side by side. Results go to
//! ~/AI/AppData/improv-coach/drills/<stamp>-replay.jsonl, one JSON line per reply. The Claude
//! brains are billed per token; the summary shows each one's tokens, cost and reply time.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::json;

use crate::characters::{self, CharacterBook};
use crate::games;
use crate::llm::{self, Tokens};
use crate::rules::{self, LineRule, TurnContext};
use crate::scene::{HISTORY_LINES, Services, build_messages_with};
use crate::store::{Speaker, Store};
use crate::text::{leading_direction, strip_brackets};

/// Opus always thinks, so a call can take a while.
const TIMEOUT: Duration = Duration::from_secs(90);

struct Opts {
    /// (session id, number of points)
    sessions: Vec<(String, usize)>,
    partners: Vec<String>,
    /// The funny section off, on, or both.
    funny: Vec<bool>,
}

fn parse(args: &[String]) -> Result<Opts> {
    let mut o = Opts {
        sessions: Vec::new(),
        partners: ["local", "haiku", "sonnet", "opus"]
            .map(String::from)
            .to_vec(),
        funny: vec![false, true],
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--partners" => {
                o.partners = it
                    .next()
                    .context("--partners a,b,c")?
                    .split(',')
                    .map(String::from)
                    .collect()
            }
            "--funny" => {
                o.funny = match it.next().context("--funny both|on|off")?.as_str() {
                    "both" => vec![false, true],
                    "on" => vec![true],
                    "off" => vec![false],
                    other => bail!("--funny both|on|off, not {other:?}"),
                }
            }
            s if s.starts_with("--") => bail!("unknown option {s}"),
            s => {
                let (id, n) = s.split_once(':').unwrap_or((s, "1"));
                o.sessions
                    .push((id.to_string(), n.parse().context("points")?));
            }
        }
    }
    if o.sessions.is_empty() {
        bail!("replay <session-id>[:points] ... (session ids are in History)");
    }
    Ok(o)
}

/// `n` positions spread over `len` items (the middle one for n = 1).
fn spread(len: usize, n: usize) -> Vec<usize> {
    if n == 0 || len == 0 {
        return Vec::new();
    }
    if n >= len {
        return (0..len).collect();
    }
    if n == 1 {
        return vec![len / 2];
    }
    (0..n)
        .map(|k| (k * (len - 1) + (n - 1) / 2) / (n - 1))
        .collect()
}

pub async fn run(root: &Path, svc: Services, args: &[String]) -> Result<()> {
    let opts = parse(args)?;
    let appdata = crate::appdata_dir();
    let store = Store::new(appdata.join("sessions"))?;
    let all_games = games::load_all(&root.join("games"))?;
    let book = CharacterBook::load(characters::builtin_dir(), appdata.join("characters"))?;
    let options = llm::brain_options(&svc.llm_url, &svc.llm_model);
    let mut brains = Vec::new();
    for id in &opts.partners {
        brains.push(options.iter().find(|b| b.id == id).with_context(|| {
            format!("no partner brain {id:?} (Claude brains need CLAUDE_PARTNER_API_KEY in .env)")
        })?);
    }
    let out_dir = appdata.join("drills");
    std::fs::create_dir_all(&out_dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H-%M-%S");
    let path = out_dir.join(format!("{stamp}-replay.jsonl"));
    let mut out = std::fs::File::create(&path)?;

    // per brain: (times in ms, tokens, failures)
    let mut stats: BTreeMap<String, (Vec<u64>, Tokens, usize)> = BTreeMap::new();
    for (sid, n) in &opts.sessions {
        let session = store.load(sid)?;
        let game = all_games
            .iter()
            .find(|g| g.id == session.game_id)
            .with_context(|| format!("game {} no longer exists", session.game_id))?;
        let char_id = session
            .partner
            .character
            .clone()
            .unwrap_or_else(|| game.character.clone());
        let character = book
            .get(&char_id)
            .with_context(|| format!("no character {char_id:?}"))?;
        let t = &session.transcript;
        let player_lines: Vec<usize> = (0..t.len())
            .filter(|&i| t[i].speaker == Speaker::Player)
            .collect();
        // not the very first line: with nothing yet to build on, replies tell little
        let pool = if player_lines.len() > 2 {
            &player_lines[1..]
        } else {
            &player_lines[..]
        };
        for (pi, &k) in spread(pool.len(), *n).iter().enumerate() {
            let i = pool[k];
            let slice = &t[..=i];
            let before = &t[..i];
            let partner_line_no = before
                .iter()
                .filter(|l| l.speaker == Speaker::Partner)
                .count()
                + 1;
            let spoken_before = before.iter().filter(|l| l.speaker != Speaker::Host).count();
            let last_host = slice.iter().rposition(|l| l.speaker == Speaker::Host);
            let last_partner = slice.iter().rposition(|l| l.speaker == Speaker::Partner);
            let has_cues = !game.cues.is_empty() && last_host.is_some();
            let story = || {
                slice
                    .iter()
                    .filter(|l| l.speaker != Speaker::Host)
                    .flat_map(|l| l.text.split_whitespace())
                    .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
                    .filter(|w| !w.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let letter = game
                .uses_letters()
                .then(|| games::alphabet_letter(spoken_before + 1));
            let ctx = TurnContext {
                player_broke: t[i].broke_rule.is_some(),
                letter,
                story: if game.one_word() {
                    story()
                } else {
                    String::new()
                },
                player_line: Some(t[i].text.clone()),
                cue: has_cues
                    .then(|| last_host.map(|h| (game.cue_label.clone(), t[h].text.clone())))
                    .flatten(),
                cue_is_new: has_cues && last_host > last_partner,
                clue: (!game.clues.is_empty())
                    .then(|| game.clues[(pi * 7 + 3) % game.clues.len()].clone()),
            };
            let tail: Vec<_> = slice[slice.len().saturating_sub(3)..]
                .iter()
                .map(|l| json!({"speaker": l.speaker, "text": l.text}))
                .collect();
            println!(
                "{} ({}) point {}: after the player line {:?}",
                session.id,
                game.id,
                pi + 1,
                t[i].text
            );
            for &funny in &opts.funny {
                games::set_funny(funny);
                let system = games::partner_system_prompt(game, &session.suggestion, character);
                for opt in &brains {
                    // lean mode (Claude brains): the game's [[lean]] moves, the whole scene
                    let lean = opt.brain.lean();
                    let mv = game.move_for_mode(partner_line_no, lean);
                    let note = rules::note(game, &mv, &ctx);
                    let rule = LineRule::for_move(&mv, letter);
                    let history = build_messages_with(
                        &system,
                        game.current_take(slice),
                        &game.cue_label,
                        (!lean).then_some(HISTORY_LINES),
                    );
                    let started = Instant::now();
                    let result = tokio::time::timeout(TIMEOUT, async {
                        if rule.is_empty() {
                            let msgs = rules::with_note(&history, &note, rules::PLACEMENT);
                            let (raw, used) = opt.brain.complete(&svc.http, &msgs).await?;
                            let (direction, line) = leading_direction(&raw);
                            anyhow::Ok((direction, strip_brackets(line), used, None))
                        } else {
                            let r = rules::checked_reply(
                                &svc,
                                &opt.brain,
                                &history,
                                &note,
                                &rule,
                                rules::PLACEMENT,
                                TIMEOUT,
                                !lean,
                            )
                            .await?;
                            anyhow::Ok((r.direction, r.text, r.tokens, Some(r.outcome)))
                        }
                    })
                    .await;
                    let ms = started.elapsed().as_millis() as u64;
                    let entry = stats.entry(opt.id.to_string()).or_default();
                    let record = match result {
                        Ok(Ok((direction, text, used, outcome))) => {
                            entry.0.push(ms);
                            entry.1 += used;
                            json!({"text": text, "direction": direction, "tokens": used,
                                   "outcome": outcome})
                        }
                        Ok(Err(e)) => {
                            entry.2 += 1;
                            json!({"error": format!("{e:#}")})
                        }
                        Err(_) => {
                            entry.2 += 1;
                            json!({"error": "timed out"})
                        }
                    };
                    let mut line = json!({
                        "session": session.id, "game": game.id, "point": pi + 1,
                        "partner_line_no": partner_line_no, "context": tail,
                        "player_line": t[i].text, "note": note,
                        "brain": opt.id, "funny": funny, "ms": ms,
                    });
                    line.as_object_mut()
                        .expect("object")
                        .extend(record.as_object().expect("object").clone());
                    writeln!(out, "{line}")?;
                }
            }
        }
    }
    games::set_funny(true);

    println!("\nTimes and cost per brain:");
    for opt in &brains {
        if let Some((times, tokens, failed)) = stats.get(opt.id) {
            let mut sorted = times.clone();
            sorted.sort_unstable();
            let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0);
            let max = sorted.last().copied().unwrap_or(0);
            let cost = opt
                .brain
                .cost_usd(*tokens)
                .map(|c| format!(", about ${c:.4}"))
                .unwrap_or_default();
            println!(
                "  {:7} {} replies, median {median} ms, max {max} ms, {} tokens in / {} out{cost}{}",
                opt.id,
                sorted.len(),
                tokens.input,
                tokens.output,
                if *failed > 0 {
                    format!(", {failed} FAILED")
                } else {
                    String::new()
                }
            );
        }
    }
    println!("Replies: {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_spread_over_the_player_lines() {
        assert_eq!(spread(11, 3), vec![0, 5, 10]);
        assert_eq!(spread(5, 1), vec![2]);
        assert_eq!(spread(3, 5), vec![0, 1, 2]);
        assert_eq!(spread(4, 2), vec![0, 3]);
        assert!(spread(0, 2).is_empty());
    }

    #[test]
    fn arguments_name_sessions_and_choices() {
        let a = |s: &[&str]| parse(&s.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        let o = a(&[
            "2026-10-19T20-03-59:2",
            "x",
            "--partners",
            "local,haiku",
            "--funny",
            "on",
        ])
        .unwrap();
        assert_eq!(
            o.sessions,
            vec![("2026-10-19T20-03-59".into(), 2), ("x".into(), 1)]
        );
        assert_eq!(o.partners, ["local", "haiku"]);
        assert_eq!(o.funny, vec![true]);
        assert!(a(&[]).is_err());
        assert!(a(&["x", "--funny", "maybe"]).is_err());
    }
}
