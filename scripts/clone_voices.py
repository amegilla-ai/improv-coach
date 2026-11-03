#!/usr/bin/env python3
"""Clone the built-in characters' accented voices from open recordings and freeze them.

VoiceDesign cannot do accents (README "What voices can do"), so a character with a [clone] table
in characters/<id>.toml takes its voice from a real speaker instead: a 10-15 s reference built
from that speaker's clips, which the Qwen3-TTS streaming service (improv-qwen3-tts, :8023) clones.

    uv run -q --with pyarrow python -I scripts/clone_voices.py              # every [clone] character
    uv run -q --with pyarrow python -I scripts/clone_voices.py --only tom   # one character
    uv run -q --with pyarrow python -I scripts/clone_voices.py --audition vctk:p326 dialects:irish_male/1234

--audition renders each speaker's reference plus two in-scene lines through the clone service into
~/AI/AppData/improv-coach/voice-takes/auditions/ (nothing is frozen): listen, then put the speaker
you like in the character's [clone] table and run --only. A designed voice that is replaced is kept
in voice-takes/designed/.

Sources (credit both in the README; speakers stay anonymous):
- vctk: CSTR VCTK Corpus 0.92, CC BY 4.0. Single files are read out of the official 11 GB zip with
  HTTP range requests and cached in ~/AI/AppData/improv-coach/voice-sources/vctk/.
- dialects: UK and Ireland English Dialect Speech (OpenSLR 83), CC BY-SA 4.0, as the
  ylacombe/english_dialects parquet files in the central HF cache (needs pyarrow, hence uv).
"""
import argparse
import glob
import io
import json
import os
import pathlib
import shutil
import subprocess
import sys
import time
import tomllib
import urllib.error
import urllib.request
import wave
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
APPDATA = pathlib.Path.home() / "AI/AppData/improv-coach"
VOICES = APPDATA / "voices"  # scanned by the clone service: reference clips only
TAKES = APPDATA / "voice-takes"  # must stay outside VOICES
SOURCES = APPDATA / "voice-sources"
HF_HUB = pathlib.Path(os.environ.get("HF_HOME", pathlib.Path.home() / "AI/Models/HuggingFace")) / "hub"
CLONE_URL = "http://127.0.0.1:8023/v1/audio/speech"
VCTK_ZIP = ("https://datashare.ed.ac.uk/server/api/core/bitstreams/"
            "535f4286-e54c-4038-838c-a02285e32cb2/content")
DIALECTS = "ylacombe/english_dialects"
DIALECT_SKIP = ("degrees", "Station", "Line", " line", "Route", "route", "public transport",
                "Messages from", "Flights from", "minutes to go")
PLAIN = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ ,.'?!-")
RATE = 24000
GAP = 0.3  # seconds of silence between clips
MIN_REF, MAX_REF = 10.0, 15.0  # a usable clone reference is roughly 10-15 s
AUDITION_LINES = [
    ("cheerful, curious", "Right, so you've brought me a goat. That's fine. "
                          "Where exactly were you planning to keep him?"),
    ("nervous, fast", "Oh no, no, no. I told the whole village the wedding was on Tuesday, "
                      "and it is definitely Thursday."),
]
# Partner lines for the runaway check after a freeze. The designed voices ran away on 2 of
# these 14 x 8 (2026-11-03), so the odd one is the model; more than one is the reference.
CHECK_LINES = [
    ("amused", "Well now, look what the cat dragged in."),
    ("nervous, fast", "I didn't touch the cake. I was nowhere near the cake."),
    ("warm", "Come here, sit down. Tell me everything."),
    ("deadpan", "That is the worst idea I have heard today, and I love it."),
    ("excited", "Yes! And we'll take the boat!"),
    ("sad, quiet", "He never came back for his hat."),
 ("surprised", "Wait, you're telling me the lighthouse has been empty this whole time?"),
 ("proud", "I built this shed with my own two hands, and only one of them is still working."),
 ("whispering", "Don't look now, but the vicar is wearing your coat."),
 ("angry", "Twelve years! Twelve years I have waited for that parcel!"),
 ("gentle", "It's alright. Everyone gets lost in the supermarket sometimes."),
 ("confused", "Sorry, which one of us is the dentist?"),
 ("delighted", "Oh, you remembered my birthday! Nobody ever remembers my birthday."),
 ("serious", "Captain, the penguins have taken the engine room."),
 ("bored", "Yes. Another cheese. How lovely."),
 ("tender", "You were always better at this than me, you know."),
 ("panicked", "The cake is on fire, the guests are here, and I can't find the dog!"),
 ("cheerful", "Morning! Lovely day for a funeral, isn't it?"),
 ("thoughtful", "Maybe the map was upside down all along."),
 ("sheepish", "I may have sold the car. To a goat. Long story."),
]


class RangeFile(io.RawIOBase):
    """A read-only file over HTTP range requests, so zipfile can pull single members."""

    def __init__(self, url: str):
        self.url, self.pos = url, 0
        with urllib.request.urlopen(urllib.request.Request(url, headers={"Range": "bytes=0-0"})) as r:
            self.size = int(r.headers["Content-Range"].split("/")[1])

    def readable(self): return True
    def seekable(self): return True
    def tell(self): return self.pos

    def seek(self, off, whence=0):
        self.pos = off if whence == 0 else self.pos + off if whence == 1 else self.size + off
        return self.pos

    def readinto(self, b):
        if self.pos >= self.size or len(b) == 0:
            return 0
        end = min(self.pos + len(b), self.size) - 1
        req = urllib.request.Request(self.url, headers={"Range": f"bytes={self.pos}-{end}"})
        for attempt in range(6):  # DataShare answers 503 to bursts of requests
            try:
                with urllib.request.urlopen(req, timeout=120) as r:
                    data = r.read()
                break
            except (urllib.error.URLError, TimeoutError):
                if attempt == 5:
                    raise
                time.sleep(5 * 2 ** attempt)
        b[:len(data)] = data
        self.pos += len(data)
        return len(data)


def decode(audio: bytes) -> bytes:
    """Any audio file -> 24 kHz mono s16le PCM, silence trimmed at the ends and pauses inside cut
    to 0.3 s (a clone copies its reference's pauses: 1.5 s ones put 1 s of silence before lines)."""
    trim = "silenceremove=start_periods=1:start_threshold=-45dB"
    pauses = (f"silenceremove=stop_periods=-1:stop_duration={GAP}:stop_threshold=-45dB:"
              f"stop_silence={GAP}")
    out = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", "pipe:0", "-af",
                          f"{trim},{pauses},areverse,{trim},areverse", "-ar", str(RATE), "-ac", "1",
                          "-f", "s16le", "pipe:1"], input=audio, capture_output=True, check=True)
    return out.stdout


def seconds(pcm: bytes) -> float:
    return len(pcm) / 2 / RATE


def vctk_clips(speaker: str) -> list[tuple[str, bytes]]:
    """(text, pcm) for a VCTK speaker's longest sentences, cached after the first fetch."""
    cache = SOURCES / "vctk" / speaker
    index = cache / "lines.tsv"
    if not index.exists():
        print(f"  fetching VCTK {speaker} from the corpus zip")
        cache.mkdir(parents=True, exist_ok=True)
        z = zipfile.ZipFile(io.BufferedReader(RangeFile(VCTK_ZIP), buffer_size=1 << 20))
        names = set(z.namelist())
        lines = {}
        for n in names:
            if n.startswith(f"txt/{speaker}/") and n.endswith(".txt"):
                utt = n.rsplit("/", 1)[1][:-4]
                # 001-024 are the elicitation paragraph every speaker read: skip it.
                if int(utt.split("_")[1]) > 24 and \
                        f"wav48_silence_trimmed/{speaker}/{utt}_mic2.flac" in names:
                    lines[utt] = z.read(n).decode().strip()
        if not lines:
            sys.exit(f"no VCTK speaker {speaker}")
        rows = []
        for utt in sorted(lines, key=lambda u: (-len(lines[u]), u))[:12]:
            (cache / f"{utt}.flac").write_bytes(z.read(f"wav48_silence_trimmed/{speaker}/{utt}_mic2.flac"))
            rows.append(f"{utt}\t{lines[utt]}")
        index.write_text("\n".join(rows) + "\n")
    out = []
    for row in index.read_text().splitlines():
        utt, text = row.split("\t", 1)
        out.append((text, decode((cache / f"{utt}.flac").read_bytes())))
    return out


def dialect_clips(spec: str) -> list[tuple[str, bytes]]:
    """(text, pcm) for an OpenSLR 83 speaker, spec "<subset>/<speaker_id>" e.g. "welsh_male/12484"."""
    import pyarrow.parquet as pq  # only this source needs it

    subset, speaker = spec.split("/")
    pattern = str(HF_HUB / "datasets--ylacombe--english_dialects/snapshots/*" / subset / "*.parquet")
    if not glob.glob(pattern):
        print(f"  downloading {DIALECTS} {subset} to the HF cache")
        subprocess.run(["hf", "download", DIALECTS, "--repo-type", "dataset", "--include",
                        f"{subset}/*"], check=True, stdout=subprocess.DEVNULL)
    out = []
    for f in sorted(glob.glob(pattern)):
        t = pq.read_table(f).to_pylist()
        for row in sorted(t, key=lambda r: r["line_id"]):
            text = row["text"].strip()
            # Skip the flat weather and travel announcements; their run-on, unpunctuated
            # transcripts gave clones that ran on for minutes (2026-11-03).
            # Plain words only: "75" or "\u00a3" in a transcript does not match what was said.
            if str(row["speaker_id"]) != speaker or any(w in text for w in DIALECT_SKIP) \
                    or not set(text) <= PLAIN:
                continue
            if text[-1] not in ".?!":
                text += "."
            out.append((text, decode(row["audio"]["bytes"])))
    if not out:
        sys.exit(f"no speaker {speaker} in the {subset} shards present in the HF cache")
    return out


def reference(source: str) -> tuple[bytes, str]:
    """Builds a 10-15 s reference (PCM, exact words) from a source "vctk:p326" or
    "dialects:<subset>/<id>"; "@N" on the end skips the speaker's first N usable clips (another
    reference from the same speaker, for when one fails the check)."""
    source, _, skip = source.partition("@")
    kind, spec = source.split(":", 1)
    clips = vctk_clips(spec) if kind == "vctk" else dialect_clips(spec) if kind == "dialects" else None
    if clips is None:
        sys.exit(f"unknown source {source!r}: use vctk:<speaker> or dialects:<subset>/<speaker_id>")
    clips = [(text, clip) for text, clip in clips if 2.0 <= seconds(clip) <= 8.0][int(skip or 0):]
    gap = b"\0\0" * int(GAP * RATE)
    pcm, words = b"", []
    for text, clip in clips:
        if seconds(pcm + gap + clip) > MAX_REF:
            continue
        pcm = pcm + gap + clip if pcm else clip
        words.append(text)
        if seconds(pcm) >= MIN_REF:
            break
    if seconds(pcm) < MIN_REF:
        sys.exit(f"{source}: only {seconds(pcm):.1f} s of usable clips")
    # One level for every reference, whatever the recording's gain.
    norm = subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "s16le", "-ar", str(RATE), "-ac", "1",
                           "-i", "pipe:0", "-af", "loudnorm=I=-20:TP=-2", "-ar", str(RATE),
                           "-f", "s16le", "pipe:1"], input=pcm, capture_output=True, check=True)
    return norm.stdout, " ".join(words)


def write_wav(path: pathlib.Path, pcm: bytes) -> None:
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm)


def refresh() -> None:
    """Rebuilds voices.json inside the clone service; its server hot-reloads it."""
    subprocess.run(["docker", "exec", "improv-qwen3-tts", "python3", "/config/generate_voices.py"],
                   check=True, stdout=subprocess.DEVNULL)


def synth(voice_id: str, text: str, instruct: str) -> bytes:
    body = {"model": "tts-1", "input": text, "voice": voice_id, "response_format": "pcm",
            "instruct": instruct}
    req = urllib.request.Request(CLONE_URL, data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=300) as r:
        return r.read()


def freeze(voice_id: str, pcm: bytes, words: str) -> None:
    wav = VOICES / f"{voice_id}.wav"
    kept = TAKES / "designed" / f"{voice_id}.wav"
    if wav.exists() and not kept.exists():  # keep the designed voice the first time only
        kept.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(wav, kept)
        shutil.copyfile(VOICES / f"{voice_id}.reference.txt", kept.with_suffix(".reference.txt"))
    write_wav(wav, pcm)
    (VOICES / f"{voice_id}.reference.txt").write_text(words + "\n")
    print(f"  -> {voice_id}: {seconds(pcm):.1f} s")


def ran_away(pcm: bytes, text: str) -> bool:
    """Longer than the words could need: the app's backstop (scene.rs) would cut it off."""
    return seconds(pcm) > 4.0 + 0.8 * len(text.split())


def check(voice_id: str) -> int:
    """Speaks the check lines (after one warm-up that rebuilds the embedding); returns runaways.

    References with unpunctuated or mismatched transcripts, or long pauses, gave clones that ran
    on for minutes or started with seconds of silence (2026-11-03); the designed voices never did.
    """
    synth(voice_id, "I have been waiting here for quite a while, you know.", "calm")
    lines = CHECK_LINES + AUDITION_LINES
    bad = sum(ran_away(synth(voice_id, text, instruct), text) for instruct, text in lines)
    print(f"  {voice_id}: {bad}/{len(lines)} check lines ran away"
          + ("  !! try another speaker, or the same one with @N" if bad > 1 else ""))
    return bad


def audition(sources: list[str]) -> None:
    out_dir = TAKES / "auditions"
    out_dir.mkdir(parents=True, exist_ok=True)
    for n, source in enumerate(sources):
        print(source)
        pcm, words = reference(source)
        name = source.replace(":", "-").replace("/", "-").replace("@", "-skip")
        write_wav(out_dir / f"{name}-ref.wav", pcm)
        # Registered under a throwaway id just long enough to render the lines.
        vid = f"EN_A_Audition{n}"
        write_wav(VOICES / f"{vid}.wav", pcm)
        (VOICES / f"{vid}.reference.txt").write_text(words + "\n")
        refresh()
        try:
            for k, (instruct, text) in enumerate(AUDITION_LINES, 1):
                # Same backstop as the app (scene.rs): a take longer than the words could need
                # ran away (seen on the first line after a voice is registered); try again.
                for _ in range(3):
                    pcm_line = synth(vid, text, instruct)
                    if not ran_away(pcm_line, text):
                        break
                    print(f"  line {k} ran to {seconds(pcm_line):.0f} s, retrying")
                write_wav(out_dir / f"{name}-line{k}.wav", pcm_line)
        finally:
            for f in VOICES.glob(f"{vid}.*"):
                f.unlink()
            refresh()
        print(f"  {seconds(pcm):.1f} s reference + {len(AUDITION_LINES)} lines in {out_dir}")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", help="clone just these characters (file names without .toml, comma-separated)")
    ap.add_argument("--audition", nargs="+", metavar="SOURCE",
                    help="render speakers to listen to, e.g. vctk:p326 dialects:welsh_male/12484")
    args = ap.parse_args()
    VOICES.mkdir(parents=True, exist_ok=True)
    if args.audition:
        audition(args.audition)
        return 0
    done = []
    for f in sorted((ROOT / "characters").glob("*.toml")):
        c = tomllib.loads(f.read_text())
        if "clone" not in c or (args.only and f.stem not in args.only.split(",")):
            continue
        source = c["clone"]["source"]
        print(f"{c['voice_id']} ({c['name']}): {source}")
        freeze(c["voice_id"], *reference(source))
        done.append(c["voice_id"])
    if not done:
        print("nothing to clone (no matching character with a [clone] table)", file=sys.stderr)
        return 1
    refresh()
    print("checking for runaway takes")
    return 1 if max(check(v) for v in done) > 1 else 0


if __name__ == "__main__":
    sys.exit(main())
