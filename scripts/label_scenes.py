#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
"""Cut a transcribed improv show into scenes and label who speaks (personal training data).

Input: <training dir>/<id>.json (scripts/youtube_transcripts.py) and, if present, <id>.laughter.json
(scripts/laughter.py). Output: <id>.scenes.json, with each scene as speaker turns.

What it does:
1. Cleans the transcript: whisper loops on a line during laughter, so runs of the same line are
   collapsed to one; music-only lines are dropped.
2. Marks where the audience laughed (from the laughter windows) as {LAUGH} after the line before it.
3. Asks Claude, through the Claude Code CLI on your subscription (never the paid API), to find the
   real scenes and give each line a speaker letter. The model only returns line ranges and letters,
   never the text, so the words stay exactly as transcribed and the answer is short.
4. Builds turns from those letters (consecutive lines by one speaker are joined).

    uv run scripts/label_scenes.py ID [ID ...] [--model haiku|sonnet] [--chunk 350]
    (an id that starts with a dash needs `--` first)

Speakers are guesses from the words alone (the audio is not used): treat A/B as "performer 1 and 2
in this scene", with the model's own confidence rating, and check a sample by eye.
"""
import argparse
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

TRAINING = pathlib.Path.home() / "AI/AppData/improv-coach/training/youtube"
CLAUDE = pathlib.Path.home() / ".local/bin/claude"
LAUGH_THRESHOLD = 0.35  # same as scripts/laughter.py
LAUGH_LEAD_S = 3.0  # a laugh belongs to the last line ending within this long after it starts
MUSIC_ONLY = re.compile(r"^\W*(?:\[?music\]?|\(?music\)?|\W)*$", re.I)

SYSTEM = """You help prepare training data from automatic transcripts of improvised comedy shows.
The transcript has no speaker names, may merge or split what people say, and marks audience
laughter as {LAUGH} after the line that got it. Each line starts with its number.

Find the improvised SCENES: stretches where performers play characters and talk to each other.
Leave out everything else: hosts, introductions, gathering audience suggestions, interviews,
explanations, songs, commentary between scenes, and applause.

A new scene starts when the place, the characters or the situation changes, even if the show later
calls back to an earlier idea: do not join different scenes into one long scene.

For each scene return the first and last line numbers, a one-sentence summary of the situation, the
setting in a few words, how many performers speak (speakers), and `labels`: for EVERY line from
first to last inclusive, a pair `number:letter`, all separated by single spaces, e.g. "40:A 41:B
42:B 43:A". Use A, B, C... for the performers (the same letter for the same character through the
scene) and ? for a line that is not a performer (a narrator, a host, an audience shout). two_person is true when
exactly two performers take turns. confidence is high, medium or low: how sure you are of the
speaker letters, given that you only have the words. A scene boundary you are unsure of is
better cut short than stretched."""

SCHEMA = {
    "type": "object",
    "properties": {"scenes": {"type": "array", "items": {
        "type": "object",
        "properties": {
            "first": {"type": "integer"}, "last": {"type": "integer"},
            "summary": {"type": "string"}, "setting": {"type": "string"},
            "speakers": {"type": "integer"}, "labels": {"type": "string"},
            "two_person": {"type": "boolean"},
            "confidence": {"type": "string", "enum": ["high", "medium", "low"]},
        },
        "required": ["first", "last", "summary", "setting", "speakers", "labels", "two_person",
                     "confidence"],
        "additionalProperties": False}}},
    "required": ["scenes"], "additionalProperties": False,
}


def norm(text):
    return re.sub(r"[^a-z0-9 ]", "", text.lower()).strip()


def clean_segments(segments):
    """Drops music-only lines and collapses runs of the same line (whisper loops during laughter)."""
    out = []
    for seg in segments:
        if MUSIC_ONLY.match(seg["text"]):
            continue
        if out and norm(out[-1]["text"]) == norm(seg["text"]) and norm(seg["text"]):
            out[-1]["end"] = seg["end"]
            out[-1]["repeated"] = out[-1].get("repeated", 1) + 1
            continue
        out.append(dict(seg))
    return out


def bursts_from_windows(windows, threshold=LAUGH_THRESHOLD):
    """Consecutive laugh-heavy windows joined into bursts (the same rule as scripts/laughter.py)."""
    bursts, cur = [], None
    for w in windows:
        if w["laugh"] >= threshold and w["laugh"] >= w["applause"]:
            cur = cur or {"start": w["start"], "peak": 0.0}
            cur["peak"] = max(cur["peak"], w["laugh"])
        elif cur:
            bursts.append(cur)
            cur = None
    if cur:
        bursts.append(cur)
    return bursts


def mark_laughs(segments, bursts):
    """Sets seg['laugh'] = peak on the last line ending within LAUGH_LEAD_S after each burst starts."""
    for b in bursts:
        before = [s for s in segments if s["end"] <= b["start"] + LAUGH_LEAD_S]
        if before:
            before[-1]["laugh"] = max(before[-1].get("laugh", 0.0), b["peak"])


def clock(t):
    t = int(t)
    return f"{t // 60}:{t % 60:02d}"


def render(segments, offset):
    """Numbered lines for the model; line numbers continue from `offset` across chunks."""
    return "\n".join(f"{offset + i} [{clock(s['start'])}] {s['text']}" + (" {LAUGH}" if s.get("laugh") else "")
                     for i, s in enumerate(segments))


def ask_claude(transcript_text, model):
    """One non-interactive Claude Code call (subscription login, no tools). Returns (scenes, tokens)."""
    env = {k: os.environ[k] for k in ("HOME", "PATH", "USER", "LANG", "XDG_RUNTIME_DIR") if k in os.environ}
    cmd = [str(CLAUDE), "-p", "--output-format", "json", "--tools", "", "--no-session-persistence",
           "--model", model, "--effort", "medium", "--system-prompt", SYSTEM,
           "--json-schema", json.dumps(SCHEMA)]
    with tempfile.TemporaryDirectory() as cwd:  # empty directory: no project files or settings
        res = subprocess.run(cmd, input=transcript_text, capture_output=True, text=True, env=env, cwd=cwd, timeout=600)
    try:
        out = json.loads(res.stdout)
    except json.JSONDecodeError:
        raise RuntimeError(f"claude failed: {res.stderr.strip()[:300] or res.stdout[:300]}")
    if out.get("is_error") or out.get("subtype") != "success":
        raise RuntimeError(f"claude could not finish: {str(out.get('result'))[:300]}")
    usage = out.get("modelUsage", {})
    tokens = sum(u.get("inputTokens", 0) + u.get("outputTokens", 0) + u.get("cacheReadInputTokens", 0)
                 + u.get("cacheCreationInputTokens", 0) for u in usage.values())
    return out["structured_output"]["scenes"], tokens


def build_scene(raw, segments, index):
    """A scene's turns from its labels; None if the labels do not fit the line range."""
    first, last = raw["first"], raw["last"]
    if not 0 <= first <= last < len(segments):
        return None
    # explicit "number:letter" pairs, so a miscount cannot shift the speakers
    given = {int(n): letter for n, letter in re.findall(r"(\d+)\s*:\s*([A-Za-z?])", raw["labels"])}
    if sum(1 for n in range(first, last + 1) if n in given) < 0.8 * (last - first + 1):
        return None  # too many lines left unlabelled to trust
    turns = []
    for n in range(first, last + 1):
        letter, seg = given.get(n, "?").upper(), segments[n]
        if letter == "?":
            continue
        if turns and turns[-1]["speaker"] == letter and not turns[-1].get("_closed"):
            turns[-1]["text"] += " " + seg["text"]
            turns[-1]["end"] = seg["end"]
        else:
            turns.append({"speaker": letter, "text": seg["text"], "start": seg["start"], "end": seg["end"]})
        turns[-1]["laugh"] = seg.get("laugh", 0.0)
        turns[-1].pop("_closed", None)
    if len(turns) < 2:
        return None
    return {"id": index, "summary": raw["summary"], "setting": raw["setting"], "speakers": raw["speakers"],
            "two_person": raw["two_person"], "confidence": raw["confidence"],
            "start": segments[first]["start"], "end": segments[last]["end"], "turns": turns}


def label_video(vid, model, chunk, directory):
    doc = json.loads((directory / f"{vid}.json").read_text())
    segments = clean_segments(doc["segments"])
    laugh_file = directory / f"{vid}.laughter.json"
    if laugh_file.exists():
        mark_laughs(segments, bursts_from_windows(json.loads(laugh_file.read_text())["windows"]))
    scenes, tokens, dropped = [], 0, 0
    for start in range(0, len(segments), chunk):
        part = segments[start:start + chunk]
        raw_scenes, used = ask_claude(render(part, start), model)
        tokens += used
        for raw in raw_scenes:
            scene = build_scene(raw, segments, len(scenes))
            if scene:
                scenes.append(scene)
            else:
                dropped += 1
    result = {"source": doc["source"], "model": model, "cleaned_lines": len(segments),
              "collapsed_repeats": len(doc["segments"]) - len(segments), "scenes": scenes}
    (directory / f"{vid}.scenes.json").write_text(json.dumps(result, indent=1, ensure_ascii=False))
    two = [s for s in scenes if s["two_person"]]
    turns = sum(len(s["turns"]) for s in scenes)
    print(f"{vid} {doc['source']['title'][:50]!r}: {len(scenes)} scenes ({len(two)} two-person), "
          f"{turns} turns, {result['collapsed_repeats']} repeats collapsed, {dropped} unusable, {tokens} tokens")
    return result


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("videos", nargs="+")
    ap.add_argument("--dir", default=str(TRAINING))
    ap.add_argument("--model", default="haiku", help="haiku (default, cheapest for your plan) or sonnet")
    ap.add_argument("--chunk", type=int, default=350, help="transcript lines per request")
    args = ap.parse_args()
    if not CLAUDE.exists():
        sys.exit(f"Claude Code not found at {CLAUDE}")
    directory = pathlib.Path(args.dir)
    for vid in args.videos:
        if not (directory / f"{vid}.json").exists():
            print(f"{vid}: no transcript")
            continue
        try:
            label_video(vid, args.model, args.chunk, directory)
        except Exception as e:  # one video must not stop the rest
            print(f"{vid}: FAILED: {e}")


if __name__ == "__main__":
    main()
