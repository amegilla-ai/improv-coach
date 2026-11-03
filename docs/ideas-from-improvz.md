# Game ideas from improvz

improvz was the earlier, Python version of this app (text first, voice optional; archived on
GitHub 2026-11-02 as `amegilla-ai/improvz`). Its code and game files are not ported: these are the
ideas worth rebuilding fresh, as game files written the way [game-rules.md](game-rules.md) says.
The games it shared with this app (Alphabet, First Line/Last Line, Questions Only, Yes And, Genre
Switch, Status Swap, Open Scene) are already here. Its coaching criteria are in
[coaching-criteria.md](coaching-criteria.md).

Built so far (2026-11-03): Heightening Game and Reincorporation Drill (level 1 of Heighten the
Pattern and Don't Lose the Thread), One Line Each (Don't Lose the Thread level 2), Character Intro
(Who Are We? level 3) and Yes, Let's.

## Best fits for the drill plan

| Idea | What you do | How it could be built here | Fills |
|---|---|---|---|
| Heightening Game (UCB) | Lines 1-2 set up a normal scene; 3-4 find one unusual thing; 5-8 heighten it with "if this is true, what else is true?"; 9-10 land it at its most extreme | Partner moves by line (`lines` phases), like Status Swap | Heighten the Pattern |
| Reincorporation Drill | Lines 1-3 establish two named things (an object, a person, a phrase); later lines call back and use them; the last line closes on one of them | Phased moves; the partner's callback lines quote earlier details code picks from the transcript | Don't Lose the Thread |
| One Line Each | Every line is exactly one sentence and picks up a specific detail from the last; the last lines reincorporate the opening | A one-sentence player check (new) plus `{added}`; end phase like the above | Don't Lose the Thread |
| Object Justification | An everyday object (1-2), an unusual second use (3-5), heighten that one use (6-8), close on its consequence (9-10) | Phased moves; the object from the `ingredients` | Heighten the Pattern / Specificity |
| Character Intro | In your first two lines, imply your job, age or relationship status without stating it, then hold one strong emotion | A level for Who Are We? (character, not relationship) | Scene initiation |

## Scene games

| Idea | What you do | How it could be built here |
|---|---|---|
| Emotional Quadrants | The same scene in two emotions, switching between them: first emotion, second, first, second | Phases by line; the pair picked by code (two `feeling` ingredients); or two-emotion cues |
| Emotional Scene | Both of you carry a strong, different emotion from the first line, never named, while doing a small task after something just happened | `goal` + a partner emotion picked by code; the setup from ingredients (activity, place) |
| Environment Build | Three new physical details in the first three lines, then every line uses one already there; you never leave the place | Close to Scene Painting, but as a scene; phases by line |
| Columns | Before each of your lines the screen shows a random word you must work into it naturally; the partner treats it as ordinary | Like a secret card per line (a word list), shown to you only; coach checks each word landed |
| Yes, Let's | Every line starts "Let's..." or "Yes, let's", accepts the last offer as done and adds the next step of an activity | `starts_with` on both sides (one phrase each, or a new either-of check); the activity from `ingredients`. Also on Chris Mead's list. |

## Story and solo

| Idea | What you do | How it could be built here |
|---|---|---|
| Conducted Story | One shared story, a sentence each, in one genre; a named hero with a want by line 2; heading to a decision by line 10; closed by line 12 | Phases by line, like Yes/No Story's opener; `max_lines = 12` |
| Complaints Department | A complaint letter to a real company written a word each, then the company's reply | Word at a Time with the letter so far (`{story}`) and a sign-off rule; one-word checks exist |
| Monologue Warmup | A one-minute solo monologue as a character, with a clear point of view | Needs the partner to stay silent and a longer end-of-turn pause; the coach scores it |
| What Are You Doing? | Name an activity you are not doing; your partner then does it, and so on | Voice-only version of a mime game; partly covered by What Are We Doing? |
