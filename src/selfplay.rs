//! `improv-coach selfplay [--word W | --suggestion TEXT] [--game ID] [--a BRAIN] [--b BRAIN]
//!  [--char-a ID] [--char-b ID] [--lines N] [--scenes N] [--parallel N] [--funny on|off]`
//!
//! Two AI players play a scene against each other, in text, from a single word. By default the
//! game is Open Scene and each scene gets a random word (lighthouse, umbrella, vicar...). Each
//! player is a partner exactly as the app builds one (the same system prompt, per-turn notes, rule
//! checks and brain) with its own character; to each, the other is "the user". No microphone,
//! voice or browser. Scenes are printed and saved to ~/AI/AppData/improv-coach/selfplay/ as
//! Markdown and JSON.
//!
//! Other games work when both sides play alike (see SUPPORTED). The local brain needs an
//! OpenAI-compatible server (llama-server by default; set LLM_URL and LLM_MODEL to use another
//! such as vLLM); the Claude brains are billed per token (about $0.003 a scene per side).
//! `--parallel N` plays N scenes at once, which suits a batching server like vLLM.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures_util::future::join_all;
use serde_json::json;

use crate::characters::{self, Character, CharacterBook};
use crate::games::{self, Check, Game, Move};
use crate::llm::{self, BrainOption, Tokens};
use crate::rules::{self, LineRule, TurnContext};
use crate::scene::{HISTORY_LINES, Services, build_messages_with};
use crate::store::{Line, Speaker};
use crate::text::{leading_direction, strip_brackets};

const TIMEOUT: Duration = Duration::from_secs(90);
/// Games where both players follow the same rules, so each can play the partner's side.
const SUPPORTED: &[&str] = &[
    "open-scene",
    "yes-and",
    "questions-only",
    "i-know",
    "alphabet-scene",
    "word-at-a-time",
    "emotional-rollercoaster",
    "genre-switch",
];
/// A host cue is called after every this many lines (cue games).
const CUE_EVERY: usize = 4;
/// One-word suggestions, picked at random when none is given.
const WORDS: &[&str] = &[
    "lighthouse",
    "umbrella",
    "staircase",
    "pigeon",
    "wedding",
    "submarine",
    "teapot",
    "elevator",
    "scarecrow",
    "passport",
    "trombone",
    "wardrobe",
    "landlord",
    "fireworks",
    "dentist",
    "bicycle",
    "museum",
    "kettle",
    "bridge",
    "sandwich",
    "radiator",
    "helicopter",
    "mattress",
    "parrot",
    "lasagne",
    "telescope",
    "graveyard",
    "trampoline",
    "accountant",
    "snowman",
    "ferry",
    "chandelier",
    "cactus",
    "bakery",
    "hammock",
    "sausage",
    "marathon",
    "librarian",
    "volcano",
    "fridge",
    "tuba",
    "puddle",
    "costume",
    "moustache",
    "anchor",
    "carpet",
    "jigsaw",
    "bonfire",
    "vicar",
    "roundabout",
];

struct Opts {
    game: String,
    brains: [String; 2],
    chars: [Option<String>; 2],
    lines: usize,
    scenes: usize,
    parallel: usize,
    /// A fixed suggestion for every scene (otherwise a random word each).
    suggestion: Option<String>,
    funny: bool,
}

fn parse(args: &[String]) -> Result<Opts> {
    let mut o = Opts {
        game: "open-scene".into(),
        brains: ["local".into(), "local".into()],
        chars: [None, None],
        lines: 16,
        scenes: 1,
        parallel: 1,
        suggestion: None,
        funny: true,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |what: &str| {
            it.next()
                .cloned()
                .with_context(|| format!("{a} needs {what}"))
        };
        match a.as_str() {
            "--game" => o.game = val("a game id")?,
            "--a" => o.brains[0] = val("local|haiku|sonnet|opus")?,
            "--b" => o.brains[1] = val("local|haiku|sonnet|opus")?,
            "--char-a" => o.chars[0] = Some(val("a character id")?),
            "--char-b" => o.chars[1] = Some(val("a character id")?),
            "--lines" => o.lines = val("a number")?.parse()?,
            "--scenes" => o.scenes = val("a number")?.parse()?,
            "--parallel" => o.parallel = val("a number")?.parse()?,
            "--word" | "--suggestion" => o.suggestion = Some(val("the word or suggestion")?),
            "--funny" => o.funny = val("on|off")? != "off",
            other => bail!("unknown option {other}"),
        }
    }
    if o.lines < 2 || o.scenes == 0 || o.parallel == 0 {
        bail!("--lines must be at least 2, --scenes and --parallel at least 1");
    }
    Ok(o)
}

/// What the scene's opening line is asked to do when nobody has spoken (the player's side of a
/// game that the human opens): one-word games start a story, alphabet games start with A.
fn opener(game: &Game) -> Move {
    Move {
        say: if game.one_word() {
            "You start the story. Say its first word."
        } else {
            "You start the scene. Say your first line, inspired by the suggestion."
        }
        .into(),
        check: if game.one_word() {
            Some(Check::OneWord)
        } else if game.uses_letters() {
            Some(Check::Letter)
        } else {
            None
        },
        starts_with: None,
        lines: None,
        one_idea: true,
        answers_user: true,
    }
}

/// Removes a "Sue: " speaker label the model sometimes puts in front of its line.
fn strip_own_name(text: &str, name: &str) -> String {
    let label = format!("{name}:");
    match text.get(..label.len()) {
        Some(head) if head.eq_ignore_ascii_case(&label) => {
            text[label.len()..].trim_start().to_string()
        }
        _ => text.to_string(),
    }
}

/// One thing said in the scene.
struct Entry {
    /// 0 or 1 (which player), or None for the host calling a cue.
    who: Option<usize>,
    text: String,
    direction: Option<String>,
}

/// The scene as `agent` sees it: its own lines are the partner's, the other's are the player's.
fn view(entries: &[Entry], agent: usize) -> Vec<Line> {
    entries
        .iter()
        .map(|e| Line {
            speaker: match e.who {
                Some(w) if w == agent => Speaker::Partner,
                Some(_) => Speaker::Player,
                None => Speaker::Host,
            },
            text: e.text.clone(),
            at_ms: 0,
            interrupted: false,
            broke_rule: None,
        })
        .collect()
}

/// A finished scene.
struct Played {
    suggestion: String,
    entries: Vec<Entry>,
    tokens: [Tokens; 2],
    millis: [Vec<u64>; 2],
}

/// Plays one scene to the end.
async fn play(
    svc: &Services,
    game: &Game,
    people: &[&Character; 2],
    brains: &[&BrainOption; 2],
    suggestion: String,
    lines: usize,
    scene_no: usize,
) -> Result<Played> {
    // to each player the other is "the user": an improviser, not a human
    let systems: Vec<String> = people
        .iter()
        .map(|c| {
            games::partner_system_prompt(game, &suggestion, c)
                .replace("one human player", "another improviser")
                // the character's name is the improviser's, not a name inside the scene
                .replace(
                    &format!("You are {}.", c.name),
                    &format!(
                        "You are the improviser {}: that is you, not the person you play in the \
                         scene. Give the people in the scene their own names.",
                        c.name
                    ),
                )
        })
        .collect();
    let mut entries: Vec<Entry> = Vec::new();
    let mut own = [0usize; 2]; // each player's lines so far, for the game's moves
    let mut cues_called = 0usize;
    let mut cues_seen = [0usize; 2];
    let mut cue: Option<String> = None;
    let mut tokens = [Tokens::default(); 2];
    let mut millis = [Vec::<u64>::new(), Vec::<u64>::new()];
    for spoken in 0..lines {
        let who = spoken % 2;
        let other = 1 - who;
        if !game.cues.is_empty() && spoken > 0 && spoken % CUE_EVERY == 0 {
            let c = game.cues[(scene_no + cues_called) % game.cues.len()].clone();
            entries.push(Entry {
                who: None,
                text: c.clone(),
                direction: None,
            });
            cue = Some(c);
            cues_called += 1;
        }
        let brain = &brains[who].brain;
        let lean = brain.lean();
        let letter = game.uses_letters().then(|| games::alphabet_letter(spoken));
        // the human's side of a game they open has no partner move: use the opening instruction
        let opening = spoken == 0 && !game.partner_starts;
        let mv = if opening {
            opener(game)
        } else {
            game.move_for_mode(own[who] + 1, lean)
        };
        let ctx = TurnContext {
            player_broke: false,
            letter,
            story: if game.one_word() {
                entries
                    .iter()
                    .filter(|e| e.who.is_some())
                    .flat_map(|e| e.text.split_whitespace())
                    .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
                    .filter(|w| !w.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                String::new()
            },
            player_line: entries
                .iter()
                .rev()
                .find(|e| e.who == Some(other))
                .map(|e| e.text.clone()),
            cue: cue.clone().map(|c| (game.cue_label.clone(), c)),
            cue_is_new: cues_called != cues_seen[who],
            clue: None,
        };
        cues_seen[who] = cues_called;
        let note = rules::note(game, &mv, &ctx);
        let rule = LineRule::for_move(&mv, letter);
        let seen = view(&entries, who);
        let history = build_messages_with(
            &systems[who],
            game.current_take(&seen),
            &game.cue_label,
            (!lean).then_some(HISTORY_LINES),
        );
        let started = Instant::now();
        let (direction, text, used) = if rule.is_empty() {
            let msgs = rules::with_note(&history, &note, rules::PLACEMENT);
            let (raw, used) = tokio::time::timeout(TIMEOUT, brain.complete(&svc.http, &msgs))
                .await
                .context("the model took too long")??;
            let (direction, line) = leading_direction(&raw);
            (
                direction,
                strip_own_name(&strip_brackets(line), &people[who].name),
                used,
            )
        } else {
            let r = rules::checked_reply(
                svc,
                brain,
                &history,
                &note,
                &rule,
                rules::PLACEMENT,
                TIMEOUT,
                !lean,
            )
            .await?;
            (
                r.direction,
                strip_own_name(&r.text, &people[who].name),
                r.tokens,
            )
        };
        millis[who].push(started.elapsed().as_millis() as u64);
        tokens[who] += used;
        entries.push(Entry {
            who: Some(who),
            text,
            direction,
        });
        if !opening {
            own[who] += 1;
        }
    }
    Ok(Played {
        suggestion,
        entries,
        tokens,
        millis,
    })
}

pub async fn run(root: &Path, svc: Services, args: &[String]) -> Result<()> {
    let opts = parse(args)?;
    if !SUPPORTED.contains(&opts.game.as_str()) {
        bail!(
            "selfplay supports games where both sides play alike: {}",
            SUPPORTED.join(", ")
        );
    }
    let appdata = crate::appdata_dir();
    let all = games::load_all(&root.join("games"))?;
    let game = all
        .iter()
        .find(|g| g.id == opts.game)
        .with_context(|| format!("no game {:?}", opts.game))?;
    let book = CharacterBook::load(characters::builtin_dir(), appdata.join("characters"))?;
    // by default: the game's own character, and the next built-in one for the other side
    let ids: Vec<&str> = book.all().iter().map(|c| c.id.as_str()).collect();
    let first = ids.iter().position(|id| *id == game.character).unwrap_or(0);
    let defaults = [ids[first], ids[(first + 1) % ids.len()]];
    let options = llm::brain_options(&svc.llm_url, &svc.llm_model);
    let pick_brain = |id: &String| {
        options
            .iter()
            .find(|b| b.id == id.as_str())
            .with_context(|| {
                format!("no brain {id:?} (Claude brains need CLAUDE_PARTNER_API_KEY in .env)")
            })
    };
    let pick_person = |i: usize| {
        let cid = opts.chars[i].as_deref().unwrap_or(defaults[i]);
        book.get(cid)
            .with_context(|| format!("no character {cid:?}"))
    };
    let people = [pick_person(0)?, pick_person(1)?];
    let brains = [pick_brain(&opts.brains[0])?, pick_brain(&opts.brains[1])?];
    games::set_funny(opts.funny);
    let out_dir = appdata.join("selfplay");
    std::fs::create_dir_all(&out_dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H-%M-%S").to_string();
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos() as usize;

    let scene_numbers: Vec<usize> = (0..opts.scenes).collect();
    for batch in scene_numbers.chunks(opts.parallel) {
        let runs = batch.iter().map(|&n| {
            let suggestion = opts
                .suggestion
                .clone()
                .unwrap_or_else(|| WORDS[(seed + n * 7) % WORDS.len()].to_string());
            play(&svc, game, &people, &brains, suggestion, opts.lines, n)
        });
        for (n, result) in batch.iter().zip(join_all(runs).await) {
            let played = result.with_context(|| format!("scene {} failed", n + 1))?;
            println!(
                "\n=== {} | {} ({}) vs {} ({}) | suggestion: {}\n",
                game.name,
                people[0].name,
                brains[0].id,
                people[1].name,
                brains[1].id,
                played.suggestion
            );
            for e in &played.entries {
                match e.who {
                    Some(w) => println!(
                        "{} {}: {}{}",
                        if w == 0 { "A" } else { "B" },
                        people[w].name,
                        e.direction
                            .as_deref()
                            .map(|d| format!("[{d}] "))
                            .unwrap_or_default(),
                        e.text
                    ),
                    None => println!("   [host: the {} is now {}]", game.cue_label, e.text),
                }
            }
            save(&out_dir, &stamp, *n, game, &people, &brains, &played)?;
        }
    }
    games::set_funny(true);
    println!("\nsaved in {}", out_dir.display());
    Ok(())
}

fn save(
    dir: &Path,
    stamp: &str,
    scene_no: usize,
    game: &Game,
    people: &[&Character; 2],
    brains: &[&BrainOption; 2],
    played: &Played,
) -> Result<()> {
    let name = format!(
        "{stamp}-{}-{}-vs-{}-{}",
        game.id,
        brains[0].id,
        brains[1].id,
        scene_no + 1
    );
    let mut md = format!(
        "# {}: {} vs {}\n\nSuggestion: {}\n\n",
        game.name, people[0].name, people[1].name, played.suggestion
    );
    for i in 0..2 {
        let cost = brains[i]
            .brain
            .cost_usd(played.tokens[i])
            .map(|c| {
                format!(
                    ", {} tokens in / {} out, about ${c:.4}",
                    played.tokens[i].input, played.tokens[i].output
                )
            })
            .unwrap_or_default();
        let mut sorted = played.millis[i].clone();
        sorted.sort_unstable();
        md.push_str(&format!(
            "- {} = {} ({}), median reply {} ms{cost}\n",
            if i == 0 { "A" } else { "B" },
            people[i].name,
            brains[i].id,
            sorted.get(sorted.len() / 2).copied().unwrap_or(0)
        ));
    }
    md.push('\n');
    for e in &played.entries {
        match e.who {
            Some(w) => md.push_str(&format!(
                "**{} {}:** {}{}\n\n",
                if w == 0 { "A" } else { "B" },
                people[w].name,
                e.direction
                    .as_deref()
                    .map(|d| format!("*[{d}]* "))
                    .unwrap_or_default(),
                e.text
            )),
            None => md.push_str(&format!(
                "*(host: the {} is now {})*\n\n",
                game.cue_label, e.text
            )),
        }
    }
    std::fs::write(dir.join(format!("{name}.md")), md)?;
    let json = json!({
        "game": game.id, "suggestion": played.suggestion,
        "players": (0..2).map(|i| json!({"character": people[i].id, "brain": brains[i].id,
                                        "tokens": played.tokens[i], "reply_ms": played.millis[i]})).collect::<Vec<_>>(),
        "lines": played.entries.iter().map(|e| json!({
            "who": e.who.map(|w| if w == 0 { "A" } else { "B" }), "text": e.text, "direction": e.direction,
        })).collect::<Vec<_>>(),
    });
    std::fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec_pretty(&json)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn options_name_the_word_brains_and_size() {
        let o = parse(&args(&[
            "--word",
            "kettle",
            "--a",
            "haiku",
            "--lines",
            "8",
            "--parallel",
            "4",
            "--funny",
            "off",
        ]))
        .unwrap();
        assert_eq!(o.suggestion.as_deref(), Some("kettle"));
        assert_eq!(
            (o.game.as_str(), o.brains[0].as_str(), o.brains[1].as_str()),
            ("open-scene", "haiku", "local")
        );
        assert_eq!((o.lines, o.scenes, o.parallel, o.funny), (8, 1, 4, false));
        assert!(parse(&args(&["--lines", "1"])).is_err());
        assert!(parse(&args(&["--parallel", "0"])).is_err());
        assert!(parse(&args(&["--bogus"])).is_err());
    }

    #[test]
    fn every_supported_game_exists_and_has_an_opener_that_fits_its_rules() {
        let chars = characters::load_dir(&characters::builtin_dir(), true).unwrap();
        for id in SUPPORTED {
            let path =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("games/{id}.toml"));
            let g = games::load(&path, &chars).unwrap();
            let m = opener(&g);
            assert!(m.say.starts_with("You start"), "{id}");
            assert_eq!(m.check == Some(Check::OneWord), g.one_word(), "{id}");
            assert_eq!(
                m.check == Some(Check::Letter),
                g.uses_letters() && !g.one_word(),
                "{id}"
            );
        }
    }

    #[test]
    fn each_player_sees_its_own_lines_as_the_partners() {
        let e = vec![
            Entry {
                who: Some(0),
                text: "Hello.".into(),
                direction: None,
            },
            Entry {
                who: None,
                text: "panic".into(),
                direction: None,
            },
            Entry {
                who: Some(1),
                text: "Hi.".into(),
                direction: None,
            },
        ];
        let a: Vec<Speaker> = view(&e, 0).iter().map(|l| l.speaker).collect();
        let b: Vec<Speaker> = view(&e, 1).iter().map(|l| l.speaker).collect();
        assert_eq!(a, [Speaker::Partner, Speaker::Host, Speaker::Player]);
        assert_eq!(b, [Speaker::Player, Speaker::Host, Speaker::Partner]);
    }

    #[test]
    fn a_speaker_label_in_front_of_a_line_is_removed() {
        assert_eq!(
            strip_own_name("Sue: Shh yourself, Gerald.", "Sue"),
            "Shh yourself, Gerald."
        );
        assert_eq!(strip_own_name("sue:  Hello", "Sue"), "Hello");
        assert_eq!(strip_own_name("Sue, shh.", "Sue"), "Sue, shh.");
        assert_eq!(strip_own_name("Hi", "Sue"), "Hi");
    }

    #[test]
    fn the_word_list_has_single_distinct_words() {
        let mut seen = std::collections::HashSet::new();
        for w in WORDS {
            assert!(!w.contains(' '), "{w}");
            assert!(seen.insert(w), "{w} twice");
        }
    }
}
