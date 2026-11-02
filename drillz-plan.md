# Skillz Drillz — Revised Implementation Instructions

> **Status (2026-10-30):** first release built, not yet voice-tested. Done: `[skill]` table in
> game TOML, prompt_response mode, the Skillz Drillz tab, the coach's drill assessment, and four
> level-1 drills: `who-are-we`, `where-are-we`, `what-are-we-doing` (separate drills, replacing
> item 1 "Three Things in Three Lines" at the user's request) and `first-second-third-idea`.
> Next: voice test (see Testing), then "After the first release" in order. See README "Status".

Build Skillz Drillz as a new tab in the existing improv-coach application.

## Architecture constraints

The application is Rust (axum + tokio), plain HTML/JavaScript, TOML-defined games and JSON-file persistence.

Do not introduce:
- A separate exercise engine.
- A database.
- New model servers.
- New voice services.
- A second coaching system.

Reuse the existing shared game engine, local Gemma partner, voice pipeline, Claude Code coach and JSON persistence.

## Required design

There are two exercise modes:

1. `scene`: Gemma plays a scene partner.
2. `prompt_response`: Gemma gives the user a spoken challenge and waits for their response.

Both use the existing turn pipeline. The distinction controls presentation and coaching, not a separate model architecture.

Add minimal optional training metadata to TOML so the Skillz Drillz tab can identify:
- Target skill.
- Interaction mode.
- Difficulty level.
- Learning objective.

Do not change the existing TOML schema unnecessarily. Check whether existing metadata or game categorisation can already provide these fields.

## First release

Implement:

1. Three Things in Three Lines, reusing the existing game.
2. First, Second, Third Idea, as a new prompt-response TOML game.
3. Skillz Drillz tab.
4. Drill-specific Claude coach assessment.
5. JSON persistence of drill metadata and assessment.

The tab should allow starting either exercise and reviewing its feedback.

## Coach extension

Extend the existing post-scene Claude coach.

For a drill, return:
- Target skill.
- Score from 1–5.
- Exact transcript evidence.
- One missed opportunity, quoting the relevant user line.
- One actionable recommendation.
- Next difficulty: increase, repeat or decrease.

Preserve the existing coach report fields and normal game coaching.

Scores must be based on the exercise objective, not general entertainment or humour.

## Partner instructions

Keep Gemma's per-turn notes short.

Always use the existing quoted-last-line mechanism.

Do not give Gemma responsibility for judging the user's performance.

In prompt-response mode, Gemma must:
- Give one clear stimulus.
- Ask the user to perform the task.
- Never supply the user's answer.
- Ask for the next response when the exercise requires multiple rounds.

Avoid examples in per-turn instructions because Gemma tends to copy them.

## After the first release

Implement the remaining exercises in this order:

1. Make It More Specific.
2. Yes And — Make It Useful.
3. Heighten the Pattern.
4. Don't Lose the Thread.
5. Three-Line to Full Scene.

Prefer existing TOML functionality. Only introduce a new runtime mechanic if an exercise demonstrably cannot be expressed using existing fields.

## Testing

Test the actual voice experience, not just TOML parsing.

For each drill:
- Verify the correct number of turns.
- Verify the AI prompts rather than doing the exercise.
- Inspect the actual per-turn notes.
- Check whether the user gets sufficient opportunities to practise.
- Check Claude's assessment against the actual transcript.
- Verify the scene JSON and text trace are preserved.

Use the existing partner drill, replay and review tools where appropriate.

Do not implement all seven exercises before testing the first two.

First inspect the repository and report the files and minimal changes required. Then implement the first release.