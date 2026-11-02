#!/usr/bin/env bash
# Write everything that decides how the games play into one Markdown file, to ask another model
# for feedback:   scripts/export_games.sh [output.md]
# Default output: ~/AI/AppData/improv-coach/exports/games-for-review-<date>.md
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=${1:-$HOME/AI/AppData/improv-coach/exports/games-for-review-$(date +%Y-%m-%d).md}
SESSIONS="$HOME/AI/AppData/improv-coach/sessions"
mkdir -p "$(dirname "$OUT")"

section() {   # section <title> <fence language> <file...>
  local title=$1 lang=$2; shift 2
  for f in "$@"; do
    printf '\n### %s: `%s`\n\n```%s\n' "$title" "$f" "$lang"
    cat "$f"
    printf '```\n'
  done
}

{
cat <<'EOF'
# improv-coach: the games, for review

improv-coach is a voice app for practising short-form improv games out loud. The human player
speaks; speech recognition turns it into text; a local LLM (Gemma 4 26B-A4B, a mixture-of-experts
model with about 4B active parameters, served by llama.cpp, thinking off) writes the partner's
reply; text-to-speech says it. After the scene a coach (a separate model) gives notes.

How a partner line is made:
1. A system prompt, built once per scene (`partner_system_prompt` below): the game's name and
   the audience suggestion, the player's own partner rules, a "what makes it funny" list, the
   game's `goal`, the partner character, and the format rules.
2. The last 12 lines of the scene as alternating user/assistant messages.
3. A short per-turn note in round brackets, appended to the player's latest line (`note` below),
   built from the game's `[[move]]` for that line, plus code-filled details (alphabet letter,
   host cue, length reminder).
4. Code checks the reply where a game has a checkable form (a question, a letter, a word), and
   retries once if it fails.

Games are data (TOML); `docs/game-rules.md` below explains the fields. The partner rules and the
coach rules are the player's own wording.

What I'd like feedback on:
- Is each game's mechanic set up correctly, as the game is really played?
- Will these goals and per-turn notes get good, responsive improv from a small local model?
  The main complaint: the partner sometimes says something unrelated to the player's line.
- Which games suit a small local model, and which should be cut?
- Anything in the rules, characters or prompts that works against the games.

EOF

printf '\n## 1. How the prompt is built (Rust)\n\n```rust\n'
sed -n '/^pub fn partner_system_prompt/,/^}/p' src/games.rs
printf '\n'
sed -n '/^const ONE_IDEA/p' src/rules.rs
printf '\n'
sed -n '/^pub fn note(/,/^}/p' src/rules.rs
printf '```\n'

printf '\n## 2. Prompts (the player'"'"'s rules)\n'
section "Prompt" markdown prompts/partner-rules.md prompts/partner-funny.md \
  prompts/partner-turn-reminder.md prompts/coach-rules.md

printf '\n## 3. How games are written\n'
section "Doc" markdown docs/game-rules.md docs/improv-principles.md

printf '\n## 4. The games\n'
section "Game" toml games/*.toml

printf '\n## 5. The partner characters\n'
section "Character" toml characters/*.toml

printf '\n## 6. Recent scenes, as played (newest first)\n'
printf '\nWhat the partner was actually sent and said, from the scene traces.\n'
for f in $(ls -t "$SESSIONS"/*.json 2>/dev/null | grep -v ratings.json | head -5); do
  python3 -I - "$f" <<'PY'
import json, pathlib, sys
path = pathlib.Path(sys.argv[1])
s = json.loads(path.read_text())
print(f"\n### {s['game_name']}: {s['suggestion']}")
print(f"\nBrain: {s.get('brain') or 'local'}, character: {(s.get('partner') or {}).get('character') or 'game default'}\n")
for l in s["transcript"]:
    who = {"player": "Player", "partner": "Partner", "host": "Host"}[l["speaker"]]
    print(f"- **{who}:** {l['text']}")
trace = path.with_suffix(".trace.jsonl")
if trace.exists():
    notes = [e for e in map(json.loads, trace.read_text().splitlines()) if "note" in e]
    if notes:
        print("\nPer-turn notes the partner got:\n")
        for e in notes:
            print(f"- turn {e.get('turn')}: {e['note']}")
PY
done

latest=$(ls -t "$SESSIONS"/*.trace.jsonl 2>/dev/null | head -1 || true)
if [[ -n "$latest" ]]; then
  printf '\n## 7. A complete system prompt, as sent (latest scene)\n\n```text\n'
  python3 -I -c 'import json,sys; print(json.loads(open(sys.argv[1]).readline()).get("system_prompt",""))' "$latest"
  printf '```\n'
fi
} > "$OUT"

echo "wrote $OUT ($(wc -c < "$OUT") bytes, about $(( $(wc -w < "$OUT") * 4 / 3 )) tokens)"
