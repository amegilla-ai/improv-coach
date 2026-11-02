//! Speech-to-text via whisper-server (whisper.cpp, large-v3-turbo).

use anyhow::{Context, Result};
use serde::Deserialize;

pub const SAMPLE_RATE: u32 = 16_000;

/// Whisper's usual output on silence or noise; never treat these as a line of dialogue.
const NON_SPEECH: &[&str] = &[
    "[BLANK_AUDIO]",
    "(silence)",
    "[ Silence ]",
    "[MUSIC]",
    "(music)",
];

/// Phrases whisper is known to invent from a breath or a short noise. Only dropped when the
/// sound was short, so a genuine longer line that happens to be "Thank you" still counts.
const PHANTOMS: &[&str] = &[
    "thank you",
    "thank you very much",
    "thanks",
    "thanks for watching",
    "thank you for watching",
    "bye",
    "bye bye",
    "you",
    "please subscribe",
];
/// Utterances shorter than this (including 250 ms of lead-in and the 1 s end-of-turn silence, so
/// about 0.5 s of sound) may be phantoms. A real "Thank you." is about 0.7 s of speech, so it
/// comes to ~2 s of audio: the old limit of 3 s threw such lines away (seen 2026-10-19, 2.7 s).
const PHANTOM_MAX_SECS: f32 = 1.8;
/// More sound than a phantom phrase takes to say: 0.4 s plus 0.4 s a word (1.2 s for "Thank
/// you"). Measured 2026-11-02 on TTS clips: "Thank you." is 0.5-0.65 s of sound and "Thank you
/// very much." about 1.0 s, while the phantoms seen that day came from 1.4-2.2 s of thinking
/// noises ("hmm", breathing).
fn phantom_max_voiced_secs(phrase: &str) -> f32 {
    0.4 + 0.4 * phrase.split_whitespace().count() as f32
}
/// A 20 ms frame counts as sound when its peak reaches this (of 32767): quiet room noise and the
/// end-of-turn silence stay below it.
const VOICED_PEAK: i16 = 1000;

/// Seconds of the utterance that have sound in them (20 ms frames whose peak reaches
/// VOICED_PEAK), as opposed to the lead-in and end-of-turn silence.
pub fn voiced_secs(pcm16k: &[i16]) -> f32 {
    let frame = SAMPLE_RATE as usize / 50;
    let loud = pcm16k
        .chunks(frame)
        .filter(|f| f.iter().any(|s| s.unsigned_abs() >= VOICED_PEAK as u16))
        .count();
    loud as f32 * 0.02
}

/// What whisper made of one utterance.
#[derive(Debug, Default)]
pub struct Heard {
    /// The line, or empty when nothing real was heard.
    pub text: String,
    /// A phrase whisper invented and that was dropped.
    pub phantom: Option<String>,
    pub voiced_secs: f32,
}

/// True when whisper's text is most likely invented rather than heard: a known phantom phrase
/// from a very short sound, or from far more sound than the phrase takes to say.
pub fn is_phantom_heard(text: &str, audio_secs: f32, voiced_secs: f32) -> bool {
    let norm = normalise(text);
    is_phantom(text, audio_secs)
        || (PHANTOMS.contains(&norm.as_str()) && voiced_secs > phantom_max_voiced_secs(&norm))
}

fn normalise(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
        .trim()
        .to_string()
}

/// True when whisper's text is most likely invented rather than heard.
pub fn is_phantom(text: &str, audio_secs: f32) -> bool {
    let t = text.trim();
    if NON_SPEECH.iter().any(|n| t.eq_ignore_ascii_case(n)) {
        return true;
    }
    let norm: String = t
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    audio_secs < PHANTOM_MAX_SECS && PHANTOMS.contains(&norm.trim())
}

// verbose_json would add whisper's confidence, but costs ~100 ms a line (measured 2026-11-02:
// 225 ms against 120 ms)
#[derive(Deserialize)]
struct Response {
    text: String,
}

pub async fn transcribe(http: &reqwest::Client, url: &str, pcm16k: &[i16]) -> Result<Heard> {
    let form = reqwest::multipart::Form::new()
        .part(
            "file",
            reqwest::multipart::Part::bytes(wav_bytes(pcm16k)).file_name("utterance.wav"),
        )
        .text("response_format", "json")
        .text("temperature", "0.0");
    let resp: Response = http
        .post(url)
        .multipart(form)
        .send()
        .await
        .context("whisper-server unreachable")?
        .error_for_status()?
        .json()
        .await?;
    let text = resp.text.trim();
    let secs = pcm16k.len() as f32 / SAMPLE_RATE as f32;
    let voiced = voiced_secs(pcm16k);
    if is_phantom_heard(text, secs, voiced) {
        tracing::info!(
            "ignored whisper phantom {text:?} from {secs:.1} s of audio ({voiced:.1} s voiced)"
        );
        return Ok(Heard {
            phantom: Some(text.to_string()),
            voiced_secs: voiced,
            ..Heard::default()
        });
    }
    Ok(Heard {
        text: text.to_string(),
        phantom: None,
        voiced_secs: voiced,
    })
}

pub fn wav_bytes(pcm16k: &[i16]) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::with_capacity(44 + pcm16k.len() * 2));
    {
        let mut w = hound::WavWriter::new(&mut cursor, spec).expect("in-memory wav");
        for &s in pcm16k {
            w.write_sample(s).expect("in-memory wav");
        }
        w.finalize().expect("in-memory wav");
    }
    cursor.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phantom_phrases_are_dropped_only_from_short_sounds() {
        assert!(is_phantom("Thank you.", 1.5));
        assert!(is_phantom(" Thanks for watching!", 1.2));
        assert!(is_phantom("[BLANK_AUDIO]", 9.0));
        assert!(
            !is_phantom("Thank you.", 2.7),
            "about 1.5 s of sound: a real line is kept"
        );
        assert!(!is_phantom("Thank you.", 4.0), "a long, real line is kept");
        assert!(
            !is_phantom("Thank you, doctor.", 1.5),
            "more than the phantom itself"
        );
        assert!(!is_phantom("Yes.", 1.0));
    }

    #[test]
    fn a_phantom_phrase_from_long_thinking_noises_is_dropped() {
        // 2026-11-02: "Thank you." from 3.5 s of audio, about 2 s of it humming
        assert!(is_phantom_heard("Thank you.", 3.5, 2.0));
        assert!(
            !is_phantom_heard("Thank you.", 2.7, 0.7),
            "a real Thank you: kept"
        );
        assert!(
            !is_phantom_heard("Thank you very much.", 2.9, 1.1),
            "a real Thank you very much: kept"
        );
        assert!(
            !is_phantom_heard("Thank you for coming, everyone.", 4.0, 2.0),
            "a longer line: kept"
        );
    }

    #[test]
    fn voiced_time_counts_only_frames_with_sound() {
        let mut pcm = vec![0i16; 16_000]; // 1 s of silence
        pcm.extend(std::iter::repeat_n(4000i16, 8_000)); // 0.5 s of sound
        pcm.extend(std::iter::repeat_n(200i16, 16_000)); // 1 s of room noise
        assert!((voiced_secs(&pcm) - 0.5).abs() < 0.03);
    }

    #[test]
    fn wav_round_trips_samples() {
        let samples: Vec<i16> = (0..1600).map(|i| ((i * 37) % 2000 - 1000) as i16).collect();
        let bytes = wav_bytes(&samples);
        let mut r = hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(r.spec().sample_rate, SAMPLE_RATE);
        let back: Vec<i16> = r.samples::<i16>().map(|s| s.unwrap()).collect();
        assert_eq!(back, samples);
    }
}
