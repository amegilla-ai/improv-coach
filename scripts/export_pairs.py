#!/usr/bin/env python3
"""Turn the labelled scenes (scripts/label_scenes.py) into chat training pairs for Axolotl.

Standard library only:   python3 -I scripts/export_pairs.py [--min-turns 4] [--funny-only]

Each two-person scene gives two conversations: once with performer A as the partner (the
"assistant") and B as the user, and once the other way round. The system prompt is the one the app
gives its partner (the rulebook, the "what makes it funny" section and the Open Scene goal, with
the scene's setting as the suggestion), and a scene the partner opens starts with the same
"(Begin the scene.)" user turn the app sends. Training should compute loss on the assistant turns
only. Long scenes are cut into windows of at most WINDOW turns.

Format: Axolotl's Gemma 4 example reads {"conversations": [{"from": ..., "value": ...}]} with
type chat_template (see README "Training data"). Output, in ~/AI/AppData/improv-coach/training/pairs/:
    improv-sft.jsonl        every conversation
    improv-sft-funny.jsonl  only conversations where the audience laughed after a partner turn
    improv-sft.meta.jsonl   one line per conversation (same order): source, scene, confidence, laughs
    improv-sft.preview.md   the same conversations written out to read (open it in an editor)
    improv-sft-funny.preview.md   the same, only the conversations the audience laughed at
"""
import argparse
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
TRAINING = pathlib.Path.home() / "AI/AppData/improv-coach/training"
WINDOW = 24  # turns per conversation


def system_prompt(setting):
    """What the app's partner is told (src/games.rs partner_system_prompt), for the Open Scene game."""
    rules = (ROOT / "prompts/partner-rules.md").read_text()
    funny = (ROOT / "prompts/partner-funny.md").read_text().strip()
    return (
        'You are an improv scene partner, playing the short-form game "Open Two-Person Scene" out loud '
        'with one human player ("the user").\n'
        f"Suggestion from the audience: {setting}\n\n"
        f"Partner rules:\n{rules}\n"
        f"What makes the scene funny, without trying to be funny:\n{funny}\n"
        "The game: A straight two-person scene from the suggestion. Help establish who you are to each "
        "other, where you are and what you want; once something unusual appears, heighten it.\n\n"
        "Reply with your character's spoken words only: no narration, asterisks, emojis or lists."
    )


def conversations(scene, partner, system):
    """Windows of the scene as [{'from','value'}...] with `partner` as the assistant."""
    msgs = []
    for t in scene["turns"]:
        role = "gpt" if t["speaker"] == partner else "human"
        if msgs and msgs[-1]["from"] == role:  # a labelling slip: keep the alternation
            msgs[-1]["value"] += " " + t["text"]
            msgs[-1]["laugh"] = t["laugh"]
        else:
            msgs.append({"from": role, "value": t["text"], "laugh": t["laugh"]})
    out = []
    for start in range(0, len(msgs), WINDOW):
        part = msgs[start:start + WINDOW]
        if part and part[0]["from"] == "gpt":
            part.insert(0, {"from": "human", "value": "(Begin the scene.)", "laugh": 0})
        while part and part[-1]["from"] == "human":  # end on the partner's line
            part.pop()
        if sum(1 for m in part if m["from"] == "gpt") >= 2:
            out.append(part)
    convs = [[{"from": "system", "value": system}] + [{"from": m["from"], "value": m["value"]} for m in part]
             for part in out]
    laughs = [sum(1 for m in part if m["from"] == "gpt" and m["laugh"]) for part in out]
    flags = [[bool(m["laugh"]) for m in part] for part in out]  # per message after the system prompt
    return convs, laughs, flags


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--min-turns", type=int, default=4, help="skip scenes shorter than this")
    ap.add_argument("--dir", default=str(TRAINING / "youtube"))
    ap.add_argument("--out", default=str(TRAINING / "pairs"))
    args = ap.parse_args()
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    n = funny = scenes = 0
    assistant_turns = 0
    with open(out / "improv-sft.jsonl", "w") as sft, open(out / "improv-sft-funny.jsonl", "w") as fun, \
            open(out / "improv-sft.meta.jsonl", "w") as meta, open(out / "improv-sft.preview.md", "w") as prev, \
            open(out / "improv-sft-funny.preview.md", "w") as fprev:
        intro = ("\n\nLines marked **PARTNER** are what the model learns to say; the other performer's lines are "
                 "context. **(laugh)** means the audience laughed after that line.\n")
        prev.write("# Improv training pairs (readable preview)" + intro)
        fprev.write("# Improv training pairs: only where the audience laughed after a partner line" + intro)
        for path in sorted(pathlib.Path(args.dir).glob("*.scenes.json")):
            doc = json.loads(path.read_text())
            for scene in doc["scenes"]:
                letters = {t["speaker"] for t in scene["turns"]}
                if not scene["two_person"] or len(letters) != 2 or len(scene["turns"]) < args.min_turns:
                    continue
                scenes += 1
                system = system_prompt(scene["setting"] or scene["summary"])
                for partner in sorted(letters):
                    convs, laughs, flags = conversations(scene, partner, system)
                    for conv, laugh, flag in zip(convs, laughs, flags):
                        line = json.dumps({"conversations": conv}, ensure_ascii=False)
                        sft.write(line + "\n")
                        if laugh:
                            fun.write(line + "\n")
                            funny += 1
                        text = (f"\n## {n + 1}. {doc['source']['title'][:70]}  \n"
                                f"{doc['source']['channel']} | scene {scene['id']} | partner {partner} | "
                                f"confidence {scene['confidence']} | {scene['summary']}\n\n")
                        for m, laughed in zip(conv[1:], flag):
                            who = "**PARTNER**" if m["from"] == "gpt" else "other"
                            text += f"- {who}: {m['value']}{' **(laugh)**' if laughed else ''}\n"
                        prev.write(text)
                        if laugh:
                            fprev.write(text)
                        meta.write(json.dumps({
                            "video": doc["source"]["id"], "channel": doc["source"]["channel"],
                            "title": doc["source"]["title"], "scene": scene["id"], "partner": partner,
                            "confidence": scene["confidence"], "partner_laughs": laugh}) + "\n")
                        n += 1
                        assistant_turns += sum(1 for m in conv if m["from"] == "gpt")
    print(f"{scenes} two-person scenes -> {n} conversations ({funny} with a laugh after a partner line), "
          f"{assistant_turns} partner lines to learn from\nwritten to {out}")


if __name__ == "__main__":
    main()
