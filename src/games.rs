//! Game definitions (games/*.toml) and the system prompt built from them.
//!
//! A game is a one-line `goal` (stable context, in the system prompt) plus `[[move]]`s: what the
//! partner's next line must do, sent fresh every turn (see `rules.rs`). Moves can carry a `check`
//! that code verifies, and `[player]` can check the player's lines the same way. Why this shape:
//! docs/game-rules.md.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::characters::Character;
use crate::store::{Line, Speaker};

/// The player's choice of partner (the game's default character otherwise). The character carries
/// everything: voice, personality and backstory.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct PartnerChoice {
    /// Character id (characters/*.toml or the player's own).
    #[serde(default)]
    pub character: Option<String>,
}

impl PartnerChoice {
    /// Keeps only a known character.
    pub fn validated(self, characters: &[Character]) -> Self {
        Self {
            character: self
                .character
                .filter(|c| characters.iter().any(|x| &x.id == c)),
        }
    }
}

/// Partner lines are always Qwen3-TTS (a character's cloned voice); Kokoro is the host only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TtsEngine {
    Kokoro,
    Qwen3,
}

/// A rule about a line's form that code can verify (rules.rs), rather than trust the model with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// Ends with a question mark (for the player: or starts like a question).
    Question,
    /// Contains no question.
    Statement,
    /// The first word starts with the line's alphabet letter (the line's position decides it).
    Letter,
    /// Exactly one word (the partner's reply is cut to its first word).
    OneWord,
    /// Everything is said aloud: no [bracketed] or *starred* actions after the direction.
    Spoken,
    /// One sentence; a short interjection ("Oh.") does not count as a second (rules.rs).
    OneSentence,
}

/// What the partner's next line must do.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    /// The instruction for the line, phrased as what to do. May use {letter} (the line's alphabet
    /// letter), {story} (every word said so far, for one-word games), {added} (the player's
    /// last line, without the game's opening words such as "I know"), {clue} (the next of the
    /// game's `clues`) and an ingredient category such as {location} (a random one, picked
    /// fresh each turn from data/scene-ingredients.json).
    pub say: String,
    #[serde(default)]
    pub check: Option<Check>,
    /// The line must begin with these words (e.g. "Yes, and").
    #[serde(default)]
    pub starts_with: Option<String>,
    /// The partner's lines this move is for, counted from 1, e.g. [1, 3]. Moves without it are
    /// used throughout; when several apply they take turns, in file order.
    #[serde(default)]
    pub lines: Option<[usize; 2]>,
    /// Whether the note ends with "Say one idea in one short sentence..." (false for a move that
    /// must fit several things in one line, e.g. Three-Line Scene).
    #[serde(default = "yes")]
    pub one_idea: bool,
    /// Whether the partner answers the player's last line (the note quotes it). False for drills
    /// of separate one-line scenes, where the partner just opens the next one.
    #[serde(default = "yes")]
    pub answers_user: bool,
}

fn yes() -> bool {
    true
}

impl Move {
    fn applies_to(&self, line: usize) -> bool {
        self.lines
            .is_none_or(|[from, to]| (from..=to).contains(&line))
    }
}

/// Rules for the player's own lines, checked by code on the transcript.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerRule {
    #[serde(default)]
    pub check: Option<Check>,
    #[serde(default)]
    pub starts_with: Option<String>,
    /// Added to the partner's instruction when the player breaks the rule (e.g. call it out).
    /// Without it a break is only noted in the transcript for the coach.
    #[serde(default)]
    pub on_break: Option<String>,
    /// The player's first line the rule applies to, counted from 1 (e.g. 2 when the opening line
    /// is free). 0 or 1: every line.
    #[serde(default)]
    pub from_line: usize,
}

/// The six skills Skillz Drillz trains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillArea {
    Initiation,
    IdeaGeneration,
    Building,
    Specificity,
    Escalation,
    Listening,
}

/// How a drill is played: a scene with the partner, or the partner giving a spoken challenge
/// and waiting for the user's answer (it never answers for them).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DrillMode {
    #[default]
    Scene,
    PromptResponse,
}

/// Training metadata: a game with `[skill]` is a Skillz Drillz drill, and the coach scores it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub target: SkillArea,
    #[serde(default)]
    pub mode: DrillMode,
    /// Difficulty, 1 (easiest) to 5.
    #[serde(default = "level_one")]
    pub level: u8,
    /// What the user practises, in one sentence; the coach scores against it.
    pub objective: String,
    /// Drills with the same family are the levels of one drill, shown as one card on the Skillz
    /// Drillz tab (e.g. "Where Are We?").
    #[serde(default)]
    pub family: Option<String>,
    /// A short label for this level's button, e.g. "you start, secret card".
    #[serde(default)]
    pub step: Option<String>,
    /// What scores 1 to 5 look like for this drill (five anchors, from docs/coaching-criteria.md);
    /// without it the coach uses a general scale.
    #[serde(default)]
    pub rubric: Vec<String>,
    /// Separate one-line scenes, each a partner opener the user replies to (Partner Starts): the
    /// coach rates each reply right or not, and the score is the count. Secret card drills are
    /// rated per card without it.
    #[serde(default)]
    pub reps: bool,
}

fn level_one() -> u8 {
    1
}

/// Test material for `improv-coach drill` (not used in scenes).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Drill {
    /// Player lines that break the game's rule, slipped into a drill to test `[player]`.
    #[serde(default)]
    pub breaks: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// One short line for the game's card (about 30 characters); `description` is the full one.
    #[serde(default)]
    pub summary: String,
    pub description: String,
    /// Where the game comes from, when it is someone else's; shown on its card.
    #[serde(default)]
    pub source: Option<String>,
    /// URL of the game's card image, set at startup when `static/images/games/<id>.webp` exists
    /// (scripts/game_images.py makes them); not written in the game file.
    #[serde(skip_deserializing)]
    pub image: Option<String>,
    /// How to play, shown to the player before the scene.
    pub how_to_play: String,
    pub minutes: u32,
    /// Default partner character (a built-in one, characters/*.toml).
    pub character: String,
    /// The partner's Qwen3-TTS voice for this scene, set from the chosen character.
    #[serde(skip)]
    pub voice: String,
    #[serde(default)]
    pub partner_starts: bool,
    pub suggestions: Vec<String>,
    /// One or two sentences on what the game is, for the partner's system prompt.
    pub goal: String,
    /// The skill this game trains and what good looks like, for the coach.
    pub coach_focus: String,
    /// What the partner's lines must do (none: the general "react, then add one thing").
    #[serde(default, rename = "move")]
    pub moves: Vec<Move>,
    /// Lean mode (a strong partner such as Claude): the same, but stated once and left to the
    /// model to apply by reading the conversation, instead of moves chosen by line number. Games
    /// without `[[lean]]` use their moves.
    #[serde(default, rename = "lean")]
    pub lean_moves: Vec<Move>,
    #[serde(default)]
    pub player: PlayerRule,
    /// Host cues called on a timer, e.g. emotions or genres.
    #[serde(default)]
    pub cues: Vec<String>,
    /// What a cue is ("emotion", "genre", "change"), used in prompts and on screen.
    #[serde(default = "default_cue_label")]
    pub cue_label: String,
    #[serde(default)]
    pub cue_every_secs: u32,
    /// Each cue starts the scene again from the top: the partner sees only the lines since the
    /// latest cue (One Thing Changes).
    #[serde(default)]
    pub cue_restarts: bool,
    /// The scene ends when the player says the suggestion's last line (First Line, Last Line).
    #[serde(default)]
    pub end_on_last_line: bool,
    /// The scene ends when a player line ends with this phrase (Yes/No Story: "The end").
    #[serde(default)]
    pub end_phrase: Option<String>,
    /// Picked by code for {clue}, in turn from a random start, so none repeats until all are used.
    #[serde(default)]
    pub clues: Vec<String>,
    /// End the scene once this many player + partner lines have been said.
    #[serde(default)]
    pub max_lines: Option<usize>,
    /// Override of the end-of-turn silence for fast games (e.g. one word at a time).
    #[serde(default)]
    pub end_of_turn_ms: Option<u64>,
    #[serde(default)]
    pub drill: Drill,
    /// Ingredient categories (data/scene-ingredients.json) the suggestion is built from, one
    /// random pick each ("location|problem": one of those categories); none: a random topic.
    #[serde(default)]
    pub ingredients: Vec<String>,
    /// Secret card drills: an ingredient category (data/scene-ingredients.json). Before each of
    /// the player's lines the screen shows them a random one to get across without naming it;
    /// the partner never sees it.
    #[serde(default)]
    pub card: Option<String>,
    /// Skillz Drillz metadata; None for an ordinary game.
    #[serde(default)]
    pub skill: Option<Skill>,
}

/// What a card of an ingredient category is called, for the player and the coach.
pub fn card_word(category: &str) -> &'static str {
    match category {
        "location" => "place",
        "relationship" => "relationship",
        "activity" => "activity",
        "feeling" => "feeling",
        "problem" => "problem",
        "object" => "object",
        _ => "topic",
    }
}

fn default_cue_label() -> String {
    "emotion".into()
}

/// The move used when a game has none for a line: react to the player, then add one thing
/// (edit prompts/partner-turn-reminder.md, not code).
const DEFAULT_MOVE: &str = include_str!("../prompts/partner-turn-reminder.md");

impl Game {
    /// The move for the partner's `line`-th line (1 = its first), outside lean mode.
    #[cfg(test)]
    pub fn move_for(&self, line: usize) -> Move {
        self.move_for_mode(line, false)
    }

    /// Like `move_for`; in lean mode the game's `[[lean]]` moves are used when it has any.
    pub fn move_for_mode(&self, line: usize, lean: bool) -> Move {
        let list = if lean && !self.lean_moves.is_empty() {
            &self.lean_moves
        } else {
            &self.moves
        };
        let active: Vec<&Move> = list.iter().filter(|m| m.applies_to(line)).collect();
        match active.len() {
            0 => Move {
                say: DEFAULT_MOVE.trim().to_string(),
                check: None,
                starts_with: None,
                lines: None,
                one_idea: true,
                answers_user: true,
            },
            n => active[(line.max(1) - 1) % n].clone(),
        }
    }

    /// The coach rates each rep (card or partner opener) right or not, and the score is the count.
    pub fn rated_per_rep(&self) -> bool {
        self.card.is_some() && self.skill.is_some() || self.skill.as_ref().is_some_and(|s| s.reps)
    }

    /// No suggestion is announced or shown: in quick-challenge drills it is the partner's own
    /// first line, and in secret card drills the cards take its place.
    pub fn suggestion_is_opener(&self) -> bool {
        self.card.is_some()
            || self
                .skill
                .as_ref()
                .is_some_and(|s| s.mode == DrillMode::PromptResponse)
    }

    /// Whether any line in this game is checked against the alphabet.
    pub fn uses_letters(&self) -> bool {
        self.player.check == Some(Check::Letter)
            || self.moves.iter().any(|m| m.check == Some(Check::Letter))
    }

    pub fn one_word(&self) -> bool {
        self.moves.iter().any(|m| m.check == Some(Check::OneWord))
    }

    /// The part of the scene the partner sees: all of it, or (when cues restart the scene) from
    /// the latest cue on.
    pub fn current_take<'a>(&self, transcript: &'a [Line]) -> &'a [Line] {
        if !self.cue_restarts {
            return transcript;
        }
        match transcript.iter().rposition(|l| l.speaker == Speaker::Host) {
            Some(i) => &transcript[i..],
            None => transcript,
        }
    }
}

/// The last line in a First Line, Last Line suggestion: `... Last line: "Never trust a pelican."`
pub fn last_line(suggestion: &str) -> Option<String> {
    let lower = suggestion.to_lowercase();
    let at = lower.rfind("last line")?;
    let rest = &suggestion[at..];
    let open = rest.find(['"', '\u{201c}'])?;
    let quoted = &rest[open + rest[open..].chars().next()?.len_utf8()..];
    let close = quoted.find(['"', '\u{201d}'])?;
    let line = quoted[..close].trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// Whether `spoken` (speech recognition of the player's line) ends with `phrase`, ignoring case
/// and punctuation: "...and they lived happily. The end!" ends with "the end".
pub fn ends_with_phrase(spoken: &str, phrase: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split_whitespace()
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (have, want) = (words(spoken), words(phrase));
    !want.is_empty() && have.ends_with(&want)
}

/// Whether `spoken` (speech recognition of the player's line) contains `target`: at least 80% of
/// its words, in order, so a dropped or mis-heard word still counts.
pub fn says_line(spoken: &str, target: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split_whitespace()
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    };
    let (have, want) = (words(spoken), words(target));
    if want.len() < 2 {
        return false;
    }
    // longest common subsequence of words
    let mut prev = vec![0usize; want.len() + 1];
    for h in &have {
        let mut cur = vec![0usize; want.len() + 1];
        for (j, w) in want.iter().enumerate() {
            cur[j + 1] = if h == w {
                prev[j] + 1
            } else {
                cur[j].max(prev[j + 1])
            };
        }
        prev = cur;
    }
    prev[want.len()] * 5 >= want.len() * 4
}

pub fn load_all(dir: &Path) -> Result<Vec<Game>> {
    let characters = crate::characters::load_dir(&crate::characters::builtin_dir(), true)?;
    let mut games = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            games.push(load(&path, &characters)?);
        }
    }
    games.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(games)
}

pub fn load(path: &Path, characters: &[Character]) -> Result<Game> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut game: Game =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    game.id = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    validate(&game, characters).with_context(|| format!("invalid game {}", path.display()))?;
    Ok(game)
}

/// Placeholders a move's `say` may use; code fills them in each turn.
const PLACEHOLDERS: &[&str] = &["letter", "story", "added", "clue"];

fn validate(game: &Game, characters: &[Character]) -> Result<()> {
    if !characters.iter().any(|c| c.id == game.character) {
        bail!("character {:?} is not a built-in character", game.character);
    }
    if game.suggestions.is_empty() {
        bail!("needs at least one suggestion");
    }
    if !game.cues.is_empty() && game.cue_every_secs == 0 {
        bail!("cues needs cue_every_secs > 0");
    }
    if game.max_lines == Some(0) {
        bail!("max_lines must be at least 1");
    }
    if game.goal.trim().is_empty() {
        bail!("needs a goal");
    }
    if game.coach_focus.trim().is_empty() {
        bail!("needs a coach_focus");
    }
    if game
        .moves
        .iter()
        .chain(&game.lean_moves)
        .any(|m| m.say.contains("{clue}"))
        && game.clues.is_empty()
    {
        bail!("a move uses {{clue}}, so the game needs clues");
    }
    if let Some(skill) = &game.skill {
        if !(1..=5).contains(&skill.level) {
            bail!("skill level must be 1 to 5");
        }
        if skill.objective.trim().is_empty() {
            bail!("skill needs an objective");
        }
        if !skill.rubric.is_empty()
            && (skill.rubric.len() != 5 || skill.rubric.iter().any(|r| r.trim().is_empty()))
        {
            bail!("a skill rubric needs five anchors, for scores 1 to 5");
        }
        if skill.mode == DrillMode::PromptResponse && !game.partner_starts {
            bail!(
                "a prompt_response drill needs partner_starts = true (the partner gives the challenge)"
            );
        }
    }
    if let Some(c) = game
        .ingredients
        .iter()
        .flat_map(|c| c.split('|'))
        .chain(game.card.iter().map(String::as_str))
        .find(|c| !crate::suggest::categories().any(|k| k == *c))
    {
        bail!(
            "unknown ingredient category {c:?} (data/scene-ingredients.json has: {})",
            crate::suggest::categories().collect::<Vec<_>>().join(", ")
        );
    }
    if game.cue_restarts && game.cues.is_empty() {
        bail!("cue_restarts needs cues");
    }
    if game.end_on_last_line
        && let Some(s) = game.suggestions.iter().find(|s| last_line(s).is_none())
    {
        bail!("end_on_last_line, but no last line found in the suggestion {s:?}");
    }
    if game
        .end_phrase
        .as_deref()
        .is_some_and(|p| !p.chars().any(char::is_alphanumeric))
    {
        bail!("end_phrase has no words");
    }
    for m in game.moves.iter().chain(&game.lean_moves) {
        if let Some([from, to]) = m.lines
            && (from == 0 || to < from)
        {
            bail!("move lines {:?} must count from 1 upwards", m.lines);
        }
        let mut rest = m.say.as_str();
        while let Some(open) = rest.find('{') {
            let close = rest[open..]
                .find('}')
                .with_context(|| format!("unclosed {{ in {:?}", m.say))?;
            let name = &rest[open + 1..open + close];
            if !PLACEHOLDERS.contains(&name) && !crate::suggest::categories().any(|c| c == name) {
                bail!("unknown placeholder {{{name}}} in {:?}", m.say);
            }
            rest = &rest[open + close..];
        }
    }
    Ok(())
}

/// The partner rulebook shared by every game (edit prompts/partner-rules.md, not code).
const PARTNER_RULES: &str = include_str!("../prompts/partner-rules.md");

/// What makes a scene funny without trying to be funny (prompts/partner-funny.md): drafted by
/// Claude and approved by the user on 2026-10-19, next to (not inside) the user's rulebook, whose
/// rule 9 says "Don't try to be clever or land jokes" and gave the model nothing else about humour.
const PARTNER_FUNNY: &str = include_str!("../prompts/partner-funny.md");

static FUNNY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Turns the "what makes it funny" section off or on (on by default; `drill --no-funny` and
/// `replay --funny off` compare).
pub fn set_funny(on: bool) {
    FUNNY.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn funny_section() -> String {
    if FUNNY.load(std::sync::atomic::Ordering::Relaxed) {
        format!(
            "What makes the scene funny, without trying to be funny:\n{}\n",
            PARTNER_FUNNY.trim_end()
        )
    } else {
        String::new()
    }
}

/// System prompt for the scene partner: only what stays the same all scene. What the next line
/// must do arrives each turn as a note in round brackets (rules.rs).
pub fn partner_system_prompt(game: &Game, suggestion: &str, character: &Character) -> String {
    format!(
        "You are an improv scene partner, playing the short-form game \"{game_name}\" out loud with \
         one human player (\"the user\").\nSuggestion from the audience: {suggestion}\n\n\
         Partner rules:\n{PARTNER_RULES}\n{funny}\nThe game: {goal}\n\n\
         You are {name}. Personality: {personality} {backstory}\
         Your personality colours every line. The game and the user's offers always come first.\n\
         The user plays their own character: don't name them or decide what they do or feel. If \
         they give themselves a name, use it; names you invent are for other people.\n\n\
         Before each of your lines you get a note in round brackets saying what that line must do. \
         Follow it, and keep it to yourself: it is never part of the scene.\n\
         Your lines are spoken aloud, so keep each one short: one breath, twelve words at most.\n\
         Speak British English: British words and spellings (flat, lift, mum; colour, favourite).\n\
         Reply with your character's spoken words only: no narration, asterisks, emojis or lists. \
         Begin every reply with a short delivery direction in square brackets, for example \
         [nervous, fast] or [deadpan], then the line. The direction is how you say it, not who you \
         are.",
        game_name = game.name,
        funny = funny_section(),
        goal = game.goal.trim(),
        name = character.name,
        personality = character.personality,
        backstory = if character.backstory.trim().is_empty() {
            String::new()
        } else {
            format!(
                "Backstory: {} Your backstory is background: bring it in only now and then, \
                 when it fits the scene. ",
                character.backstory.trim()
            )
        },
    )
}

/// The alphabet letter for the line at `index` (0 = the first line, A). The position decides the
/// letter, not what the previous line happened to start with, so one slip or a mis-heard first
/// word cannot make the sequence jump.
pub fn alphabet_letter(index: usize) -> char {
    (b'A' + (index % 26) as u8) as char
}

/// For one-word games: the first word of a reply, keeping trailing punctuation (code-side
/// guarantee, because a model will sometimes say a whole phrase).
pub fn first_word(reply: &str) -> Option<String> {
    let word = reply
        .split_whitespace()
        .find(|w| w.chars().any(char::is_alphanumeric))?;
    Some(word.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::characters::{builtin_dir, load_dir};

    fn games_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("games")
    }

    fn chars() -> Vec<Character> {
        load_dir(&builtin_dir(), true).unwrap()
    }

    pub fn game(id: &str) -> Game {
        load(&games_dir().join(format!("{id}.toml")), &chars()).unwrap()
    }

    fn character(id: &str) -> Character {
        chars().into_iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn every_game_file_loads_and_validates() {
        let games = load_all(&games_dir()).unwrap();
        assert!(
            games.len() >= 14,
            "expected the starter set, got {}",
            games.len()
        );
        for g in &games {
            assert!(!g.id.is_empty());
        }
    }

    #[test]
    fn old_style_fields_are_rejected_not_ignored() {
        let text = std::fs::read_to_string(games_dir().join("yes-and.toml")).unwrap();
        let old = format!("{text}\nturn_rule = \"alphabet\"\n");
        assert!(toml::from_str::<Game>(&old).is_err());
    }

    #[test]
    fn a_game_must_name_a_builtin_character() {
        let mut g = game("yes-and");
        g.character = "nobody".into();
        assert!(validate(&g, &chars()).is_err());
    }

    #[test]
    fn unknown_placeholders_and_bad_line_ranges_are_rejected() {
        let mut g = game("yes-and");
        g.moves[0].say = "Start with {letr}.".into();
        assert!(validate(&g, &chars()).is_err());
        g.moves[0].say = "Start with {letter}.".into();
        assert!(validate(&g, &chars()).is_ok());
        g.moves[0].say = "Speak as someone in {location}.".into();
        assert!(validate(&g, &chars()).is_ok(), "an ingredient category");
        g.moves[0].lines = Some([3, 2]);
        assert!(validate(&g, &chars()).is_err());
    }

    #[test]
    fn moves_take_turns_and_phases_switch_by_line() {
        let gift = game("gift-exchange");
        assert_eq!(gift.move_for(1), gift.moves[0]);
        assert_eq!(gift.move_for(2), gift.moves[1]);
        assert_eq!(gift.move_for(3), gift.moves[2]);
        assert_eq!(gift.move_for(4), gift.moves[0]);
        let status = game("status-swap");
        assert!(status.move_for(1).say.contains("firmly"));
        assert!(status.move_for(5).say.contains("small step"));
        assert!(status.move_for(20).say.contains("flipped"));
        let open = game("open-scene");
        assert!(open.move_for(2).say.contains("who you are to each other"));
        assert_ne!(open.move_for(4), open.move_for(5)); // later moves take turns
        let genre = game("genre-switch");
        assert!(genre.moves.is_empty());
        assert_eq!(genre.move_for(5).say, DEFAULT_MOVE.trim());
    }

    fn line(speaker: Speaker, text: &str) -> Line {
        Line {
            speaker,
            text: text.into(),
            at_ms: 0,
            interrupted: false,
            broke_rule: None,
        }
    }

    #[test]
    fn a_change_cue_restarts_the_scene_the_partner_sees() {
        let t = vec![
            line(Speaker::Player, "Here is the book."),
            line(Speaker::Partner, "It is three months late."),
            line(Speaker::Host, "you are now siblings"),
            line(Speaker::Player, "Mum will kill us."),
        ];
        let take = game("one-thing-changes").current_take(&t);
        assert_eq!(take.len(), 2);
        assert_eq!(take[0].speaker, Speaker::Host);
        assert_eq!(
            game("genre-switch").current_take(&t).len(),
            4,
            "other cue games keep it all"
        );
    }

    #[test]
    fn the_last_line_is_found_and_recognised_when_said() {
        for s in game("first-line-last-line").suggestions {
            assert!(last_line(&s).is_some(), "{s}");
        }
        let l = last_line(r#"First line: "Is this seat taken?" Last line: "Happy birthday, Dad.""#);
        assert_eq!(l.as_deref(), Some("Happy birthday, Dad."));
        let goat = "Then I suppose the goat stays.";
        assert!(says_line("Fine. Then I suppose the goat stays!", goat));
        assert!(
            says_line("then I suppose that goat stays", goat),
            "one word misheard"
        );
        assert!(!says_line("What about the goat?", goat));
        assert!(!says_line("I suppose", goat));
    }

    #[test]
    fn the_end_phrase_counts_only_at_the_end_of_the_line() {
        assert!(ends_with_phrase("And they all ate pie. The end!", "The end"));
        assert!(ends_with_phrase("the end", "The end"));
        assert!(!ends_with_phrase("In the end she sang.", "The end"));
        assert!(!ends_with_phrase("She went to the weekend.", "The end"));
    }

    #[test]
    fn lean_mode_states_a_changing_role_once_instead_of_by_line_number() {
        let gift = game("gift-exchange");
        assert_eq!(gift.move_for_mode(1, true), gift.move_for_mode(2, true));
        assert!(gift.move_for_mode(2, true).say.contains("just handed you"));
        assert_ne!(gift.move_for_mode(1, false), gift.move_for_mode(2, false));
        // a game without [[lean]] uses its moves
        let yes_and = game("yes-and");
        assert_eq!(
            yes_and.move_for_mode(3, true),
            yes_and.move_for_mode(3, false)
        );
        assert!(!game("three-line-scene").move_for(1).one_idea);
    }

    #[test]
    fn a_clue_placeholder_needs_clues() {
        let mut g = game("gift-exchange");
        assert!(g.moves.iter().any(|m| m.say.contains("{clue}")));
        g.clues.clear();
        assert!(validate(&g, &chars()).is_err());
    }

    #[test]
    fn a_drill_rubric_has_five_anchors_or_none() {
        let mut g = game("heightening-game");
        let skill = g.skill.as_mut().unwrap();
        assert_eq!(skill.rubric.len(), 5);
        skill.rubric.pop();
        assert!(validate(&g, &chars()).is_err());
        g.skill.as_mut().unwrap().rubric.clear();
        assert!(validate(&g, &chars()).is_ok());
    }

    #[test]
    fn alphabet_letter_comes_from_the_line_position_and_wraps() {
        assert_eq!(alphabet_letter(0), 'A');
        assert_eq!(alphabet_letter(2), 'C');
        assert_eq!(alphabet_letter(25), 'Z');
        assert_eq!(alphabet_letter(26), 'A');
    }

    #[test]
    fn one_word_games_keep_only_the_first_real_word() {
        assert_eq!(
            first_word("  Suddenly, the dragon sneezed.").as_deref(),
            Some("Suddenly,")
        );
        assert_eq!(first_word("... banana").as_deref(), Some("banana"));
        assert_eq!(first_word("  ...  "), None);
    }

    #[test]
    fn the_system_prompt_holds_stable_context_only() {
        let g = game("questions-only");
        let p = partner_system_prompt(&g, "a lighthouse", &character("bert"));
        assert!(p.contains("You are Bert."));
        assert!(p.contains("Warm and supportive"), "the character's play style");
        assert!(!p.contains("Backstory:"), "built-ins have no backstory");
        let mut own = character("bert");
        own.backstory = "Keeps bees.".into();
        let p2 = partner_system_prompt(&g, "a lighthouse", &own);
        assert!(p2.contains("Backstory: Keeps bees. Your backstory is background"));
        assert!(p.contains(g.goal.trim()));
        assert!(p.contains("square brackets"), "every line can be directed");
        assert!(
            !p.contains(&g.moves[0].say),
            "per-line instructions arrive each turn, not here"
        );
    }

    #[test]
    fn every_partner_prompt_carries_the_shared_rulebook() {
        for g in load_all(&games_dir()).unwrap() {
            let p = partner_system_prompt(&g, "x", &character(&g.character));
            assert!(p.contains("Add one new thing each turn"), "{}", g.id);
            assert!(
                p.contains("11. Don't break the game's constraint"),
                "{}",
                g.id
            );
        }
    }

    #[test]
    fn the_funny_section_sits_beside_the_rulebook_and_can_be_switched_off() {
        let g = game("yes-and");
        let c = character("tom");
        set_funny(true);
        let on = partner_system_prompt(&g, "x", &c);
        assert!(on.contains("What makes the scene funny"));
        assert!(on.contains("a want, a worry or a secret"));
        assert!(
            on.contains("9. Don't try to be clever"),
            "the rulebook is untouched"
        );
        set_funny(false);
        let off = partner_system_prompt(&g, "x", &c);
        set_funny(true);
        assert!(!off.contains("What makes the scene funny"));
        assert!(off.contains("9. Don't try to be clever"));
    }

    #[test]
    fn partner_choice_keeps_only_known_characters() {
        let pick = |id: &str| {
            PartnerChoice {
                character: Some(id.into()),
            }
            .validated(&chars())
        };
        assert_eq!(pick("nobody").character, None);
        assert_eq!(pick("bert").character.as_deref(), Some("bert"));
    }
}
