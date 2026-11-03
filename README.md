# Improv Coach

Practise short-form improv games out loud with an AI scene partner, then get notes from an AI coach.

You speak into a browser page; a local voice pipeline on the DGX Spark hears you, an LLM plays your
scene partner in character and in the partner's own voice, and the reply is spoken back. When the
scene ends, Claude gives short, casual feedback on seven checks (accepted or blocked, added or only
reacted, specific, playful, listened, gave rather than asked, feeling and relationship), each backed by a quote of your own line, plus one thing that worked and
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
   **Listen only** (any game) hides the lines while you play, so you play by ear; they appear when
   the scene ends. Secret cards are read out, and their text shows when you tap it.

## Skillz Drillz

The Play page lists Skillz Drillz first and the longer games below. A drill has one card (its
skill on top), which opens the level the coach last suggested; the drill's page has a button per
level, its recent scores and the coach's last advice. Drills are grouped by skill (scene
initiation, idea generation, building, specificity, escalation, listening). A drill is an ordinary game file with a `[skill]` table
(target skill, mode, level, objective; see [docs/game-rules.md](docs/game-rules.md)). After a
drill the coach adds a drill assessment to its report: the skill scored 1-5 against the objective
(not for being funny; against the drill's own `rubric` where it has one), your exact words as evidence, one missed chance, one recommendation, and
whether to go up a level, repeat it or go down. Scores show on the drill's page and are saved in the
session JSON. The plan is in `drillz-plan.md`. Drills are for quick, focused reps, built up in
levels (1 you start, 2 the partner starts and you react, 3-5 still to build). So far:
- Level 1, secret cards: Who Are We?, Where Are We? and What Are We Doing? Secret Card. Before each
  scene the thread shows you a card (a relationship, place or activity) your partner cannot see.
  You start with a line that makes it clear without naming it; the partner answers once inside
  your scene; then a new card. Eight two-line scenes. The coach adds a table: each card, your
  line, whether it came across and whether you named it.
- Level 2, partner starts: the partner gives an opener that gives nothing away and you make the
  who, where or what clear in your reply; it does not answer but says "New scene" and gives the
  next (move option `answers_user = false`). Five openers, up to 4 minutes. Each new opener is
  built from fresh ingredients code picks that turn: a feeling and one other category (place,
  activity or relationship), the two taking turns, never the category being practised.
- One Word POV (initiation, level 3): a secret card drill on a random topic word; your opening
  line shows a point of view inspired by it, without saying it.
- First, Second, Third Idea (idea generation, level 1); Good, Bad, Weird Advice and Yes/No Story
  (idea generation, level 2).
- Weirdos (building): level 1 One Weirdo, the partner questions your unusual opinion; level 2 Two
  Weirdos, a scene where you share it and push it further.
- Action, Detail, Emotion (specificity, level 1); Paint the Picture (specificity): level 1 Object
  History, level 2 Scene Painting.
- Heighten the Pattern (escalation): level 1 Heightening Game, the partner reveals one unusual
  thing at line 3 and you take it one logical step further every line.
- Don't Lose the Thread (listening): level 1 Reincorporation Drill, the partner's first line names
  a person and an object; you bring them back, use them, and close on one. Level 2 One Line Each:
  you start, every line is one sentence (checked) that picks up a detail of the last, and your
  last line brings back the opening.
- Who Are We to Each Other? level 3, Character Intro: from a place and a feeling, you show who
  you are (job, age or relationship) in your first two lines without saying it.
Fourteen of the games and drills came from Chris Mead's exercise list (`source = "Chris Mead"`, shown
as a chip on the card). Still to come: Heighten the Pattern level 2 (Object Justification) and
Three-Line to Full Scene. No timers (the user's choice).

## Games

Each game is one TOML file in [games/](games/): a one-sentence `goal`, plus `[[move]]`s saying
what the partner's next line must do, and optional checks that code runs on the lines. How to
write one, and why games are shaped this way: [docs/game-rules.md](docs/game-rules.md). Add a
game by adding a file; `cargo test` checks that every game file loads, and
`cargo run --release -- drill <game>` plays it against a simulated player and reports how well
the partner keeps its rules.

| Game | Drill character | Mechanics |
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
| Superhero, Superhero | Tom | partner (the sidekick) opens "Superhero, Superhero"; your lines start "I know exactly what to do", its lines "But Superhero, Superhero" and build the new disaster from your fix (`{added}`) (checked) |
| Action, Detail, Emotion | Arthur | Skillz Drillz (specificity): partner sets a story, then calls one code-picked word (Action, Detail or Emotion) after each stretch of your story (checked) |
| What You Just Said Is Important to Me Because... | Maya | your first line is free; then every line, yours and the partner's, starts with that phrase (checked) |
| Good, Bad, Weird Advice | Sue | Skillz Drillz (idea generation 2): three questions (the suggestion, then two code-picked), each asked for good, bad, then weird advice by partner line (checked questions) |
| One Weirdo / Two Weirdos | Jess / Tom | Skillz Drillz family "Weirdos" (building): 1, the partner questions your unusual opinion; 2, a scene where you share it and push it further each line (`{added}`) |
| Object History / Scene Painting | Bert / Maya | Skillz Drillz family "Paint the Picture" (specificity): take turns adding one detail to an object, or one object to a room (`{added}`) |
| Yes/No Story | Jess | Skillz Drillz (idea generation 2): you tell a story a sentence at a time; the partner says a code-picked Yes or No (about 2:1), and on No you replace the sentence; the story runs until you say "The end" (checked) |
| One Word POV | Julian | Skillz Drillz (initiation 3): secret card drill on a random topic; your opening line shows a point of view inspired by it, without saying it |
| Truth Tellers | Maya | open scene; either of you can say "The truth about me / you / us is..."; every third partner line is a truth (checked opening), the rest accept and add |
| Taxi Driver | Julian | partner opens as a big character driving a taxi (the suggestion); you play close to yourself; it reacts to your exact words (`{added}`) |
| Say One Thing, Do Another | Sue | a dramatic situation, but you talk only about an everyday topic (a random one from the ingredients) |
| Heightening Game | Bert | Skillz Drillz (escalation 1, family "Heighten the Pattern"): an everyday scene; the partner reveals one unusual thing on its second line, then accepts each step you take (`{added}`); 12 lines |
| Yes, Let's | Diane | the partner suggests a first step ("Let's..."); every line after starts "Yes, let's" (checked both sides), treats the last idea as done and adds the next step (`{added}`) |
| One Line Each | Sue | Skillz Drillz (listening 2, "Don't Lose the Thread"): you start; one sentence a line (checked both sides), each picking up a detail of the last; your 7th line closes on the opening |
| Character Intro | Jess | Skillz Drillz (initiation 3, "Who Are We to Each Other?"): you start from a place and a feeling and show who you are in two lines, unsaid; 8 lines |
| Reincorporation Drill | Arthur | Skillz Drillz (listening 1, family "Don't Lose the Thread"): the partner opens naming a person and an object, builds without new people, and from its 6th line brings one back; 14 lines |

| Field | Meaning |
|---|---|
| `name`, `description`, `how_to_play`, `minutes` | shown on the page; `description` also goes to the coach |
| `summary` | one short line for the game's card (about 30 characters); the full `description` shows on hover |
| `source` | where the game comes from, when it is someone else's (e.g. "Chris Mead"); shown as a chip on its card |
| card image | not a field: `static/images/games/<id>.webp` if it exists (made from ComfyUI renders by `scripts/game_images.py`; prompts in docs/game-image-prompts.md); a drill's levels share one |
| `character` | the partner for `drill`, the judge and replay, which need the same one every run (a built-in character id from `characters/`); in play the partner is random unless you pick one |
| `partner_starts` | partner opens after the host's announcement (default: you do) |
| `suggestions` | style examples: each scene the LLM invents a fresh suggestion in their form and length, unlike the last 15 (a drill: its own last 15; a game: other games' last 15, not the drills' openers), in British English. It falls back to one of these if the LLM is slow. It starts from random ingredients in `data/scene-ingredients.json` (about 2,000 each of relationships, places and activities, about 500 everyday objects, plus problems, feelings and topics): the game's `ingredients` says which, `"location|problem"` meaning one of the two, and without it a random topic. The ingredients are a starting point Gemma builds the game's form from (a place becomes Superhero's disaster or Gift Exchange's occasion), keeping what fits. See them with `cargo run --release -- suggest <game> [count]` |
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
- `coach-rules.md`: the coach's seven checks (the last three approved 2026-11-03), quotes as evidence, one thing that worked and one to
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
  whole simulated scenes (about 5 cents for all 14 games of the time on Haiku).

## Characters

A character is the whole partner: a name, a one-line summary, a voice, a personality (which
decides how they play) and an optional backstory. Every partner line is spoken in the character's
own voice with a per-line delivery direction ("[nervous, fast]", "[deadpan]").

The built-ins' personalities are neutral improv play styles ("Raises the stakes a little with each
line", "Plays it straight: treats unusual ideas as normal"), with no gender, no backstory and nothing
tied to where the voice is from (2026-11-03, the user's choice): vivid backstories and quirks
pulled every scene their way, and regional traits read as stereotypes. The accent is in the voice
only; the partner prompt gets just the name and the play style.

- **Built in**, in [characters/](characters/): 30, each with an accent cloned from an open
  recording (2026-11-03), listed below. Unless you pick one, every scene gets a random character
  (built-in or yours), shown under the picker when the scene starts. A game file still names one
  character, used only by `drill`, the judge and replay.
- **Yours**: made on the **Characters** page and stored in
  `~/AI/AppData/improv-coach/characters/`. "New character" takes a voice description (who they
  sound like: age, texture, energy, pace; never an emotion) and designs 3 takes to audition. The
  voice designer starts on demand (~30 s the first time, ~1 min in all) and stops after 10 idle
  minutes; the chosen take goes live straight away. Your characters can be deleted (their voice
  files move to `voice-takes/retired/`); built-in ones cannot.

| Character | Summary | Voice id | Speaker | Source |
|---|---|---|---|---|
| Aoife | Dublin, specific | EN_F_Aoife | VCTK speaker p288: Dublin, female, 22 | `vctk:p288` |
| Arjun | Indian English, thoughtful | EN_M_Arjun | VCTK speaker p251: Indian, male, 26 | `vctk:p251@3` |
| Arthur | Irish, full of wonder | EN_M_Storyteller | UK and Ireland English Dialects (OpenSLR 83), irish_male speaker 4310 | `dialects:irish_male/4310@3` |
| Bert | Welsh, supportive | EN_M_Gentle | UK and Ireland English Dialects (OpenSLR 83), welsh_male speaker 12484 | `dialects:welsh_male/12484` |
| Chloe | Mancunian, imaginative | EN_F_Chloe | VCTK speaker p236: Manchester, female, 23 | `vctk:p236@3` |
| Ciaran | Belfast, optimistic | EN_M_Ciaran | VCTK speaker p292: Belfast, male, 23 | `vctk:p292` |
| Darren | Brummie, raises stakes | EN_M_Darren | VCTK speaker p256: Birmingham, male, 24 | `vctk:p256` |
| Diane | Northern English, enthusiastic | EN_F_Host | UK and Ireland English Dialects (OpenSLR 83), northern_female speaker 6136 | `dialects:northern_female/6136` |
| Ffion | Welsh, sincere | EN_F_Ffion | VCTK speaker p253: Cardiff, female, 22 | `vctk:p253` |
| Gaz | Geordie, playful | EN_M_Gaz | VCTK speaker p286: Newcastle (Geordie), male, 23 | `vctk:p286` |
| Hannah | Yorkshire, practical | EN_F_Hannah | VCTK speaker p267: Yorkshire, female, 23 | `vctk:p267` |
| Isla | Aberdeen, steady | EN_F_Isla | VCTK speaker p249: Aberdeen, female, 22 | `vctk:p249` |
| Jess | New Zealand, quick-witted | EN_F_Spark | VCTK speaker p335: New Zealand, female, 25 | `vctk:p335@3` |
| Joe | Cumbrian, observant | EN_M_Joe | VCTK speaker p227: Cumbria, male, 38 | `vctk:p227` |
| Julian | Southern English, committed | EN_M_Actor | UK and Ireland English Dialects (OpenSLR 83), southern_male speaker 7049 | `dialects:southern_male/7049` |
| Kelly | Geordie, bold choices | EN_F_Kelly | VCTK speaker p269: Newcastle (Geordie), female, 20 | `vctk:p269` |
| Leanne | Teesside, relationships | EN_F_Leanne | VCTK speaker p230: Stockton-on-Tees (Teesside), female, 22 | `vctk:p230` |
| Magnus | Orkney, matter-of-fact | EN_M_Magnus | VCTK speaker p260: Orkney, male, 21 | `vctk:p260` |
| Marcus | London, clear status | EN_M_Marcus | VCTK speaker p243: London, male, 22 | `vctk:p243` |
| Maya | South African, honest | EN_F_Grounded | VCTK speaker p314: South African, Cape Town, female, 26 | `vctk:p314@3` |
| Megan | Canadian, generous | EN_F_Megan | VCTK speaker p303: Canadian (Toronto), female, 24 | `vctk:p303` |
| Orla | Derry, expressive | EN_F_Orla | VCTK speaker p351: Derry, female, 21 | `vctk:p351` |
| Padraig | Donegal, gentle | EN_M_Padraig | VCTK speaker p364: Donegal, male, 23 | `vctk:p364` |
| Priya | Indian English, callbacks | EN_F_Priya | VCTK speaker p248: Indian, female, 23 | `vctk:p248@6` |
| Rob | Yorkshire, straight | EN_M_Rob | VCTK speaker p270: Yorkshire, male, 21 | `vctk:p270` |
| Rosie | West Country, curious | EN_F_Rosie | VCTK speaker p239: South-west England, female, 22 | `vctk:p239` |
| Sam | East Midlands, vivid | EN_M_Sam | VCTK speaker p259: Nottingham, male, 23 | `vctk:p259` |
| Sue | Scottish, dry | EN_F_Friend | UK and Ireland English Dialects (OpenSLR 83), scottish_female speaker 6136 | `dialects:scottish_female/6136` |
| Thabo | South African, calm | EN_M_Thabo | VCTK speaker p347: South African (Johannesburg), male, 26 | `vctk:p347@6` |
| Tom | Australian, says yes fast | EN_M_Everyman | VCTK speaker p326: Australian, Sydney, male, 26 | `vctk:p326` |

Character names are shown as graffiti tags in [Sedgwick Ave Display](https://github.com/googlefonts/sedgwickave)
(SIL Open Font License, `static/fonts/`), with ligatures off so names like Ffion read correctly.

**Portraits**: `python3 -I scripts/character_images.py` renders the prompts in
[docs/character-image-prompts.md](docs/character-image-prompts.md) through FLUX.2 Klein 9B in
ComfyUI (:8188, same model, sampler and seed as the game cards) and writes
`static/images/characters/<id>.webp` (384 x 384) from the 1024 x 1024 render. With no ids it
renders only characters without a render; give ids to redo some, `--seed N` to try another seed.
The Characters page shows the portrait on each built-in card (about 10 s a render).

**What voices can do** (14 test voices designed and listened to, 2026-10-19):

- Works: age (a child, a 95-year-old), texture (gravelly, breathy whisper, squeaky cartoon), energy
  and pace (a fast-talking New Yorker).
- Does not work: accents (Australian, French, Indian, Irish, posh English and Scottish all came out
  without the accent, and the built-in characters do not sound British), and non-human voices (a
  robot). Whisper rated every test voice perfectly clear, so clarity is no guide to whether a
  character comes through: listen.
- Personalities and backstories can be almost anything human; the partner rulebook always applies.

**Accents come from cloning a real speaker.** A built-in character's `[clone]` table names one
speaker from an open dataset; `scripts/clone_voices.py` joins 10-15 s of that speaker's clips into
the reference (with the exact words) under the character's existing `voice_id`, and the clone
service copies the voice, accent included. The speakers are anonymous volunteers, used only as
characters. The designed voices they replaced are kept in `voice-takes/designed/`.

| Source | Accents | Licence |
|---|---|---|
| [CSTR VCTK Corpus 0.92](https://datashare.ed.ac.uk/handle/10283/3443) (Yamagishi, Veaux, MacDonald, University of Edinburgh) | Australian, New Zealand, South African, Indian, Canadian, Irish, Northern Irish, Scottish, Welsh, English; speakers aged 18-29 | CC BY 4.0 |
| [UK and Ireland English Dialect Speech](https://openslr.org/83) (OpenSLR 83, Demirsahin et al., Google), as [ylacombe/english_dialects](https://huggingface.co/datasets/ylacombe/english_dialects) | Irish (male only), Midlands, northern, Scottish, southern, Welsh | CC BY-SA 4.0 |

```bash
# Listen to candidate speakers: their reference plus two in-scene lines, nothing frozen
uv run -q --with pyarrow python -I scripts/clone_voices.py --audition vctk:p374 dialects:welsh_male/6136
# Then put the one you like in the character's [clone] source and freeze it
uv run -q --with pyarrow python -I scripts/clone_voices.py --only bert
```

VCTK speakers are listed in its `speaker-info.txt` (`vctk:p326`); OpenSLR 83 speakers are
`dialects:<subset>/<speaker_id>`. VCTK files are read out of the corpus zip one at a time (cached
in `voice-sources/vctk/`); the dialect parquet files go to the central HF cache. Auditions land
in `voice-takes/auditions/`.

The reference has to be clean or the clone misbehaves: a bad one gives takes that run on for
about 145 s (the app's length backstop cuts them, but what is left is babble). The first OpenSLR
references (weather and train announcements with unpunctuated transcripts, digits like "75" spoken
as words, 1.5 s pauses) ran away on 1-2 lines in 6. The script now keeps only plain-word
sentences, adds full stops, cuts pauses to 0.3 s, and after freezing speaks 22 partner lines per
voice; more than one runaway means a bad reference. Some speakers fail whatever clips are used
(southern 4310, VCTK p323: 9 of 22); others pass with different clips, so `@N` on a source skips
that speaker's first N usable clips (Arthur, Jess, Maya, Arjun and Chloe use `@3`, Priya and
Thabo `@6`). For comparison the designed
voices ran away on 2 of 112 of the same lines (2026-11-03). The check also rebuilds the clone
service's embedding, which otherwise makes the first line after a change slow.

Re-design a built-in character's voice without an accent (characters with `[clone]` are skipped;
every take is kept in `voice-takes/` to audition):

```bash
(cd docker && docker compose --profile casting up -d qwen3-voicedesign)   # casting server, :8021
python3 -I scripts/cast_voices.py --only bert           # 3 takes, keeps the clearest
python3 -I scripts/cast_voices.py --pick bert=2         # prefer another take after listening
(cd docker && docker compose --profile casting stop qwen3-voicedesign)
docker exec improv-qwen3-tts python3 /config/generate_voices.py   # pick up the new reference
```

**Judging elsewhere.** Every scene (after it ends, and in History) has a **Download for judging**
link: a Markdown file with the coach's rules (`prompts/coach-rules.md`, unchanged), the scene, the
drill's objective and secret cards, asking for a readable report. Paste it into any AI chat, so
friends can be judged on their own AI account. Your earlier sessions are left out. Set the
**coach** to **Off: download only** so a finished scene sends nothing to Claude (it is saved per
browser; `COACH_MODEL=off` makes it the default for browsers that have not chosen).

**Local coach: tried and not used.** `improv-coach coach-compare <session-id>...` coaches saved
scenes with local Gemma (same prompt and schema) and writes each report next to the stored Claude
one in `~/AI/AppData/improv-coach/drills/coach-compare/`. On 10 drills (2026-11-02) Gemma scored
higher than Claude on 9, always said go up a level, and agreed on whether a card came across in
26 of 48; its notes were vague. Use the command to test a future local model.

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
| `COACH_MODEL` | `opus` | coach model when the page does not choose one; `off` runs no coaching (friends' browsers then default to Download for judging) |
| `CLAUDE_PARTNER_API_KEY` | unset | a Claude API key: offers Claude Haiku 5.5 as the partner brain (billed per token, separately from your plan; see "Partner brain") |
| `PARTNER_BRAIN` | `local` | default partner brain (`local` or `haiku`) before the page chooses |
| `CLAUDE_PARTNER_MODEL` | `claude-haiku-5-5` | the Claude model for the partner (tested with Haiku 5.5 only) |
| `BIND_ADDR` | `0.0.0.0:8770` | |
| `END_OF_TURN_MS` | 1000 | silence that ends your line; lower is snappier but more likely to split a line (500 was too short in real use) |
| `BARGE_IN_MS` | 300 | speech needed to interrupt the partner |
| `MIN_UTTERANCE_MS` | 250 | shorter sounds are ignored |
| `MIN_SPEECH_PEAK` | 1500 | quieter sounds (peak sample, of 32767) are ignored: breaths and earbud bumps otherwise become phantom lines like "Thank you." (speech peaks ~5,000-30,000). Separately, a whisper "Thank you"/"Bye" is dropped when the sound was very short (under 1.8 s including the 1 s end-of-turn silence) or much longer than the phrase takes to say (over 0.4 s + 0.4 s a word of sound: thinking noises), so a real one is kept |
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

## Status (2026-11-03)

Working: 39 games and drills (20 games, 19 drill levels), the host announcement, fresh suggestions
built from random ingredients, barge-in, mid-line pauses, cues, characters (including creating
your own), transcripts, latency metrics, session history with a full text trace per scene,
heart/skull ratings, the coach, the judge, and the Play page: Skillz Drillz cards first (one per
drill, its levels on the drill's page), the longer games below, each card with a one-line
`summary` and a neon graffiti image of mythical creatures. Listen only works in every game. 78
unit tests pass; `cargo clippy --all-targets -- -D warnings` is clean. The games and drills
from Chris Mead's list (added 2026-11-02) and the five from the improvz ideas (Heightening Game,
Reincorporation Drill, Yes, Let's, One Line Each, Character Intro; 2026-11-03) have not been
voice-tested or drilled yet.

Decisions:
- Games are played with the local Gemma partner. Claude Haiku 5.5 stays as an option but is not
  the fix for game problems (2026-10-29).
- The coach and the judge run on your Claude subscription; audio is never saved.
- Approved edits to your own wording: `prompts/partner-funny.md` bullet 1 and
  `prompts/partner-rules.md` rule 12 (2026-10-30).
- Suggestions are always invented by Gemma, from random picks out of a large ingredients file,
  never picked from a list (2026-11-02). Audited per game on 2026-11-03: told to make every
  ingredient clear, Gemma glued unrelated picks ("A compass inside a coding club") or only
  restated them, and gave games suggestions they could not use (Superhero got "a wig shop because
  the school has closed"). Now the ingredients are a starting point for the game's own form, most
  games draw one ingredient (or one of two categories), and pairs are kept only where they fit
  (relationship + place, place + feeling).
- Drills are quick reps of one skill, levelled, with no timers; Who / Where / What each have a
  "you start" secret card version (level 1) (2026-11-02).
- Games may come from Chris Mead's exercise list, credited with `source`; no game has the partner
  block or play badly on purpose (2026-11-02).
- Card images: one mythical creature (or pair) and colour pop per game, made in ComfyUI at
  1152 x 864 from docs/game-image-prompts.md, shrunk by scripts/game_images.py (2026-11-02).
- A drill can carry a `rubric`: five score anchors, adapted from docs/coaching-criteria.md, that
  the coach scores against instead of the general scale (2026-11-03).
- Every game names its suggestion `ingredients` (a topic alone gave the same few ideas), and the
  Who / Where / What partner-starts openers get fresh ingredients each turn (2026-11-03): a
  feeling and one other category, alternating, since random place + activity pairs contradict.
- The partner and the suggestions speak British English: one line in the partner's system prompt,
  added by code, not part of the partner rules (2026-11-03).
- Random partners are picked with the `rand` crate, and each scene start logs `partner: <id>
  (random of N)` or `(chosen: <id>)` in the app log (2026-11-03).
- The speech gate plays the first 300 ms of the quiet at a line's end, faded out: cutting it all
  took the soft end of the last word, and lines sounded unfinished (2026-11-03,
  docs/benchmarks.md).
- The coach's rule 5 gained three user-approved checks: listened; gave, not asked; feeling and
  relationship (2026-11-03).
- Built-in characters each have a different non-American accent, cloned from VCTK and OpenSLR 83
  speakers (`[clone]` in characters/*.toml, scripts/clone_voices.py) under the same voice ids, so
  games are unchanged (2026-11-03).

Next steps, in order:
1. Drill (`cargo run --release -- drill <game>`, run by the user) and voice-test the new games
   and drills: Superhero, Superhero; Action, Detail, Emotion; What You Just Said...; Good, Bad,
   Weird Advice; Weirdos; Paint the Picture; Yes/No Story; One Word POV; Truth Tellers; Taxi
   Driver; Say One Thing, Do Another; Heightening Game; Reincorporation Drill; Yes, Let's; One
   Line Each; Character Intro.
2. Voice-test the secret card drills and check the coach's per-card table against the transcript.
3. More from Chris Mead's list: Repeat & Add (needs a "repeats the last line" check, for Don't
   Lose the Thread), Mapping, Old Job New Job, When Harry Met Sally, Scene Study, Tell Them the
   Truth.
4. From the improvz ideas (docs/ideas-from-improvz.md), in order: Object Justification (Heighten
   the Pattern level 2); then Emotional Quadrants, Environment
   Build, Conducted Story, Complaints Department, Columns. Give the older drills rubrics from
   docs/coaching-criteria.md.
5. Drill levels 4-5, then Three-Line to Full Scene (`drillz-plan.md`).
6. Carry-overs: finish the partner drill for Status Swap, Three-Line Scene, Word at a Time and Yes
   And; run the `drill --answer feeling` A/B; find a better Three-Line relationship wording; use
   the heart/skull tally to cut games.
7. From 2026-11-03 (see Known limits): more occasion examples for Gift Exchange; test single words
   in every voice; tell the coach how a scene ended, and that Gift Exchange's gifts are new each
   time; a crutch-word check for Gemma (judge, then `drill --judge` A/B).

Known limits:
- Some invented openers still hint at the thing a partner-starts drill practises.
- Gift Exchange: about half its suggestions are not really occasions ("a roadside breakdown"); it
  has only four examples to copy.
- Word at a Time: some cloned voices (seen with Thabo) give no audible speech for a single word,
  so the partner goes quiet for a turn. Not yet tested across the voices.
- The coach is not told how a scene ended, so a scene cut by the timer just after the partner's
  line reads as if the user cut in; and in Gift Exchange it marks a run of new gifts as drift,
  though a new gift each time is the game.
- Gemma has favourite details it reuses across scenes ("smelling of peppermint", blue, velvet,
  silver).
- First, Second, Third Idea: the partner sometimes praises an idea ("how ambitious!"), which is
  mild judging. Watch for it.
- The partner reuses the shape of its own earlier lines ("Yes, and we can...").
- Voices: designed voices cannot do accents, so the built-in characters' accents are cloned from
  open recordings (see Characters). Not yet heard by ear in a scene. The clones copy
  the speaker's age as well as the accent: VCTK speakers are 18-29, so Tom, Jess and Maya sound
  young, and an older character needs an older speaker.
- Some card images miss a detail of their prompt (Yes/No Story has two thumbs up; Good, Bad, Weird
  Advice has no googly eyes). Redo with a new seed and rerun scripts/game_images.py.
- Echo with the HDMI monitor speakers is untested (scenes so far used earbuds). Keep "Let me
  interrupt the partner" off on speakers until it has been tried.
- `pkill -f "improv-coach ..."` matches its own shell and kills it; stop processes with
  `pgrep -x improv-coach`. After `scripts/services.sh down`, check with `pgrep` that
  llama-server and whisper-server are really gone.
