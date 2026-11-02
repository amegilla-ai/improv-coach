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

#[derive(Deserialize)]
struct Response {
    text: String,
}

pub async fn transcribe(http: &reqwest::Client, url: &str, pcm16k: &[i16]) -> Result<String> {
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
    if is_phantom(text, secs) {
        tracing::info!("ignored whisper phantom {text:?} from {secs:.1} s of audio");
        return Ok(String::new());
    }
    Ok(text.to_string())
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
    fn wav_round_trips_samples() {
        let samples: Vec<i16> = (0..1600).map(|i| ((i * 37) % 2000 - 1000) as i16).collect();
        let bytes = wav_bytes(&samples);
        let mut r = hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(r.spec().sample_rate, SAMPLE_RATE);
        let back: Vec<i16> = r.samples::<i16>().map(|s| s.unwrap()).collect();
        assert_eq!(back, samples);
    }
}
