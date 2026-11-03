//! Per-turn rules. Each partner line gets a short note saying what it must do (the game's move,
//! with letters and the story filled in by code), and code checks lines' form: a partner line
//! that breaks its check is asked for once more, then repaired where possible; a player line that
//! breaks the game's rule is noted for the coach and, if the game says so, called out.
//! Why: a small model forgets rules buried in a long system prompt, but follows a short note
//! right before it speaks (docs/game-rules.md).

use std::time::Duration;

use anyhow::Result;

use crate::games::{Check, Game, Move, first_word};
use crate::llm::{Brain, Message, Tokens};
use crate::scene::{Services, push_merged};
use crate::text::{leading_direction, strip_brackets};

/// Ends every note (except one-word games): Claude Haiku wrote 30-50 word lines with two ideas
/// when only the rulebook mentioned length, and "one short sentence" came back as one long
/// comma-joined sentence. A rough size is easier to follow. The model judges it; code does not
/// cut lines.
const ONE_IDEA: &str = "Reply in one breath: one short sentence, twelve words at most.";

/// Ends every note (except one-word games): Gemma called the player "Arthur" (or Nigel, Gerald)
/// unprompted in ~3% of drill lines, and a sentence about it in the system prompt did not change
/// that (2026-10-29); the note right before the reply is what it follows.
const NO_NAME: &str = "Don't give the user a name.";

/// The user's line quoted at the start of the note, so the partner answers it before doing the
/// game's job: when a move gave it a job (hand over a gift, switch emotion, restart, find a
/// letter) it often dropped the user's line (judge, drill 2026-10-29). I Know quotes the line in
/// its own move ({added}), which is where quoting was found to work.
const ANSWER_FIRST: &str = "Answer one detail of it first.";
/// The variant `drill --answer feeling` tests: the judge suggested reacting with feeling, so the
/// partner neither just argues nor just agrees.
const ANSWER_WITH_FEELING: &str = "React to one detail of it with feeling first.";

static WITH_FEELING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Switches the note's opening to ANSWER_WITH_FEELING (off by default; for drills).
pub fn set_answer_with_feeling(on: bool) {
    WITH_FEELING.store(on, std::sync::atomic::Ordering::Relaxed);
}
/// In a prompt-response drill the partner only sets challenges: it must not build on the user's
/// answer (that would do the exercise for them) or judge it (the coach does that afterwards).
const ACKNOWLEDGE: &str = "Acknowledge it in a few words, without adding to it or judging it.";
/// Longer user lines are cut to this many words in the quote.
const QUOTE_WORDS: usize = 30;

/// What changes from turn to turn, for the note.
#[derive(Debug, Default, Clone)]
pub struct TurnContext {
    /// The player's last line broke the game's rule.
    pub player_broke: bool,
    /// The alphabet letter for the partner's line.
    pub letter: Option<char>,
    /// Every word said so far (one-word games).
    pub story: String,
    /// The player's line the partner is answering, if any.
    pub player_line: Option<String>,
    /// The host's current cue: (what it is, e.g. "emotion"; the cue).
    pub cue: Option<(String, String)>,
    /// The cue was called since the partner's last line.
    pub cue_is_new: bool,
    /// The game's clue for this line, for {clue}.
    pub clue: Option<String>,
}

/// The note for the partner's next line, e.g. "(Ask one question that ...)".
pub fn note(game: &Game, mv: &Move, ctx: &TurnContext) -> String {
    let mut parts = Vec::new();
    if ctx.player_broke
        && let Some(call) = &game.player.on_break
    {
        parts.push(call.trim().to_string());
    }
    let one_word = mv.check == Some(Check::OneWord);
    if let Some(line) = ctx.player_line.as_deref().filter(|l| {
        mv.answers_user && !one_word && !mv.say.contains("{added}") && !l.trim().is_empty()
    }) {
        parts.push(format!(
            "The user just said: \"{}\". {}",
            quote(line),
            if game
                .skill
                .as_ref()
                .is_some_and(|s| s.mode == crate::games::DrillMode::PromptResponse)
            {
                ACKNOWLEDGE
            } else if WITH_FEELING.load(std::sync::atomic::Ordering::Relaxed) {
                ANSWER_WITH_FEELING
            } else {
                ANSWER_FIRST
            }
        ));
    }
    let letter = ctx.letter.map(String::from).unwrap_or_default();
    let added = ctx
        .player_line
        .as_deref()
        .map(|l| after_opening(l, game.player.starts_with.as_deref()))
        .unwrap_or_default();
    parts.push(
        mv.say
            .trim()
            .replace("{letter}", &letter)
            .replace("{story}", ctx.story.trim())
            .replace("{added}", &added)
            .replace("{clue}", ctx.clue.as_deref().unwrap_or_default()),
    );
    if let Some(say) = parts.last_mut() {
        *say = crate::suggest::fill(say, crate::suggest::random_seed());
    }
    if mv.check == Some(Check::Letter)
        && !mv.say.contains("{letter}")
        && let Some(l) = ctx.letter
    {
        parts.push(format!(
            "Start your line with a word beginning with the letter {l}."
        ));
    }
    if let Some(words) = &mv.starts_with
        && !mv.say.contains(words.as_str())
    {
        parts.push(format!("Start your line with the words \"{words}\"."));
    }
    let length = (mv.check != Some(Check::OneWord) && mv.one_idea).then(|| ONE_IDEA.to_string());
    if let Some((label, cue)) = &ctx.cue {
        parts.push(if ctx.cue_is_new && game.cue_restarts {
            format!(
                "The host has just called a change: {cue}. Start the scene again from the top \
                 with this change, and let everything else adapt to it."
            )
        } else if ctx.cue_is_new {
            format!(
                "The host has just called a new {label}: {cue}. Switch to it now and play it fully."
            )
        } else {
            format!("The {label} is still {cue}: keep playing it.")
        });
    }
    parts.extend(length);
    if !one_word {
        parts.push(NO_NAME.to_string());
    }
    format!("({})", parts.join(" "))
}

/// A user line for the note: one line, at most QUOTE_WORDS words.
fn quote(line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() <= QUOTE_WORDS {
        words.join(" ")
    } else {
        format!("{}...", words[..QUOTE_WORDS].join(" "))
    }
}

/// What the player added after the game's opening words: "I know, and you hid it." ->
/// "and you hid it." (the whole line when it has no such opening).
fn after_opening(line: &str, opening: Option<&str>) -> String {
    let line = line.trim();
    let Some(opening) = opening else {
        return line.to_string();
    };
    if !starts_with_words(line, opening) {
        return line.to_string();
    }
    let n = words(opening).len();
    let rest: Vec<&str> = line.split_whitespace().skip(n).collect();
    rest.join(" ")
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_string()
}

/// Where the note goes in the messages sent to the LLM. improvz found that a note glued to the
/// player's line was sometimes read as part of it; `improv-coach drill` compares the options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// At the end of the player's message.
    Append,
    /// As a user message of its own after the player's line.
    Separate,
    /// As a system message after the player's line.
    System,
}

pub const PLACEMENT: Placement = Placement::Append;

impl std::str::FromStr for Placement {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s {
            "append" => Self::Append,
            "separate" => Self::Separate,
            "system" => Self::System,
            _ => anyhow::bail!("placement is append, separate or system"),
        })
    }
}

pub fn with_note(history: &[Message], note: &str, placement: Placement) -> Vec<Message> {
    let mut msgs = history.to_vec();
    match placement {
        Placement::Append => push_merged(&mut msgs, Message::user(note)),
        Placement::Separate => msgs.push(Message::user(note)),
        Placement::System => msgs.push(Message::system(note)),
    }
    msgs
}

// ---------------------------------------------------------------------------------------------
// Checks

/// The form a line must have.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LineRule {
    pub check: Option<Check>,
    pub starts_with: Option<String>,
    pub letter: Option<char>,
}

impl LineRule {
    pub fn for_move(mv: &Move, letter: Option<char>) -> Self {
        Self {
            check: mv.check,
            starts_with: mv.starts_with.clone(),
            letter,
        }
    }

    pub fn for_player(game: &Game, letter: Option<char>) -> Self {
        Self {
            check: game.player.check,
            starts_with: game.player.starts_with.clone(),
            letter,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.check.is_none() && self.starts_with.is_none()
    }

    /// Checks a partner line (without its leading direction, brackets as written). The error is
    /// the reminder for a second try.
    pub fn verify(&self, line: &str) -> std::result::Result<(), String> {
        if self.check == Some(Check::Spoken) && line.contains(['[', '*', '(']) {
            return Err(
                "Say everything out loud as spoken words: describe any action in what \
                        you say, with no brackets or asterisks."
                    .into(),
            );
        }
        let text = strip_brackets(line);
        if text.is_empty() {
            return Err("Say a line.".into());
        }
        match self.check {
            Some(Check::Question) if !ends_with_question(&text) => {
                return Err("Your line must be a question that ends with a question mark.".into());
            }
            Some(Check::Statement) if text.contains('?') => {
                return Err("Your line must be a statement of fact, with no question.".into());
            }
            Some(Check::Letter) => {
                if let Some(l) = self.letter
                    && !starts_with_letter(&text, l)
                {
                    return Err(format!(
                        "The very first word of your line must begin with the letter {l}."
                    ));
                }
            }
            Some(Check::OneWord) if words(&text).len() != 1 => {
                return Err("Say exactly one word.".into());
            }
            Some(Check::OneSentence) if sentences(&text).len() > 1 => {
                return Err("Say exactly one sentence.".into());
            }
            _ => {}
        }
        if let Some(phrase) = &self.starts_with
            && !opens_with(&text, phrase)
        {
            return Err(if ends_with_punctuation(phrase) {
                format!("Your line must open with \"{phrase}\" said on its own, then the detail.")
            } else {
                format!("Your line must start with the words \"{phrase}\".")
            });
        }
        Ok(())
    }

    /// Whether asking again is worth the wait (one-word replies are simply cut to one word).
    pub fn retry_helps(&self) -> bool {
        self.check != Some(Check::OneWord)
    }

    /// Mends a line that still breaks the rule, where code can: None if it cannot.
    pub fn repair(&self, line: &str) -> Option<String> {
        let mut text = strip_brackets(line);
        if text.is_empty() {
            return None;
        }
        if self.check == Some(Check::OneWord) {
            text = first_word(&text)?;
        }
        if self.check == Some(Check::OneSentence) {
            // keep everything up to the end of the first real sentence
            let first = sentences(&text).into_iter().next()?;
            text = text[..first.1].trim().to_string();
        }
        if let Some(phrase) = &self.starts_with
            && !opens_with(&text, phrase)
        {
            if ends_with_punctuation(phrase) {
                // "I know you hid it." -> "I know! You hid it."; "You hid it." -> "I know! You hid it."
                let rest = if starts_with_words(&text, phrase) {
                    let n = words(phrase).len();
                    text.split_whitespace()
                        .skip(n)
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    text.clone()
                };
                let mut chars = rest.chars();
                let first = chars.next()?.to_uppercase().to_string();
                text = format!("{phrase} {first}{}", chars.as_str());
            } else {
                let mut rest = text.chars();
                let first = rest.next()?;
                let first = if text.starts_with("I ") || text.starts_with("I'") {
                    first.to_string()
                } else {
                    first.to_lowercase().to_string()
                };
                text = format!("{phrase} {first}{}", rest.as_str());
            }
        }
        self.verify(&text).ok().map(|()| text)
    }

    /// Why a player's line breaks the rule ("not a question"), or None. Lenient, because the
    /// text comes from speech recognition: a spoken question can lose its question mark.
    pub fn player_break(&self, line: &str) -> Option<String> {
        let text = line.trim();
        if text.is_empty() {
            return None;
        }
        match self.check {
            Some(Check::Question) if !sounds_like_question(text) => {
                return Some("not a question".into());
            }
            Some(Check::Statement) if text.contains('?') => {
                return Some("a question, not a statement".into());
            }
            Some(Check::OneSentence) if sentences(text).len() > 1 => {
                return Some("more than one sentence".into());
            }
            Some(Check::Letter) => {
                if let Some(l) = self.letter
                    && !starts_with_letter(text, l)
                {
                    return Some(format!("did not start with the letter {l}"));
                }
            }
            _ => {}
        }
        if let Some(phrase) = &self.starts_with
            && !starts_with_words(text, phrase)
        {
            return Some(format!("did not start with \"{phrase}\""));
        }
        None
    }
}

/// Words a sentence needs to count: "Oh." or "Yes, dear." before a sentence is not a second one.
const SENTENCE_WORDS: usize = 3;

/// The real sentences in `text`, as (start, end) byte ranges: split after ".", "!" or "?" that is
/// followed by a space, with pieces under SENTENCE_WORDS words joined to the sentence after them
/// (or before, at the end). Titles such as "Mr." do not end a sentence.
fn sentences(text: &str) -> Vec<(usize, usize)> {
    const TITLES: &[&str] = &["mr.", "mrs.", "ms.", "dr.", "st.", "prof."];
    let mut pieces = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    for (i, c) in text.char_indices() {
        let next_is_space = bytes.get(i + 1).is_some_and(|b| b.is_ascii_whitespace());
        if matches!(c, '.' | '!' | '?') && next_is_space {
            let piece = &text[start..=i];
            let last = piece.split_whitespace().last().unwrap_or("").to_lowercase();
            if !TITLES.contains(&last.as_str()) {
                pieces.push((start, i + 1));
                start = i + 1;
            }
        }
    }
    if !text[start..].trim().is_empty() {
        pieces.push((start, text.len()));
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut pending: Option<usize> = None;
    for (s, e) in pieces {
        let s = pending.take().unwrap_or(s);
        if words(&text[s..e]).len() < SENTENCE_WORDS {
            pending = Some(s);
        } else {
            out.push((s, e));
        }
    }
    if let Some(s) = pending {
        match out.last_mut() {
            Some(last) => last.1 = text.len(),
            None => out.push((s, text.len())),
        }
    }
    out
}

/// Lower-case words without punctuation ("Yes, and..." -> ["yes", "and"]).
fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric() || *c == '\'')
                .collect::<String>()
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

fn ends_with_punctuation(phrase: &str) -> bool {
    phrase.trim_end().ends_with(['!', '.', '?', ','])
}

/// Whether `text` opens with `phrase`. A phrase written with closing punctuation ("I know!") must
/// be said on its own: "I know! You hid it." counts, "I know you hid it." does not.
fn opens_with(text: &str, phrase: &str) -> bool {
    if !starts_with_words(text, phrase) {
        return false;
    }
    let Some(end) = phrase
        .trim_end()
        .chars()
        .last()
        .filter(|c| "!.?,".contains(*c))
    else {
        return true;
    };
    text.split_whitespace()
        .nth(words(phrase).len().saturating_sub(1))
        .is_some_and(|token| token.trim_end_matches(['"', '\'', ')']).ends_with(end))
}

fn starts_with_words(text: &str, phrase: &str) -> bool {
    let want = words(phrase);
    let have = words(text);
    have.len() >= want.len() && have[..want.len()] == want[..]
}

fn starts_with_letter(text: &str, letter: char) -> bool {
    text.chars()
        .find(|c| c.is_alphanumeric())
        .is_some_and(|c| c.eq_ignore_ascii_case(&letter))
}

fn ends_with_question(text: &str) -> bool {
    text.trim_end_matches(['"', '\'', ')', ' ']).ends_with('?')
}

const QUESTION_STARTS: &[&str] = &[
    "who",
    "what",
    "where",
    "when",
    "why",
    "how",
    "which",
    "whose",
    "is",
    "are",
    "am",
    "was",
    "were",
    "do",
    "does",
    "did",
    "can",
    "could",
    "will",
    "would",
    "shall",
    "should",
    "may",
    "might",
    "have",
    "has",
    "had",
    "isn't",
    "aren't",
    "don't",
    "doesn't",
    "didn't",
    "can't",
    "won't",
    "wouldn't",
    "shouldn't",
    "haven't",
];

fn sounds_like_question(text: &str) -> bool {
    ends_with_question(text)
        || text.contains('?')
        || words(text)
            .first()
            .is_some_and(|w| QUESTION_STARTS.contains(&w.as_str()))
}

// ---------------------------------------------------------------------------------------------
// A checked partner reply

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Right first time.
    Passed,
    /// Right on the second try.
    Retried,
    /// Mended by code.
    Repaired,
    /// Still breaks the rule; used anyway.
    Failed,
}

#[derive(Debug, Clone)]
pub struct Reply {
    /// Everything the model wrote for this line, in order, and what each broke.
    pub attempts: Vec<Attempt>,
    pub direction: Option<String>,
    /// The line as it will be spoken (no brackets).
    pub text: String,
    pub outcome: Outcome,
    /// What the first try broke, if anything.
    pub first_error: Option<String>,
    /// Tokens used over all tries (Claude only).
    pub tokens: Tokens,
}

/// One try at a partner line.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Attempt {
    pub raw: String,
    /// The check it failed, if any.
    pub error: Option<String>,
}

impl Reply {
    /// The reply as the LLM would have written it: "[direction] line".
    pub fn with_direction(&self) -> String {
        match &self.direction {
            Some(d) => format!("[{d}] {}", self.text),
            None => self.text.clone(),
        }
    }
}

/// Asks for the partner's line and checks it against `rule`: one more try with the reason if it
/// fails, then a repair, then the line as it is.
#[allow(clippy::too_many_arguments)]
pub async fn checked_reply(
    svc: &Services,
    brain: &Brain,
    history: &[Message],
    note: &str,
    rule: &LineRule,
    placement: Placement,
    timeout: Duration,
    repair: bool,
) -> Result<Reply> {
    let mut first_error = None;
    let mut last = (None, String::new());
    let mut tokens = Tokens::default();
    let mut attempts: Vec<Attempt> = Vec::new();
    for attempt in 0..2 {
        let note = match &first_error {
            None => note.to_string(),
            Some(why) => format!("{} Important: {why})", note.trim_end_matches(')')),
        };
        let msgs = with_note(history, &note, placement);
        let (raw, used) = tokio::time::timeout(timeout, brain.complete(&svc.http, &msgs))
            .await
            .map_err(|_| anyhow::anyhow!("LLM gave no reply in {} s", timeout.as_secs()))??;
        tokens += used;
        let (direction, line) = leading_direction(&raw);
        attempts.push(Attempt {
            raw: raw.clone(),
            error: None,
        });
        match rule.verify(line) {
            Ok(()) => {
                return Ok(Reply {
                    attempts,
                    direction,
                    text: strip_brackets(line),
                    outcome: if attempt == 0 {
                        Outcome::Passed
                    } else {
                        Outcome::Retried
                    },
                    first_error,
                    tokens,
                });
            }
            Err(why) => {
                tracing::info!("partner line broke its check ({why}): {raw:?}");
                if let Some(a) = attempts.last_mut() {
                    a.error = Some(why.clone());
                }
                last = (direction, line.to_string());
                if first_error.is_none() {
                    first_error = Some(why);
                }
                if !rule.retry_helps() {
                    break;
                }
            }
        }
    }
    let (direction, line) = last;
    // lean mode: no repairs; a line that still breaks the rule after the retry is used as written
    let (text, outcome) = match repair.then(|| rule.repair(&line)).flatten() {
        Some(t) => (t, Outcome::Repaired),
        None => (strip_brackets(&line), Outcome::Failed),
    };
    Ok(Reply {
        attempts,
        direction,
        text,
        outcome,
        first_error,
        tokens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::characters::{builtin_dir, load_dir};

    fn game(id: &str) -> Game {
        let chars = load_dir(&builtin_dir(), true).unwrap();
        crate::games::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("games/{id}.toml")),
            &chars,
        )
        .unwrap()
    }

    fn rule(check: Option<Check>, starts_with: Option<&str>, letter: Option<char>) -> LineRule {
        LineRule {
            check,
            starts_with: starts_with.map(str::to_string),
            letter,
        }
    }

    #[test]
    fn partner_checks() {
        let q = rule(Some(Check::Question), None, None);
        assert!(q.verify("Is that a whale?").is_ok());
        assert!(q.verify("Is that a whale?\"").is_ok());
        assert!(q.verify("That is a whale.").is_err());
        assert_eq!(q.repair("That is a whale."), None);

        let s = rule(Some(Check::Statement), None, None);
        assert!(s.verify("You always hated boats.").is_ok());
        assert!(s.verify("Remember the boat? You hated it.").is_err());

        let l = rule(Some(Check::Letter), None, Some('C'));
        assert!(l.verify("\"Careful, it bites.\"").is_ok());
        assert!(l.verify("Be careful.").is_err());

        let w = rule(Some(Check::OneWord), None, None);
        assert!(w.verify("dragon").is_ok());
        assert!(!w.retry_helps());
        assert_eq!(w.repair("dragon sneezed loudly").as_deref(), Some("dragon"));

        let y = rule(None, Some("Yes, and"), None);
        assert!(y.verify("Yes and the boat sank.").is_ok());
        assert_eq!(
            y.repair("The boat sank.").as_deref(),
            Some("Yes, and the boat sank.")
        );
        assert_eq!(
            y.repair("I sank it.").as_deref(),
            Some("Yes, and I sank it.")
        );

        let one = rule(Some(Check::OneSentence), None, None);
        assert!(one.verify("Oh. The red hat was your mother's, Mr. Hale.").is_ok());
        assert!(one.verify("The hat was hers. She wore it to the races.").is_err());
        assert_eq!(
            one.repair("The hat was hers. She wore it to the races.").as_deref(),
            Some("The hat was hers.")
        );
        assert_eq!(
            one.player_break("I found the hat. It was in the shed.").as_deref(),
            Some("more than one sentence")
        );
        assert!(one.player_break("Yes, dear. It was in the shed.").is_none());
        assert!(one.player_break("It was in the shed, wasn't it, dear?").is_none());

        let sp = rule(Some(Check::Spoken), None, None);
        assert!(sp.verify("Here, take this. Careful, it's heavy.").is_ok());
        assert!(sp.verify("Here. [hands over a box]").is_err());
        assert_eq!(
            sp.repair("Here. [hands over a box]").as_deref(),
            Some("Here.")
        );
    }

    #[test]
    fn i_know_must_be_said_on_its_own() {
        let r = rule(None, Some("I know!"), None);
        assert!(r.verify("I know! You hid it in the shed.").is_ok());
        assert!(r.verify("I know, and you hid it.").is_err());
        let e = r.verify("I know you hid it in the shed.").unwrap_err();
        assert!(e.contains("said on its own"), "{e}");
        assert_eq!(
            r.repair("I know you hid it in the shed.").as_deref(),
            Some("I know! You hid it in the shed.")
        );
        assert_eq!(
            r.repair("I know, and you hid it.").as_deref(),
            Some("I know! And you hid it.")
        );
        assert_eq!(
            r.repair("You hid it.").as_deref(),
            Some("I know! You hid it.")
        );
        // the player's rule has no punctuation: "I know, ..." and "I know. ..." both count
        let p = rule(None, Some("I know"), None);
        assert_eq!(p.player_break("I know, and you hid it."), None);
    }

    #[test]
    fn every_note_asks_for_one_idea_except_in_one_word_games() {
        let y = game("yes-and");
        assert!(note(&y, &y.move_for(1), &TurnContext::default()).contains(ONE_IDEA));
        let w = game("word-at-a-time");
        assert!(!note(&w, &w.move_for(1), &TurnContext::default()).contains(ONE_IDEA));
    }

    #[test]
    fn player_checks_are_lenient_about_missing_question_marks() {
        let q = rule(Some(Check::Question), None, None);
        assert_eq!(q.player_break("Why is the boat on fire."), None);
        assert_eq!(q.player_break("The boat is on fire?"), None);
        assert_eq!(
            q.player_break("The boat is on fire.").as_deref(),
            Some("not a question")
        );
        let k = rule(None, Some("I know"), None);
        assert_eq!(k.player_break("I know, and you loved it."), None);
        assert!(k.player_break("Yes, and you loved it.").is_some());
        let l = rule(Some(Check::Letter), None, Some('B'));
        assert_eq!(l.player_break("Bring the cake."), None);
        assert!(l.player_break("Get the cake.").is_some());
    }

    #[test]
    fn the_note_carries_the_move_letter_call_out_and_cue() {
        let g = game("questions-only");
        let mut ctx = TurnContext {
            player_broke: true,
            cue: Some(("emotion".into(), "panic".into())),
            cue_is_new: true,
            ..Default::default()
        };
        let n = note(&g, &g.move_for(1), &ctx);
        assert!(n.starts_with('(') && n.ends_with(')'), "{n}");
        assert!(
            n.contains(g.player.on_break.as_deref().unwrap().trim()),
            "{n}"
        );
        assert!(n.contains("just called a new emotion: panic"), "{n}");
        ctx.cue_is_new = false;
        assert!(note(&g, &g.move_for(1), &ctx).contains("still panic"));

        let a = game("alphabet-scene");
        let ctx = TurnContext {
            letter: Some('D'),
            ..Default::default()
        };
        let n = note(&a, &a.move_for(2), &ctx);
        assert!(n.contains("letter D"), "{n}");
        assert!(!n.contains('{'), "placeholders filled: {n}");

        let k = game("i-know");
        let ctx = TurnContext {
            player_line: Some("I know, but I love tacky. Marigolds are better.".into()),
            ..Default::default()
        };
        let n = note(&k, &k.move_for(2), &ctx);
        assert!(
            n.contains("\"but I love tacky. Marigolds are better.\""),
            "{n}"
        );

        let g = game("gift-exchange");
        let ctx = TurnContext {
            clue: Some("ice-cold".into()),
            ..Default::default()
        };
        let n = note(&g, &g.move_for(2), &ctx);
        assert!(n.contains("ice-cold") && !n.contains('{'), "{n}");

        let o = game("one-thing-changes");
        let ctx = TurnContext {
            cue: Some(("change".into(), "it is 1850".into())),
            cue_is_new: true,
            ..Default::default()
        };
        assert!(note(&o, &o.move_for(1), &ctx).contains("Start the scene again from the top"));

        let w = game("word-at-a-time");
        let ctx = TurnContext {
            story: "Once upon a".into(),
            player_line: Some("a".into()),
            ..Default::default()
        };
        let n = note(&w, &w.move_for(1), &ctx);
        assert!(n.contains("\"Once upon a\""), "{n}");
        assert!(
            !n.contains("just said") && !n.contains(NO_NAME),
            "one-word games: {n}"
        );
    }

    #[test]
    fn the_note_quotes_the_user_first_and_says_not_to_name_them() {
        let g = game("gift-exchange");
        let ctx = TurnContext {
            player_line: Some("Watch your step.   The sand is soft.".into()),
            ..Default::default()
        };
        let n = note(&g, &g.move_for(2), &ctx);
        assert!(
            n.starts_with(
                "(The user just said: \"Watch your step. The sand is soft.\". Answer one detail"
            ),
            "{n}"
        );
        assert!(n.ends_with(&format!("{NO_NAME})")), "{n}");
        // I Know quotes the line in its own move: not twice
        let k = game("i-know");
        let ctx = TurnContext {
            player_line: Some("I know, and you hid it.".into()),
            ..Default::default()
        };
        assert_eq!(note(&k, &k.move_for(2), &ctx).matches("just").count(), 1);
        // no line to answer (the partner opens): no quote
        assert!(!note(&g, &g.move_for(1), &TurnContext::default()).contains("just said"));
        // a prompt-response drill acknowledges the answer instead of building on it
        let idea = game("first-second-third-idea");
        let ctx = TurnContext {
            player_line: Some("He wants to race it.".into()),
            ..Default::default()
        };
        let n = note(&idea, &idea.move_for(2), &ctx);
        assert!(n.contains(ACKNOWLEDGE) && !n.contains(ANSWER_FIRST), "{n}");
        // separate one-line scenes: the partner does not answer, it opens the next one
        let quick = game("where-are-we");
        let n = note(&quick, &quick.move_for(2), &ctx);
        assert!(!n.contains("just said") && !n.contains(ACKNOWLEDGE), "{n}");
        assert!(n.contains("New scene"), "{n}");
        // secret card drills: you start, and the partner answers inside your scene
        let card = game("where-card");
        let n = note(&card, &card.move_for(1), &ctx);
        assert!(n.contains("just said") && n.contains(ANSWER_FIRST), "{n}");
        let long = "word ".repeat(40);
        assert!(
            quote(&long).ends_with("word...")
                && quote(&long).split_whitespace().count() == QUOTE_WORDS
        );
    }

    #[test]
    fn notes_can_go_in_three_places() {
        let h = vec![Message::system("S"), Message::user("Hi.")];
        let a = with_note(&h, "(N)", Placement::Append);
        assert_eq!(a.len(), 2);
        assert_eq!(a[1].content, "Hi.\n(N)");
        let s = with_note(&h, "(N)", Placement::Separate);
        assert_eq!((s.len(), s[2].role), (3, "user"));
        let y = with_note(&h, "(N)", Placement::System);
        assert_eq!((y.len(), y[2].role), (3, "system"));
    }
}
