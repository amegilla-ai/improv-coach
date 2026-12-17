# Status (2026-11-03)

Working: 39 games and drills (20 games, 19 drill levels), the host announcement, fresh suggestions
built from random ingredients, barge-in, mid-line pauses, cues, characters (including creating
your own), transcripts, latency metrics, session history with a full text trace per scene,
heart/skull ratings, the coach, the judge, and the Play page: Skillz Drillz cards first (one per
drill, its levels on the drill's page), the longer games below, each card with a one-line
`summary` and a neon graffiti image of mythical creatures. Listen only works in every game. 80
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
  (relationship + place).
- Second suggestion audit, against each exercise's point (2026-11-04): a suggestion must not
  give away or do the player's job for what the game practises. Who Are We? level 3 (was
  Character Intro, place + feeling) is now about the relationship, from a two-person situation;
  the partner-starts openers treat their picks as a starting point and drop anything that gives
  the skill away; Three-Line Scene never starts from a place; the Weirdos draw one pick; Alphabet
  Scene and Questions Only have plain examples (the rule is the challenge); Gift Exchange starts
  from a relationship; Good, Bad, Weird Advice builds its later questions from random problems
  instead of a fixed list; problems and topics grew to about 300 each.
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
   Line Each; Who Are We? You Start; and, after the 2026-11-04 suggestion
   audit, Who / Where / What Partner Starts, Three-Line Scene, the Weirdos, Alphabet Scene,
   Questions Only, Gift Exchange and Good, Bad, Weird Advice.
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
  open recordings (see README "Characters"). Not yet heard by ear in a scene. The clones copy
  the speaker's age as well as the accent: VCTK speakers are 18-29, so Tom, Jess and Maya sound
  young, and an older character needs an older speaker.
- Some card images miss a detail of their prompt (Yes/No Story has two thumbs up; Good, Bad, Weird
  Advice has no googly eyes). Redo with a new seed and rerun scripts/game_images.py.
- Echo with the HDMI monitor speakers is untested (scenes so far used earbuds). Keep "Let me
  interrupt the partner" off on speakers until it has been tried.
- `pkill -f "improv-coach ..."` matches its own shell and kills it; stop processes with
  `pgrep -x improv-coach`. After `scripts/services.sh down`, check with `pgrep` that
  llama-server and whisper-server are really gone.
