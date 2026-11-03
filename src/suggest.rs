//! Audience suggestions. Code picks random ingredients (a relationship, a location, an
//! activity...) from data/scene-ingredients.json; the local LLM writes a suggestion around them
//! in the form of the game's examples. A game names the categories it draws from in
//! `ingredients`; games without one get a topic. The examples are only used as they are when the
//! LLM is slow or fails.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Result, bail};

use crate::games::{self, Game};
use crate::llm::{self, Message};
use crate::scene::Services;

/// How many recent sessions' suggestions a new one must not repeat.
pub const RECENT: usize = 15;

/// How many of a drill's recent sessions' cards a new session's cards must not repeat.
pub const RECENT_CARD_SESSIONS: usize = 5;

/// The category a game without `ingredients` draws from.
const DEFAULT_CATEGORY: &str = "topic";

static INGREDIENTS: LazyLock<BTreeMap<String, Vec<String>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/scene-ingredients.json"))
        .expect("data/scene-ingredients.json is a map of category to list")
});

/// The ingredient categories there are.
pub fn categories() -> impl Iterator<Item = &'static str> {
    INGREDIENTS.keys().map(String::as_str)
}

/// A small, good-enough mixer, so each category gets its own random pick from one seed.
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// One random ingredient from each of the game's categories, as (category, ingredient). An entry
/// such as "location|problem" is one of those categories, picked at random.
pub fn pick(game: &Game, seed: u64) -> Vec<(String, String)> {
    let default = [DEFAULT_CATEGORY.to_string()];
    let cats: &[String] = if game.ingredients.is_empty() {
        &default
    } else {
        &game.ingredients
    };
    cats.iter()
        .enumerate()
        .filter_map(|(i, entry)| {
            let options: Vec<&str> = entry.split('|').collect();
            let cat = options[mix(seed ^ mix(i as u64 + 101)) as usize % options.len()];
            let list = INGREDIENTS.get(cat)?;
            let n = mix(seed ^ mix(i as u64 + 1)) as usize % list.len();
            Some((cat.to_string(), list[n].clone()))
        })
        .collect()
}

/// Fills each ingredient placeholder in `text` (`{relationship}`, `{location}`, `{feeling}`...)
/// with a random ingredient from that category, a fresh pick for every turn's note.
pub fn fill(text: &str, seed: u64) -> String {
    let mut out = text.to_string();
    for (i, (cat, list)) in INGREDIENTS.iter().enumerate() {
        let tag = format!("{{{cat}}}");
        if out.contains(&tag) && !list.is_empty() {
            let n = mix(seed ^ mix(i as u64 + 1)) as usize % list.len();
            out = out.replace(&tag, &list[n]);
        }
    }
    out
}

/// A random seed (rand's thread generator, seeded from the operating system).
pub fn random_seed() -> u64 {
    rand::random()
}

/// Words too common to make two cards alike ("a pet shop" and "a toy shop" are different places).
const COMMON_WORDS: &[&str] = &[
    "a", "an", "the", "of", "on", "at", "in", "to", "and", "with", "s", "shop", "room", "club",
    "hall", "office", "party", "centre", "station",
];

/// A card's main words, for keeping near-twins ("a departure lounge", "an airport departure
/// gate") out of one session.
fn main_words(card: &str) -> Vec<String> {
    card.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && !COMMON_WORDS.contains(w))
        .map(str::to_string)
        .collect()
}

/// `n` different random ingredients from `category`, for secret cards, avoiding `recent` ones
/// while enough others are left, and no two sharing a main word while that is possible (fewer
/// if the category has fewer than `n`).
pub fn deal(category: &str, n: usize, seed: u64, recent: &[String]) -> Vec<String> {
    let Some(list) = INGREDIENTS.get(category) else {
        return Vec::new();
    };
    let fresh: Vec<&String> = list.iter().filter(|c| !recent.contains(c)).collect();
    let mut pool: Vec<&String> = if fresh.len() >= n {
        fresh
    } else {
        list.iter().collect()
    };
    let mut out: Vec<String> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut x = seed;
    while out.len() < n && !pool.is_empty() {
        x = mix(x);
        let card = pool.swap_remove(x as usize % pool.len());
        let words = main_words(card);
        let unlike = words.iter().all(|w| !used.contains(w));
        // a near-twin is put aside, unless only near-twins are left
        if unlike
            || pool
                .iter()
                .all(|c| main_words(c).iter().any(|w| used.contains(w)))
        {
            used.extend(words);
            out.push(card.clone());
        }
    }
    out
}

/// The request to the LLM: the game, its examples for form, recent suggestions to avoid, and
/// the picked ingredients.
pub fn ask(game: &Game, picks: &[(String, String)], recent: &[String]) -> String {
    // with ingredients the examples only show the form: copied whole, they are too vague
    let examples = if game.ingredients.is_empty() {
        "Examples of suggestions for this game (copy their form and length, NOT their topics)"
    } else {
        "Examples of the form (copy their form and length, NOT their topics)"
    };
    let mut ask = format!(
        "Game: {} - {}\n\n{examples}:\n",
        game.name, game.description
    );
    for ex in &game.suggestions {
        ask.push_str(&format!("- {ex}\n"));
    }
    if !recent.is_empty() {
        ask.push_str("\nRecently used, so do not reuse or resemble these:\n");
        for r in recent {
            ask.push_str(&format!("- {r}\n"));
        }
    }
    if game.ingredients.is_empty() {
        let topic = picks
            .first()
            .map(|(_, v)| v.as_str())
            .unwrap_or("everyday life");
        ask.push_str(&format!(
            "\nInvent one fresh, specific, playful suggestion set in or around: {topic}. Reply \
             with the suggestion only: no quotes, no preamble."
        ));
        return ask;
    }
    // the ingredients are a starting point, not a checklist: told to make each one clear, Gemma
    // glued unrelated picks together ("A compass inside a coding club") or only restated them
    ask.push_str("\nStarting point:\n");
    for (cat, v) in picks {
        ask.push_str(&format!("- {cat}: {v}\n"));
    }
    ask.push_str(
        "Write one suggestion for this game, in the form and length of the examples, built from \
         the starting point. It must make sense on its own as one idea that the game can be \
         played with, and be no longer than the examples. Keep each part of the starting point \
         that fits; change or leave out a part that does not.",
    );
    if game.skill.is_some() {
        // a drill practises one skill, so the suggestion must be easy to work with
        ask.push_str(
            " Keep it as plain and everyday as the examples: ordinary people in an ordinary \
             situation, nothing fantastical, elaborate or wacky.",
        );
    }
    ask.push_str(" Reply with the suggestion only: no quotes, no preamble.");
    ask
}

/// A new suggestion from the LLM and the ingredients it was built from; the suggestion is None
/// (use `stock`) if the LLM is slow or fails.
pub async fn fresh(
    svc: &Services,
    game: &Game,
    recent: &[String],
    seed: u64,
) -> (Option<String>, Vec<(String, String)>) {
    let picks = pick(game, seed);
    let messages = [
        Message::system(
            "You invent audience suggestions for short-form improv games, in British English.",
        ),
        Message::user(ask(game, &picks, recent)),
    ];
    let reply = tokio::time::timeout(
        Duration::from_secs(4),
        llm::complete(&svc.http, &svc.llm_url, &svc.llm_model, &messages, 80, 1.0),
    )
    .await;
    let text = match reply {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            tracing::warn!("could not invent a suggestion: {e:#}");
            return (None, picks);
        }
        Err(_) => {
            tracing::warn!("inventing a suggestion took too long; using a stock one");
            return (None, picks);
        }
    };
    (clean(&text), picks)
}

/// One of the game's own suggestions, preferring one not used recently.
pub fn stock(game: &Game, recent: &[String], seed: u64) -> String {
    let unused: Vec<&String> = game
        .suggestions
        .iter()
        .filter(|s| !recent.contains(s))
        .collect();
    if unused.is_empty() {
        game.suggestions[seed as usize % game.suggestions.len()].clone()
    } else {
        unused[seed as usize % unused.len()].clone()
    }
}

/// The first line of the reply, without a list marker or wrapping quotes (quotes inside, as in
/// a "First line: ... Last line: ..." suggestion, are kept).
pub fn clean(reply: &str) -> Option<String> {
    let mut s = reply
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .trim_start_matches(['*', '-', ' ']);
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') && s.matches('"').count() == 2 {
        s = &s[1..s.len() - 1];
    }
    let s = s.trim();
    (!s.is_empty() && s.len() <= 200).then(|| s.to_string())
}

/// `improv-coach suggest <game> [count]`: print fresh suggestions for a game with the
/// ingredients behind each, without playing (needs llama-server).
pub async fn run_cli(root: &Path, svc: Services, args: &[String]) -> Result<()> {
    let Some(id) = args.first() else {
        bail!("usage: improv-coach suggest <game> [count]");
    };
    let count: usize = args.get(1).map(|n| n.parse()).transpose()?.unwrap_or(10);
    let game = games::load_all(&root.join("games"))?
        .into_iter()
        .find(|g| &g.id == id)
        .ok_or_else(|| anyhow::anyhow!("no game {id}"))?;
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    for i in 0..count {
        let (s, picks) = fresh(&svc, &game, &[], mix(seed + i as u64)).await;
        let picks: Vec<String> = picks.iter().map(|(c, v)| format!("{c}: {v}")).collect();
        println!(
            "{}\n    ({})",
            s.unwrap_or_else(|| "(no reply)".into()),
            picks.join("; ")
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::tests::game;

    #[test]
    fn ingredient_placeholders_get_a_pick_from_their_category() {
        let out = fill("Someone with {relationship}, {feeling}, {clue}.", 7);
        assert!(INGREDIENTS["relationship"].iter().any(|r| out.contains(r.as_str())), "{out}");
        assert!(INGREDIENTS["feeling"].iter().any(|f| out.contains(f.as_str())), "{out}");
        assert!(out.ends_with(", {clue}."), "other placeholders are left alone: {out}");
        let picks: std::collections::HashSet<String> =
            (0..20).map(|s| fill("{location}", s)).collect();
        assert!(picks.len() > 10, "a fresh pick per seed");
    }

    #[test]
    fn every_category_has_plenty_of_distinct_ascii_ingredients() {
        for cat in categories() {
            let list = &INGREDIENTS[cat];
            assert!(list.len() >= 50, "{cat} has only {}", list.len());
            let mut seen = std::collections::HashSet::new();
            for v in list {
                assert!(v.is_ascii() && !v.trim().is_empty(), "{cat}: {v:?}");
                assert!(seen.insert(v), "{cat}: {v} twice");
            }
        }
    }

    #[test]
    fn an_either_entry_picks_one_of_its_categories() {
        let mut g = game("open-scene");
        g.ingredients = vec!["location|problem".into()];
        let cats: std::collections::HashSet<String> = (0..40)
            .map(|s| {
                let picks = pick(&g, s);
                assert_eq!(picks.len(), 1);
                picks[0].0.clone()
            })
            .collect();
        assert_eq!(cats, ["location", "problem"].map(String::from).into());
    }

    #[test]
    fn picks_one_from_each_category_and_vary_with_the_seed() {
        let g = game("where-are-we");
        let picks = pick(&g, 1);
        let cats: Vec<&str> = picks.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(
            cats,
            g.ingredients.iter().map(String::as_str).collect::<Vec<_>>()
        );
        let distinct: std::collections::HashSet<String> =
            (0..50).map(|s| pick(&g, s)[0].1.clone()).collect();
        assert!(
            distinct.len() > 20,
            "only {} different picks",
            distinct.len()
        );
    }

    #[test]
    fn a_game_without_ingredients_gets_a_topic() {
        // every game names its ingredients now; the fallback is still there for a new one
        let mut g = game("yes-and");
        assert!(!g.ingredients.is_empty());
        g.ingredients.clear();
        let picks = pick(&g, 3);
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].0, "topic");
        assert!(ask(&g, &picks, &[]).contains(&format!("set in or around: {}", picks[0].1)));
    }

    #[test]
    fn a_drill_asks_for_plain_lines_built_from_its_ingredients() {
        let g = game("where-are-we");
        let picks = pick(&g, 5);
        let a = ask(&g, &picks, &["Mind your head.".into()]);
        for (c, v) in &picks {
            assert!(a.contains(&format!("- {c}: {v}")), "{a}");
        }
        assert!(a.contains("nothing fantastical"));
        assert!(a.contains("do not reuse or resemble"));
        assert!(!a.contains("playful"));
    }

    #[test]
    fn dealt_cards_are_different_and_from_the_category() {
        let cards = deal("location", 6, 42, &[]);
        assert_eq!(cards.len(), 6);
        let set: std::collections::HashSet<&String> = cards.iter().collect();
        assert_eq!(set.len(), 6);
        assert!(cards.iter().all(|c| INGREDIENTS["location"].contains(c)));
        assert_ne!(deal("location", 6, 43, &[]), cards);
        assert!(deal("nope", 3, 1, &[]).is_empty());
        // recent cards are skipped while there are enough others
        for seed in 0..20 {
            assert!(
                deal("location", 8, seed, &cards)
                    .iter()
                    .all(|c| !cards.contains(c))
            );
        }
        // no two cards in a session share a main word
        for seed in 0..200 {
            let cards = deal("location", 9, seed, &[]);
            let mut seen = std::collections::HashSet::new();
            for c in &cards {
                let words: std::collections::HashSet<String> = main_words(c).into_iter().collect();
                assert!(words.is_disjoint(&seen), "{c} shares a word in {cards:?}");
                seen.extend(words);
            }
        }
        assert_eq!(
            main_words("an airport departure gate"),
            ["airport", "departure", "gate"]
        );
        assert_eq!(main_words("a pet shop"), ["pet"]);
        let all = INGREDIENTS["feeling"].clone();
        assert_eq!(deal("feeling", 3, 1, &all).len(), 3);
    }

    #[test]
    fn stock_skips_recent_ones() {
        let mut g = game("where-are-we");
        g.suggestions = vec!["a".into(), "b".into(), "c".into()];
        let recent = vec!["a".to_string(), "c".to_string()];
        for seed in 0..5 {
            assert_eq!(stock(&g, &recent, seed), "b");
        }
        let all = g.suggestions.clone();
        assert!(g.suggestions.contains(&stock(&g, &all, 7)));
    }

    #[test]
    fn cleanup_keeps_inner_quotes_and_drops_wrapping_ones() {
        let flfl = r#"First line: "Watch your step." Last line: "The bus was haunted.""#;
        assert_eq!(clean(flfl).as_deref(), Some(flfl));
        assert_eq!(
            clean("\"a haunted bus\"\nextra").as_deref(),
            Some("a haunted bus")
        );
        assert_eq!(
            clean("- two lighthouse keepers").as_deref(),
            Some("two lighthouse keepers")
        );
        assert_eq!(clean("   "), None);
    }
}
