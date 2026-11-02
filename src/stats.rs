//! Numbers about a scene that code counts from the transcript (no model needed): shown under the
//! coach's notes and given to the coach as facts.

use std::collections::HashMap;

use serde::Serialize;

use crate::store::{Session, Speaker};

/// The player's habit worth naming: the same opening words on this many lines or more.
const REPEAT_AT_LEAST: usize = 3;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SceneStats {
    pub your_lines: usize,
    pub partner_lines: usize,
    /// Average words in the player's lines.
    pub avg_words: f32,
    pub longest_words: usize,
    /// The player's lines that broke the game's rule.
    pub rule_breaks: usize,
    /// Most-used opening words, e.g. ("do you think", 4), when used on 3 lines or more.
    pub repeated_opening: Option<(String, usize)>,
    /// Times the player cut the partner off.
    pub interruptions: usize,
    /// Median time from the end of the player's line to the partner's first sound.
    pub partner_reply_ms: Option<u64>,
}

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

pub fn scene_stats(s: &Session) -> SceneStats {
    let yours: Vec<Vec<String>> = s
        .transcript
        .iter()
        .filter(|l| l.speaker == Speaker::Player)
        .map(|l| words(&l.text))
        .collect();
    let mut openings: HashMap<String, usize> = HashMap::new();
    for w in yours.iter().filter(|w| w.len() >= 3) {
        *openings.entry(w[..3].join(" ")).or_default() += 1;
    }
    let repeated_opening = openings
        .into_iter()
        .filter(|(_, n)| *n >= REPEAT_AT_LEAST)
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)));
    let mut replies: Vec<u64> = s.turns.iter().filter_map(|t| t.to_first_audio_ms).collect();
    replies.sort_unstable();
    let total: usize = yours.iter().map(Vec::len).sum();
    SceneStats {
        your_lines: yours.len(),
        partner_lines: s
            .transcript
            .iter()
            .filter(|l| l.speaker == Speaker::Partner)
            .count(),
        avg_words: if yours.is_empty() {
            0.0
        } else {
            total as f32 / yours.len() as f32
        },
        longest_words: yours.iter().map(Vec::len).max().unwrap_or(0),
        rule_breaks: s
            .transcript
            .iter()
            .filter(|l| l.broke_rule.is_some())
            .count(),
        repeated_opening,
        interruptions: s.transcript.iter().filter(|l| l.interrupted).count(),
        partner_reply_ms: replies.get(replies.len() / 2).copied(),
    }
}

impl SceneStats {
    /// One line for the coach's prompt.
    pub fn for_coach(&self) -> String {
        let mut parts = vec![
            format!("{} lines from the user", self.your_lines),
            format!("{:.0} words per line on average", self.avg_words),
            format!("{} that broke the game's rule", self.rule_breaks),
        ];
        if let Some((opening, n)) = &self.repeated_opening {
            parts.push(format!("{n} lines start \"{opening}...\""));
        }
        if self.interruptions > 0 {
            parts.push(format!("{} interruptions", self.interruptions));
        }
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Line, TurnMetrics};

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
    fn counts_lines_words_breaks_openings_and_reply_time() {
        let mut s = Session::new("questions-only", "Questions Only", "cascaded", "rain", 1000);
        s.transcript = vec![
            line(Speaker::Partner, "Is that your umbrella?"),
            line(Speaker::Player, "Do you think I should change my shoes?"),
            line(Speaker::Partner, "Why?"),
            line(Speaker::Player, "Do you think we should run?"),
            line(Speaker::Player, "Do you think, honestly, that I'm fit?"),
            line(Speaker::Player, "It is raining."),
        ];
        s.transcript[5].broke_rule = Some("not a question".into());
        s.turns = [900, 1500, 1200]
            .iter()
            .map(|&ms| TurnMetrics {
                to_first_audio_ms: Some(ms),
                ..Default::default()
            })
            .collect();
        let st = scene_stats(&s);
        assert_eq!((st.your_lines, st.partner_lines, st.rule_breaks), (4, 2, 1));
        assert_eq!(st.repeated_opening, Some(("do you think".into(), 3)));
        assert_eq!(st.longest_words, 8);
        assert_eq!(st.partner_reply_ms, Some(1200));
        assert!(st.for_coach().contains("3 lines start \"do you think...\""));
    }

    #[test]
    fn an_opening_used_twice_is_not_a_habit() {
        let mut s = Session::new("yes-and", "Yes, And", "cascaded", "x", 1000);
        s.transcript = vec![
            line(Speaker::Player, "Yes and the boat sank."),
            line(Speaker::Player, "Yes and the boat sank again."),
        ];
        assert_eq!(scene_stats(&s).repeated_opening, None);
    }
}
