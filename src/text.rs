//! Text shaping between the LLM stream and the TTS: sentence chunking and delivery directions.

const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "st", "prof", "mt", "vs", "etc", "no",
];

/// Splits a stream of LLM text deltas into speakable sentences, so TTS can start on the first
/// sentence while the LLM is still generating the rest.
#[derive(Default)]
pub struct SentenceChunker {
    buf: String,
}

impl SentenceChunker {
    /// Feeds a delta; returns any sentences completed by it.
    pub fn push(&mut self, delta: &str) -> Vec<String> {
        self.buf.push_str(delta);
        let mut out = Vec::new();
        while let Some(end) = self.sentence_end() {
            let sentence: String = self.buf.drain(..end).collect();
            let sentence = sentence.trim();
            if !sentence.is_empty() {
                out.push(sentence.to_string());
            }
        }
        out
    }

    /// Returns whatever is left once the LLM stream is done.
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buf);
        let rest = rest.trim();
        (!rest.is_empty()).then(|| rest.to_string())
    }

    /// Byte index just past a sentence terminator that is followed by whitespace.
    fn sentence_end(&self) -> Option<usize> {
        let chars: Vec<(usize, char)> = self.buf.char_indices().collect();
        for (i, &(pos, c)) in chars.iter().enumerate() {
            if !matches!(c, '.' | '!' | '?') {
                continue;
            }
            // Swallow closing quotes/brackets and repeated terminators ("?!", "...", ".\"").
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j].1, '.' | '!' | '?' | '"' | '\'' | ')' | ']')
            {
                j += 1;
            }
            let &(next_pos, next) = chars.get(j)?;
            if !next.is_whitespace() || (c == '.' && self.is_abbreviation(pos)) {
                continue;
            }
            return Some(next_pos);
        }
        None
    }

    fn is_abbreviation(&self, dot_pos: usize) -> bool {
        let word = self.buf[..dot_pos]
            .rsplit(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap_or("");
        ABBREVIATIONS.contains(&word.to_lowercase().as_str())
    }
}

/// Splits a leading "[direction]" off a reply, e.g. "[nervous, fast] Hello." ->
/// (Some("nervous, fast"), "Hello."). Brackets anywhere else are removed so TTS never reads them.
pub fn split_direction(text: &str) -> (Option<String>, String) {
    let (direction, rest) = leading_direction(text);
    (direction, strip_brackets(rest))
}

/// Like `split_direction`, but leaves the rest as written (brackets included), for checks.
pub fn leading_direction(text: &str) -> (Option<String>, &str) {
    let trimmed = text.trim_start();
    if let Some(stripped) = trimmed.strip_prefix('[')
        && let Some(close) = stripped.find(']')
    {
        let d = stripped[..close].trim();
        let direction = (!d.is_empty()).then(|| d.to_string());
        return (direction, stripped[close + 1..].trim());
    }
    (None, trimmed.trim_end())
}

/// Removes any [bracketed] or *starred* stage directions and tidies whitespace.
pub fn strip_brackets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0u32;
    let mut in_stars = false;
    for c in text.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            '*' => in_stars = !in_stars,
            _ if depth == 0 && !in_stars => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk_all(deltas: &[&str]) -> Vec<String> {
        let mut c = SentenceChunker::default();
        let mut out: Vec<String> = deltas.iter().flat_map(|d| c.push(d)).collect();
        out.extend(c.finish());
        out
    }

    #[test]
    fn splits_streamed_sentences_as_they_complete() {
        let mut c = SentenceChunker::default();
        assert!(c.push("Well, Doctor").is_empty());
        assert!(c.push(", I have to tell you.").is_empty()); // no whitespace after "." yet
        assert_eq!(
            c.push(" The spaceship"),
            vec!["Well, Doctor, I have to tell you."]
        );
        assert_eq!(c.finish().as_deref(), Some("The spaceship"));
    }

    #[test]
    fn keeps_abbreviations_quotes_and_double_punctuation_together() {
        assert_eq!(
            chunk_all(&["Dr. Patel said \"No way!\" ", "Really?! Yes... ", "fine"]),
            vec!["Dr. Patel said \"No way!\"", "Really?!", "Yes...", "fine"]
        );
    }

    #[test]
    fn leading_direction_is_split_off_and_other_brackets_removed() {
        assert_eq!(
            split_direction("[nervous, fast] Is that *gulps* a [whispers] dragon?"),
            (
                Some("nervous, fast".to_string()),
                "Is that a dragon?".to_string()
            )
        );
        assert_eq!(
            split_direction("No direction here."),
            (None, "No direction here.".to_string())
        );
    }
}
