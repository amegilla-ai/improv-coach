#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = ["torch", "transformers", "numpy", "huggingface_hub", "yt-dlp"]
# ///
"""Find where an audience laughs in a video you have transcribed, and which lines came just before.

A laugh right after a line is a free "this was funny" label for training data. This runs the
Audio Spectrogram Transformer (AST, fine-tuned on AudioSet; BSD-3) over the audio in sliding
windows, takes its "Laughter" family of classes, joins consecutive windows into bursts, and lines
the bursts up with the transcript made by scripts/youtube_transcripts.py.

    uv run scripts/laughter.py VIDEO_ID_OR_URL [...]      # top 15 moments of each
    (a video id that starts with a dash needs `--` before the ids: laughter.py --top 5 -- -abc...)
    uv run scripts/laughter.py VIDEO_ID --top 30 --clips  # also write short audio clips to listen to
    (--keep-audio keeps the downloaded WAV; by default it is deleted after the video is done)

Needs <training dir>/<id>.json (the transcript). Writes <id>.laughter.json next to it, and with
--clips the audio around the top moments in <training dir>/clips/<id>/. Runs on the GPU when
torch has one, otherwise on the CPU (slower). The model (~350 MB) goes to $HF_HOME.
"""
import argparse
import json
import pathlib
import subprocess
import sys
import time
import wave

import numpy as np

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import youtube_transcripts as yt  # noqa: E402  (download_audio, video_id, clock, OUT)

MODEL = "MIT/ast-finetuned-audioset-10-10-0.4593"
REVISION = "f826b80d28226b62986cc218e5cec390b1096902"  # pinned; see manifests/models.md
SAMPLE_RATE = 16000
LAUGH = {"Laughter", "Giggle", "Snicker", "Belly laugh", "Chuckle, chortle"}
APPLAUSE = {"Applause", "Clapping", "Cheering"}
MUSIC = {"Music"}


def load_wav(path):
    """16 kHz mono 16-bit WAV (what youtube_transcripts.py writes) as float32 in [-1, 1]."""
    with wave.open(str(path), "rb") as w:
        if w.getframerate() != SAMPLE_RATE or w.getnchannels() != 1 or w.getsampwidth() != 2:
            raise ValueError(f"{path} is not 16 kHz mono 16-bit")
        return np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0


def load_model():
    import torch
    from huggingface_hub import snapshot_download
    from transformers import ASTFeatureExtractor, ASTForAudioClassification

    # only the safetensors weights: the repo also holds a duplicate pytorch_model.bin
    snapshot_download(MODEL, revision=REVISION, allow_patterns=["*.json", "model.safetensors"])
    device = "cuda" if torch.cuda.is_available() else "cpu"
    extractor = ASTFeatureExtractor.from_pretrained(MODEL, revision=REVISION)
    model = ASTForAudioClassification.from_pretrained(MODEL, revision=REVISION).to(device).eval()
    return model, extractor, device


def tag_audio(samples, model, extractor, device, win_s=5.0, hop_s=2.5, batch=16):
    """Per window: probabilities of laughter, applause and music (max over each family's classes)."""
    import torch

    labels = model.config.id2label
    ids = {name: [i for i, l in labels.items() if l in group]
           for name, group in (("laugh", LAUGH), ("applause", APPLAUSE), ("music", MUSIC))}
    win, hop = int(win_s * SAMPLE_RATE), int(hop_s * SAMPLE_RATE)
    starts = list(range(0, max(1, len(samples) - win + 1), hop))
    out = []
    for i in range(0, len(starts), batch):
        chunk = [samples[s:s + win] for s in starts[i:i + batch]]
        feats = extractor(chunk, sampling_rate=SAMPLE_RATE, return_tensors="pt").to(device)
        with torch.no_grad():
            probs = torch.sigmoid(model(**feats).logits).cpu().numpy()
        for s, p in zip(starts[i:i + batch], probs):
            out.append({"start": s / SAMPLE_RATE, "end": (s + win) / SAMPLE_RATE,
                        **{name: float(p[idx].max()) for name, idx in ids.items()}})
    return out


def find_bursts(windows, threshold=0.35, min_windows=1):
    """Joins consecutive windows whose laughter probability is high and above applause's."""
    bursts, cur = [], None
    for w in windows:
        hit = w["laugh"] >= threshold and w["laugh"] >= w["applause"]
        if hit:
            cur = cur or {"start": w["start"], "end": w["end"], "peak": 0.0, "n": 0}
            cur["end"], cur["peak"], cur["n"] = w["end"], max(cur["peak"], w["laugh"]), cur["n"] + 1
        elif cur:
            bursts.append(cur)
            cur = None
    if cur:
        bursts.append(cur)
    return [b for b in bursts if b["n"] >= min_windows]


def moments(segments, bursts, lead_s=3.0, context=3):
    """For each burst, the transcript lines just before it (the likely cause of the laugh).

    A window is 5 s long, so a burst's start is only good to a couple of seconds: the lines taken
    are those ending within `lead_s` after the burst's start, and up to `context` lines before.
    """
    out = []
    for b in bursts:
        cut = b["start"] + lead_s
        before = [i for i, s in enumerate(segments) if s["end"] <= cut]
        if not before:
            continue
        last = before[-1]
        out.append({
            "burst": b,
            "lines": [{"t": segments[i]["start"], "text": segments[i]["text"]}
                      for i in range(max(0, last - context + 1), last + 1)],
        })
    return out


def write_clip(wav, start, out_path, before=8.0, length=14.0):
    out_path.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-ss", str(max(0.0, start - before)),
                    "-t", str(length), "-i", str(wav), str(out_path)], check=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("videos", nargs="+", help="video ids or URLs (already transcribed)")
    ap.add_argument("--dir", default=str(yt.OUT), help="training directory")
    ap.add_argument("--top", type=int, default=15)
    ap.add_argument("--threshold", type=float, default=0.35, help="laughter probability to count")
    ap.add_argument("--clips", action="store_true", help="write audio clips of the top moments")
    ap.add_argument("--keep-audio", action="store_true", help="keep the downloaded WAV files")
    args = ap.parse_args()

    out_dir = pathlib.Path(args.dir)
    model, failed = None, []
    for video in args.videos:
        vid = yt.video_id(video) or video
        transcript = out_dir / f"{vid}.json"
        if not transcript.exists():
            print(f"{vid}: no transcript at {transcript} (run scripts/youtube_transcripts.py first)")
            continue
        doc = json.loads(transcript.read_text())
        title = doc["source"]["title"]
        wav = out_dir / "audio" / f"{vid}.wav"
        if not wav.exists():
            for attempt in (1, 2, 3):  # YouTube sometimes answers 403; a pause usually fixes it
                try:
                    wav, _ = yt.download_audio(doc["source"]["url"], out_dir / "audio")
                    break
                except Exception as e:
                    print(f"{vid}: download failed ({str(e)[-80:]}), try {attempt} of 3")
                    time.sleep(20 * attempt)
            else:
                failed.append(vid)
                continue
        samples = load_wav(wav)
        model = model or load_model()
        windows = tag_audio(samples, *model)
        bursts = find_bursts(windows, args.threshold)
        found = moments(doc["segments"], bursts)
        secs = len(samples) / SAMPLE_RATE
        laugh_s = sum(b["end"] - b["start"] for b in bursts)
        print(f"\n=== {vid} {title!r} ({secs / 60:.1f} min): {len(bursts)} laughter bursts, "
              f"{100 * laugh_s / secs:.0f}% of the video")
        found.sort(key=lambda m: (-m["burst"]["peak"], -m["burst"]["n"]))
        (out_dir / f"{vid}.laughter.json").write_text(json.dumps(
            {"model": f"{MODEL}@{REVISION}", "threshold": args.threshold, "windows": windows,
             "moments": found}, indent=1))
        for rank, m in enumerate(found[:args.top], 1):
            b = m["burst"]
            print(f"#{rank}  laugh at {yt.clock(b['start'])} (peak {b['peak']:.2f}, {b['n']} windows)")
            for line in m["lines"]:
                print(f"   [{yt.clock(line['t'])}] {line['text']}")
            if args.clips:
                write_clip(wav, b["start"], out_dir / "clips" / vid / f"{rank:02d}-{int(b['start'])}s.wav")
        if not args.keep_audio:
            wav.unlink(missing_ok=True)
    if failed:
        print(f"\n{len(failed)} could not be downloaded: {' '.join(failed)}")


if __name__ == "__main__":
    main()
