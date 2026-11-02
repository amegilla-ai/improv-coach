//! The partner's "brain": the local OpenAI-compatible llama-server (Gemma, free) or Claude through
//! the Claude API (billed per token, opt-in with CLAUDE_PARTNER_API_KEY). Plus the local chat
//! calls used for everything else (suggestions, the drill's simulated player).

use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system",
            content: content.into(),
        }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user",
            content: content.into(),
        }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant",
            content: content.into(),
        }
    }
}

/// Streams content deltas into `out`. Thinking is turned off: with reasoning on, replies take
/// seconds instead of ~0.5 s (see docs/benchmarks.md).
pub async fn stream_chat(
    http: &reqwest::Client,
    base_url: &str,
    model: &str,
    messages: &[Message],
    out: mpsc::Sender<String>,
) -> Result<()> {
    let body = json!({
        "model": model,
        "messages": messages,
        "stream": true,
        "max_tokens": 80, // backstop: replies are meant to be one short sentence
        "temperature": 0.9,
        "chat_template_kwargs": {"enable_thinking": false},
    });
    let resp = http
        .post(format!("{base_url}/chat/completions"))
        .json(&body)
        .send()
        .await
        .context("LLM server unreachable")?;
    if !resp.status().is_success() {
        bail!(
            "LLM error {}: {}",
            resp.status(),
            resp.text().await.unwrap_or_default()
        );
    }
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    while let Some(chunk) = stream.next().await {
        buf.push_str(&String::from_utf8_lossy(&chunk?));
        while let Some(nl) = buf.find('\n') {
            let line: String = buf.drain(..=nl).collect();
            let Some(data) = line.trim().strip_prefix("data: ") else {
                continue;
            };
            if data == "[DONE]" {
                return Ok(());
            }
            let v: Value = serde_json::from_str(data).context("bad SSE chunk")?;
            if let Some(delta) = v["choices"][0]["delta"]["content"].as_str()
                && !delta.is_empty()
                && out.send(delta.to_string()).await.is_err()
            {
                return Ok(()); // receiver gone: turn was cancelled
            }
        }
    }
    Ok(())
}

/// One short, non-streaming completion (thinking off), e.g. inventing a suggestion.
pub async fn complete(
    http: &reqwest::Client,
    base_url: &str,
    model: &str,
    messages: &[Message],
    max_tokens: u32,
    temperature: f32,
) -> Result<String> {
    let body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": max_tokens,
        "temperature": temperature,
        "chat_template_kwargs": {"enable_thinking": false},
    });
    let v: Value = http
        .post(format!("{base_url}/chat/completions"))
        .json(&body)
        .send()
        .await
        .context("LLM server unreachable")?
        .error_for_status()?
        .json()
        .await?;
    Ok(v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string())
}

// ---------------------------------------------------------------------------------------------
// Brains: who writes the partner's lines

/// Tokens one call used (Claude only; the local server is free).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    /// Lines the local model wrote because the Claude call failed.
    #[serde(default)]
    pub fallbacks: u32,
}

impl std::ops::AddAssign for Tokens {
    fn add_assign(&mut self, o: Self) {
        self.input += o.input;
        self.output += o.output;
        self.fallbacks += o.fallbacks;
    }
}

#[derive(Debug, Clone)]
pub enum Brain {
    /// improv-coach's own llama-server (OpenAI-compatible).
    Local { url: String, model: String },
    /// Claude through the Claude API. `fallback` writes the line if the API call fails.
    Claude {
        model: String,
        key: String,
        fallback: Option<Box<Brain>>,
    },
}

/// A brain the page offers.
#[derive(Debug, Clone)]
pub struct BrainOption {
    pub id: &'static str,
    pub name: &'static str,
    pub brain: Brain,
}

const CLAUDE_URL: &str = "https://api.anthropic.com/v1/messages";
/// Partner lines are one or two sentences; Claude's tokenizer counts more tokens than Gemma's.
const CLAUDE_MAX_TOKENS: u32 = 160;

/// The brains available: local always, Claude Haiku when CLAUDE_PARTNER_API_KEY is set. The key
/// has its own name so nothing else (Claude Code, other tools) picks it up as ANTHROPIC_API_KEY.
pub fn brain_options(local_url: &str, local_model: &str) -> Vec<BrainOption> {
    let local = Brain::Local {
        url: local_url.to_string(),
        model: local_model.to_string(),
    };
    let mut out = vec![BrainOption {
        id: "local",
        name: "Local Gemma (free, on this machine)",
        brain: local.clone(),
    }];
    if let Ok(key) = std::env::var("CLAUDE_PARTNER_API_KEY")
        && !key.trim().is_empty()
    {
        let claude = |model: String| Brain::Claude {
            model,
            key: key.trim().to_string(),
            fallback: Some(Box::new(local.clone())),
        };
        out.push(BrainOption {
            id: "haiku",
            name: "Claude Haiku 5.5 (online, about $0.003 a scene)",
            brain: claude(
                std::env::var("CLAUDE_PARTNER_MODEL").unwrap_or_else(|_| "claude-haiku-5-5".into()),
            ),
        });
        out.push(BrainOption {
            id: "sonnet",
            name: "Claude Sonnet 5.5 (online, about $0.05 a scene)",
            brain: claude("claude-sonnet-5-5".into()),
        });
        out.push(BrainOption {
            id: "opus",
            name: "Claude Opus 5.5 (online, about $0.11 a scene, slower: it always thinks)",
            brain: claude("claude-opus-5-5".into()),
        });
    }
    out
}

impl Brain {
    pub fn is_claude(&self) -> bool {
        matches!(self, Brain::Claude { .. })
    }

    /// Lean mode: a strong brain follows the game from the conversation, so code steps back (the
    /// game's `[[lean]]` moves, the whole scene in view, no repairs of its lines).
    pub fn lean(&self) -> bool {
        self.is_claude()
    }

    /// Estimated API cost of `t` in US dollars, from the prices as of 2026-10-19 (per million
    /// input / output tokens, prompts under 100k tokens: Haiku 5.5 $0.10 / $0.50, Sonnet 5.5
    /// $2 / $10, Opus 5.5 $4 / $20). None when free or the model's price is not known here.
    pub fn cost_usd(&self, t: Tokens) -> Option<f64> {
        let Brain::Claude { model, .. } = self else {
            return None;
        };
        let (input, output) = if model.contains("haiku-5-5") {
            (0.10, 0.50)
        } else if model.contains("sonnet-5-5") {
            (2.0, 10.0)
        } else if model.contains("opus-5-5") {
            (4.0, 20.0)
        } else {
            return None;
        };
        Some((t.input as f64 * input + t.output as f64 * output) * 1e-6)
    }

    /// Streams the reply's text into `out`.
    pub async fn stream(
        &self,
        http: &reqwest::Client,
        messages: &[Message],
        out: mpsc::Sender<String>,
    ) -> Result<Tokens> {
        match self {
            Brain::Local { url, model } => {
                stream_chat(http, url, model, messages, out).await?;
                Ok(Tokens::default())
            }
            Brain::Claude {
                model,
                key,
                fallback,
            } => {
                let mut sent = false;
                match claude_stream(http, key, model, messages, &out, &mut sent).await {
                    Ok(t) => Ok(t),
                    Err(e) if !sent && fallback.is_some() => {
                        tracing::warn!("Claude failed ({e:#}); the local model writes this line");
                        let mut t = Box::pin(
                            fallback
                                .as_deref()
                                .expect("checked")
                                .stream(http, messages, out),
                        )
                        .await?;
                        t.fallbacks += 1;
                        Ok(t)
                    }
                    Err(e) => Err(e),
                }
            }
        }
    }

    /// One whole reply (for checked lines).
    pub async fn complete(
        &self,
        http: &reqwest::Client,
        messages: &[Message],
    ) -> Result<(String, Tokens)> {
        match self {
            Brain::Local { url, model } => Ok((
                complete(http, url, model, messages, 80, 0.9).await?,
                Tokens::default(),
            )),
            Brain::Claude {
                model,
                key,
                fallback,
            } => match claude_complete(http, key, model, messages).await {
                Ok(r) => Ok(r),
                Err(e) if fallback.is_some() => {
                    tracing::warn!("Claude failed ({e:#}); the local model writes this line");
                    let (text, mut t) = Box::pin(
                        fallback
                            .as_deref()
                            .expect("checked")
                            .complete(http, messages),
                    )
                    .await?;
                    t.fallbacks += 1;
                    Ok((text, t))
                }
                Err(e) => Err(e),
            },
        }
    }
}

/// Thinking and size settings that keep a partner line fast, per model (each model's rules differ):
/// Haiku 5.5 accepts thinking "disabled"; Sonnet 5.5 rejects that and turns thinking off with
/// "between_tools"; Opus 5.5 always thinks, so `effort` low is the only lever and `max_tokens`
/// must leave room for the thinking. Returns (thinking field, max_tokens).
fn claude_settings(model: &str) -> (Option<Value>, u32) {
    if model.contains("haiku") {
        (Some(json!({"type": "disabled"})), CLAUDE_MAX_TOKENS)
    } else if model.contains("sonnet") {
        (Some(json!({"type": "between_tools"})), 400)
    } else {
        (None, 2000)
    }
}

/// A Claude API request body. The first system message becomes `system`; later ones (notes) join
/// the user turn before them. Turns alternate, start with the user and end with the user (Claude
/// 5.5 models reject a reply started for them). Sampling is left at the models' defaults (they
/// reject others), and thinking is as low as each model allows, for speed.
pub fn claude_body(model: &str, messages: &[Message], stream: bool) -> Value {
    let mut system = Vec::new();
    let mut turns: Vec<(&'static str, String)> = Vec::new();
    for m in messages {
        match m.role {
            "system" if turns.is_empty() => system.push(m.content.clone()),
            role => {
                let role = if role == "assistant" {
                    "assistant"
                } else {
                    "user"
                };
                match turns.last_mut() {
                    Some((r, text)) if *r == role => {
                        text.push('\n');
                        text.push_str(&m.content);
                    }
                    _ => turns.push((role, m.content.clone())),
                }
            }
        }
    }
    if turns.first().is_none_or(|(r, _)| *r != "user") {
        turns.insert(0, ("user", "(Begin the scene.)".into()));
    }
    if turns.last().is_some_and(|(r, _)| *r == "assistant") {
        turns.push(("user", "(Your next line.)".into()));
    }
    let (thinking, max_tokens) = claude_settings(model);
    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "system": system.join("\n\n"),
        "messages": turns.iter().map(|(r, c)| json!({"role": r, "content": c})).collect::<Vec<_>>(),
        "output_config": {"effort": "low"},
        "stream": stream,
    });
    if let Some(t) = thinking {
        body["thinking"] = t;
    }
    body
}

async fn claude_post(http: &reqwest::Client, key: &str, body: &Value) -> Result<reqwest::Response> {
    let resp = http
        .post(CLAUDE_URL)
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(body)
        .send()
        .await
        .context("Claude API unreachable")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        bail!(
            "Claude API error {status}: {}",
            text.chars().take(300).collect::<String>()
        );
    }
    Ok(resp)
}

/// What one Claude streaming event means for us.
#[derive(Debug, PartialEq)]
pub enum ClaudeEvent {
    Text(String),
    InputTokens(u64),
    OutputTokens(u64),
    /// The model declined (safety classifiers) or the stream reported an error.
    Failed(String),
    Other,
}

pub fn claude_event(v: &Value) -> ClaudeEvent {
    match v["type"].as_str().unwrap_or_default() {
        "content_block_delta" if v["delta"]["type"] == "text_delta" => {
            ClaudeEvent::Text(v["delta"]["text"].as_str().unwrap_or_default().to_string())
        }
        "message_start" => {
            ClaudeEvent::InputTokens(v["message"]["usage"]["input_tokens"].as_u64().unwrap_or(0))
        }
        "message_delta" if v["delta"]["stop_reason"] == "refusal" => {
            ClaudeEvent::Failed("the model declined to write this line".into())
        }
        "message_delta" => {
            ClaudeEvent::OutputTokens(v["usage"]["output_tokens"].as_u64().unwrap_or(0))
        }
        "error" => ClaudeEvent::Failed(v["error"]["message"].as_str().unwrap_or("error").into()),
        _ => ClaudeEvent::Other,
    }
}

async fn claude_stream(
    http: &reqwest::Client,
    key: &str,
    model: &str,
    messages: &[Message],
    out: &mpsc::Sender<String>,
    sent: &mut bool,
) -> Result<Tokens> {
    let resp = claude_post(http, key, &claude_body(model, messages, true)).await?;
    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut tokens = Tokens::default();
    while let Some(chunk) = stream.next().await {
        buf.push_str(&String::from_utf8_lossy(&chunk?));
        while let Some(nl) = buf.find('\n') {
            let line: String = buf.drain(..=nl).collect();
            let Some(data) = line.trim().strip_prefix("data: ") else {
                continue;
            };
            let v: Value = serde_json::from_str(data).context("bad SSE event")?;
            match claude_event(&v) {
                ClaudeEvent::Text(t) if !t.is_empty() => {
                    *sent = true;
                    if out.send(t).await.is_err() {
                        return Ok(tokens); // receiver gone: turn was cancelled
                    }
                }
                ClaudeEvent::InputTokens(n) => tokens.input = n,
                ClaudeEvent::OutputTokens(n) => tokens.output = n,
                ClaudeEvent::Failed(why) => bail!("Claude: {why}"),
                _ => {}
            }
        }
    }
    Ok(tokens)
}

async fn claude_complete(
    http: &reqwest::Client,
    key: &str,
    model: &str,
    messages: &[Message],
) -> Result<(String, Tokens)> {
    let v: Value = claude_post(http, key, &claude_body(model, messages, false))
        .await?
        .json()
        .await?;
    if v["stop_reason"] == "refusal" {
        bail!("Claude: the model declined to write this line");
    }
    // read text blocks by type: a response can also hold other kinds of block
    let text: String = v["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect();
    let tokens = Tokens {
        input: v["usage"]["input_tokens"].as_u64().unwrap_or(0),
        output: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        ..Default::default()
    };
    Ok((text.trim().to_string(), tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_body_alternates_starts_and_ends_with_the_user() {
        let msgs = vec![
            Message::system("You are Tom."),
            Message::assistant("[warm] Hello there."),
            Message::user("Hi."),
            Message::user("(Ask a question.)"),
            Message::system("(late note)"),
        ];
        let b = claude_body("claude-haiku-5-5", &msgs, true);
        assert_eq!(b["system"], "You are Tom.");
        let m = b["messages"].as_array().unwrap();
        assert_eq!(
            m[0]["role"], "user",
            "a scene the partner opens starts with a user turn"
        );
        assert_eq!(m[1]["role"], "assistant");
        assert_eq!(m[2]["role"], "user");
        assert_eq!(m[2]["content"], "Hi.\n(Ask a question.)\n(late note)");
        assert_eq!(m.len(), 3);
        assert_eq!(b["thinking"]["type"], "disabled");
        let s = claude_body("claude-sonnet-5-5", &msgs, false);
        assert_eq!(s["thinking"]["type"], "between_tools");
        let o = claude_body("claude-opus-5-5", &msgs, false);
        assert!(
            o.get("thinking").is_none(),
            "Opus 5.5 always thinks: leave the field out"
        );
        assert_eq!(o["output_config"]["effort"], "low");
        assert!(
            o["max_tokens"].as_u64().unwrap() >= 1000,
            "room for the thinking"
        );
        assert!(
            b.get("temperature").is_none(),
            "Haiku 5.5 rejects custom sampling"
        );
    }

    #[test]
    fn claude_stream_events_are_read() {
        let ev = |s: &str| claude_event(&serde_json::from_str(s).unwrap());
        assert_eq!(
            ev(
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#
            ),
            ClaudeEvent::Text("Hel".into())
        );
        assert_eq!(
            ev(
                r#"{"type":"message_start","message":{"usage":{"input_tokens":1234,"output_tokens":1}}}"#
            ),
            ClaudeEvent::InputTokens(1234)
        );
        assert_eq!(
            ev(
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":42}}"#
            ),
            ClaudeEvent::OutputTokens(42)
        );
        assert!(matches!(
            ev(
                r#"{"type":"message_delta","delta":{"stop_reason":"refusal"},"usage":{"output_tokens":0}}"#
            ),
            ClaudeEvent::Failed(_)
        ));
        assert_eq!(ev(r#"{"type":"ping"}"#), ClaudeEvent::Other);
    }

    #[test]
    fn haiku_cost_estimate() {
        let b = Brain::Claude {
            model: "claude-haiku-5-5".into(),
            key: String::new(),
            fallback: None,
        };
        let usd = b
            .cost_usd(Tokens {
                input: 30_000,
                output: 1_000,
                ..Default::default()
            })
            .unwrap();
        assert!((usd - 0.0035).abs() < 1e-9);
        let local = Brain::Local {
            url: String::new(),
            model: String::new(),
        };
        assert_eq!(local.cost_usd(Tokens::default()), None);
        let t = Tokens {
            input: 1_000_000,
            output: 1_000_000,
            ..Default::default()
        };
        let cost = |m: &str| {
            Brain::Claude {
                model: m.into(),
                key: String::new(),
                fallback: None,
            }
            .cost_usd(t)
        };
        assert_eq!(cost("claude-sonnet-5-5"), Some(12.0));
        assert_eq!(cost("claude-opus-5-5"), Some(24.0));
        assert_eq!(cost("claude-something-else"), None);
    }
}
