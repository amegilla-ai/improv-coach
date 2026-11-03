#!/usr/bin/env python3
"""Design the built-in characters' voices (characters/*.toml) with Qwen3-TTS VoiceDesign and freeze them.
Characters with a [clone] table are skipped: their voices come from scripts/clone_voices.py.

Needs the casting server (docker compose --profile casting up -d qwen3-voicedesign, port 8021)
and whisper-server (port 8771) running. Standard library only:

    python3 -I scripts/cast_voices.py                   # design every voice, 3 takes each
    python3 -I scripts/cast_voices.py --only diane       # redo one character's voice
    python3 -I scripts/cast_voices.py --pick diane=2     # use take 2 instead (after listening)

Each take is checked with whisper; the clearest becomes the reference clip in
~/AI/AppData/improv-coach/voices/<id>.wav (+ .reference.txt), which the Qwen3-TTS streaming
service clones. All takes stay in ~/AI/AppData/improv-coach/voice-takes/ for auditioning.
"""
import argparse
import difflib
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import tomllib
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
APPDATA = pathlib.Path.home() / "AI/AppData/improv-coach"
VOICES = APPDATA / "voices"  # scanned by the clone service: reference clips only
TAKES = APPDATA / "voice-takes"  # must stay outside VOICES
DESIGN_URL = "http://127.0.0.1:8021/v1/audio/speech"
STT_URL = "http://127.0.0.1:8771/inference"


def design(voice_id: str, description: str, text: str) -> bytes:
    body = {"model": "tts-1", "input": text, "voice": voice_id, "instruct": description,
            "language": "English", "response_format": "wav"}
    req = urllib.request.Request(DESIGN_URL, data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=300) as r:
        return r.read()


def transcribe(wav: pathlib.Path) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        mono16k = pathlib.Path(tmp) / "a.wav"
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(wav), "-ar", "16000",
                        "-ac", "1", str(mono16k)], check=True)
        boundary = "castvoices"
        data = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\n"
                "Content-Type: audio/wav\r\n\r\n").encode() + mono16k.read_bytes() + (
                f"\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\n"
                f"json\r\n--{boundary}--\r\n").encode()
        req = urllib.request.Request(STT_URL, data=data,
                                     headers={"Content-Type": f"multipart/form-data; boundary={boundary}"})
        with urllib.request.urlopen(req, timeout=120) as r:
            return json.load(r)["text"].strip()


def duration(wav: pathlib.Path) -> float:
    out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0",
                          str(wav)], capture_output=True, text=True, check=True)
    return float(out.stdout.strip())


def clarity(heard: str, text: str) -> float:
    words = lambda s: "".join(c.lower() if c.isalnum() or c == " " else " " for c in s).split()
    return difflib.SequenceMatcher(None, words(heard), words(text)).ratio()


def freeze(voice_id: str, take: pathlib.Path, text: str) -> None:
    shutil.copyfile(take, VOICES / f"{voice_id}.wav")
    (VOICES / f"{voice_id}.reference.txt").write_text(text + "\n")
    print(f"  -> {voice_id} = {take.name}")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", help="design just this character (file name without .toml)")
    ap.add_argument("--pick", help="CHARACTER=N: freeze take N of a voice already designed")
    ap.add_argument("--takes", type=int, default=3)
    args = ap.parse_args()
    text = (ROOT / "voices/reference-text.txt").read_text().strip()
    cast = []
    for f in sorted((ROOT / "characters").glob("*.toml")):
        c = tomllib.loads(f.read_text())
        if "clone" in c:  # cloned from a recording by scripts/clone_voices.py, not designed
            continue
        cast.append({"key": f.stem, "id": c["voice_id"], "description": c["voice"]})
    VOICES.mkdir(parents=True, exist_ok=True)
    TAKES.mkdir(parents=True, exist_ok=True)

    if args.pick:
        key, n = args.pick.split("=")
        v = next(v for v in cast if v["key"] == key)
        freeze(v["id"], TAKES / f"{v['id']}-{n}.wav", text)
        return 0

    for v in cast:
        if args.only and v["key"] != args.only:
            continue
        print(f"{v['id']}: {v['description']}")
        best = None
        for n in range(1, args.takes + 1):
            take = TAKES / f"{v['id']}-{n}.wav"
            take.write_bytes(design(v["id"], v["description"], text))
            secs = duration(take)
            score = clarity(transcribe(take), text)
            ok = 6.0 <= secs <= 20.0  # a usable clone reference is roughly 5-15 s
            print(f"  take {n}: {secs:4.1f} s, clarity {score:.2f}{'' if ok else '  (length unusable)'}")
            if ok and (best is None or score > best[0]):
                best = (score, take)
        if best is None:
            print(f"  !! no usable take for {v['id']}", file=sys.stderr)
            continue
        freeze(v["id"], best[1], text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
