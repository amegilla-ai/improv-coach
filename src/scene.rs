//! One improv scene over a WebSocket: VAD turn-taking, the cascaded partner (STT -> LLM -> TTS),
//! barge-in, host cues, transcript and per-turn latency.
//!
//! Browser -> server: binary = mic PCM (16 kHz mono s16le); text = {"type":"end"} |
//!   {"type":"playback","playing":bool}
//! Server -> browser: binary = partner PCM (24 kHz mono s16le); text = setup | state | line |
//!   metrics | cue | flush | error | ended (see `send_json` call sites)

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use axum::extract::ws::{Message as WsMessage, WebSocket};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::games::{self, Game, TtsEngine};
use crate::llm::{Brain, Message};
use crate::rules::{self, LineRule, TurnContext};
use crate::store::{Line, Session, Speaker, Store, TurnMetrics};
use crate::suggest;
use crate::text::{SentenceChunker, split_direction, strip_brackets};
use crate::trace::Trace;
use crate::{stt, tts};

const FRAME: usize = 256; // earshot frame: 16 ms at 16 kHz
const FRAME_MS: u64 = 16;
/// Give up on a TTS stream that sends nothing for this long (it would otherwise hold the scene).
const TTS_STALL: Duration = Duration::from_secs(15);
/// Longest a partner reply may take to generate (normally ~1 s).
const LLM_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Services {
    pub http: reqwest::Client,
    pub stt_url: String,
    pub llm_url: String,
    pub llm_model: String,
    pub tts: tts::TtsUrls,
}

#[derive(Clone, Copy)]
pub struct VadConfig {
    pub threshold: f32,
    /// Silence that ends a turn. Adds directly to perceived latency.
    pub end_of_turn_ms: u64,
    /// Sustained speech needed to interrupt the partner.
    pub barge_in_ms: u64,
    /// Shorter utterances are treated as noise.
    pub min_utterance_ms: u64,
    /// Quieter sounds (peak sample) are breaths or bumps, not speech: whisper turns them into
    /// phantom lines such as "Thank you.".
    pub min_peak: i16,
}

// ---------------------------------------------------------------------------------------------
// Endpointing

#[derive(Debug, PartialEq)]
pub enum VadEvent {
    Start,
    End {
        pcm: Vec<i16>,
        speech_ms: u64,
        peak: i16,
    },
}

/// Turns per-frame voice scores into utterances, keeping a short pre-roll so word onsets survive.
pub struct Endpointer {
    threshold: f32,
    start_frames: u32,
    end_frames: u32,
    preroll: VecDeque<i16>,
    preroll_max: usize,
    in_speech: bool,
    run: u32,
    silence: u32,
    speech_frames: u32,
    utterance: Vec<i16>,
    peak: i16,
}

impl Endpointer {
    pub fn new(cfg: &VadConfig) -> Self {
        Self {
            threshold: cfg.threshold,
            start_frames: 4, // 64 ms of voice to open an utterance
            end_frames: (cfg.end_of_turn_ms / FRAME_MS).max(1) as u32,
            preroll: VecDeque::new(),
            preroll_max: 16 * 250, // 250 ms
            in_speech: false,
            run: 0,
            silence: 0,
            speech_frames: 0,
            utterance: Vec::new(),
            peak: 0,
        }
    }

    pub fn push(&mut self, frame: &[i16], score: f32) -> Option<VadEvent> {
        let voiced = score >= self.threshold;
        if !self.in_speech {
            self.preroll.extend(frame.iter().copied());
            while self.preroll.len() > self.preroll_max {
                self.preroll.pop_front();
            }
            self.run = if voiced { self.run + 1 } else { 0 };
            if self.run >= self.start_frames {
                self.in_speech = true;
                self.speech_frames = self.run;
                self.silence = 0;
                self.run = 0;
                self.utterance = self.preroll.drain(..).collect();
                self.peak = frame.iter().map(|s| s.saturating_abs()).max().unwrap_or(0);
                return Some(VadEvent::Start);
            }
            return None;
        }
        self.utterance.extend_from_slice(frame);
        if voiced {
            self.peak = frame
                .iter()
                .map(|s| s.saturating_abs())
                .fold(self.peak, i16::max);
        }
        if voiced {
            self.speech_frames += 1;
            self.silence = 0;
        } else {
            self.silence += 1;
        }
        if self.silence >= self.end_frames {
            self.in_speech = false;
            let speech_ms = self.speech_frames as u64 * FRAME_MS;
            return Some(VadEvent::End {
                pcm: std::mem::take(&mut self.utterance),
                speech_ms,
                peak: self.peak,
            });
        }
        None
    }

    /// Loudest voiced sample in the current utterance (0 when not in speech).
    pub fn peak(&self) -> i16 {
        if self.in_speech { self.peak } else { 0 }
    }

    /// Voiced time in the current utterance (0 when not in speech).
    pub fn speech_ms(&self) -> u64 {
        if self.in_speech {
            self.speech_frames as u64 * FRAME_MS
        } else {
            0
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Conversation history for the LLM

/// Lines of the scene the partner sees. A small model loses the thread in a long transcript, and
/// later lines would cost more than earlier ones; the rules arrive fresh each turn anyway.
pub const HISTORY_LINES: usize = 12;

/// Builds alternating user/assistant messages from the last `HISTORY_LINES` of the transcript.
/// Host cues are folded into the user side.
#[cfg(test)]
pub fn build_messages(system: &str, transcript: &[Line], cue_label: &str) -> Vec<Message> {
    build_messages_with(system, transcript, cue_label, Some(HISTORY_LINES))
}

/// Like `build_messages`, with the number of recent lines to show (None: the whole scene, for a
/// strong brain that can use earlier details).
pub fn build_messages_with(
    system: &str,
    transcript: &[Line],
    cue_label: &str,
    limit: Option<usize>,
) -> Vec<Message> {
    let mut msgs = vec![Message::system(system)];
    let mut start = limit.map_or(0, |n| transcript.len().saturating_sub(n));
    // a cut transcript starts on one of the player's lines, as a scene does
    while start > 0
        && transcript
            .get(start)
            .is_some_and(|l| l.speaker == Speaker::Partner)
    {
        start += 1;
    }
    let recent = &transcript[start.min(transcript.len())..];
    if recent
        .first()
        .is_some_and(|l| l.speaker == Speaker::Partner)
    {
        msgs.push(Message::user("(Begin the scene.)"));
    }
    for line in recent {
        let m = match line.speaker {
            Speaker::Player => Message::user(line.text.clone()),
            Speaker::Host => {
                Message::user(format!("(Host cue: the {cue_label} is now {}.)", line.text))
            }
            Speaker::Partner if line.interrupted => Message::assistant(format!("{} --", line.text)),
            Speaker::Partner => Message::assistant(line.text.clone()),
        };
        push_merged(&mut msgs, m);
    }
    msgs
}

pub fn push_merged(msgs: &mut Vec<Message>, m: Message) {
    match msgs.last_mut() {
        Some(last) if last.role == m.role && last.role != "system" => {
            last.content.push('\n');
            last.content.push_str(&m.content);
        }
        _ => msgs.push(m),
    }
}

// ---------------------------------------------------------------------------------------------
// One partner turn (runs as its own task so barge-in can abort it)

struct TurnInput {
    id: u64,
    pcm: Option<Vec<i16>>,
    history: Vec<Message>,
    game: Arc<Game>,
    /// The host's current cue (emotion, genre, change), if the game has cues.
    cue: Option<String>,
    /// Alphabet games: the letters the partner's reply and the player's line must start with.
    partner_letter: Option<char>,
    player_letter: Option<char>,
    /// Whether the player's line is checked against the game's rule (not when it continues the
    /// previous line, or before the rule's `from_line`).
    check_player: bool,
    /// A host cue was called since the partner's last line.
    cue_is_new: bool,
    /// The start of the player's line when this audio continues it.
    line_so_far: Option<String>,
    /// The game's clue for this line (Gift Exchange), for {clue}.
    clue: Option<String>,
    /// Every word said so far, for one-word games.
    story: String,
    /// Which of the partner's lines this is (1 = its first): picks the game's move.
    partner_line: usize,
    speech_end: Instant,
    /// Who writes the partner's line.
    brain: Arc<Brain>,
    trace: Trace,
}

/// One-word games: every word said so far (both players, in order) as one line, without the
/// full stops STT adds to each word.
fn story_words<'a>(lines: impl IntoIterator<Item = &'a str>) -> String {
    lines
        .into_iter()
        .flat_map(str::split_whitespace)
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Qwen3-TTS delivery direction implied by the current cue.
fn cue_delivery(game: &Game, cue: Option<&str>) -> Option<String> {
    let cue = cue?;
    match game.cue_label.as_str() {
        "emotion" => Some(cue.to_string()),
        "genre" => Some(format!("in the style of {cue}")),
        _ => None,
    }
}

enum TurnEvent {
    /// The player's words, and how they broke the game's rule (if they did).
    UserLine(u64, String, Option<String>),
    NoSpeech(u64),
    PartnerSentence(u64, String),
    Done(u64, TurnMetrics),
    Failed(u64, String),
    /// The host finished generating the opening announcement.
    Announced(u64),
}

/// Kokoro voice for the host's announcement (distinct from every game's partner voice).
const HOST_VOICE: &str = "af_heart";

fn announcement(game: &Game, suggestion: &str) -> String {
    let who = if game.partner_starts {
        "Your partner starts."
    } else {
        "You start."
    };
    if game.suggestion_is_opener() {
        // the partner says it as its first line: announcing it too would say it twice
        return format!("{}. {who} Lights up!", game.name);
    }
    format!(
        "{}. Your suggestion is: {suggestion}. {who} Lights up!",
        game.name
    )
}

/// Speaks the opening announcement so the player hears something at once and knows who starts.
async fn announce(
    svc: Arc<Services>,
    id: u64,
    text: String,
    out: mpsc::Sender<WsMessage>,
    ev: mpsc::Sender<TurnEvent>,
) {
    let result = async {
        let stream = tts::speak(
            &svc.http,
            &svc.tts,
            TtsEngine::Kokoro,
            HOST_VOICE,
            &text,
            None,
        )
        .await?;
        let mut stream = std::pin::pin!(stream);
        let mut aligner = tts::SampleAligner::default();
        while let Some(chunk) = stream.next().await {
            let bytes = aligner.align(&chunk?);
            if !bytes.is_empty() && out.send(WsMessage::Binary(bytes.into())).await.is_err() {
                break;
            }
        }
        anyhow::Ok(())
    }
    .await;
    if let Err(e) = result {
        tracing::warn!("announcement failed: {e:#}");
    }
    let _ = ev.send(TurnEvent::Announced(id)).await;
}

fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

async fn run_turn(
    svc: Arc<Services>,
    input: TurnInput,
    out: mpsc::Sender<WsMessage>,
    ev: mpsc::Sender<TurnEvent>,
) {
    let id = input.id;
    if let Err(e) = turn_inner(&svc, input, &out, &ev).await {
        tracing::warn!("turn {id} failed: {e:#}");
        let _ = ev.send(TurnEvent::Failed(id, format!("{e:#}"))).await;
    }
}

async fn turn_inner(
    svc: &Services,
    input: TurnInput,
    out: &mpsc::Sender<WsMessage>,
    ev: &mpsc::Sender<TurnEvent>,
) -> Result<()> {
    let TurnInput {
        id,
        pcm,
        mut history,
        game,
        cue,
        partner_letter,
        player_letter,
        check_player,
        cue_is_new,
        line_so_far,
        clue,
        mut story,
        partner_line,
        speech_end,
        brain,
        trace,
    } = input;
    let mut m = TurnMetrics::default();
    let delivery = cue_delivery(&game, cue.as_deref());
    let mut player_broke = false;
    let mut player_line = None;

    if let Some(pcm) = pcm {
        let t = Instant::now();
        let heard = stt::transcribe(&svc.http, &svc.stt_url, &pcm).await?;
        m.stt_ms = ms(t.elapsed());
        let text = heard.text;
        if text.is_empty() {
            trace.event(
                "no_speech",
                json!({"turn": id, "stt_ms": m.stt_ms, "phantom": heard.phantom,
                       "voiced_secs": heard.voiced_secs}),
            );
            let _ = ev.send(TurnEvent::NoSpeech(id)).await;
            return Ok(());
        }
        let broke = if check_player {
            LineRule::for_player(&game, player_letter).player_break(&text)
        } else {
            None
        };
        if let Some(why) = &broke {
            tracing::info!("turn {id}: the player's line broke the rule: {why}");
        }
        player_broke = broke.is_some();
        trace.event(
            "player",
            json!({"turn": id, "text": text, "stt_ms": m.stt_ms,
                   "voiced_secs": heard.voiced_secs,
                   "continues_line": line_so_far.is_some(), "broke_rule": broke}),
        );
        let _ = ev.send(TurnEvent::UserLine(id, text.clone(), broke)).await;
        story = story_words([story.as_str(), text.as_str()]);
        player_line = Some(match &line_so_far {
            Some(start) => format!("{start} {text}"),
            None => text.clone(),
        });
        push_merged(&mut history, Message::user(text));
    }

    let mv = game.move_for_mode(partner_line, brain.lean());
    let ctx = TurnContext {
        player_broke,
        letter: partner_letter,
        story,
        player_line,
        cue: cue.map(|c| (game.cue_label.clone(), c)),
        cue_is_new,
        clue,
    };
    let note = rules::note(&game, &mv, &ctx);
    let rule = LineRule::for_move(&mv, partner_letter);
    tracing::info!("turn {id}: note {note:?}");
    trace.event(
        "partner_turn",
        json!({"turn": id, "partner_line": partner_line, "move": mv.say, "note": note,
               "checked": !rule.is_empty(), "messages_before_note": history.len().saturating_sub(1)}),
    );

    let mut chunker = SentenceChunker::default();
    let mut direction: Option<String> = None;
    let mut first_sentence = true;
    let llm_start = Instant::now();

    if !rule.is_empty() {
        // A checked line is written in full and checked before any of it is spoken.
        let reply = rules::checked_reply(
            svc,
            &brain,
            &history,
            &note,
            &rule,
            rules::PLACEMENT,
            LLM_TIMEOUT,
            !brain.lean(),
        )
        .await?;
        let took = ms(llm_start.elapsed());
        m.llm_first_token_ms = Some(took);
        m.llm_first_sentence_ms = Some(took);
        m.check = Some(reply.outcome);
        m.tokens = brain.is_claude().then_some(reply.tokens);
        trace.event(
            "attempts",
            json!({"turn": id, "attempts": reply.attempts, "outcome": reply.outcome,
                   "tokens": reply.tokens, "ms": took}),
        );
        tracing::info!(
            "turn {id}: checked reply in {took} ms, {:?} (first try: {:?})",
            reply.outcome,
            reply.first_error
        );
        let mut sentences = chunker.push(&reply.with_direction());
        sentences.extend(chunker.finish());
        for s in sentences {
            say(
                svc,
                &game,
                &s,
                &mut first_sentence,
                &mut direction,
                delivery.as_deref(),
                out,
                ev,
                id,
                speech_end,
                &mut m,
                &trace,
            )
            .await?;
        }
        let _ = ev.send(TurnEvent::Done(id, m)).await;
        return Ok(());
    }

    let history = rules::with_note(&history, &note, rules::PLACEMENT);
    let (tx, mut rx) = mpsc::channel::<String>(64);
    // A reply takes ~1 s; a stuck LLM stream must not hold the scene in "partner thinking".
    let llm = async {
        let tokens = tokio::time::timeout(LLM_TIMEOUT, brain.stream(&svc.http, &history, tx))
            .await
            .map_err(|_| {
                anyhow::anyhow!("LLM gave no complete reply in {} s", LLM_TIMEOUT.as_secs())
            })??;
        let llm_ms = ms(llm_start.elapsed());
        tracing::info!("turn {id}: LLM finished in {llm_ms} ms");
        anyhow::Ok((tokens, llm_ms))
    };
    // Speak each sentence as soon as it is complete, while the LLM writes the rest. With llama.cpp
    // this barely slows either TTS (docs/benchmarks.md); under vLLM, Qwen3-TTS slowed ~7x.
    let mut raw_reply = String::new();
    let speak = async {
        let mut sentences = Vec::new();
        while let Some(delta) = rx.recv().await {
            m.llm_first_token_ms
                .get_or_insert_with(|| ms(llm_start.elapsed()));
            raw_reply.push_str(&delta);
            sentences.extend(chunker.push(&delta));
            if !sentences.is_empty() {
                m.llm_first_sentence_ms
                    .get_or_insert_with(|| ms(llm_start.elapsed()));
            }
            for s in sentences.drain(..) {
                say(
                    svc,
                    &game,
                    &s,
                    &mut first_sentence,
                    &mut direction,
                    delivery.as_deref(),
                    out,
                    ev,
                    id,
                    speech_end,
                    &mut m,
                    &trace,
                )
                .await?;
            }
        }
        if let Some(s) = chunker.finish() {
            m.llm_first_sentence_ms
                .get_or_insert_with(|| ms(llm_start.elapsed()));
            say(
                svc,
                &game,
                &s,
                &mut first_sentence,
                &mut direction,
                delivery.as_deref(),
                out,
                ev,
                id,
                speech_end,
                &mut m,
                &trace,
            )
            .await?;
        }
        anyhow::Ok(())
    };
    let (llm_result, speak_result) = tokio::join!(llm, speak);
    let (tokens, llm_ms) = llm_result?;
    speak_result?;
    trace.event(
        "reply",
        json!({"turn": id, "raw": raw_reply, "tokens": tokens, "llm_ms": llm_ms}),
    );
    m.tokens = brain.is_claude().then_some(tokens);
    let _ = ev.send(TurnEvent::Done(id, m)).await;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn say(
    svc: &Services,
    game: &Game,
    sentence: &str,
    first_sentence: &mut bool,
    direction: &mut Option<String>,
    delivery: Option<&str>,
    out: &mpsc::Sender<WsMessage>,
    ev: &mpsc::Sender<TurnEvent>,
    id: u64,
    speech_end: Instant,
    m: &mut TurnMetrics,
    trace: &Trace,
) -> Result<()> {
    let text = if *first_sentence {
        *first_sentence = false;
        let (d, rest) = split_direction(sentence);
        if d.is_some() {
            *direction = d;
        }
        rest
    } else {
        strip_brackets(sentence)
    };
    if text.is_empty() {
        return Ok(());
    }
    let _ = ev.send(TurnEvent::PartnerSentence(id, text.clone())).await;
    let instruct = match (delivery, direction.as_deref()) {
        (Some(e), Some(d)) => Some(format!("{e}; {d}")),
        (Some(e), None) => Some(e.to_string()),
        (None, d) => d.map(str::to_string),
    };
    let tts_start = Instant::now();
    let stop = speak_line(
        svc,
        game,
        &text,
        instruct.as_deref(),
        out,
        id,
        speech_end,
        tts_start,
        m,
        trace,
    )
    .await?;
    if stop == Some(GateStop::NoSpeech) && instruct.is_some() {
        // Some directions make Qwen3-TTS pad a line with silence and never finish it; the same
        // line without a direction comes out normally.
        tracing::warn!("turn {id}: direction {instruct:?} gave no speech, retrying without it");
        trace.event(
            "tts_retry",
            json!({"turn": id, "direction": instruct, "text": text}),
        );
        speak_line(
            svc, game, &text, None, out, id, speech_end, tts_start, m, trace,
        )
        .await?;
    }
    Ok(())
}

/// Streams one TTS take to the browser through a `SpeechGate`. Returns why the gate stopped it.
#[allow(clippy::too_many_arguments)]
async fn speak_line(
    svc: &Services,
    game: &Game,
    text: &str,
    instruct: Option<&str>,
    out: &mpsc::Sender<WsMessage>,
    id: u64,
    speech_end: Instant,
    tts_start: Instant,
    m: &mut TurnMetrics,
    trace: &Trace,
) -> Result<Option<GateStop>> {
    let take_start = Instant::now();
    let stream = tts::speak(
        &svc.http,
        &svc.tts,
        TtsEngine::Qwen3,
        &game.voice,
        text,
        instruct,
    )
    .await?;
    let mut stream = std::pin::pin!(stream);
    let mut aligner = tts::SampleAligner::default();
    let mut gate = SpeechGate::default();
    // Backstop: never more audio than the words could need.
    let words = text.split_whitespace().count() as f64;
    let max_samples = ((4.0 + 0.8 * words) * tts::SAMPLE_RATE as f64) as usize;
    let mut sent = 0usize;
    let mut stop = None;
    loop {
        let chunk = match tokio::time::timeout(TTS_STALL, stream.next()).await {
            Ok(Some(chunk)) => chunk?,
            Ok(None) => break,
            Err(_) => anyhow::bail!("TTS stalled for {} s on {text:?}", TTS_STALL.as_secs()),
        };
        let bytes = aligner.align(&chunk);
        let samples: Vec<i16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c))
            .collect();
        let (to_send, gate_stop) = gate.push(&samples);
        sent += to_send.len();
        send_audio(out, &to_send, speech_end, tts_start, m).await;
        if gate_stop.is_some() {
            stop = gate_stop;
            break;
        }
        if sent > max_samples {
            tracing::warn!(
                "turn {id}: TTS ran past {words} words' length, cutting it off: {text:?}"
            );
            stop = Some(GateStop::EndOfLine);
            break;
        }
    }
    if stop.is_none() {
        let rest = gate.finish();
        sent += rest.len();
        send_audio(out, &rest, speech_end, tts_start, m).await;
    }
    trace.event(
        "speak",
        json!({"turn": id, "text": text, "voice": game.voice, "direction": instruct,
               "audio_secs": sent as f64 / tts::SAMPLE_RATE as f64,
               "tts_ms": ms(take_start.elapsed()), "stop": format!("{stop:?}")}),
    );
    tracing::info!(
        "turn {id}: spoke {:.1} s in {} ms ({}, direction {:?}, stop {:?}): {text:?}",
        sent as f64 / tts::SAMPLE_RATE as f64,
        ms(take_start.elapsed()),
        game.voice,
        instruct,
        stop
    );
    Ok(stop)
}

async fn send_audio(
    out: &mpsc::Sender<WsMessage>,
    samples: &[i16],
    speech_end: Instant,
    tts_start: Instant,
    m: &mut TurnMetrics,
) {
    if samples.is_empty() {
        return;
    }
    if m.to_first_audio_ms.is_none() {
        m.tts_first_audio_ms = Some(ms(tts_start.elapsed()));
        m.to_first_audio_ms = Some(ms(speech_end.elapsed()));
        let _ = out
            .send(text_msg(
                json!({"type": "state", "state": "partner_speaking"}),
            ))
            .await;
    }
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let _ = out.send(WsMessage::Binary(bytes.into())).await;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateStop {
    /// No speech in the first seconds of the take.
    NoSpeech,
    /// Speech followed by a long silence: the line is over (or the model is padding it).
    EndOfLine,
}

/// Watches TTS audio as it streams. Qwen3-TTS sometimes fails to end a line: with some delivery
/// directions it pads it with seconds of silence before and after, plus stray murmurs. The gate
/// drops leading silence, stops at a long trailing silence, and reports a take that never speaks.
/// The first `KEEP_TAIL` of the quiet at a line's end is played, faded out: it holds the soft end of
/// the last word (below `QUIET_PEAK`), and cutting it there sounded like the line was cut off.
#[derive(Default)]
pub struct SpeechGate {
    window: Vec<i16>,
    started: bool,
    lead: usize,
    held: Vec<i16>,
    trail: usize,
}

impl SpeechGate {
    const WINDOW: usize = tts::SAMPLE_RATE as usize / 10; // 100 ms
    const QUIET_PEAK: i16 = 600; // about -35 dBFS
    const MAX_LEAD: usize = 3 * tts::SAMPLE_RATE as usize;
    const MAX_TRAIL: usize = 12 * tts::SAMPLE_RATE as usize / 10; // 1.2 s
    const KEEP_TAIL: usize = 3 * tts::SAMPLE_RATE as usize / 10; // 300 ms

    /// Feeds samples; returns the audio to play now, and a reason to stop if the take is done.
    pub fn push(&mut self, samples: &[i16]) -> (Vec<i16>, Option<GateStop>) {
        self.window.extend_from_slice(samples);
        let mut out = Vec::new();
        while self.window.len() >= Self::WINDOW {
            let w: Vec<i16> = self.window.drain(..Self::WINDOW).collect();
            let quiet = w.iter().map(|s| s.saturating_abs()).max().unwrap_or(0) < Self::QUIET_PEAK;
            if !self.started {
                if quiet {
                    self.lead += w.len();
                    if self.lead >= Self::MAX_LEAD {
                        return (out, Some(GateStop::NoSpeech));
                    }
                } else {
                    self.started = true;
                    out.extend(w);
                }
            } else if quiet {
                self.trail += w.len();
                self.held.extend(w);
                if self.trail >= Self::MAX_TRAIL {
                    out.extend(self.tail(Vec::new()));
                    return (out, Some(GateStop::EndOfLine));
                }
            } else {
                // a pause inside the line: play it
                out.append(&mut self.held);
                self.trail = 0;
                out.extend(w);
            }
        }
        (out, None)
    }

    /// End of the stream: the rest of the audio, without trailing silence.
    pub fn finish(&mut self) -> Vec<i16> {
        let rest = std::mem::take(&mut self.window);
        let loud = rest.iter().any(|s| s.saturating_abs() >= Self::QUIET_PEAK);
        if self.started && loud {
            let mut out = std::mem::take(&mut self.held);
            out.extend(rest);
            out
        } else if self.started {
            self.tail(rest)
        } else {
            Vec::new()
        }
    }

    /// The start of the quiet held at the end of a line (and `rest`), faded out to silence.
    fn tail(&mut self, rest: Vec<i16>) -> Vec<i16> {
        let mut out = std::mem::take(&mut self.held);
        out.extend(rest);
        out.truncate(Self::KEEP_TAIL);
        let n = out.len() as f32;
        for (i, s) in out.iter_mut().enumerate() {
            *s = (*s as f32 * (1.0 - i as f32 / n)) as i16;
        }
        out
    }
}

fn text_msg(v: Value) -> WsMessage {
    WsMessage::Text(v.to_string().into())
}

// ---------------------------------------------------------------------------------------------
// The scene session

pub struct SceneDeps {
    pub services: Arc<Services>,
    pub store: Arc<Store>,
    pub vad: VadConfig,
    /// Who writes the partner's lines this scene, and its id ("local", "haiku").
    pub brain: Arc<Brain>,
    pub brain_id: String,
}

struct Scene {
    deps: SceneDeps,
    game: Arc<Game>,
    barge_in: bool,
    out: mpsc::Sender<WsMessage>,
    ev_tx: mpsc::Sender<TurnEvent>,
    ev_rx: mpsc::Receiver<TurnEvent>,
    session: Session,
    system: String,
    t0: Instant,
    /// The scene's full text trace (trace.rs).
    trace: Trace,
    detector: earshot::Detector,
    endpointer: Endpointer,
    frame_buf: Vec<i16>,
    /// Mic samples received, and the loudest since the last level log line.
    mic_samples: u64,
    mic_peak: i16,
    /// Everything the mic sent, kept only when DEBUG_MIC_DIR is set (troubleshooting).
    mic_record: Option<Vec<i16>>,
    barged_this_utterance: bool,
    /// The turn id of a host reading (opening announcement, a card): speech during it is a new
    /// line, never the player continuing their last one.
    host_turn: Option<u64>,
    turn: Option<JoinHandle<()>>,
    turn_id: u64,
    /// Audio of the running turn until its transcript arrives (re-used if the turn is aborted).
    pending_pcm: Option<Vec<i16>>,
    carry_pcm: Vec<i16>,
    carried_turn: Option<u64>,
    /// Player line that the next transcript continues (the player paused mid-line).
    merge_into: Option<usize>,
    /// Partner line still being generated.
    partner_line: Option<usize>,
    /// Partner line fully generated but possibly still playing in the browser.
    audible_line: Option<usize>,
    client_playing: bool,
    /// The host's current cue (emotion, genre, change).
    cue: Option<String>,
    cue_idx: usize,
    /// A cue is due (its timer fired) but waits for a quiet moment.
    cue_pending: bool,
    /// Cues called so far, and how many the partner had seen at its last turn.
    cues_called: usize,
    cues_seen: usize,
    /// Walks the game's clues from a random start.
    clue_idx: usize,
    /// Set when the game's line limit is reached: end now, or once the last reply has played.
    end_requested: bool,
    end_after_playback: bool,
}

pub async fn run(
    socket: WebSocket,
    mut deps: SceneDeps,
    game: Arc<Game>,
    barge_in: bool,
    character: crate::characters::Character,
) -> Option<String> {
    // Per-game turn-taking: fast games (one word at a time) need shorter pauses and short words.
    if let Some(ms) = game.end_of_turn_ms {
        deps.vad.end_of_turn_ms = ms;
    }
    if game.one_word() {
        deps.vad.min_utterance_ms = deps.vad.min_utterance_ms.min(100);
    }
    let (mut sink, mut stream) = socket.split();
    let (out, mut out_rx) = mpsc::channel::<WsMessage>(512);
    let writer = tokio::spawn(async move {
        while let Some(m) = out_rx.recv().await {
            if sink.send(m).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let past = deps.store.list().unwrap_or_default();
    let recent: Vec<String> = past
        .iter()
        // a drill only avoids its own recent suggestions: other games' elaborate ones pull it away
        // from plain ones; a game only avoids other games', not the drills' (their one-line
        // openers, listed as "recently used", made Gemma write a game's suggestion as a line)
        .filter(|s| match game.skill {
            Some(_) => s.game_id == game.id,
            None => s.skill.is_none(),
        })
        .take(suggest::RECENT)
        .map(|s| s.suggestion.clone())
        .collect();
    // secret card drills: no card from this drill's last few sessions comes up again, and no card
    // the player gave a thumbs down
    let recent_cards: Vec<String> = past
        .iter()
        .filter(|s| s.game_id == game.id)
        .take(suggest::RECENT_CARD_SESSIONS)
        .flat_map(|s| s.cards.iter().cloned())
        .chain(deps.store.bad_cards())
        .collect();
    // secret card drills: the cards are the suggestions, so do not wait for an invented one
    let (invented, picks) = if game.card.is_some() {
        (None, Vec::new())
    } else {
        suggest::fresh(&deps.services, &game, &recent, nanos as u64).await
    };
    let invented_ok = invented.is_some();
    let suggestion = invented.unwrap_or_else(|| suggest::stock(&game, &recent, nanos as u64));
    tracing::info!(
        "scene start: {} (barge-in {barge_in}), suggestion: {suggestion}",
        game.id
    );
    let mut session = Session::new(
        &game.id,
        &game.name,
        "cascaded",
        &suggestion,
        deps.vad.end_of_turn_ms,
    );
    // record the character actually played, even when it was the game's default
    session.brain = Some(deps.brain_id.clone());
    session.skill = game.skill.clone();
    if let Some(cat) = &game.card {
        // one card per player line; a scene without max_lines gets plenty
        let n = game.max_lines.map_or(20, |m| m / 2 + 1);
        session.cards = suggest::deal(cat, n, suggest::random_seed(), &recent_cards);
    }
    session.partner = games::PartnerChoice {
        character: Some(character.id.clone()),
    };
    let t0 = Instant::now();
    let trace = Trace::open(&deps.store.trace_path(&session.id), t0);
    trace.event(
        "suggestion",
        json!({
            "suggestion": suggestion,
            "invented": invented_ok,
            "ingredients": picks.iter().map(|(c, v)| json!({c: v})).collect::<Vec<_>>(),
        }),
    );
    let (ev_tx, ev_rx) = mpsc::channel(256);
    let mut scene = Scene {
        system: games::partner_system_prompt(&game, &suggestion, &character),
        endpointer: Endpointer::new(&deps.vad),
        deps,
        game: game.clone(),
        barge_in,
        out: out.clone(),
        ev_tx,
        ev_rx,
        session,
        t0,
        trace,
        detector: earshot::Detector::default(),
        frame_buf: Vec::with_capacity(FRAME * 4),
        mic_samples: 0,
        mic_peak: 0,
        mic_record: std::env::var_os("DEBUG_MIC_DIR").map(|_| Vec::new()),
        barged_this_utterance: false,
        host_turn: None,
        turn: None,
        turn_id: 0,
        pending_pcm: None,
        carry_pcm: Vec::new(),
        carried_turn: None,
        merge_into: None,
        partner_line: None,
        audible_line: None,
        client_playing: false,
        cue: None,
        cue_idx: nanos as usize,
        cue_pending: false,
        cues_called: 0,
        cues_seen: 0,
        clue_idx: nanos as usize / 7,
        end_requested: false,
        end_after_playback: false,
    };

    scene.trace.event(
        "scene",
        json!({
            "session": scene.session.id,
            "game": serde_json::to_value(&*game).unwrap_or_default(),
            "character": serde_json::to_value(&character).unwrap_or_default(),
            "suggestion": suggestion,
            "brain": scene.deps.brain_id,
            "barge_in": barge_in,
            "end_of_turn_ms": scene.deps.vad.end_of_turn_ms,
            "history_lines": HISTORY_LINES,
            "system_prompt": scene.system,
        }),
    );
    let shown = (!game.suggestion_is_opener()).then_some(&suggestion);
    scene.send(json!({"type": "setup", "suggestion": shown, "game": {
        "id": game.id, "name": game.name, "how_to_play": game.how_to_play,
        "minutes": game.minutes, "partner_starts": game.partner_starts},
        "partner": {"id": character.id, "name": character.name, "summary": character.summary}}));
    // the first card is on screen before anything is said, and read out after the game's name
    let first_card = scene.show_player_card();
    let opening = match first_card {
        Some(card) => format!("{}. You start. {card}", game.name),
        None => announcement(&game, &suggestion),
    };
    scene.turn_id += 1;
    scene.host_turn = Some(scene.turn_id);
    scene.turn = Some(tokio::spawn(announce(
        scene.deps.services.clone(),
        scene.turn_id,
        opening,
        out.clone(),
        scene.ev_tx.clone(),
    )));
    scene.send(json!({"type": "state", "state": "announcing"}));

    let scene_end = tokio::time::sleep(Duration::from_secs(game.minutes as u64 * 60));
    tokio::pin!(scene_end);
    let cue_period = Duration::from_secs(game.cue_every_secs.max(1) as u64);
    let mut cues = tokio::time::interval_at(tokio::time::Instant::now() + cue_period, cue_period);
    let has_cues = !game.cues.is_empty();

    loop {
        tokio::select! {
            msg = stream.next() => match msg {
                Some(Ok(WsMessage::Binary(b))) => scene.on_audio(&b),
                Some(Ok(WsMessage::Text(t))) => {
                    let v: Value = serde_json::from_str(&t).unwrap_or_default();
                    match v["type"].as_str() {
                        Some("end") => break,
                        Some("playback") => {
                            scene.client_playing = v["playing"].as_bool().unwrap_or(false);
                            if !scene.client_playing {
                                scene.audible_line = None;
                                if scene.end_after_playback {
                                    scene.end_requested = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break,
            },
            Some(ev) = scene.ev_rx.recv() => scene.on_event(ev),
            _ = cues.tick(), if has_cues => scene.cue_pending = true,
            _ = &mut scene_end => break,
        }
        // a due cue waits for a quiet moment: nobody speaking, and a line from the player since
        // the last cue (so a new emotion or genre is not stacked on one nobody has played yet)
        if scene.cue_pending && scene.cue_ready() {
            scene.cue_pending = false;
            scene.next_cue();
        }
        if scene.end_requested {
            tracing::info!("scene over (line limit or last line said)");
            break;
        }
    }

    scene.finish();
    // the session id, when the partner said something there is to review
    let played = scene
        .session
        .transcript
        .iter()
        .any(|l| l.speaker == Speaker::Partner)
        .then(|| scene.session.id.clone());
    drop(scene);
    drop(out);
    let _ = writer.await;
    played
}

impl Scene {
    fn send(&self, v: Value) {
        // try_send: never block the session loop on a slow browser
        let _ = self.out.try_send(text_msg(v));
    }

    fn now_ms(&self) -> u64 {
        ms(self.t0.elapsed())
    }

    fn turn_running(&self) -> bool {
        self.turn.as_ref().is_some_and(|h| !h.is_finished())
    }

    fn partner_active(&self) -> bool {
        self.turn_running() || self.client_playing
    }

    fn on_audio(&mut self, bytes: &[u8]) {
        self.frame_buf.extend(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes(*c)),
        );
        while self.frame_buf.len() >= FRAME {
            let frame: Vec<i16> = self.frame_buf.drain(..FRAME).collect();
            self.mic_peak = frame
                .iter()
                .map(|s| s.saturating_abs())
                .fold(self.mic_peak, i16::max);
            self.mic_samples += FRAME as u64;
            if let Some(rec) = self.mic_record.as_mut() {
                rec.extend_from_slice(&frame);
            }
            if self.mic_samples % (stt::SAMPLE_RATE as u64 * 10) < FRAME as u64 {
                // every ~10 s: proof that audio arrives, and how loud (peak of 32767)
                tracing::info!(
                    "mic: {} s received, peak level {}",
                    self.mic_samples / 16_000,
                    self.mic_peak
                );
                self.mic_peak = 0;
            }
            let score = self.detector.predict_i16(&frame);
            match self.endpointer.push(&frame, score) {
                Some(VadEvent::Start) => {
                    self.barged_this_utterance = false;
                    if !self.partner_active() {
                        self.send(json!({"type": "state", "state": "user_speaking"}));
                    }
                }
                Some(VadEvent::End {
                    pcm,
                    speech_ms,
                    peak,
                }) => self.on_utterance(pcm, speech_ms, peak),
                None => {}
            }
            if !self.barged_this_utterance
                && self.endpointer.speech_ms() >= self.deps.vad.min_utterance_ms
                && self.endpointer.peak() >= self.deps.vad.min_peak
                && self.turn_running()
                && self.host_turn != Some(self.turn_id)
                && !self.client_playing
            {
                // Still talking and the partner has not made a sound yet: not an interruption,
                // the player is finishing their line (any echo risk only starts with partner audio).
                self.barged_this_utterance = true;
                self.continue_line();
            }
            if self.barge_in
                && !self.barged_this_utterance
                && self.endpointer.speech_ms() >= self.deps.vad.barge_in_ms
                && self.endpointer.peak() >= self.deps.vad.min_peak
                && self.partner_active()
            {
                self.barged_this_utterance = true;
                self.interrupt();
            }
        }
    }

    /// Drops the partner's not-yet-audible reply so the new speech joins the player's last line.
    fn continue_line(&mut self) {
        while let Ok(ev) = self.ev_rx.try_recv() {
            self.on_event(ev);
        }
        if self.client_playing {
            return; // the reply became audible meanwhile: that is an interruption, not a pause
        }
        if let Some(h) = self.turn.take() {
            h.abort();
        }
        // The reply was never heard: drop its queued audio and take its text back off the screen.
        self.send(json!({"type": "flush"}));
        if let Some(i) = self.partner_line.take() {
            self.session.transcript.truncate(i);
            self.send(json!({"type": "retract", "index": i}));
        }
        if let Some(pcm) = self.pending_pcm.take() {
            // not transcribed yet: send both parts to STT together
            self.carry_pcm = pcm;
            self.carried_turn = Some(self.turn_id);
        } else if self
            .session
            .transcript
            .last()
            .is_some_and(|l| l.speaker == Speaker::Player)
        {
            // already transcribed: append the next transcript to that line
            self.merge_into = Some(self.session.transcript.len() - 1);
        }
        tracing::info!("player kept talking: partner reply cancelled, line continues");
        self.trace
            .event("continue_line", json!({"turn": self.turn_id}));
        self.send(json!({"type": "state", "state": "user_speaking"}));
    }

    fn on_utterance(&mut self, pcm: Vec<i16>, speech_ms: u64, peak: i16) {
        tracing::info!(
            "utterance: {speech_ms} ms of speech, peak {peak}, partner active: {}",
            self.partner_active()
        );
        let too_quiet = peak < self.deps.vad.min_peak;
        if speech_ms < self.deps.vad.min_utterance_ms || too_quiet || self.partner_active() {
            // noise (too short or too quiet), or speech over the partner that did not count
            // as an interruption (likely echo)
            self.trace.event(
                "ignored",
                json!({"speech_ms": speech_ms, "peak": peak, "too_quiet": too_quiet,
                       "partner_active": self.partner_active()}),
            );
            if !self.partner_active() {
                self.send(json!({"type": "state", "state": "listening"}));
            }
            return;
        }
        self.start_turn(Some(pcm));
    }

    fn start_turn(&mut self, pcm: Option<Vec<i16>>) {
        let pcm_is_some = pcm.is_some();
        let pcm = pcm.map(|p| {
            let mut all = std::mem::take(&mut self.carry_pcm);
            all.extend(p);
            all
        });
        self.turn_id += 1;
        self.pending_pcm = pcm.clone();
        let continues_line = self.merge_into.is_some();
        let (partner_letter, player_letter) = self.letters(pcm_is_some);
        let spoken = self
            .session
            .transcript
            .iter()
            .filter(|l| l.speaker != Speaker::Host);
        let partner_lines = spoken
            .clone()
            .filter(|l| l.speaker == Speaker::Partner)
            .count();
        let player_lines = spoken
            .clone()
            .filter(|l| l.speaker == Speaker::Player)
            .count();
        // the line being answered: a new one, or the last one continued
        let player_line = if continues_line {
            player_lines
        } else {
            player_lines + 1
        };
        let cue_is_new = self.cues_called != self.cues_seen;
        let clue = (!self.game.clues.is_empty()).then(|| {
            self.clue_idx = (self.clue_idx + 1) % self.game.clues.len();
            self.game.clues[self.clue_idx].clone()
        });
        self.cues_seen = self.cues_called;
        let story = if self.game.one_word() {
            story_words(spoken.map(|l| l.text.as_str()))
        } else {
            String::new()
        };
        let input = TurnInput {
            id: self.turn_id,
            pcm,
            history: build_messages_with(
                &self.system,
                self.game.current_take(&self.session.transcript),
                &self.game.cue_label,
                (!self.deps.brain.lean()).then_some(HISTORY_LINES),
            ),
            game: self.game.clone(),
            cue: self.cue.clone(),
            partner_letter,
            player_letter,
            check_player: !continues_line && player_line >= self.game.player.from_line,
            cue_is_new,
            clue,
            line_so_far: self
                .merge_into
                .map(|i| self.session.transcript[i].text.clone()),
            story,
            partner_line: partner_lines + 1,
            speech_end: Instant::now(),
            brain: self.deps.brain.clone(),
            trace: self.trace.clone(),
        };
        let svc = self.deps.services.clone();
        self.turn = Some(tokio::spawn(run_turn(
            svc,
            input,
            self.out.clone(),
            self.ev_tx.clone(),
        )));
        self.send(json!({"type": "state", "state": "thinking"}));
    }

    fn interrupt(&mut self) {
        self.trace.event("interrupt", json!({"turn": self.turn_id}));
        // Apply anything the turn already reported before cutting it off.
        while let Ok(ev) = self.ev_rx.try_recv() {
            self.on_event(ev);
        }
        if let Some(h) = self.turn.take() {
            h.abort();
        }
        if let Some(pcm) = self.pending_pcm.take() {
            // the player kept talking before we even had their words: keep the audio for the next turn
            self.carry_pcm = pcm;
            self.carried_turn = Some(self.turn_id);
        }
        if let Some(i) = self.partner_line.take().or(self.audible_line.take()) {
            self.session.transcript[i].interrupted = true;
            self.send_line(i);
        }
        self.audible_line = None;
        self.client_playing = false;
        self.send(json!({"type": "flush"}));
        self.send(json!({"type": "state", "state": "user_speaking"}));
    }

    fn on_event(&mut self, ev: TurnEvent) {
        match ev {
            TurnEvent::UserLine(id, text, broke_rule) => {
                if self.carried_turn == Some(id) {
                    return; // its audio was carried into the next turn
                }
                if id == self.turn_id {
                    self.pending_pcm = None;
                }
                self.audible_line = None;
                if let Some(i) = self.merge_into.take() {
                    self.session.transcript[i].text.push(' ');
                    self.session.transcript[i].text.push_str(&text);
                    self.send_line(i);
                    if self.said_last_line(i) {
                        self.end_on_player_line();
                    }
                    return;
                }
                let at_ms = self.now_ms();
                self.session.transcript.push(Line {
                    speaker: Speaker::Player,
                    text,
                    at_ms,
                    interrupted: false,
                    broke_rule,
                });
                let i = self.session.transcript.len() - 1;
                self.send_line(i);
                self.save_progress();
                if self.line_limit_reached() || self.said_last_line(i) {
                    self.end_on_player_line();
                } else if self.game.partner_starts {
                    // the next card, before the partner's reply opens the next round (not read
                    // out: the partner's reply is about to be spoken)
                    let _ = self.show_player_card();
                }
            }
            TurnEvent::NoSpeech(id) => {
                tracing::info!("turn {id}: no words recognised");
                if id == self.turn_id {
                    self.pending_pcm = None;
                    self.send(json!({"type": "state", "state": "listening"}));
                }
            }
            TurnEvent::PartnerSentence(id, text) => {
                if id != self.turn_id {
                    return;
                }
                let i = match self.partner_line {
                    Some(i) => {
                        self.session.transcript[i].text.push(' ');
                        self.session.transcript[i].text.push_str(&text);
                        i
                    }
                    None => {
                        let at_ms = self.now_ms();
                        self.session.transcript.push(Line {
                            speaker: Speaker::Partner,
                            text,
                            at_ms,
                            interrupted: false,
                            broke_rule: None,
                        });
                        let i = self.session.transcript.len() - 1;
                        self.partner_line = Some(i);
                        i
                    }
                };
                self.send_line(i);
            }
            TurnEvent::Done(id, metrics) => {
                if id != self.turn_id {
                    return;
                }
                tracing::info!("turn {id}: partner replied, {metrics:?}");
                self.trace
                    .event("partner_done", json!({"turn": id, "metrics": metrics}));
                self.audible_line = self.partner_line.take();
                self.show_player_letter();
                if !self.game.partner_starts && !self.line_limit_reached() {
                    // you start each scene: the next card once the partner has answered, read out
                    // after the partner's line has played
                    if let Some(spoken) = self.show_player_card() {
                        self.read_card(spoken);
                    }
                }
                self.send(json!({"type": "metrics", "metrics": metrics}));
                self.session.turns.push(metrics);
                self.save_progress();
                if self.line_limit_reached() {
                    self.end_after_playback = true; // let the partner's last line finish playing
                }
            }
            TurnEvent::Failed(id, message) => {
                if id != self.turn_id {
                    return;
                }
                self.partner_line = None;
                self.pending_pcm = None;
                self.trace
                    .event("turn_failed", json!({"turn": id, "error": message}));
                self.send(json!({"type": "error", "message": message}));
                self.send(json!({"type": "state", "state": "listening"}));
            }
            TurnEvent::Announced(id) => {
                if id != self.turn_id {
                    return; // the player spoke over the announcement and a turn already started
                }
                if self.game.partner_starts {
                    self.start_turn(None);
                } else {
                    self.send(json!({"type": "state", "state": "your_start"}));
                    self.show_player_letter();
                }
            }
        }
    }

    /// Saves the session as it stands, so a stopped server or a closed tab loses nothing; the
    /// final save at the end of the scene adds the end time.
    fn save_progress(&self) {
        if self.session.transcript.is_empty() {
            return;
        }
        if let Err(e) = self.deps.store.save(&self.session) {
            tracing::warn!("could not save the session so far: {e:#}");
        }
    }

    fn send_line(&self, i: usize) {
        let l = &self.session.transcript[i];
        self.send(
            json!({"type": "line", "index": i, "speaker": l.speaker, "text": l.text,
            "interrupted": l.interrupted, "broke_rule": l.broke_rule}),
        );
    }

    /// Lines spoken so far (host cues are not lines).
    fn spoken_lines(&self) -> usize {
        self.session
            .transcript
            .iter()
            .filter(|l| l.speaker != Speaker::Host)
            .count()
    }

    /// Alphabet games: the letters for the turn being started, (partner, player). A turn with the
    /// player's audio answers the player's line: a new line, or (after a mid-line pause) the last.
    fn letters(&self, answers_player: bool) -> (Option<char>, Option<char>) {
        if !self.game.uses_letters() {
            return (None, None);
        }
        let spoken = self.spoken_lines();
        if !answers_player {
            return (Some(games::alphabet_letter(spoken)), None);
        }
        let player_index = if self.merge_into.is_some() {
            spoken.saturating_sub(1)
        } else {
            spoken
        };
        (
            Some(games::alphabet_letter(player_index + 1)),
            Some(games::alphabet_letter(player_index)),
        )
    }

    /// Alphabet games: show the player the letter their next line starts with.
    fn show_player_letter(&self) {
        if self.game.uses_letters() {
            let letter = games::alphabet_letter(self.spoken_lines());
            self.send(json!({"type": "cue", "label": "your letter", "text": letter.to_string()}));
        }
    }

    /// Secret card drills: show the player, in the transcript, the card for their next line (the
    /// partner never sees it; it is not a transcript line). Shown before the partner's opener.
    /// Shows the player's next secret card in the thread; returns it as the host reads it out
    /// ("Your place: a bakery."), so the player can practise taking it in by ear.
    fn show_player_card(&self) -> Option<String> {
        let cat = self.game.card.as_ref()?;
        let said = self
            .session
            .transcript
            .iter()
            .filter(|l| l.speaker == Speaker::Player)
            .count();
        let card = self.session.cards.get(said)?;
        let word = games::card_word(cat);
        self.trace
            .event("card", json!({"line": said + 1, "card": card}));
        self.send(json!({"type": "card", "label": format!("secret {word}"), "text": card}));
        Some(format!("Your {word}: {card}."))
    }

    /// Reads a card out in the host voice, as a turn of its own (speaking over it starts the
    /// player's line, as with the opening announcement).
    fn read_card(&mut self, spoken: String) {
        self.turn_id += 1;
        self.host_turn = Some(self.turn_id);
        self.turn = Some(tokio::spawn(announce(
            self.deps.services.clone(),
            self.turn_id,
            spoken,
            self.out.clone(),
            self.ev_tx.clone(),
        )));
    }

    /// The player had the last line: end without a partner reply.
    fn end_on_player_line(&mut self) {
        if let Some(h) = self.turn.take() {
            h.abort();
        }
        self.end_requested = true;
    }

    /// First Line, Last Line: the player's line `i` says the suggestion's last line; or it ends
    /// with the game's end phrase (Yes/No Story: "The end").
    fn said_last_line(&self, i: usize) -> bool {
        if let Some(p) = &self.game.end_phrase
            && games::ends_with_phrase(&self.session.transcript[i].text, p)
        {
            tracing::info!("the player said {p:?}: scene over");
            return true;
        }
        if !self.game.end_on_last_line {
            return false;
        }
        let Some(last) = games::last_line(&self.session.suggestion) else {
            return false;
        };
        let said = games::says_line(&self.session.transcript[i].text, &last);
        if said {
            tracing::info!("the player said the last line {last:?}: scene over");
        }
        said
    }

    fn line_limit_reached(&self) -> bool {
        self.game.max_lines.is_some_and(|max| {
            let spoken = self
                .session
                .transcript
                .iter()
                .filter(|l| l.speaker != Speaker::Host)
                .count();
            spoken >= max
        })
    }

    /// Whether a due cue can be called now.
    fn cue_ready(&self) -> bool {
        let after = self
            .session
            .transcript
            .iter()
            .rposition(|l| l.speaker == Speaker::Host)
            .map_or(0, |i| i + 1);
        !self.partner_active()
            && self.endpointer.speech_ms() == 0
            && self.session.transcript[after..]
                .iter()
                .any(|l| l.speaker == Speaker::Player)
    }

    fn next_cue(&mut self) {
        let cues = &self.game.cues;
        // walk the list from a random starting point, so no cue repeats until all have been used
        self.cue_idx = (self.cue_idx + 1) % cues.len();
        let cue = cues[self.cue_idx].clone();
        self.cue = Some(cue.clone());
        self.cues_called += 1;
        self.trace
            .event("cue", json!({"label": self.game.cue_label, "cue": cue}));
        let at_ms = self.now_ms();
        self.session.transcript.push(Line {
            speaker: Speaker::Host,
            text: cue.clone(),
            at_ms,
            interrupted: false,
            broke_rule: None,
        });
        self.send_line(self.session.transcript.len() - 1);
        self.send(json!({"type": "cue", "label": self.game.cue_label, "text": cue}));
    }

    fn finish(&mut self) {
        tracing::info!(
            "scene end: {} lines, {} s of mic audio received",
            self.session.transcript.len(),
            self.mic_samples / stt::SAMPLE_RATE as u64
        );
        if let (Some(rec), Some(dir)) = (self.mic_record.take(), std::env::var_os("DEBUG_MIC_DIR"))
        {
            let path = std::path::Path::new(&dir).join(format!("{}-mic.wav", self.session.id));
            match std::fs::write(&path, stt::wav_bytes(&rec)) {
                Ok(()) => tracing::info!("mic audio saved to {}", path.display()),
                Err(e) => tracing::warn!("could not save mic audio: {e}"),
            }
        }
        if let Some(h) = self.turn.take() {
            h.abort();
        }
        if let Some(i) = self.partner_line.take() {
            self.session.transcript[i].interrupted = true;
        }
        self.session.ended_at = Some(chrono::Local::now());
        self.trace.event(
            "scene_end",
            json!({"lines": self.session.transcript.len(),
                   "mic_secs": self.mic_samples / stt::SAMPLE_RATE as u64}),
        );
        if self.deps.brain.is_claude() {
            let mut used = crate::llm::Tokens::default();
            for t in self.session.turns.iter().filter_map(|t| t.tokens) {
                used += t;
            }
            self.session.partner_tokens = Some(used);
            self.session.partner_cost_usd = self.deps.brain.cost_usd(used);
            tracing::info!(
                "partner used {} input + {} output Claude tokens (about ${:.4})",
                used.input,
                used.output,
                self.session.partner_cost_usd.unwrap_or_default()
            );
        }
        if self.session.transcript.is_empty() {
            self.send(json!({"type": "ended", "session_id": null}));
            return;
        }
        match self.deps.store.save(&self.session) {
            Ok(()) => self.send(json!({"type": "ended", "session_id": self.session.id})),
            Err(e) => self.send(
                json!({"type": "error", "message": format!("could not save session: {e:#}")}),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> VadConfig {
        VadConfig {
            threshold: 0.5,
            end_of_turn_ms: 160,
            barge_in_ms: 300,
            min_utterance_ms: 250,
            min_peak: 0,
        }
    }

    #[test]
    fn endpointer_opens_after_64ms_and_closes_after_silence_with_preroll() {
        let mut e = Endpointer::new(&cfg());
        let frame = [1i16; FRAME];
        // 5 frames of silence fill the pre-roll
        for _ in 0..5 {
            assert_eq!(e.push(&frame, 0.1), None);
        }
        // a single voiced blip does not open an utterance
        assert_eq!(e.push(&frame, 0.9), None);
        assert_eq!(e.push(&frame, 0.1), None);
        for i in 0..4 {
            let ev = e.push(&frame, 0.9);
            assert_eq!(ev.is_some(), i == 3, "opens on the 4th voiced frame");
        }
        assert_eq!(e.speech_ms(), 64);
        for _ in 0..20 {
            assert_eq!(e.push(&frame, 0.9), None);
        }
        assert_eq!(e.speech_ms(), 64 + 320);
        let mut end = None;
        for _ in 0..10 {
            if let Some(ev) = e.push(&frame, 0.1) {
                end = Some(ev);
                break;
            }
        }
        let Some(VadEvent::End {
            pcm,
            speech_ms,
            peak,
        }) = end
        else {
            panic!("utterance did not end")
        };
        assert_eq!(speech_ms, 64 + 320);
        assert_eq!(peak, 1, "peak of the voiced frames");
        // pre-roll (all 11 frames so far fit in 250 ms) + 20 voiced + 10 silent frames
        assert_eq!(pcm.len(), FRAME * (11 + 20 + 10));
        assert_eq!(e.speech_ms(), 0);
    }

    fn line(speaker: Speaker, text: &str, interrupted: bool) -> Line {
        Line {
            speaker,
            text: text.into(),
            at_ms: 0,
            interrupted,
            broke_rule: None,
        }
    }

    #[test]
    fn a_quick_challenge_drill_does_not_announce_its_opener() {
        let quick = crate::games::tests::game("where-are-we");
        let a = announcement(&quick, "Right, here we are then.");
        assert!(
            !a.contains("here we are") && a.contains("Your partner starts"),
            "{a}"
        );
        // secret card drills: the cards take the suggestion's place
        let card = crate::games::tests::game("where-card");
        let a = announcement(&card, "your secret cards");
        assert!(
            !a.contains("secret cards") && a.contains("You start"),
            "{a}"
        );
        let yes = crate::games::tests::game("yes-and");
        assert!(announcement(&yes, "a lighthouse").contains("Your suggestion is: a lighthouse"));
    }

    fn tone(secs: f32, level: i16) -> Vec<i16> {
        vec![level; (secs * tts::SAMPLE_RATE as f32) as usize]
    }

    #[test]
    fn speech_gate_trims_lead_keeps_pauses_and_stops_at_long_silence() {
        let mut g = SpeechGate::default();
        let mut audio = tone(0.5, 0); // leading silence: dropped
        audio.extend(tone(1.0, 5000)); // speech
        audio.extend(tone(0.3, 0)); // short pause inside the line: kept
        audio.extend(tone(0.5, 5000)); // speech
        audio.extend(tone(2.0, 0)); // runaway padding: stop
        let mut played = Vec::new();
        let mut stop = None;
        for chunk in audio.chunks(1000) {
            let (out, s) = g.push(chunk);
            played.extend(out);
            if s.is_some() {
                stop = s;
                break;
            }
        }
        assert_eq!(stop, Some(GateStop::EndOfLine));
        assert_eq!(
            played.len(),
            tone(1.8, 0).len() + tone(0.3, 0).len(),
            "speech + pause + speech, then the start of the quiet (the end of the last word)"
        );
    }

    /// Needs the Qwen3-TTS service: `cargo test -- --ignored runaway`. This line + direction made
    /// Qwen3-TTS produce 40 s of mostly silence (2026-10-19); the gate + plain retry must turn it
    /// into a normal-length line.
    #[tokio::test]
    #[ignore]
    async fn runaway_direction_is_retried_plain_and_trimmed() {
        let svc = Services {
            http: reqwest::Client::new(),
            stt_url: String::new(),
            llm_url: String::new(),
            llm_model: String::new(),
            tts: tts::TtsUrls {
                kokoro: "http://127.0.0.1:8880/v1".into(),
                qwen3: "http://127.0.0.1:8023/v1".into(),
            },
        };
        let characters =
            crate::characters::load_dir(&crate::characters::builtin_dir(), true).unwrap();
        let mut game = games::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("games/questions-only.toml"),
            &characters,
        )
        .unwrap();
        game.voice = "EN_F_Spark".into();
        let (out, mut rx) = mpsc::channel(4096);
        let (ev, _ev_rx) = mpsc::channel(64);
        let mut m = TurnMetrics::default();
        let (mut first, mut direction) = (true, None);
        let started = Instant::now();
        say(
            &svc,
            &game,
            "[stern, professional] Do you want to see the official decree signed by the Department of Inner Turmoil?",
            &mut first,
            &mut direction,
            None,
            &out,
            &ev,
            1,
            started,
            &mut m,
            &Trace::off(),
        )
        .await
        .unwrap();
        drop(out);
        let mut samples = 0;
        while let Some(msg) = rx.recv().await {
            if let WsMessage::Binary(b) = msg {
                samples += b.len() / 2;
            }
        }
        let secs = samples as f64 / tts::SAMPLE_RATE as f64;
        println!(
            "played {secs:.1} s in {:.1} s",
            started.elapsed().as_secs_f64()
        );
        assert!((2.5..8.0).contains(&secs), "played {secs:.1} s of audio");
    }

    #[test]
    fn speech_gate_reports_a_take_that_never_speaks() {
        let mut g = SpeechGate::default();
        let (out, stop) = g.push(&tone(3.5, 100));
        assert!(out.is_empty());
        assert_eq!(stop, Some(GateStop::NoSpeech));
    }

    #[test]
    fn speech_gate_finish_keeps_a_faded_tail_of_the_trailing_quiet() {
        let mut g = SpeechGate::default();
        let (out, _) = g.push(&tone(1.0, 5000));
        assert_eq!(out.len(), tone(1.0, 0).len());
        let (out, _) = g.push(&tone(0.5, 500));
        assert!(out.is_empty(), "held until we know whether speech resumes");
        let tail = g.finish();
        assert_eq!(tail.len(), tone(0.3, 0).len(), "only the first 300 ms of the quiet");
        assert_eq!(tail[0], 500, "the soft end of the word, as it was");
        assert!(tail.last().unwrap().abs() < 5, "faded out");
    }

    #[test]
    fn story_joins_words_without_stt_punctuation() {
        assert_eq!(
            story_words(["Once.", "upon", "a.", "dragon's", "Sneezed!"]),
            "Once upon a dragon's Sneezed"
        );
    }

    #[test]
    fn history_keeps_the_recent_lines_starting_with_the_player() {
        let mut t = Vec::new();
        for i in 0..20 {
            t.push(line(Speaker::Partner, &format!("p{i}"), false));
            t.push(line(Speaker::Player, &format!("u{i}"), false));
        }
        let m = build_messages("SYS", &t, "emotion");
        assert_eq!(m[1].role, "user");
        assert_eq!(m[1].content, "u14");
        assert_eq!(m.len(), 1 + HISTORY_LINES - 1);
        assert_eq!(m.last().unwrap().content, "u19");
    }

    #[test]
    fn history_alternates_roles_and_marks_interruptions() {
        let t = vec![
            line(Speaker::Partner, "Welcome to the show!", false),
            line(Speaker::Player, "Thanks.", false),
            line(Speaker::Host, "panic", false),
            line(Speaker::Partner, "So tell me", true),
            line(Speaker::Player, "Sorry,", false),
            line(Speaker::Player, "I mean yes.", false),
        ];
        let m = build_messages("SYS", &t, "emotion");
        let roles: Vec<&str> = m.iter().map(|m| m.role).collect();
        assert_eq!(
            roles,
            ["system", "user", "assistant", "user", "assistant", "user"]
        );
        assert_eq!(m[1].content, "(Begin the scene.)");
        assert_eq!(
            m[3].content,
            "Thanks.\n(Host cue: the emotion is now panic.)"
        );
        assert_eq!(m[4].content, "So tell me --");
        assert_eq!(m[5].content, "Sorry,\nI mean yes.");
    }
}
