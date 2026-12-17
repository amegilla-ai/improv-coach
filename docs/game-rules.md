# Writing game rules

How a game's rules reach the partner, and how to write them so the local model (Gemma 4 26B-A4B,
about 4B active parameters) follows them. The shape comes from what failed and worked here and in
the older improvz project (its `docs/PROMPT_ARCHITECTURE.md`).

## What goes wrong with a small model

- **It gets lost.** It has no memory between turns, and a rule in a long system prompt fades as
  the scene grows: I Know's partner drifted into agreeing instead of making statements; improvz
  scenes abandoned their premise after about 7-8 rounds.
- **It gets contaminated.** Text it was given leaks into what it says: rule text glued to the
  player's line read as part of it, example phrases repeated word for word, an avoid-list
  producing exactly what it listed, the backstory taking over every scene, its own earlier lines
  copied.

## The shape of a game

```toml
goal = "A scene in which every line, yours and the user's, is a question."   # system prompt

[[move]]                      # what the partner's next line must do, sent fresh each turn
say = "Ask one question that responds to what was just said and adds something new."
check = "question"            # verified by code

[player]                      # the rule for your lines, checked by code
check = "question"
on_break = "The user's last line was a statement, which breaks the game. Call it out in character first, then ask your question."
```

Each turn the partner gets the stable system prompt (the rulebook in `prompts/partner-rules.md`, the
character, the game's `goal`, the suggestion), the last 12 lines of the scene (the whole scene in lean mode), and one short note in
round brackets built from the move:

```
(The user's last line was a statement, which breaks the game. Call it out in character first,
then ask your question. Ask one question that responds to what was just said and adds something new.)
```

| Part | Job |
|---|---|
| `goal` | What the game is, in a sentence or two. Orientation, not per-line instructions. |
| `coach_focus` | The skill the game trains and what good looks like, for the coach (not the partner) |
| `source` | Where the game comes from, when it is someone else's; shown on its card, not sent to the partner or the coach |
| `[[move]] say` | What the next line must do. One or two sentences. |
| `[[move]] check` | `question`, `statement`, `letter`, `one_word`, `one_sentence` (a short interjection such as "Oh." does not count as a second sentence) or `spoken` (no bracketed actions), verified by code |
| `[[move]] starts_with` | Words the line must open with, e.g. `"Yes, and"` (verified, and repaired by adding them) |
| `[[move]] lines` | Which of the partner's lines the move is for, e.g. `[1, 3]`; without it the move applies throughout |
| `[player] check`, `starts_with` | The rule for your lines; a break is marked in the transcript and shown to the coach |
| `[player] on_break` | What the partner does when you break it (added to its note) |
| `[player] from_line` | Your first line the rule applies to (Yes, And's opening line is free) |
| `[drill] breaks` | Rule-breaking lines `improv-coach drill` slips in to test `[player]` |
| `[[lean]]` | The same as `[[move]]`, used instead in lean mode (Claude brains): the roles stated once, left to the model to apply by reading the conversation. Only where a move is picked by line number (Gift Exchange, Status Swap). |
| `one_idea` (on a move) | `false` leaves the "one breath" length note off a move that must fit several things in one line |
| `answers_user` (on a move) | `false`: the note does not quote the player's line, so the partner does not answer it (drills of separate one-line scenes, where the partner just opens the next one) |
| `clues` | A list code picks from, in turn, for `{clue}` in a move (Gift Exchange: what the partner's gift feels like) |
| `cue_restarts` | Each host cue restarts the scene: the partner sees only the lines since the latest cue (One Thing Changes) |
| `end_on_last_line` | The scene ends when you say the suggestion's last line (First Line, Last Line; matched on 80% of its words, in order) |
| `end_phrase` | The scene ends when one of your lines ends with this phrase (Yes/No Story: "The end"; case and punctuation ignored) |
| `max_lines` | The scene ends after this many lines (yours and the partner's; a partner line finishes playing first) |
| `ingredients` | Categories from `data/scene-ingredients.json` (`relationship`, `location`, `activity`, `problem`, `feeling`, `topic`, `object`) to build the suggestion from: code picks one at random from each and the LLM writes a suggestion that shows them all; `"location|problem"` is one of those categories at random (Open Two-Person Scene: two unrelated picks made clunky suggestions). Every game names its own: with only a random topic, Gemma fell back on the same favourites (retired spies, game shows, wedding receptions). Without it, a random `topic` and a "playful" suggestion. A drill must not draw on the thing it practises (Where Are We? has no `location`). Check with `cargo run --release -- suggest <game>`. |
| `card` | Secret card drill: an ingredient category. The thread shows the player a random one (e.g. a location) to get across without naming it; the partner never sees it. Without `partner_starts`, the player starts each scene and the next card appears once the partner has answered; with it, before the partner's next opener. No suggestion is announced or invented. The cards are saved in the session and the coach fills in one row per card (came across? named it?). |
| `[skill]` | Makes the game a Skillz Drillz drill: `target` (`initiation`, `idea_generation`, `building`, `specificity`, `escalation`, `listening`), `mode` (`scene`, or `prompt_response`: the partner sets challenges and the note says "acknowledge it, without adding to it or judging it" instead of "answer one detail"), `level` (1-5) and `objective` (one sentence; the coach scores 1-5 against it); optional `rubric` (five score anchors, 1 to 5, the coach scores against instead of its general scale; adapted from [coaching-criteria.md](coaching-criteria.md)), `family` (drills with the same family are the levels of one drill: one card in Skillz Drillz, a button per level on the drill's page, the coach's last advice picks the level the card opens) and `step` (the level button's label); `reps = true` for a drill of separate one-line scenes that each start with a partner opener (Partner Starts): the coach rates each reply right or not, and the score shown is the count ("4 of 5 right"), as for secret card drills, which are rated per card without it. `prompt_response` drills need `partner_starts = true`. Every drill is listed in Skillz Drillz, not with the games. |

Moves without `lines` take turns in file order (Gift Exchange: receive, give, receive...). Moves
with `lines` are phases (Status Swap: hold, shift, flip). A game with no moves uses
`prompts/partner-turn-reminder.md` (react to the user, then add one thing). Host cues are added to
the note automatically: "just called a new emotion: panic" once, then "still panic".

## How code keeps the partner on the rules

- **Counting and remembering are code's job.** The alphabet letter comes from the line's
  position, the phase from the partner's line number, the story so far from the transcript.
  Placeholders in `say` are filled in each turn: `{letter}`, `{story}`, `{added}` (your last line
  without the game's opening words, so I Know's partner builds on exactly your detail) and
  `{clue}`, and an ingredient category such as `{location}`, `{relationship}`, `{activity}` or
  `{feeling}`: a random one from `data/scene-ingredients.json`, picked fresh for every note. The
  partner-starts Who, Where and What drills use them for each new opener, so Gemma never falls back
  on the same safe line ("heavier than it looks") or the character's backstory; each draws only on
  categories the drill does not practise.
- **One idea per line.** Every note ends with "Say one idea, in one short sentence." (not in
  one-word games). Claude Haiku wrote 30-45 word lines with two ideas when only the rulebook
  mentioned length. It is an instruction, not a cut: the model judges what one idea is.
- **Scene structure is code's job too.** A small model does not restart a scene or notice that
  it is over: `cue_restarts` and `end_on_last_line` do it.
- **A checked line is written in full and checked before it is spoken.** If it breaks the check
  the model gets one more try, with the reason added to the note; if that also fails, code repairs
  it where it can (adds the opening words, cuts to one word, removes brackets) and otherwise uses it
  as it is. Checked games cost about 0.3-0.5 s more before the partner speaks; unchecked games
  stream sentence by sentence as before.
- **Your lines are checked leniently,** because they come through speech recognition: a question
  counts if it ends with "?" or starts like one (who, what, is, do, can...).
- **The local model sees only the last 12 lines**, so a line late in the scene is as easy as an early one. A Claude brain sees the whole scene (lean mode), so it can call back to earlier details.

## Writing a move

1. **Say what to do, not what to avoid.** "Make one new statement as plain fact", not "Don't
   agree". A negative names the very thing you don't want.
2. **No quoted example phrases.** The model repeats them word for word, every time. Describe the
   kind of thing instead ("how heavy it is, how big").
3. **One or two sentences.** If it needs a paragraph, it is two moves (split by `lines`) or part
   of the `goal`.
4. **No labels, counts or stage names** ("round 3", "phase two"): the model may say them.
5. **If code can check it, add a `check`;** if code can compute it, use a placeholder rather than
   asking the model to work it out.
6. **One place per rule.** A rule in `say` doesn't also go in `goal`.

## Checking a change

```bash
cargo run --release -- drill questions-only            # one game, 20 partner lines
cargo run --release -- drill                           # every game
cargo run --release -- drill i-know --placement system # try a different note placement
```

A simulated player (the same local model, told how to play) plays the game; every 4th player line
from the 3rd is one of the game's `[drill] breaks`. The report shows checks right first time
(overall, lines 1-5 and lines 15+, so drift shows), what a retry or repair rescued, player breaks
caught, and contamination flags: no direction, stage direction, rule words, repeats itself (same
opening as an earlier line), backstory (backstory words in the line), long. Read the transcript in
`~/AI/AppData/improv-coach/drills/` too: checks cover a line's form, not whether its content
follows the move.

## Measured (Gemma 4 26B-A4B, 2026-10-19)

- Form checks hold: questions, letters, statements, opening words and one-word lines were right
  first time on nearly every drilled line, and every scripted player break was caught.
- Quoting your detail (`{added}`) made I Know's partner build on it nearly every line, where
  "build on the detail the user just added" alone dropped it about half the time.
- Easiest for the model: games with a role it knows (interviewer, questioner), a rule about the
  line's form, and lines that only answer the last one. Hardest: miming (Gift Exchange), scene
  structure (One Thing Changes) and endings (First Line, Last Line), hence `clues`,
  `cue_restarts` and `end_on_last_line`.
- Tried and rejected: JSON "boxes" for every reply (no leaks, but more copying, long directions,
  +1 s); a much shorter system prompt (the partner started writing its own bracketed notes); a
  shortened rulebook alone (no measurable difference). Two sentences in the system prompt keep
  the round-bracket notes from being copied: "keep it to yourself: it is never part of the
  scene" and "spoken words only: no narration, asterisks...".
- Still open: the partner reuses the shape of its own earlier lines (e.g. "Yes, and we can..."),
  and lines in cue games run long.

## Measured with Claude Haiku 5.5 as the partner (2026-10-19)

- Live: 0.6-0.9 s to the first word; 1.2-2.5 s from the end of your speech to the partner's voice.
  About $0.003 a scene.
- Lines are the weak spot: about 33 words on average with "one short sentence of about ten
  words", about 22 with "Reply in one breath: one short sentence, twelve words at most." in the
  note and a matching line in the system prompt. Sonnet and Opus obey length far better (about 14
  and 11 words).
- Blind test, 6 points from real scenes, 7 versions each: Opus 16 points, Haiku 9, Sonnet 8,
  local Gemma 3. The "what makes it funny" section: 18 points with, 18 without.
- Lean mode keeps Haiku on the game without line-number moves, but a game with a role that
  alternates (Gift Exchange) still depends on the model reading whose turn it is; read a trace if
  it goes wrong.
