//! Designing a new character's voice from the Characters page. Starts the Qwen3-TTS VoiceDesign
//! casting server on demand (docker compose profile "casting", ~30 s), makes takes to audition,
//! freezes the chosen take as a Qwen3-TTS clone voice, and stops the casting server once idle.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::json;

pub const TAKES: usize = 3;
const IDLE_STOP: Duration = Duration::from_secs(600);
const READY_TIMEOUT: Duration = Duration::from_secs(240);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Starting,
    Designing,
    Ready,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub state: JobState,
    /// Takes finished so far (playable).
    pub takes: usize,
    pub error: Option<String>,
}

pub struct Casting {
    http: reqwest::Client,
    design_url: String,
    compose_file: PathBuf,
    voices_dir: PathBuf,
    takes_dir: PathBuf,
    reference_text: String,
    jobs: Mutex<HashMap<String, Job>>,
    /// One design at a time: they share the GPU and the casting server.
    busy: tokio::sync::Mutex<()>,
    idle_generation: AtomicU64,
}

impl Casting {
    pub fn new(root: &Path, appdata: &Path) -> Result<Self> {
        let takes_dir = appdata.join("voice-takes/new");
        std::fs::create_dir_all(&takes_dir)?;
        Ok(Self {
            http: reqwest::Client::new(),
            design_url: "http://127.0.0.1:8021/v1/audio/speech".into(),
            compose_file: root.join("docker/compose.yml"),
            voices_dir: appdata.join("voices"),
            takes_dir,
            reference_text: std::fs::read_to_string(root.join("voices/reference-text.txt"))?
                .trim()
                .to_string(),
            jobs: Mutex::new(HashMap::new()),
            busy: tokio::sync::Mutex::new(()),
            idle_generation: AtomicU64::new(0),
        })
    }

    fn set(&self, job: &str, update: impl FnOnce(&mut Job)) {
        if let Some(j) = self.jobs.lock().unwrap().get_mut(job) {
            update(j);
        }
    }

    pub fn job(&self, job: &str) -> Option<Job> {
        self.jobs.lock().unwrap().get(job).cloned()
    }

    /// Starts designing `TAKES` takes of a voice; returns the job id to poll.
    pub fn start_design(self: &Arc<Self>, description: String) -> String {
        let job = format!("job{}", chrono::Local::now().format("%Y%m%d%H%M%S%3f"));
        self.jobs.lock().unwrap().insert(
            job.clone(),
            Job {
                state: JobState::Starting,
                takes: 0,
                error: None,
            },
        );
        let me = self.clone();
        let id = job.clone();
        tokio::spawn(async move {
            let _busy = me.busy.lock().await;
            if let Err(e) = me.design(&id, &description).await {
                tracing::warn!("voice design {id} failed: {e:#}");
                me.set(&id, |j| {
                    j.state = JobState::Failed;
                    j.error = Some(format!("{e:#}"));
                });
            }
            me.schedule_stop();
        });
        job
    }

    async fn design(&self, job: &str, description: &str) -> Result<()> {
        self.ensure_up().await?;
        self.set(job, |j| j.state = JobState::Designing);
        for n in 1..=TAKES {
            let wav = self.synth(description, &self.reference_text).await?;
            std::fs::write(self.take_path(job, n).context("bad take")?, wav)?;
            self.set(job, |j| j.takes = n);
        }
        self.set(job, |j| j.state = JobState::Ready);
        tracing::info!("voice design {job}: {TAKES} takes of {description:?}");
        Ok(())
    }

    async fn synth(&self, description: &str, text: &str) -> Result<Vec<u8>> {
        let body = json!({"model": "tts-1", "input": text, "voice": "EN_C_Draft",
                          "instruct": description, "language": "English", "response_format": "wav"});
        let resp = self.http.post(&self.design_url).json(&body).send().await?;
        if !resp.status().is_success() {
            bail!("voice designer: HTTP {}", resp.status());
        }
        Ok(resp.bytes().await?.to_vec())
    }

    /// Starts the casting server if needed and waits until it can actually synthesise.
    async fn ensure_up(&self) -> Result<()> {
        if self.synth("A calm adult voice", "Hi.").await.is_ok() {
            return Ok(());
        }
        tracing::info!("starting the voice designer (casting profile)");
        let out = tokio::process::Command::new("docker")
            .args(["compose", "-f"])
            .arg(&self.compose_file)
            .args(["--profile", "casting", "up", "-d", "qwen3-voicedesign"])
            .output()
            .await
            .context("could not run docker")?;
        if !out.status.success() {
            bail!(
                "could not start the voice designer: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let deadline = tokio::time::Instant::now() + READY_TIMEOUT;
        loop {
            if self.synth("A calm adult voice", "Hi.").await.is_ok() {
                return Ok(());
            }
            if tokio::time::Instant::now() > deadline {
                bail!(
                    "the voice designer did not become ready in {} s",
                    READY_TIMEOUT.as_secs()
                );
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }

    /// Stops the casting server after `IDLE_STOP` with no new design (frees ~5 GB).
    fn schedule_stop(self: &Arc<Self>) {
        let generation = self.idle_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(IDLE_STOP).await;
            if me.idle_generation.load(Ordering::SeqCst) != generation
                || me.busy.try_lock().is_err()
            {
                return;
            }
            tracing::info!("stopping the idle voice designer");
            let _ = tokio::process::Command::new("docker")
                .args(["compose", "-f"])
                .arg(&me.compose_file)
                .args(["--profile", "casting", "stop", "qwen3-voicedesign"])
                .output()
                .await;
        });
    }

    /// Path of take `n` of a job (None for a malformed job id or take number).
    pub fn take_path(&self, job: &str, n: usize) -> Option<PathBuf> {
        let ok = job.starts_with("job") && job[3..].chars().all(|c| c.is_ascii_digit());
        (ok && (1..=TAKES).contains(&n)).then(|| self.takes_dir.join(format!("{job}-{n}.wav")))
    }

    /// Makes take `n` the reference clip of `voice_id` and has the clone service pick it up.
    pub async fn freeze(&self, job: &str, n: usize, voice_id: &str) -> Result<()> {
        let take = self.take_path(job, n).context("no such take")?;
        if !take.exists() {
            bail!("take {n} of {job} does not exist");
        }
        std::fs::copy(&take, self.voices_dir.join(format!("{voice_id}.wav")))?;
        std::fs::write(
            self.voices_dir.join(format!("{voice_id}.reference.txt")),
            format!("{}\n", self.reference_text),
        )?;
        refresh_clone_voices().await
    }

    /// Moves a deleted character's voice files out of the clone service's folder.
    pub async fn retire(&self, voice_id: &str) -> Result<()> {
        let retired = self.takes_dir.with_file_name("retired");
        std::fs::create_dir_all(&retired)?;
        for entry in std::fs::read_dir(&self.voices_dir)? {
            let path = entry?.path();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if name.starts_with(&format!("{voice_id}.")) {
                std::fs::rename(&path, retired.join(&name))?;
            }
        }
        refresh_clone_voices().await
    }
}

/// Rebuilds voices.json inside the clone service; its server hot-reloads it.
async fn refresh_clone_voices() -> Result<()> {
    let out = tokio::process::Command::new("docker")
        .args([
            "exec",
            "improv-qwen3-tts",
            "python3",
            "/config/generate_voices.py",
        ])
        .output()
        .await
        .context("could not run docker")?;
    if !out.status.success() {
        bail!(
            "could not refresh voices: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Clone-voice id for a character id, e.g. "captain-kipper" -> "EN_C_CaptainKipper" (the EN_
/// prefix tells the clone service the voice is English).
pub fn voice_id_for(character_id: &str) -> String {
    let camel: String = character_id
        .split('-')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect();
    format!("EN_C_{camel}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_ids_and_take_paths_are_safe() {
        assert_eq!(voice_id_for("captain-kipper"), "EN_C_CaptainKipper");
        assert_eq!(voice_id_for("bert-2"), "EN_C_Bert2");
        let c = Casting {
            http: reqwest::Client::new(),
            design_url: String::new(),
            compose_file: PathBuf::new(),
            voices_dir: PathBuf::from("/v"),
            takes_dir: PathBuf::from("/t/new"),
            reference_text: String::new(),
            jobs: Mutex::new(HashMap::new()),
            busy: tokio::sync::Mutex::new(()),
            idle_generation: AtomicU64::new(0),
        };
        assert_eq!(
            c.take_path("job123", 2),
            Some(PathBuf::from("/t/new/job123-2.wav"))
        );
        assert_eq!(c.take_path("job123", 4), None);
        assert_eq!(c.take_path("../etc", 1), None);
        assert_eq!(c.take_path("job1/../x", 1), None);
    }
}
