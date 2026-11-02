# Improv Coach

Practise short-form improv games out loud with an AI scene partner, then get notes from an AI coach.

You speak into a browser page; a local voice pipeline on the DGX Spark hears you, an LLM plays your
scene partner in character and in the partner's own voice, and the reply is spoken back. When the
scene ends, Claude gives short, casual feedback on four checks (accepted or blocked, added or only
reacted, specific, playful), each backed by a quote of your own line, plus one thing that worked and
one thing to try, under 80 words. Sessions and feedback are kept, so the coach can notice progress
or a repeated habit.

## How it works

```
browser (mic, echo cancellation, playback)
   | 16 kHz PCM up / 24 kHz PCM down, one WebSocket per scene
Rust server :8770 (axum)
   |- VAD     earshot, in-process: decides when you have finished a line, handles barge-in
   |- STT     whisper-server :8771 (whisper.cpp, large-v3-turbo)
   |- LLM     the partner's "brain": llama-server :8772 (llama.cpp, Gemma 4 26B-A4B Q4_K_XL
   |          GGUF, free, default) or Claude Haiku 5.5 through the paid Claude API (opt-in, see
   |          "Partner brain"); thinking off. llama-server also invents each scene's suggestion
   |- TTS     partner: Qwen3-TTS :8023, the character's cloned voice + a per-line direction
   |          host announcement: Kokoro :8880
   |- casting Qwen3-TTS VoiceDesign :8021, started on demand to design a new character's voice
   '- coach   Claude Code CLI (`claude -p`, the model you pick), structured JSON notes
sessions:   ~/AI/AppData/improv-coach/sessions/<timestamp>.json (+ .trace.jsonl, see "What is saved")
```

Turn-taking (VAD, then reply) was chosen over full-duplex speech-to-speech (NVIDIA PersonaPlex): a
stronger partner and reliable rule-following matter more here than overlapping speech, and
PersonaPlex is not officially supported on the GB10.

The LLM can be any OpenAI-compatible server (`LLM_URL`). llama.cpp replaced the shared vLLM server
on 2026-10-19: about the same reply speed, a third of the memory, start-up in seconds, and far less
slowdown of Qwen3-TTS on the shared GPU.

**Timing:** after you stop talking there is 1 s of end-of-turn silence, then the partner starts in
about 1.1-1.4 s (about 0.6 s in Word at a Time). If you pause mid-line and carry on before the
partner has made a sound, its reply is dropped and your words join the same line, so pauses are
safe. While the partner waits for you there is no time limit. Measurements and the reasons behind
every setting are in [docs/benchmarks.md](docs/benchmarks.md).

## Running it

```bash
cp .env.example .env              # first time (defaults are fine)
scripts/services.sh up            # whisper-server + llama-server + Kokoro + Qwen3-TTS (~25 s)
cargo run --release               # http://localhost:8770
scripts/services.sh down          # when you are done: frees ~29 GB
scripts/services.sh status
```

Avoid running other heavy GPU jobs during a scene; the services share the GPU and voice stutters
under contention.

Needs Rust (`~/Infrastructure/bootstrap/13-rust.sh`), whisper.cpp (`bootstrap/11-whisper-cpp.sh`),
llama.cpp (`bootstrap/10-llama-cpp.sh`), Docker with the NVIDIA runtime, and Claude Code logged in
to your Claude account (for coaching). Models are listed in `~/Infrastructure/manifests/models.md`.

From a phone over Tailscale the browser only allows the microphone on HTTPS, so publish the port
with Tailscale Serve (`tailscale serve --bg 8770`) and open the `https://` address it prints.

**Echo:** with speakers, the browser's echo cancellation has to stop the partner's voice reaching
the mic. Leave "Let me interrupt the partner" off until you have checked it; with it off, anything
said while the partner is speaking is ignored. Headphones avoid the problem entirely.

## Playing

1. Pick a game. Under it, **Partner and coach** sets the **character** you play with (the game's
   default or anyone else, built in or yours), the **coach** model (Opus 5.5 for the best
   notes, Haiku 5.5 to use the least of your allowance, or Sonnet 5.5) and, when a Claude API key
   is set, the **partner brain** (see below). All three are remembered.
2. **Start scene** and allow the microphone. The host announces the game, a freshly invented
   suggestion and who starts. Alphabet Scene shows the letter your next line must start with;
   cue games show each new emotion, genre or change.
3. Play. When the scene ends (End scene, the timer, or the game's line limit), the coach's notes
   appear. Every scene is in **History**, where older scenes can be coached too.

## Skillz Drillz

The Skillz Drillz tab lists short drills by skill (scene initiation, idea generation, building,
specificity, escalation, listening). A drill is an ordinary game file with a `[skill]` table
(target skill, mode, level, objective; see [docs/game-rules.md](docs/game-rules.md)). After a
drill the coach adds a drill assessment to its report: the skill scored 1-5 against the objective
(not for being funny), your exact words as evidence, one missed chance, one recommendation, and
whether to go up a level, repeat it or go down. Scores show on the tab and are saved in the
session JSON. The plan is in `drillz-plan.md`. So far: Who Are We to Each Other?, Where Are We?,
What Are We Doing? and First, Second, Third Idea, all at level 1. Next, in order: Make It More
Specific, Yes And: Make It Useful, Heighten the Pattern, Don't Lose the Thread, Three-Line to
Full Scene.

## Games

Each game is one TOML file in [games/](games/): a one-sentence `goal`, plus `[[move]]`s saying
what the partner's next line must do, and optional checks that code runs on the lines. How to
write one, and why games are shaped this way: [docs/game-rules.md](docs/game-rules.md). Add a
game by adding a file; `cargo test` checks that every game file loads, and
`cargo run --release -- drill <game>` plays it against a simulated player and reports how well
the partner keeps its rules.

| Game | Default character | Mechanics |
|---|---|---|
| Yes, And | Tom | every line after your first starts "Yes, and" (checked, both sides) |
| Word at a Time Story | Arthur | one word per turn, 600 ms pauses, the story so far is given to the partner |
| Questions Only | Jess | partner opens; every line must be a question (checked); it calls out your statements |
| First Line, Last Line | Sue | the suggestion gives both lines; the scene ends when you say the last one |
| Emotional Rollercoaster | Maya | emotion cue every 30 s, voiced with that emotion |
| Expert Interview | Diane | partner hosts, opens and asks the questions |
| Gift Exchange | Bert | gifts handed over unnamed, named by the receiver, roles swap; each partner gift comes with one code-picked clue (heavy, ticking...), spoken (checked) |
| Alphabet Scene | Tom | letters follow line position (A, B, C...), not what was said; the page shows your letter (checked) |
| Three-Line Scene | Jess | ends after 3 lines (you, partner, you) |
| Status Swap | Julian | the suggestion sets who starts high and low status; the partner holds, shifts, then flips by line |
| Genre Switch | Julian | genre cue every 40 s, voiced in that style |
| One Thing Changes | Maya | change cue every 45 s; the scene restarts from the top with it |
| I Know | Sue | partner opens with a statement; then every line, yours and the partner's, starts "I know!" (an exclamation, not "I know that...") and adds a detail (checked) |
| Open Two-Person Scene | Maya | free scene from a suggestion |

| Field | Meaning |
|---|---|
| `name`, `description`, `how_to_play`, `minutes` | shown on the page; `description` also goes to the coach |
| `character` | default partner (a built-in character id from `characters/`) |
| `partner_starts` | partner opens after the host's announcement (default: you do) |
| `suggestions` | style examples: each scene the LLM invents a fresh suggestion in their form, set in a random area of life and unlike your last 15 (falls back to one of these if the LLM is slow) |
| `goal` | what the game is, in a sentence or two, for the partner's system prompt |
| `coach_focus` | the skill the game trains, for the coach (not the partner) |
| `[[move]]` `say`, `check`, `starts_with`, `lines` | what the partner's next line must do (sent fresh each turn), how code checks it, and for which of its lines |
| `[player]` `check`, `starts_with`, `on_break`, `from_line` | the rule for your lines, and what the partner does when you break it |
| `[drill]` `breaks` | rule-breaking lines for `improv-coach drill` to test `[player]` with |
| `[[lean]]` | the same as `[[move]]`, used instead of it in lean mode (Claude brains) |
| `one_idea` (on a move) | `false` leaves the "one breath" length note off a move that must fit several things in one line (Three-Line Scene) |
| `clues`, `cue_restarts`, `end_on_last_line` | clues code picks for `{clue}` (Gift Exchange); each cue restarts the scene (One Thing Changes); the scene ends when you say the suggestion's last line (First Line, Last Line) |
| `cues`, `cue_label`, `cue_every_secs` | the host calls a new emotion / genre / change on a timer; a due cue waits for a quiet moment (nobody speaking, and a line from you since the last cue) |
| `max_lines` | the scene ends after this many lines |
| `end_of_turn_ms` | per-game pause length |

## The partner and the coach

Both follow rulebooks in [prompts/](prompts/), plain text you can edit:

- `partner-rules.md`: the partner rulebook, shared by every game (accept every offer, one new
  thing per turn, one to three short sentences, play it straight...).
- `partner-funny.md`: "what makes the scene funny, without trying to be funny" (a specific,
  surprising detail that follows from what was said; push the user's idea further; keep building
  on the same oddity; bring back earlier details; commit to a real want and feeling). Drafted by
  Claude and approved by you on 2026-10-19; it sits beside your rulebook, not in it. Your rule 9
  ("Don't try to be clever or land jokes") was the only humour guidance before.
- `partner-turn-reminder.md`: the move for games without their own (accept what you said, build
  on it with one new detail). Each turn the partner gets a short note in brackets saying what
  its next line must do, because a model follows a rule next to where it speaks far better than
  one buried in a long system prompt ([docs/game-rules.md](docs/game-rules.md)). Every note ends
  "Reply in one breath: one short sentence, twelve words at most." and the system prompt says
  lines are spoken aloud, so keep them short. Your rulebook's rule 4 ("one to three short
  sentences") still pulls the other way; it is your wording and has not been touched.
- `coach-rules.md`: the coach's four checks, quotes as evidence, one thing that worked and one to
  try, under 80 words, casual (your rules 5-8: the summary). Rules 9-12 shape **More from the
  coach**, a section you open under the summary: the game's own skill (each game's
  `coach_focus`), two or three key moments with a stronger line you could have said, the scene's
  shape, progress against your last 5 coached scenes, and a game to play next (a button that opens
  it). Numbers counted by code (lines, words per line, rule breaks, a repeated opening, partner
  reply time) are shown there and given to the coach as facts. A report uses about 7k tokens on
  Opus (about 3k before the detail section).

## What is saved

Every scene is saved in `~/AI/AppData/improv-coach/sessions/`, **as it is played** (after each
line, so a stopped server or closed tab loses nothing), as two files:

- `<timestamp>.json`: the session: lines, timings, the brain and its Claude tokens and cost, and
  the coach's report. This is what History shows.
- `<timestamp>.trace.jsonl`: the **full text trace**, one JSON event per line: the game, the
  character and the partner's whole system prompt; for every turn the move and the exact note the
  partner was given, every reply the model wrote (including ones that failed a check and were
  retried), the tone of voice and what the voice engine did (audio length, retries), tokens, and
  scene events (cues, interruptions, ignored sounds, how the scene ended). History links to it,
  and `/api/sessions/<id>/trace` serves it. Older sessions have no trace.

**Audio is not saved**: neither your microphone nor the partner's voice (your choice on
2026-10-19). `DEBUG_MIC_DIR` can save your mic audio for troubleshooting; leave it unset.

## Partner brain

Who writes the partner's lines is a setting (`src/llm.rs`, `Brain`), chosen per scene under
**Partner and coach**:

- **Local Gemma** (default): free, on this machine, about 1 s per reply. A small model, so code
  does a lot to keep it on the rules (checks, retries, repairs, a 12-line view of the scene).
- **Claude Haiku 5.5**: offered only when `CLAUDE_PARTNER_API_KEY` is set in `.env`. Billed per
  token through the Claude API, separately from your Claude plan: about 900 input and 60 output
  tokens a line at $0.10 / $0.50 per million, so about **$0.003 a scene** ($1 for 300 scenes).
  Live: 0.6-0.9 s to the first word, 1.2-2.5 s from the end of your speech to hearing the
  partner. Each scene records its tokens and estimated cost (shown in History). Thinking is off
  and sampling is left at the model's defaults (the 5.5 models reject others). If a Claude call
  fails (offline, overloaded, declined) that line is written by local Gemma so the scene carries
  on, and History says how many. Live lines go to the Claude API.
- **Claude Sonnet 5.5** (about $0.05 a scene) and **Opus 5.5** (about $0.15 a scene, replies in
  about 2.7 s because it always thinks) are in the list too. In a blind test on six points from
  real scenes (2026-10-19, 7 versions each) Opus was your favourite (16 points to Haiku's 9,
  Sonnet's 8 and local Gemma's 3), but at 50 times Haiku's price you chose to keep Haiku. Hiding
  these two from the page is an open option.

**Lean mode** (any Claude brain). A strong model follows the game from the conversation, so
code steps back: games with `[[lean]]` moves (Gift Exchange, Status Swap) state the roles once
instead of picking a move by line number; Haiku sees the whole scene instead of the last 12
lines; a line that still breaks a rule after one retry is used as written, with no repairs. Local
Gemma keeps the scaffolding it needs. Cues and the "Thank you"/"Bye" filter changed for both
brains (see below).

**Humour.** `prompts/partner-funny.md` (see above) is in every partner prompt. The blind test
showed no measurable difference with or without it (18 points each), so it is cheap rather than
proven.

Speech recognition, voices, suggestions and the coach are the same whichever brain you choose.

**Comparing brains and prompts** on real play:

- `cargo run --release -- replay <session-id>[:points] ...` (ids are in History; `--partners
  local,haiku,sonnet,opus`, `--funny both|on|off`): for chosen points in your saved scenes, asks
  each brain for the line it would say there, given the same scene so far and the same note, so
  replies can be read side by side. Results, times and token costs go to
  `~/AI/AppData/improv-coach/drills/<stamp>-replay.jsonl`. The first comparison cost about 12
  cents.
- `cargo run --release -- drill [game ...] --partner haiku [--no-funny] [--character id]` plays
  whole simulated scenes (about 5 cents for all 14 games on Haiku).

## Characters

A character is the whole partner: a name, a one-line summary, a designed voice, a personality (which
also decides how they play) and a backstory. Every partner line is spoken in the character's own
voice with a per-line delivery direction ("[nervous, fast]", "[deadpan]").

- **Built in**, in [characters/](characters/): Tom, Diane, Jess, Arthur, Maya, Julian, Sue, Bert.
  Each game names one of these as its default.
- **Yours**: made on the **Characters** page and stored in
  `~/AI/AppData/improv-coach/characters/`. "New character" takes a voice description (who they
  sound like: age, texture, energy, pace; never an emotion) and designs 3 takes to audition. The
  voice designer starts on demand (~30 s the first time, ~1 min in all) and stops after 10 idle
  minutes; the chosen take goes live straight away. Your characters can be deleted (their voice
  files move to `voice-takes/retired/`); built-in ones cannot.

**What voices can do** (14 test voices designed and listened to, 2026-10-19):

- Works: age (a child, a 95-year-old), texture (gravelly, breathy whisper, squeaky cartoon), energy
  and pace (a fast-talking New Yorker).
- Does not work: accents (Australian, French, Indian, Irish, posh English and Scottish all came out
  without the accent, and the built-in characters do not sound British), and non-human voices (a
  robot). Whisper rated every test voice perfectly clear, so clarity is no guide to whether a
  character comes through: listen.
- Personalities and backstories can be almost anything human; the partner rulebook always applies.

Re-design a built-in character's voice (every take is kept in `voice-takes/` to audition):

```bash
(cd docker && docker compose --profile casting up -d qwen3-voicedesign)   # casting server, :8021
python3 -I scripts/cast_voices.py --only bert           # 3 takes, keeps the clearest
python3 -I scripts/cast_voices.py --pick bert=2         # prefer another take after listening
(cd docker && docker compose --profile casting stop qwen3-voicedesign)
docker exec improv-qwen3-tts python3 /config/generate_voices.py   # pick up the new reference
```

## Coaching without API costs

The coach runs the Claude Code CLI once per scene (`claude -p` with tools off, no saved session, a
JSON schema for the report, from an empty working directory), so it uses your existing Claude
subscription login: no API key and no separate bill, only your plan's usage limits. A report takes
about 8-15 s.

- `--bare` is deliberately not used: it ignores the subscription login and needs an API key.
- The CLI runs with a clean environment (HOME, PATH, USER, LANG, XDG_RUNTIME_DIR only): no
  `ANTHROPIC_API_KEY`, and nothing inherited from a Claude Code or VS Code session that started the
  server (that once inflated a run to ~31,000 tokens).
- Needs `claude auth status` to show you are logged in.

**Token usage** is recorded for every run, per model (the coach model, plus a small Haiku call
Claude Code makes itself): in the server log (`coach used N tokens ...`), in the session file
(`coach_usage`), and one JSON line per run in `~/AI/AppData/improv-coach/logs/coach-usage.jsonl`.
Measured per run (2026-10-19): Opus ~4,000 tokens; Haiku ~5,000 (it thinks more) but roughly 1/20
of Opus's share of your allowance; Sonnet ~4,000, except that its first run in a while carried
~28,000-31,000 extra input tokens added by Claude Code itself, so it is not reliably cheaper than
Opus. Total so far:

```bash
python3 -c 'import json; r=[json.loads(l) for l in open("/home/haidij/AI/AppData/improv-coach/logs/coach-usage.jsonl")]; print(len(r), "runs,", sum(x["total_tokens"] for x in r), "tokens")'
```

## Configuration (.env)

| Variable | Default | Meaning |
|---|---|---|
| `CLAUDE_BIN` | `~/.local/bin/claude` | Claude Code CLI used for coaching |
| `COACH_MODEL` | `opus` | coach model when the page does not choose one |
| `CLAUDE_PARTNER_API_KEY` | unset | a Claude API key: offers Claude Haiku 5.5 as the partner brain (billed per token, separately from your plan; see "Partner brain") |
| `PARTNER_BRAIN` | `local` | default partner brain (`local` or `haiku`) before the page chooses |
| `CLAUDE_PARTNER_MODEL` | `claude-haiku-5-5` | the Claude model for the partner (tested with Haiku 5.5 only) |
| `BIND_ADDR` | `0.0.0.0:8770` | |
| `END_OF_TURN_MS` | 1000 | silence that ends your line; lower is snappier but more likely to split a line (500 was too short in real use) |
| `BARGE_IN_MS` | 300 | speech needed to interrupt the partner |
| `MIN_UTTERANCE_MS` | 250 | shorter sounds are ignored |
| `MIN_SPEECH_PEAK` | 1500 | quieter sounds (peak sample, of 32767) are ignored: breaths and earbud bumps otherwise become phantom lines like "Thank you." (speech peaks ~5,000-30,000). Separately, a whisper "Thank you"/"Bye" is dropped only when the sound was very short (under 1.8 s including the 1 s end-of-turn silence), so a real one is kept |
| `VAD_THRESHOLD` | 0.5 | |
| `STT_URL`, `LLM_URL`, `LLM_MODEL`, `KOKORO_URL`, `QWEN3_TTS_URL` | local services | |
| `DEBUG_MIC_DIR` | unset | troubleshooting only: save each scene's mic audio as a WAV in this folder |

## Ports

| Port | Service |
|---|---|
| 8770 | improv-coach web app |
| 8771 | whisper-server (`scripts/services.sh`) |
| 8772 | llama-server Gemma (`scripts/services.sh`) |
| 8880 | Kokoro-FastAPI, host announcement (`docker/compose.yml`) |
| 8023 | Qwen3-TTS streaming, partner voices (`docker/compose.yml`) |
| 8021 | Qwen3-TTS VoiceDesign, started on demand by the app when designing a character |

## The judge: reviewing the partner

After a scene the judge (`src/judge.rs`) reviews the partner, not you, in the background
through the Claude Code CLI on your subscription (`JUDGE_MODEL`, default `sonnet`). It is for
collecting ideas, not a permanent check: it stops by itself once `JUDGE_SCENES` played scenes (15
by default, counted from `reviews.jsonl`; 0 turns it off) have been reviewed. Reviews use your plan's
usage limits, the same allowance as Claude Code itself. It reads the scene's trace, so it sees exactly what the partner was told (system
prompt and each per-turn note), and for each partner line it records:

- whether it answered something specific in the line before it (*listened*: yes, partly, no)
- whether it hijacked the scene or stepped out of character
- the likely cause in the prompt: the note, the game, the character, your rules, the "funny"
  list, the format text, the 12-line history, or the model itself

It also lists issues, each with a fix aimed at one file. Every review is appended to
`~/AI/AppData/improv-coach/insights/reviews.jsonl`, so recurring problems can be counted across
scenes. Nothing is changed automatically. A proposed fix is tested with `drill --judge` (old against
new) before it goes in, and `prompts/partner-rules.md` is never edited without you.

```bash
cargo run --release -- judge                 # review the latest played scene and print it
cargo run --release -- judge --last 5        # the last five; or give session ids
cargo run --release -- drill i-know --judge  # a "listened" score for a game, no playing needed
```

## Self-play (experimental)

Two AI players play a scene against each other, in text, from a single word:

```bash
cargo run --release -- selfplay                       # Open Scene from a random word, local brain
cargo run --release -- selfplay --word kettle --a haiku --b haiku --lines 14
cargo run --release -- selfplay --scenes 16 --parallel 16   # many scenes at once (suits vLLM)
```

Each player is a partner exactly as the app builds one (system prompt, per-turn notes, brain) with
its own character (`--char-a`, `--char-b`; the game's own character and the next built-in by
default); to each, the other is "the user". `--a` and `--b` pick the brain per side, so you can
pit Haiku against local Gemma. Other games work when both sides play alike (yes-and,
questions-only, i-know, alphabet-scene, word-at-a-time, the cue games). Scenes are printed and
saved as Markdown and JSON in `~/AI/AppData/improv-coach/selfplay/`. The local brain uses
`LLM_URL` and `LLM_MODEL`, so it can point at the shared vLLM (`LLM_URL=http://127.0.0.1:8000/v1`)
instead of llama-server; Claude brains cost about $0.003 a scene per side.

## Training data (experimental, personal use)

Scripts for collecting improv text to train a better partner. Output is in
`~/AI/AppData/improv-coach/training/`:

- `scripts/youtube_transcripts.py` downloads the audio of the videos listed in `examples.md` with
  yt-dlp and transcribes it with the local whisper-cli (no server needed). No speaker labels.
  `--info` lists titles and lengths first.
- `scripts/laughter.py <video-id>` finds where the audience laughs, using the Audio Spectrogram
  Transformer (AST, BSD-3, ~350 MB in the HF cache, GPU), and shows the transcript lines just
  before each laugh as a free "this was funny" label. `--clips` also writes short audio clips of
  the top moments so you can check them by ear.

Both run with `uv run scripts/<name>.py` (inline dependencies, no shared venv). Downloading from
YouTube is against its terms and the shows are copyrighted: keep the results private.

## Tests

```bash
cargo test                          # games, characters, VAD endpointing, speech gate, chunking, prompts, coach parsing
cargo test -- --ignored runaway     # live check against Qwen3-TTS (needs the services up)
cargo run --release -- replay <session-id>[:points] ... [--partners local,haiku,sonnet,opus]
cargo run --release -- drill [game ...] [--lines 20] [--partner local|haiku|sonnet|opus]
                                    #   [--character id] [--no-funny] [--placement append|separate|system]
                                    #   [--judge]: also a "listened" score from the judge
                                    #   [--answer feeling]: notes open "React ... with feeling"
                                    # plays games against a simulated player (needs llama-server);
                                    # report + transcripts in ~/AI/AppData/improv-coach/drills/
cargo clippy --all-targets -- -D warnings
```

## Status (2026-10-30)

Working and tested end to end: all 14 games, the host announcement, fresh suggestions, barge-in,
mid-line pauses, cues, characters (including creating your own), transcripts, latency metrics,
session history with a full text trace per scene, heart/skull ratings per scene, the coach, the
judge, and the Skillz Drillz tab. 64 unit tests pass; `cargo clippy --all-targets -- -D warnings`
is clean. Nothing has been committed to git yet.

Decisions:
- Games are played with the local Gemma partner. Claude Haiku 5.5 stays as an option but is not
  the fix for game problems (2026-10-29).
- The coach and the judge run on your Claude subscription; audio is never saved.
- Approved edits to your own wording: `prompts/partner-funny.md` bullet 1 and
  `prompts/partner-rules.md` rule 12 (2026-10-30).
- Skillz Drillz: separate Who / Where / What drills replace "Three Things in Three Lines";
  Three-Line Scene is an ordinary game again (2026-10-30).

Next steps, in order:
1. Voice-test the four level-1 drills (Who Are We to Each Other?, Where Are We?, What Are We
   Doing?, First, Second, Third Idea) against the checklist in `drillz-plan.md` "Testing". Not
   yet tried in the browser or by voice; the page JavaScript was only reviewed by eye.
2. Then build the next drills from `drillz-plan.md`: Make It More Specific, Yes And: Make It
   Useful, Heighten the Pattern, Don't Lose the Thread, Three-Line to Full Scene. Test the first
   two by voice before building the rest.
3. Carry-overs: finish the partner drill for Status Swap, Three-Line Scene, Word at a Time and Yes
   And; run the `drill --answer feeling` A/B; find a better Three-Line relationship wording (one
   rewrite on 2026-10-30 made it worse and was reverted); use the heart/skull tally to cut games.

Known limits:
- First, Second, Third Idea: the partner sometimes praises an idea ("how ambitious!"), which is
  mild judging. Watch for it.
- The partner reuses the shape of its own earlier lines ("Yes, and we can...").
- Voices: designed voices cannot do accents (see Characters).
- Echo with the HDMI monitor speakers is untested (scenes so far used earbuds). Keep "Let me
  interrupt the partner" off on speakers until it has been tried.
- `pkill -f "improv-coach ..."` matches its own shell and kills it; stop processes with
  `pgrep -x improv-coach`. After `scripts/services.sh down`, check with `pgrep` that
  llama-server and whisper-server are really gone.
