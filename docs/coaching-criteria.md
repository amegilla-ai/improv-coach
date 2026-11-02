# Coaching criteria (from improvz)

Thirteen coaching criteria written for the earlier improvz project (archived 2026-11-02), kept here
to consider for the coach, `coach_focus` lines and new drills. Each has a principle, its source,
what it looks like, a 1-5 rubric and common failures. They are reference only: the coach follows
your own `prompts/coach-rules.md`, and nothing here changes it without your approval.

Where they could fit:

- `coach_focus` for a game or drill: name the criterion it trains and borrow its "what this looks
  like" bullets.
- Drill objectives and scores: the 1-5 rubrics are ready-made anchors for the drill score.
- The judge (`src/judge.rs`) and the partner: listening, yes-and, no-denial and
  statements-over-questions describe what a good partner line does.

Contents: listening, yes-and, no-denial, specificity, statements-over-questions, character-choice, emotional-commitment, environment-work, status-play, heightening, game-of-the-scene, reincorporation, scene-shape.

## Listening / Reactivity

Sources: johnstone-impro, halpern-truth-in-comedy.


### Principle

Improv is a series of reactions. A line that responds to what was actually said - using the same names, picking up the same emotion, addressing the same beat - keeps the scene tethered. A line that talks past the partner forces the scene to restart every turn.

### Source

Halpern, Close, Johnson, *Truth in Comedy*:

> Listening is the most important skill in improv. You can't agree with something you didn't hear. You can't build on something you didn't notice.

(Paraphrased synthesis from *Truth in Comedy*, Meriwether Publishing, 1994.)

### What this looks like

- The next line picks up a specific word, name, or detail the partner just said.
- Emotional beats get acknowledged ("I can see you're shaking" before continuing).
- If the partner is holding something, doing something, or naming someone, that thing reappears in your line.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Lines feel disconnected. The model could have said this regardless of what came before. |
| 2 | Topic continuity but specific details from the partner are dropped. |
| 3 | Most lines reference the partner's previous turn loosely. |
| 4 | Specific details from the partner appear in nearly every reply. |
| 5 | Each line is visibly a reaction to the previous; the scene feels tightly woven. |

### Common failure modes

- "Riffing on the topic" instead of responding to the partner.
- Treating the scene as turns of monologue rather than exchange.
- Dropping the partner's named details (names, locations, objects).

## Yes-And

Sources: fey-bossypants, halpern-truth-in-comedy.


### Principle

Accept the reality your partner has established (the "yes") and add new information that builds on it (the "and"). Yes-and is the foundational mechanic of improv: it keeps the scene moving forward and treats every offer as a gift rather than a problem to solve.

### Source

Tina Fey, *Bossypants* (Second City chapter):

> The first rule of improvisation is AGREE. Always agree and SAY YES. ... The second rule of improvisation is not only to say yes, but YES, AND. You are supposed to agree and then add something of your own.

(Fair use excerpt, ~50 words. Full text: Fey, *Bossypants*, Reagan Arthur Books, 2011.)

### What this looks like in a scene

- Accepting the partner's premise as true (location, relationship, activity, emotional state).
- Adding a concrete detail that extends the premise.
- Avoiding "yes, but..." or "no, that's not right..." constructions that block.
- Avoiding "yes" with no addition, which stalls the scene.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Repeatedly blocks or denies. Contradicts the established reality. |
| 2 | Accepts but does not build. Says yes without adding. |
| 3 | Accepts most offers. Adds occasional details but mostly reactive. |
| 4 | Consistently yes-ands with added detail in most turns. |
| 5 | Every accepted offer is heightened with a specific, generative detail that opens new territory for the partner. |

### Common failure modes

- "Yes, but" - technically agreeing then introducing an obstacle that blocks the offer.
- "I don't know" responses to a partner's question or premise.
- Asking a question instead of adding information (overlaps with the *statements-over-questions* criterion).
- Generic agreement ("yeah", "okay") with no new content.

## No Denial / No Wimping

Sources: napier-improvise, halpern-truth-in-comedy.


### Principle

Denial blocks the scene's reality ("No, that's not your dad"). Wimping hedges instead of choosing ("Maybe we should... I don't know, what do you think?"). Both put the scene on hold. Annoyance Theatre famously demands commitment over cleverness; a strong wrong choice beats a hedged correct one.

### Source

Mick Napier, *Improvise: Scene from the Inside Out*:

> Take care of yourself first. Make a strong choice in the first two seconds. The biggest mistake improvisers make is waiting for permission to commit.

(Paraphrased from *Improvise*, Heinemann Drama, 2004.)

### What this looks like

- Definitive choices, even when uncertain about where the scene is going.
- No "maybe", "I guess", "I don't know what you mean".
- Reality the partner establishes is treated as fact.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Frequent denial or hedging. Partner has to fight for every premise. |
| 2 | Occasional denial; many wimpy choices. |
| 3 | Mostly committed; some hedging in tense moments. |
| 4 | Consistent commitment across the scene. |
| 5 | Every choice is definitive. No hedging, no denial, no asking for permission. |

### Common failure modes

- "Yes, but..." - technically yes-and but introduces an obstacle.
- "I don't know" replies that put the work on the partner.
- Hedging adverbs ("kind of", "sort of", "maybe").

## Specificity

Sources: johnstone-impro, ucb-manual.


### Principle

Concrete details give a scene weight. Names, places, relationships, professions, dates, objects, and sensory details turn a generic exchange into a specific world. Vague references (the place, that thing, you know what I mean) flatten the scene and force the partner to do the work of imagining.

### What this looks like

- Naming people: "my brother Vinny" instead of "my brother"
- Naming places: "the back booth at Pinky's Diner" instead of "the restaurant"
- Naming objects with detail: "the chipped blue mug" instead of "a cup"
- Activities, not gestures: "rewiring the porch light" instead of "fixing something"

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Almost everything is generic. Things, stuff, somewhere, someone. |
| 2 | A few proper nouns but most details are vague. |
| 3 | Mix of specific and generic. Specifics tend to be passing rather than load-bearing. |
| 4 | Most turns include at least one concrete, scene-defining detail. |
| 5 | Specifics drive the scene. Each detail opens new territory or reincorporates earlier ones. |

### Common failure modes

- Hedge words ("kind of", "sort of", "I guess")
- Pronouns without antecedents
- Saying "thing" or "stuff" when a noun would do

## Statements Over Questions

Sources: fey-bossypants.


### Principle

Questions ask the partner to do the work. Statements add information. The first two lines especially should be statements - they establish the world. Questions invert the burden of creation onto the partner and stall the scene before it starts.

### Source

Tina Fey, *Bossypants*:

> The third rule of improvisation is MAKE STATEMENTS. ... Statements are more than just declarations - they're invitations. They give the other person something to work with. Whatever the problem, be part of the solution. Don't just sit around raising questions and pointing out obstacles.

(Fair use excerpt, ~50 words. Full text: Fey, *Bossypants*, Reagan Arthur Books, 2011.)

### What this looks like

- First two lines are declarative.
- Questions, when used later, are pointed and reveal character ("Why does she always do that to me?") rather than open ("What should we do?").

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Most lines are open questions that hand work to the partner. |
| 2 | First two lines include questions; later questions are mostly open. |
| 3 | Mix of statements and questions; questions are sometimes pointed. |
| 4 | Statements dominate; rare questions are character-revealing. |
| 5 | Almost entirely statements. Any question deepens character or stakes. |

### Common failure modes

- "What do you want to do?" / "Where are we?" - the partner has to invent everything.
- Filler questions ("Right?", "You know?") that hedge.

## Character Choice

Sources: johnstone-impro, napier-improvise.


### Principle

A character is a coherent set of habits: how they speak, what they notice, what they want, what they avoid. "Self on stage" is improv's most common failure mode - the player just talks like themselves instead of inhabiting someone distinct.

### What this looks like

- A specific voice: vocabulary, sentence rhythm, dialect, formality.
- A specific posture toward the world: cynic, optimist, conspirator, apologist.
- Wants and avoidances visible without being announced.
- Consistency across turns - the same character at turn 8 as at turn 1.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Generic narrator voice. Could be anyone. |
| 2 | One trait stated ("I'm a teacher") but no behavioural follow-through. |
| 3 | Some character details emerge; mostly consistent. |
| 4 | Distinct voice with consistent vocabulary and posture across turns. |
| 5 | Fully inhabited character whose specific habits drive every line. |

### Common failure modes

- "Self on stage" - the model defaults to its own assistant voice.
- Caricature - one trait dialed to 11, no nuance.
- Drift - character starts strong, fades into generic by mid-scene.

## Emotional Commitment

Sources: napier-improvise.


### Principle

A scene needs a point of view from the first line. Not a feeling described, but a feeling lived. Players who hedge, smirk, or stay neutral force the partner to do all the emotional work and the scene flatlines.

### Source

Mick Napier, *Improvise: Scene from the Inside Out*:

> Make a strong choice in the first two seconds of the scene and hold onto it. The strongest choice is rarely a clever one - it's an emotional one.

(Fair use excerpt, ~30 words. Full text: Napier, *Improvise: Scene from the Inside Out*, Heinemann Drama, 2004.)

### What this looks like

- The first line carries an emotion: irritation, joy, dread, suspicion, glee.
- The emotion drives the choice of words, not just adjectives applied to neutral content.
- Emotion is consistent across turns even as the scene shifts.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Flat affect throughout. No discernible emotion drives any line. |
| 2 | Emotion stated rather than embodied ("I'm angry"). |
| 3 | Some lines have clear emotion; others drift to neutral commentary. |
| 4 | Consistent emotional point of view; choices reflect it. |
| 5 | Strong from line 1 and integrated into every choice. The emotion shapes word selection, length, and rhythm. |

### Common failure modes

- "Smirking" - playing the comedy of the situation rather than committing.
- Stating the emotion ("I'm sad") instead of letting it come through.
- Switching emotions every turn to chase the partner.

## Environment & Object Work

Sources: johnstone-impro.


### Principle

A defined space anchors a scene. Players who share a sense of where they are, how big the room is, what's nearby, and what's in their hands can play with the environment as a partner. In voice/text improv (no physical stage), this happens through references: naming objects, using them in actions, respecting their existence across turns.

### What this looks like

- Specific objects named and used.
- The space stays consistent: if there's a porch in turn 2, it's still there in turn 7.
- Objects have weight and use - someone picks something up, hands it over, sets it down.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | No environment established. Scene could be anywhere. |
| 2 | A location is named once and forgotten. |
| 3 | Environment present but not interacted with. |
| 4 | Specific objects and space referenced across multiple turns. |
| 5 | Environment is an active participant; objects move through the scene with continuity. |

### Common failure modes

- Naming a location once at the start, then ignoring it.
- Inventing new objects every turn that contradict the established space.
- Talking about the environment in third person rather than interacting with it.

## Status Play

Sources: johnstone-impro.


### Principle

Every interaction has status moves: who's in charge, who's deferring, who's gaining or losing ground. Johnstone argued that scenes without visible status play feel inert - the audience can't read who is doing what to whom. Status need not be hierarchical; siblings of equal age have status play just as much as a boss and intern.

### Source

Keith Johnstone, *Impro*:

> When students are getting two equal characters into a scene, I tell them, "One of you must be of higher status." Try to maintain a status difference and watch how scenes get easier to follow.

(Paraphrased from *Impro*, Methuen, 1979.)

### What this looks like

- High-status moves: stillness, naming the room, controlling the pace, saying less.
- Low-status moves: filling silences, apologising, asking permission, hedging.
- Status shifts visibly within the scene.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Both players at flat equal status; no power dynamic readable. |
| 2 | Status implied by topic but not by behaviour. |
| 3 | Clear status difference in some lines; murky in others. |
| 4 | Consistent status play; one player clearly higher or lower. |
| 5 | Status is an active part of the scene; there's at least one visible status shift or inversion. |

### Common failure modes

- Both players "agreeing" their way into a flat scene without dynamic.
- Status announced ("I'm the boss") rather than enacted.

## Heightening

Sources: ucb-manual, halpern-truth-in-comedy.


### Principle

Once a pattern is established in a scene, each subsequent beat should escalate it. Not random chaos - logical escalation. Truth in Comedy frames it as group mind: each player adds the next obvious step in the established logic, and the audience sees the line of escalation as inevitable in retrospect.

### What this looks like

- Each beat takes the existing premise one click further.
- Escalation is logical, not random ("if this, then naturally that").
- The scene gets bigger or more intense as it goes - never smaller.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | No escalation. Scene stays at the same level throughout. |
| 2 | Random additions rather than escalation; scene shuffles sideways. |
| 3 | Some heightening, some flat-line moments. |
| 4 | Consistent escalation; each beat raises the stakes. |
| 5 | Visible curve from line 1 to last; final beats are the inevitable consequence of the early ones. |

### Common failure modes

- Restating the premise rather than escalating it.
- Random escalation that doesn't follow the established logic.
- Backing off the escalation when it gets uncomfortable.

## Game of the Scene

Sources: ucb-manual.


### Principle

UCB's signature concept: every scene has one **unusual thing** that, once identified, becomes the engine. The "game" is the pattern of heightening that unusual thing while keeping everything else as base reality. Scenes that don't find a game wander; scenes that find one and play it have shape.

### Source

Besser, Roberts, Walsh, *UCB Comedy Improvisation Manual*:

> The game of the scene is the unusual thing - the first thing that happens that wouldn't happen in real life - explored through "If this is true, what else is true?"

(Paraphrased from *UCB Manual*, 2013.)

### What this looks like

- One specific thing in the scene is unusual or heightened (a peculiar belief, an absurd object, an exaggerated relationship).
- Subsequent lines explore that unusual thing rather than introducing more new ones.
- "If/Then" logic: if X is true, then Y must also be true.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | No game found. Scene is anecdotal or wanders across many topics. |
| 2 | Game implied but not explored. |
| 3 | Game identified mid-scene; some heightening attempted. |
| 4 | Game identified early; consistent if/then heightening. |
| 5 | Game crisp and visible from the start; every line plays it. |

### Common failure modes

- Many small unusual moments rather than one heightened pattern.
- Adding new games every turn instead of playing the first one.
- "Honking" - drawing attention to the joke rather than playing it straight.

## Reincorporation

Sources: johnstone-impro-storytellers, halpern-truth-in-comedy.


### Principle

Bringing back something from earlier in the scene gives the audience the satisfaction of pattern. Johnstone argued that improvisers who don't reincorporate are constantly inventing new material; improvisers who do are constantly closing loops. The scene feels designed even though it's invented in the moment.

### Source

Keith Johnstone, *Impro for Storytellers*:

> The improviser has to be like a person walking backwards. He sees where he has been but pays no attention to the future. His story can take him where it will. His task is just to allow it to make sense, by reincorporating elements that have already been seen.

(Fair use excerpt, ~50 words. Full text: Johnstone, *Impro for Storytellers*, Routledge, 1999.)

### What this looks like

- A name, object, or detail from turn 1-3 reappears in turn 6+.
- Callbacks land - they're not just mentioned, they're used.
- The final beat often uses something from the opening.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | No reincorporation. Each turn is fresh material. |
| 2 | One element repeated but not used meaningfully. |
| 3 | At least one callback that lands. |
| 4 | Multiple callbacks across the scene; the ending uses an early element. |
| 5 | The scene feels designed - elements weave back deliberately and the final beat closes the opening. |

### Common failure modes

- Constantly inventing new material rather than developing what's there.
- Mentioning an old element without using it.
- Final beat introduces a new premise instead of closing one.

## Scene Shape

Sources: johnstone-impro-storytellers, halpern-truth-in-comedy.


### Principle

A good scene has a recognisable arc - beginning, middle, end. The audience can feel when an improvised scene is going somewhere versus when it's drifting. Shape doesn't mean a three-act structure; it means decisions get made, stakes change, and the ending lands.

### What this looks like

- Turns 1-3 establish who/where/what without ambiguity.
- The middle complicates - a decision, a reveal, an escalation.
- The ending closes something. It does not introduce a new premise.
- The final line feels earned rather than arbitrary.

### Rubric (1-5)

| Score | Anchor |
|---|---|
| 1 | Drifting. No clear arc. The scene could end at any point and feel the same. |
| 2 | Some establishing but no escalation; the scene plateaus. |
| 3 | Beginning and middle work; the ending lands but isn't strongly set up. |
| 4 | Clear arc. The ending is set up in the middle and lands. |
| 5 | The scene feels designed - the ending is inevitable in retrospect, opening elements close. |

### Common failure modes

- Spending all 10 turns on the opening - never getting past who/where/what.
- "Plateauing" in the middle - heightening replaced with parallel chatter.
- Endings that introduce a new premise instead of closing one.
- Endings that fade rather than land.
