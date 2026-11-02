//! Text-to-speech: Kokoro (fast) or Qwen3-TTS (per-line emotion), both OpenAI `/audio/speech`.
//! Both return raw PCM: 24 kHz, mono, signed 16-bit little endian.

use anyhow::{Context, Result, bail};
use bytes::Bytes;
use futures_util::Stream;
use serde_json::json;

use crate::games::TtsEngine;

/// Both engines return 24 kHz mono 16-bit PCM.
pub const SAMPLE_RATE: u32 = 24_000;

/// Codec frames per streamed Qwen3 chunk (12 = 1 s). 4 gives ~190 ms to first audio on GB10 with
/// the GPU to itself, still faster than real time (RTF ~0.5; docs/benchmarks.md).
const QWEN3_CHUNK_SIZE: u32 = 4;

pub struct TtsUrls {
    pub kokoro: String,
    pub qwen3: String,
}

pub async fn speak(
    http: &reqwest::Client,
    urls: &TtsUrls,
    engine: TtsEngine,
    voice: &str,
    text: &str,
    instruct: Option<&str>,
) -> Result<impl Stream<Item = reqwest::Result<Bytes>> + use<>> {
    let (url, body) = match engine {
        TtsEngine::Kokoro => (
            format!("{}/audio/speech", urls.kokoro),
            json!({"model": "kokoro", "input": text, "voice": voice, "response_format": "pcm", "stream": true}),
        ),
        TtsEngine::Qwen3 => {
            let mut body = json!({"model": "tts-1", "input": text, "voice": voice,
                                  "response_format": "pcm", "chunk_size": QWEN3_CHUNK_SIZE});
            if let Some(i) = instruct {
                body["instruct"] = json!(i);
            }
            (format!("{}/audio/speech", urls.qwen3), body)
        }
    };
    let resp = http
        .post(&url)
        .json(&body)
        .send()
        .await
        .with_context(|| format!("TTS unreachable: {url}"))?;
    if !resp.status().is_success() {
        bail!(
            "TTS error {}: {}",
            resp.status(),
            resp.text().await.unwrap_or_default()
        );
    }
    Ok(resp.bytes_stream())
}

/// Re-frames a byte stream into whole 16-bit samples (a chunk can end mid-sample).
#[derive(Default)]
pub struct SampleAligner {
    carry: Option<u8>,
}

impl SampleAligner {
    pub fn align(&mut self, chunk: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(chunk.len() + 1);
        if let Some(b) = self.carry.take() {
            out.push(b);
        }
        out.extend_from_slice(chunk);
        if out.len() % 2 == 1 {
            self.carry = out.pop();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligner_never_emits_half_samples() {
        let mut a = SampleAligner::default();
        assert_eq!(a.align(&[1, 2, 3]), vec![1, 2]);
        assert_eq!(a.align(&[4]), vec![3, 4]);
        assert_eq!(a.align(&[5, 6]), vec![5, 6]);
    }
}
