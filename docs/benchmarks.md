# Voice stack benchmarks (DGX Spark GB10)

Measured 2026-10-18, warm (first request after start excluded), one stack running, nothing else on the GPU
except where noted. Times are wall clock from the HTTP request to the event.

## Cascaded pipeline

| Stage | Service | Result | Verdict |
|---|---|---|---|
| STT | whisper-server v1.9.5, large-v3-turbo, CUDA, :8771 | 3 s clip: ~110 ms (first call 215 ms) | go - Parakeet not needed |
| LLM | vLLM Gemma 4 26B-A4B NVFP4, :8000, `enable_thinking: false` | first token 45-255 ms, first full sentence 390-500 ms, 2-sentence reply ~0.7-0.9 s | go; later replaced by llama.cpp (see LLM server section) |
| TTS fast | Kokoro-FastAPI v0.9.0 (torch 2.8 cu129), :8880 | whole-sentence synthesis: short line ~100 ms, long line ~200 ms (it does not stream inside a sentence) | go |
| TTS expressive | faster-qwen3-tts v6.15.0-streaming, 0.6B-Base, :8023, per-line `instruct` | first audio: chunk 12 ~460 ms, chunk 6 ~245 ms, chunk 4 ~180-290 ms; RTF 0.45-0.62 | go, use `chunk_size=4` (see contention below) |

### GPU contention: TTS while vLLM is generating

| TTS | first audio, GPU to itself | first audio while Gemma generates |
|---|---|---|
| Kokoro | ~180 ms | ~400 ms (2x) |
| Qwen3-TTS chunk 6 | ~250-280 ms | ~2,640 ms (10x) |
| Qwen3-TTS chunk 4 | ~180-200 ms | ~2,490 ms (13x) |

Qwen3-TTS (CUDA graphs, many small kernels) loses badly when time-sliced against vLLM. While on
vLLM, the pipeline let the short reply finish before starting Qwen3; after the move to llama.cpp
(which slows Qwen3 only ~1.3x) every game streams per sentence. `chunk_size=4` is kept.

### End to end (scripted WebSocket client streaming real speech in real time)

Measured from the VAD end-of-turn decision to the first partner audio sent to the browser (add
`END_OF_TURN_MS` for what the player feels; it was 500 ms for these runs and is now 1000 ms):

| Game (TTS) | warm turns | first turn (cold) |
|---|---|---|
| Yes, And (Kokoro, streamed per sentence) | 675-906 ms | ~1,390 ms |
| Emotional Rollercoaster (Qwen3, chunk 6, streamed) | 1,120-1,300 ms | - |
| Emotional Rollercoaster (Qwen3, chunk 4, full reply first) | 940-1,140 ms | - |

Barge-in: speaking over the partner flushed playback ~320 ms after speech onset (`BARGE_IN_MS=300`).

Notes:
- Gemma thinking must stay off; reasoning on is the usual cause of 5-7 s replies reported on the forum.
- Kokoro logs a capability 12.1 warning (cu129 wheels carry sm_120 kernels); it runs fine.
- Qwen3-TTS reference voices are calm Kokoro reads (`bm_george`, `bf_emma`), so a partner keeps the same
  identity in either TTS. Embeddings are cached as `<voice>.0.6b.pt` next to the WAVs.
- HF cache mounts must include all of `hub/` (snapshot -> repo blobs -> `hub/blobs/` links are relative).

## LLM server: vLLM vs llama.cpp (2026-10-18)

Same model family on both, run one at a time with Kokoro and Qwen3-TTS up and nothing else on the
GPU: vLLM `RedHatAI/gemma-4-26B-A4B-it-NVFP4` (the shared Infrastructure compose, gpu-mem 0.4) vs
llama.cpp b11429 `gemma-4-26B-A4B-it-UD-Q4_K_XL.gguf`, text only (no mmproj), flags
`-c 16384 -np 1 -ngl 99 --jinja -fa on --load-mode none`. Partner requests: Yes, And system prompt +
4 turns of history, thinking off, 18 measured replies after 2 warm-ups.

| | vLLM (NVFP4) | llama.cpp (Q4_K_XL) |
|---|---|---|
| Time to healthy | 172 s | 11 s |
| Unified memory used | ~51 GiB (pre-allocates KV) | ~18 GiB |
| First token (median) | 65 ms | 130 ms |
| First full sentence (median, min-max) | 335 ms (249-593) | 403 ms (343-617) |
| Full reply, ~30 tokens (median) | 658 ms | 648 ms |
| Decode, 300-token generation | 49.5 tok/s | 52.3 tok/s |
| Kokoro first audio: alone / while LLM generates | 183 / 416 ms | 178 / 312 ms |
| Qwen3-TTS first audio: alone / while LLM generates | 337 / **2,491 ms** | 375 / **478 ms** |
| End to end, Kokoro game (warm turns) | 656-840 ms | 721-734 ms |
| End to end, Qwen3 game, full reply first | 1,036-1,159 ms | 1,071-1,197 ms |
| End to end, Qwen3 game, streamed per sentence | 1,120-1,300 ms (earlier run) | 948-1,064 ms |

Findings:
- Reply speed is a wash: vLLM starts ~70 ms sooner, llama.cpp finishes a reply as fast and decodes
  slightly faster. End to end the two are within run-to-run noise.
- llama.cpp shares the GPU far better. vLLM makes Qwen3-TTS ~7x slower while it generates;
  llama.cpp ~1.3x. With llama.cpp the "wait for the full reply" workaround for Qwen3 games is no
  longer needed (streaming per sentence is ~100 ms faster and copes better with long replies).
- llama.cpp needs a third of the memory and starts in seconds instead of ~3 minutes.
- Quality spot check: both stay in character with specific, accepting lines (samples in the run logs);
  no difference noticed at this sample size.
- This llama.cpp build no longer accepts `--no-mmap`; the equivalent is `--load-mode none`.

Decision (2026-10-19): switched to llama.cpp, with improv-coach's own text-only llama-server on
:8772 (not shared with alamy-prep's :8060, whose start script stops it on exit). Qwen3 games now
stream per sentence like Kokoro games. Whole stack (whisper + llama + both TTS) starts in ~22 s and
uses ~29 GiB.

After the switch (same scripted test, 2 runs per game):

| Game | warm turns | cold first turn |
|---|---|---|
| Yes, And (Kokoro) | 816-1,099 ms (median ~870) | ~1,750 ms |
| Emotional Rollercoaster (Qwen3, streamed) | 933-1,164 ms (median ~1,080) | ~1,580 ms |

Trade-off accepted: Kokoro games are ~100-150 ms slower than on vLLM (vLLM gets the first sentence
out ~70 ms sooner, plus run-to-run noise); Qwen3 games are the same or slightly faster. In return:
a third of the memory, start-up in seconds, and no 7x Qwen3 slowdown when replies run long.

## Not pursued: PersonaPlex (full duplex)

Dropped 2026-10-18 before measuring: turn-taking latency is acceptable to the user. For reference,
NVIDIA/personaplex#3 reports stock ~102 ms/frame on GB10 (fails the 80 ms real-time budget) and
~47 ms/frame with a community optimisation stack; forum results were mixed.

## All games on Qwen3-TTS with designed voices (2026-10-19)

Every game moved from Kokoro to Qwen3-TTS (0.6B streaming clone of voices designed with the 1.7B
VoiceDesign model; now the characters in `characters/`). Scripted client, warm turns, end-of-turn decision to first
partner audio:

| Game | reply | TTS first audio |
|---|---|---|
| Yes, And (EN_M_Everyman) | 1,100-1,150 ms | ~195 ms |
| Expert Interview (EN_F_Host) | 1,140-1,390 ms | 500-565 ms |
| Word at a Time (EN_M_Storyteller, one word) | 557-576 ms | ~190 ms |

About 0.2-0.3 s slower than Kokoro for sentence replies, in exchange for per-line delivery
directions and a distinct character per game. Casting all 8 voices (3 takes each) took ~3 minutes.

## Qwen3-TTS takes that never end (2026-10-19)

Live scenes showed two symptoms: the partner's line on screen but no sound (I Know, Questions Only),
and replies that "slowed down" late in a scene. Both were the same failure: with some delivery
directions Qwen3-TTS does not finish the take. Reproduced with "stern, professional" on a 15-word
line: 40 s of audio, 69% silence - 6 s of silence before the line, then 13 s after it, then stray
murmurs. Deterministic for that text + direction; the same line without a direction is a normal 4 s.

Fix (`SpeechGate` in src/scene.rs): drop leading silence, stop a take after 1.2 s of trailing
silence, and if a take has no speech in its first 3 s of audio, regenerate it without the
direction. Backstops: audio capped at 4 s + 0.8 s per word, 15 s stall timeout, 30 s LLM timeout.
The failing line now plays 3.3 s of clean speech, 3.6 s after the request. Normal takes also start
with ~0.6 s of silence, which is now trimmed.

2026-11-03: the gate counted anything under -35 dBFS as silence and dropped all of it at a line's
end, which took the soft end of the last word too (0.1-0.5 s; Leanne's lines sounded unfinished,
though Whisper still heard every word). It now plays the first 300 ms of that quiet, faded out.

## Partner reacting to the user's offer (2026-10-19)

In a live I Know scene the partner ignored the user's added detail ("I'm so jealous") and switched to
a new grievance of its own (rules 7 and 8). Replaying that exact moment 5 times: without a reminder
5/5 replies started a new accusation; with a one-line reminder on the latest user message
(prompts/partner-turn-reminder.md) 6/6 reacted to the confession first and none denied it ("It's
devastating to hear you finally admit it after twenty-five years..."); some still add a second
grievance after reacting. Questions Only kept answering only in questions. Not used for
Word at a Time (one-word replies).
