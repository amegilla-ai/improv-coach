# improv-coach

Rust (axum) voice improv practice app. Read README.md for the architecture and docs/benchmarks.md
for why the latency-related settings are what they are; re-measure before changing them.

- Machine conventions come from `~/Infrastructure` (manifests/, bootstrap/): app state in
  `~/AI/AppData/improv-coach`, models in the central HF cache, every port in
  `~/Infrastructure/manifests/ports.md`, models in `manifests/models.md`.
- Start/stop the voice services with `scripts/services.sh`; stop them when done. The GPU is shared
  with other projects - do not start or stop services the user did not ask for.
- The LLM is improv-coach's own llama-server on :8772 (Gemma 4 26B-A4B GGUF, text only), not the
  shared vLLM: chosen 2026-10-19 on measurements in docs/benchmarks.md. This llama.cpp build needs
  `--load-mode none`, not `--no-mmap`.
- The partner and coach rules are the user's own, in `prompts/partner-rules.md` and
  `prompts/coach-rules.md`: keep their wording; any adaptation (e.g. for speech) must be flagged.
- Coaching goes through the Claude Code CLI on the user's subscription (`src/coach.rs`), never the
  paid API: the user does not want to pay beyond their Claude plan. Never add `--bare` (it forces
  API-key auth) or pass `ANTHROPIC_API_KEY` to the CLI.
- The partner's "brain" is pluggable (`src/llm.rs`, `Brain`): local Gemma by default; Claude
  Haiku 5.5 through the paid Claude API only when the user sets `CLAUDE_PARTNER_API_KEY` (their
  explicit choice, 2026-10-19). Keep that key's own name (never `ANTHROPIC_API_KEY`) and keep it
  out of the coach's environment.
- Every scene is saved as it is played, with a full text trace (`<id>.trace.jsonl`: prompt, notes,
  every model reply, voice events). Read the trace before guessing why a scene went wrong. No audio
  is ever saved (the user's choice). Lean mode (Claude brains) and the drill/replay tools are in
  README "Partner brain".
- Games are data (`games/*.toml`); `src/games.rs` validates them. Write and change them as
  `docs/game-rules.md` says, and check a change with `cargo run --release -- drill <game>`.
- Characters are data too: built-ins in `characters/*.toml` (a game names one, for drill/judge/replay; play is random unless picked), the
  user's own in `~/AI/AppData/improv-coach/characters/` (made on the Characters page). Voice ids:
  built-ins `EN_<M|F>_<Name>`, user characters `EN_C_<Name>` (the EN_ prefix sets English).
  Built-in voices are cloned from open recordings for their accents (`[clone]` table,
  `scripts/clone_voices.py`, README "Characters"): VoiceDesign cannot do accents.
- Skillz Drillz (drills that train one skill) are game files with a `[skill]` table; the user's
  spec and build order are in `drillz-plan.md`. They are the top section of the Play page.
- Games adapted from Chris Mead's exercise list carry `source = "Chris Mead"`. No game has the
  partner block or play badly on purpose (the user's choice). Every game has a one-line `summary`
  for its card.
- Card images: prompts in `docs/game-image-prompts.md` (a different mythical creature and colour
  pop per game, rendered at 1152 x 864 in ComfyUI, `~/Infrastructure/docker/comfyui`);
  `scripts/game_images.py` turns renders into `static/images/games/<id>.webp`.
- The user runs `drill` themselves: after a game change, give them the command. Games and drills are played with local Gemma: do
  not offer Claude brains as the fix for a game problem.
- The judge (`src/judge.rs`) reviews the partner for a set number of scenes (`JUDGE_SCENES`) to
  collect ideas; changes go judge -> `drill --judge` A/B -> user approves.
- Where things stand and what is next: README "Status".
- One voice pipeline only (cascaded). Full-duplex PersonaPlex was considered and dropped
  2026-10-18: the user is happy with turn-taking.
- ASCII only in source files. `cargo test` and `cargo clippy --all-targets -- -D warnings` before commit.
- This is a fresh project; do not port code or games from the old `improvz` repo (archived on
  GitHub 2026-11-02). Its `docs/PROMPT_ARCHITECTURE.md` lessons (per-turn rules, code-side
  substitution) informed docs/game-rules.md; its game ideas, to rebuild fresh, are in
  docs/ideas-from-improvz.md and its coaching criteria in docs/coaching-criteria.md (reference
  only: the coach follows prompts/coach-rules.md).
