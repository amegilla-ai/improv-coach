//! improv-coach: practise short-form improv games out loud with an AI scene partner, then get
//! notes from an AI coach. See README.md and docs/benchmarks.md.

mod casting;
mod characters;
mod coach;
mod drill;
mod games;
mod judge;
mod llm;
mod replay;
mod rules;
mod scene;
mod selfplay;
mod stats;
mod store;
mod stt;
mod suggest;
mod text;
mod trace;
mod tts;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use anyhow::{Context, Result};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rand::seq::IndexedRandom;
use serde::Deserialize;

use crate::casting::Casting;
use crate::characters::{Character, CharacterBook};
use crate::games::Game;
use crate::scene::{SceneDeps, Services, VadConfig};
use crate::store::Store;

struct AppState {
    games: Vec<Arc<Game>>,
    services: Arc<Services>,
    store: Arc<Store>,
    vad: VadConfig,
    /// Claude Code CLI used for coaching (runs on the user's Claude subscription login).
    claude_bin: PathBuf,
    coach_model: String,
    /// The coach's thinking effort (COACH_EFFORT: low, medium, high...).
    coach_effort: String,
    /// Reviews the partner after each scene (judge.rs) until `judge_scenes` played scenes have
    /// been reviewed in all (JUDGE_SCENES; 0 turns it off).
    judge_model: String,
    judge_scenes: usize,
    insights_dir: PathBuf,
    /// One JSON line per coaching run: ~/AI/AppData/improv-coach/logs/coach-usage.jsonl
    usage_log: PathBuf,
    characters: RwLock<CharacterBook>,
    casting: Arc<Casting>,
    voices_dir: PathBuf,
    /// Who can write the partner's lines (local always; Claude Haiku with CLAUDE_PARTNER_API_KEY).
    brains: Vec<llm::BrainOption>,
    default_brain: String,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn env_num<T: std::str::FromStr>(key: &str, default: T) -> T {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// ~/AI/AppData/improv-coach (or $APPDATA_HOME/improv-coach).
fn appdata_dir() -> PathBuf {
    std::env::var("APPDATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env_or("HOME", ".")).join("AI/AppData"))
        .join("improv-coach")
}

/// Claude Code CLI (runs on the user's subscription login): coach and judge.
fn claude_bin() -> PathBuf {
    PathBuf::from(env_or(
        "CLAUDE_BIN",
        &format!("{}/.local/bin/claude", env_or("HOME", ".")),
    ))
}

/// Model the judge uses (JUDGE_MODEL).
fn judge_model() -> String {
    env_or("JUDGE_MODEL", "sonnet")
}

fn services_from_env() -> Services {
    Services {
        http: reqwest::Client::new(),
        stt_url: env_or("STT_URL", "http://127.0.0.1:8771/inference"),
        llm_url: env_or("LLM_URL", "http://127.0.0.1:8772/v1"),
        llm_model: env_or("LLM_MODEL", "gemma-4-26b-a4b"),
        tts: tts::TtsUrls {
            kokoro: env_or("KOKORO_URL", "http://127.0.0.1:8880/v1"),
            qwen3: env_or("QWEN3_TTS_URL", "http://127.0.0.1:8023/v1"),
        },
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "drill") {
        return drill::run(&root, services_from_env(), &args[1..]).await;
    }
    if args.first().is_some_and(|a| a == "replay") {
        return replay::run(&root, services_from_env(), &args[1..]).await;
    }
    if args.first().is_some_and(|a| a == "judge") {
        return judge::run_cli(&root, &args[1..]).await;
    }
    if args.first().is_some_and(|a| a == "coach-try") {
        return coach::try_cli(&root, &appdata_dir(), &claude_bin(), &args[1..]).await;
    }
    if args.first().is_some_and(|a| a == "coach-compare") {
        return coach::compare_cli(&root, &appdata_dir(), services_from_env(), &args[1..]).await;
    }
    if args.first().is_some_and(|a| a == "suggest") {
        return suggest::run_cli(&root, services_from_env(), &args[1..]).await;
    }
    if args.first().is_some_and(|a| a == "selfplay") {
        return selfplay::run(&root, services_from_env(), &args[1..]).await;
    }
    let images = root.join(GAME_IMAGES);
    let games = games::load_all(&root.join("games"))?
        .into_iter()
        .map(|mut g| {
            if images.join(format!("{}.webp", g.id)).exists() {
                g.image = Some(format!("/images/games/{}.webp", g.id));
            }
            Arc::new(g)
        })
        .collect();
    let appdata = appdata_dir();

    let services = Arc::new(services_from_env());
    let brains = llm::brain_options(&services.llm_url, &services.llm_model);
    let wanted = env_or("PARTNER_BRAIN", "local");
    let default_brain = if brains.iter().any(|b| b.id == wanted) {
        wanted
    } else {
        tracing::warn!("PARTNER_BRAIN={wanted} is not available (a key missing?): using local");
        "local".to_string()
    };
    tracing::info!(
        "partner brains: {} (default {default_brain})",
        brains.iter().map(|b| b.id).collect::<Vec<_>>().join(", ")
    );
    let state = Arc::new(AppState {
        games,
        services,
        store: Arc::new(Store::new(appdata.join("sessions"))?),
        vad: VadConfig {
            threshold: env_num("VAD_THRESHOLD", 0.5),
            end_of_turn_ms: env_num("END_OF_TURN_MS", 1000),
            barge_in_ms: env_num("BARGE_IN_MS", 300),
            min_utterance_ms: env_num("MIN_UTTERANCE_MS", 250),
            // speech peaks ~8-10k; a breath or earbud bump was ~100 and became "Thank you."
            min_peak: env_num("MIN_SPEECH_PEAK", 1500),
        },
        claude_bin: claude_bin(),
        judge_model: judge_model(),
        judge_scenes: env_num("JUDGE_SCENES", 15),
        insights_dir: appdata.join("insights"),
        coach_model: env_or("COACH_MODEL", "opus"),
        coach_effort: env_or("COACH_EFFORT", "high"),
        usage_log: appdata.join("logs/coach-usage.jsonl"),
        characters: RwLock::new(CharacterBook::load(
            characters::builtin_dir(),
            appdata.join("characters"),
        )?),
        casting: Arc::new(Casting::new(&root, &appdata)?),
        voices_dir: appdata.join("voices"),
        brains,
        default_brain,
    });
    if !state.claude_bin.exists() {
        tracing::warn!(
            "Claude Code not found at {} (set CLAUDE_BIN): scenes work, coaching will not",
            state.claude_bin.display()
        );
    }

    let app = Router::new()
        .route(
            "/",
            get(|| async {
                static_file(
                    "text/html; charset=utf-8",
                    include_str!("../static/index.html"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async { static_file("text/javascript", include_str!("../static/app.js")) }),
        )
        .route(
            "/audio-worklets.js",
            get(|| async {
                static_file(
                    "text/javascript",
                    include_str!("../static/audio-worklets.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async { static_file("text/css", include_str!("../static/style.css")) }),
        )
        .route(
            "/fonts/sedgwick-ave-display.ttf",
            get(|| async {
                // Sedgwick Ave Display, SIL Open Font License (static/fonts/SedgwickAveDisplay-OFL.txt)
                (
                    [
                        (header::CONTENT_TYPE, "font/ttf"),
                        (header::CACHE_CONTROL, "max-age=86400"),
                    ],
                    &include_bytes!("../static/fonts/SedgwickAveDisplay-Regular.ttf")[..],
                )
            }),
        )
        .route("/images/games/{file}", get(game_image))
        .route("/images/characters/{file}", get(character_image))
        .route("/api/games", get(list_games))
        .route("/api/partners", get(partners))
        .route(
            "/api/characters",
            get(list_characters).post(create_character),
        )
        .route("/api/characters/{id}", delete(delete_character))
        .route("/api/characters/{id}/sample", get(character_sample))
        .route("/api/characters/design", post(start_design))
        .route("/api/characters/design/{job}", get(design_status))
        .route("/api/characters/design/{job}/take/{n}", get(design_take))
        .route("/api/sessions", get(list_sessions))
        .route("/api/sessions/{id}", get(get_session))
        .route("/api/sessions/{id}/coach", post(coach_session))
        .route("/api/sessions/{id}/trace", get(get_trace))
        .route("/api/sessions/{id}/export", get(export_session))
        .route("/api/sessions/{id}/rating", post(rate_session))
        .route("/api/ratings", get(ratings))
        .route("/api/cards/bad", get(bad_cards).post(mark_card))
        .route("/ws/scene", get(scene_ws))
        .route("/api/client-log", post(client_log))
        .with_state(state);

    let addr = env_or("BIND_ADDR", "0.0.0.0:8770");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("improv-coach on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

fn static_file(content_type: &'static str, body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

fn err(status: StatusCode, msg: impl ToString) -> Response {
    (status, Json(serde_json::json!({"error": msg.to_string()}))).into_response()
}

/// Card images, one per game id (made by scripts/game_images.py from ComfyUI renders).
const GAME_IMAGES: &str = "static/images/games";

/// Character portraits, one per character id (made by scripts/character_images.py).
const CHARACTER_IMAGES: &str = "static/images/characters";

/// A game's card image, read from disk so a replaced image shows without a rebuild.
async fn game_image(Path(file): Path<String>) -> Response {
    webp_image(GAME_IMAGES, &file)
}

async fn character_image(Path(file): Path<String>) -> Response {
    webp_image(CHARACTER_IMAGES, &file)
}

fn webp_image(dir: &str, file: &str) -> Response {
    let id = file.strip_suffix(".webp").unwrap_or_default();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return err(StatusCode::NOT_FOUND, "no such image");
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dir).join(file);
    match std::fs::read(path) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "image/webp"), (header::CACHE_CONTROL, "no-cache")],
            bytes,
        )
            .into_response(),
        Err(_) => err(StatusCode::NOT_FOUND, "no such image"),
    }
}

async fn list_games(State(s): State<Arc<AppState>>) -> Json<Vec<Game>> {
    Json(s.games.iter().map(|g| g.as_ref().clone()).collect())
}

async fn list_sessions(State(s): State<Arc<AppState>>) -> Response {
    let ratings = s.store.ratings();
    match s.store.list() {
        Ok(list) => {
            let rows: Vec<_> = list
                .iter()
                .map(|x| serde_json::json!({
                    "id": x.id, "game_name": x.game_name, "backend": x.backend, "started_at": x.started_at,
                    "lines": x.transcript.len(), "coached": x.coach.is_some(),
                    "checks": x.coach.as_ref().map(|c| &c.checks),
                    "rating": ratings.get(&x.id).map(|r| r.rating),
                    "game_id": x.game_id,
                    "skill": x.skill.as_ref().map(|k| k.target),
                    "drill": x.coach.as_ref().and_then(|c| c.drill.as_ref()),
                }))
                .collect();
            Json(rows).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

/// A coach report as the page gets it: with the numbers code counted from the scene.
fn with_stats(report: &coach::CoachReport, session: &store::Session) -> serde_json::Value {
    let mut v = serde_json::to_value(report).unwrap_or_default();
    v["stats"] = serde_json::to_value(stats::scene_stats(session)).unwrap_or_default();
    v
}

async fn get_session(State(s): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match s.store.load(&id) {
        Ok(session) => {
            let mut v = serde_json::to_value(&session).unwrap_or_default();
            v["stats"] = serde_json::to_value(stats::scene_stats(&session)).unwrap_or_default();
            v["has_trace"] = s.store.trace_path(&id).exists().into();
            v["rating"] = serde_json::to_value(s.store.ratings().get(&id).map(|r| r.rating))
                .unwrap_or_default();
            Json(v).into_response()
        }
        Err(e) => err(StatusCode::NOT_FOUND, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct RatingBody {
    /// "heart", "skull", or null to take the rating back.
    rating: Option<store::Rating>,
}

/// Heart (keep the game) or skull (cut it) for one played scene.
async fn rate_session(
    State(s): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<RatingBody>,
) -> Response {
    match s.store.rate(&id, body.rating) {
        Ok(()) => Json(s.store.tally()).into_response(),
        Err(e) => err(StatusCode::NOT_FOUND, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct CardBody {
    card: String,
    /// true gives the card a thumbs down, false takes it back.
    bad: bool,
}

/// Secret cards given a thumbs down: never dealt again, and the list to prune the data from.
async fn bad_cards(State(s): State<Arc<AppState>>) -> Response {
    Json(s.store.bad_cards()).into_response()
}

async fn mark_card(State(s): State<Arc<AppState>>, Json(body): Json<CardBody>) -> Response {
    match s.store.mark_card(body.card.trim(), body.bad) {
        Ok(all) => Json(all).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

/// Hearts and skulls per game id, for the game picker.
async fn ratings(State(s): State<Arc<AppState>>) -> Response {
    Json(s.store.tally()).into_response()
}

/// The scene as a Markdown file to paste into any AI chat for judging.
async fn export_session(State(s): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let session = match s.store.load(&id) {
        Ok(x) => x,
        Err(e) => return err(StatusCode::NOT_FOUND, format!("{e:#}")),
    };
    let Some(game) = s.games.iter().find(|g| g.id == session.game_id) else {
        return err(
            StatusCode::NOT_FOUND,
            "the game for this session no longer exists",
        );
    };
    let name = format!("{}-{}.md", session.game_id, session.id);
    (
        [
            (
                header::CONTENT_TYPE,
                "text/markdown; charset=utf-8".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        coach::export_for_judging(game, &session),
    )
        .into_response()
}

/// The scene's full text trace (one JSON event per line), for reading or downloading.
async fn get_trace(State(s): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match std::fs::read_to_string(s.store.trace_path(&id)) {
        Ok(text) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text).into_response(),
        Err(_) => err(
            StatusCode::NOT_FOUND,
            "no trace for this session (older sessions have none)",
        ),
    }
}

async fn coach_session(
    State(s): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(q): Query<CoachQuery>,
) -> Response {
    let model = q
        .model
        .filter(|m| COACH_MODELS.iter().any(|(id, _)| id == m))
        .unwrap_or_else(|| s.coach_model.clone());
    let mut session = match s.store.load(&id) {
        Ok(x) => x,
        Err(e) => return err(StatusCode::NOT_FOUND, format!("{e:#}")),
    };
    if let Some(report) = &session.coach {
        return Json(with_stats(report, &session)).into_response();
    }
    if model == COACH_OFF {
        return err(
            StatusCode::BAD_REQUEST,
            "the coach is off: use Download for judging, or pick a coach",
        );
    }
    let Some(game) = s.games.iter().find(|g| g.id == session.game_id) else {
        return err(
            StatusCode::NOT_FOUND,
            "the game for this session no longer exists",
        );
    };
    let history: Vec<_> = s
        .store
        .list()
        .unwrap_or_default()
        .into_iter()
        .filter(|x| x.id != id)
        .collect();
    tracing::info!("coaching session {id} via Claude Code ({model})");
    let all_games: Vec<&Game> = s.games.iter().map(|g| g.as_ref()).collect();
    match coach::coach(&s.claude_bin, &model, &s.coach_effort, game, &session, &history, &all_games).await {
        Ok((report, usage)) => {
            let summary: Vec<String> = usage
                .models
                .iter()
                .map(|m| {
                    format!(
                        "{}: {} in + {} cache-write + {} cache-read, {} out ({} thinking)",
                        m.model,
                        m.input_tokens,
                        m.cache_write_tokens,
                        m.cache_read_tokens,
                        m.output_tokens,
                        m.thinking_tokens
                    )
                })
                .collect();
            tracing::info!(
                "coach used {} tokens in {} ms [{}]",
                usage.total_tokens(),
                usage.duration_ms,
                summary.join("; ")
            );
            log_coach_usage(&s.usage_log, &session, &usage);
            session.coach = Some(report.clone());
            session.coach_usage = Some(usage);
            if let Err(e) = s.store.save(&session) {
                tracing::warn!("could not save coach report: {e:#}");
            }
            Json(with_stats(&report, &session)).into_response()
        }
        Err(e) => err(StatusCode::BAD_GATEWAY, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
struct SceneQuery {
    game: String,
    #[serde(default = "yes")]
    barge_in: bool,
    // listed here rather than #[serde(flatten)]: flatten breaks parsing barge_in from a query string
    character: Option<String>,
    /// A partner brain id ("local", "haiku"); the default otherwise.
    brain: Option<String>,
}

/// Coach models the page offers (aliases passed to `claude --model`).
const COACH_MODELS: &[(&str, &str)] = &[
    ("opus", "Opus 5.5: best notes"),
    ("sonnet", "Sonnet 5.5"),
    ("haiku", "Haiku 5.5: uses the least of your allowance"),
    // no coaching runs (e.g. friends playing on this machine): the scene's Download for judging
    // file is judged elsewhere
    (COACH_OFF, "Off: download only, no coaching"),
];
const COACH_OFF: &str = "off";

async fn partners(State(s): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let models: Vec<_> = COACH_MODELS
        .iter()
        .map(|(id, name)| serde_json::json!({"id": id, "name": name}))
        .collect();
    let brains: Vec<_> = s
        .brains
        .iter()
        .map(|b| serde_json::json!({"id": b.id, "name": b.name, "paid": b.brain.is_claude()}))
        .collect();
    Json(serde_json::json!({
        "characters": s.characters.read().unwrap().all(),
        "coach_models": models,
        "brains": brains,
        "default_brain": s.default_brain,
        "default_coach": s.coach_model,
    }))
}

#[derive(Deserialize)]
struct CoachQuery {
    model: Option<String>,
}

fn yes() -> bool {
    true
}

async fn scene_ws(
    State(s): State<Arc<AppState>>,
    Query(q): Query<SceneQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    let Some(game) = s.games.iter().find(|g| g.id == q.game).cloned() else {
        return err(StatusCode::NOT_FOUND, format!("no game {:?}", q.game));
    };
    let character = {
        let book = s.characters.read().unwrap();
        let partner = games::PartnerChoice {
            character: q.character,
        }
        .validated(book.all());
        // No choice: a random character each scene (the game's own `character` is for drill,
        // judge and replay, which need the same partner every run).
        let picked = match partner.character.as_deref() {
            Some(id) => book.get(id),
            None => book.all().choose(&mut rand::rng()),
        };
        let Some(character) = picked.cloned() else {
            return err(StatusCode::NOT_FOUND, "no characters");
        };
        tracing::info!(
            "partner: {} ({} of {})",
            character.id,
            partner
                .character
                .as_ref()
                .map_or("random".to_string(), |id| format!("chosen: {id}")),
            book.all().len()
        );
        character
    };
    let mut g = (*game).clone();
    g.voice = character.voice_id.clone();
    let game = Arc::new(g);
    let wanted = q.brain.as_deref().unwrap_or(&s.default_brain);
    let choice = s
        .brains
        .iter()
        .find(|b| b.id == wanted)
        .or_else(|| s.brains.iter().find(|b| b.id == s.default_brain))
        .expect("the local brain is always available");
    let deps = SceneDeps {
        services: s.services.clone(),
        store: s.store.clone(),
        vad: s.vad,
        brain: Arc::new(choice.brain.clone()),
        brain_id: choice.id.to_string(),
    };
    ws.on_upgrade(move |socket| async move {
        let played = scene::run(socket, deps, game, q.barge_in, character).await;
        // the judge reviews the partner in the background: nobody waits for it
        let reviewed = judge::scene_reviews(&s.insights_dir);
        if let Some(id) = played.filter(|_| reviewed < s.judge_scenes) {
            let model = s.judge_model.clone();
            tracing::info!(
                "judge: reviewing scene {} of {}",
                reviewed + 1,
                s.judge_scenes
            );
            tokio::spawn(async move {
                if let Err(e) = judge::judge_session(
                    &s.claude_bin,
                    &model,
                    &s.store,
                    &s.games,
                    &s.insights_dir,
                    &id,
                )
                .await
                {
                    tracing::warn!("judge: {id}: {e:#}");
                }
            });
        }
    })
}

fn log_coach_usage(path: &std::path::Path, session: &store::Session, usage: &coach::CoachUsage) {
    use std::io::Write;
    let line = serde_json::json!({
        "at": chrono::Local::now(), "session": session.id, "game": session.game_id,
        "total_tokens": usage.total_tokens(), "usage": usage,
    });
    let result = std::fs::create_dir_all(path.parent().unwrap_or(path)).and_then(|_| {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(f, "{line}")
    });
    if let Err(e) = result {
        tracing::warn!("could not write {}: {e}", path.display());
    }
}

/// Browser progress and errors, so audio problems show up in the server log.
async fn client_log(body: String) -> StatusCode {
    let msg: String = body.chars().take(500).collect();
    tracing::info!("browser: {msg}");
    StatusCode::NO_CONTENT
}

// ---------------------------------------------------------------- characters

async fn list_characters(State(s): State<Arc<AppState>>) -> Json<Vec<Character>> {
    Json(s.characters.read().unwrap().all().to_vec())
}

/// The character saying a short line in their cloned voice (the reference clip is a stranger's
/// recording, not how the clone sounds). Made once and kept in voice-samples/ until the reference
/// changes; the reference itself if the clone service is down.
async fn character_sample(State(s): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let Some(c) = s.characters.read().unwrap().get(&id).cloned() else {
        return err(StatusCode::NOT_FOUND, "no such character");
    };
    let reference = s.voices_dir.join(format!("{}.wav", c.voice_id));
    let cached = s
        .voices_dir
        .with_file_name("voice-samples")
        .join(format!("{}.wav", c.voice_id));
    let modified = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if modified(&cached).is_some() && modified(&cached) >= modified(&reference) {
        return wav_file(&cached);
    }
    match sample_line(&s.services, &c).await {
        Ok(wav) => {
            if let Some(dir) = cached.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&cached, &wav);
            ([(header::CONTENT_TYPE, "audio/wav")], wav).into_response()
        }
        Err(e) => {
            tracing::warn!("voice sample for {id}: {e:#}");
            wav_file(&reference)
        }
    }
}

async fn sample_line(svc: &Services, c: &Character) -> Result<Vec<u8>> {
    use futures_util::StreamExt;
    let text = format!(
        "Hi, I'm {}. Give me a suggestion and let's make something up together.",
        c.name
    );
    let stream = tts::speak(
        &svc.http,
        &svc.tts,
        games::TtsEngine::Qwen3,
        &c.voice_id,
        &text,
        Some("warm, friendly"),
    )
    .await?;
    let mut stream = std::pin::pin!(stream);
    // Same backstop as a scene: more audio than the words could need is a runaway take.
    let words = text.split_whitespace().count() as f64;
    let max_bytes = ((4.0 + 0.8 * words) * tts::SAMPLE_RATE as f64) as usize * 2;
    let mut pcm = Vec::new();
    while let Some(chunk) = stream.next().await {
        pcm.extend_from_slice(&chunk?);
        anyhow::ensure!(pcm.len() <= max_bytes, "the sample ran away");
    }
    pcm.truncate(pcm.len() & !1);
    Ok(wav_bytes(&pcm))
}

/// 24 kHz mono 16-bit PCM as a WAV file.
fn wav_bytes(pcm: &[u8]) -> Vec<u8> {
    let rate = tts::SAMPLE_RATE;
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(pcm);
    w
}

fn wav_file(path: &std::path::Path) -> Response {
    match std::fs::read(path) {
        Ok(bytes) => ([(header::CONTENT_TYPE, "audio/wav")], bytes).into_response(),
        Err(_) => err(StatusCode::NOT_FOUND, "no audio"),
    }
}

#[derive(Deserialize)]
struct DesignRequest {
    voice: String,
}

async fn start_design(State(s): State<Arc<AppState>>, Json(r): Json<DesignRequest>) -> Response {
    let voice = r.voice.split_whitespace().collect::<Vec<_>>().join(" ");
    if voice.is_empty() || voice.chars().count() > characters::MAX_TEXT_CHARS {
        return err(
            StatusCode::BAD_REQUEST,
            "describe the voice in up to 400 characters",
        );
    }
    let job = s.casting.start_design(voice);
    Json(serde_json::json!({"job": job, "takes": casting::TAKES})).into_response()
}

async fn design_status(State(s): State<Arc<AppState>>, Path(job): Path<String>) -> Response {
    match s.casting.job(&job) {
        Some(j) => Json(j).into_response(),
        None => err(StatusCode::NOT_FOUND, "no such design"),
    }
}

async fn design_take(
    State(s): State<Arc<AppState>>,
    Path((job, n)): Path<(String, usize)>,
) -> Response {
    match s.casting.take_path(&job, n) {
        Some(path) => wav_file(&path),
        None => err(StatusCode::NOT_FOUND, "no such take"),
    }
}

#[derive(Deserialize)]
struct NewCharacter {
    name: String,
    summary: String,
    voice: String,
    personality: String,
    backstory: String,
    job: String,
    take: usize,
}

fn clean(text: &str, max: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}

async fn create_character(State(s): State<Arc<AppState>>, Json(r): Json<NewCharacter>) -> Response {
    let name = clean(&r.name, characters::MAX_NAME_CHARS);
    let personality = clean(&r.personality, characters::MAX_TEXT_CHARS);
    if name.is_empty() || personality.is_empty() {
        return err(
            StatusCode::BAD_REQUEST,
            "a character needs a name and a personality",
        );
    }
    let id = s.characters.read().unwrap().new_id(&name);
    let c = Character {
        voice_id: casting::voice_id_for(&id),
        id,
        summary: clean(&r.summary, 80),
        voice: clean(&r.voice, characters::MAX_TEXT_CHARS),
        name,
        personality,
        backstory: clean(&r.backstory, characters::MAX_TEXT_CHARS),
        builtin: false,
    };
    if let Err(e) = s.casting.freeze(&r.job, r.take, &c.voice_id).await {
        return err(
            StatusCode::BAD_REQUEST,
            format!("could not save the voice: {e:#}"),
        );
    }
    if let Err(e) = s.characters.write().unwrap().save_user(&c) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    tracing::info!(
        "new character {} ({}) with voice {}",
        c.name,
        c.id,
        c.voice_id
    );
    Json(s.characters.read().unwrap().get(&c.id).cloned()).into_response()
}

async fn delete_character(State(s): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let removed = s.characters.write().unwrap().delete_user(&id);
    match removed {
        Ok(c) => {
            if let Err(e) = s.casting.retire(&c.voice_id).await {
                tracing::warn!("could not retire the voice of {}: {e:#}", c.id);
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => err(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_bytes_has_a_valid_header() {
        let w = wav_bytes(&[0u8; 480]);
        assert_eq!(w.len(), 44 + 480);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()), 36 + 480);
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), tts::SAMPLE_RATE);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 480);
    }
}
