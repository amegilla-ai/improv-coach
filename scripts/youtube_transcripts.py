#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = ["yt-dlp"]
# ///
"""Transcribe the audio of YouTube videos with the local whisper.cpp (personal training data).

For each video in a list (default: examples.md in the project root) this downloads the audio
with yt-dlp, converts it to 16 kHz mono WAV with ffmpeg, and runs whisper-cli (large-v3-turbo)
on it. whisper.cpp handles long audio itself, so there is no chunking and no server to start.
Nothing here needs the improv-coach services; it uses the GPU only while whisper-cli runs.

    uv run scripts/youtube_transcripts.py --info           # titles and lengths, no download
    uv run scripts/youtube_transcripts.py                  # every video in examples.md
    uv run scripts/youtube_transcripts.py URL [URL ...]    # just these
    uv run scripts/youtube_transcripts.py --cookies-from-browser chrome   # if YouTube asks to sign in

Output goes to ~/AI/AppData/improv-coach/training/youtube/:
    <video-id>.json   source info + segments [{start, end, text}] (seconds)
    <video-id>.txt    the same as "[mm:ss] text" lines, for reading
    audio/            the WAV files (deleted after transcription unless --keep-audio)

Videos already transcribed are skipped. Channel and playlist links are skipped (they are not
one video). There is no speaker labelling: whisper.cpp only marks speaker turns with a special
model (--tinydiarize), which is not used here.

Downloading from YouTube is against its terms of service and the shows are copyrighted. This is
for private use only: keep the transcripts and anything trained on them to yourself.
"""
import argparse
import json
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = pathlib.Path.home() / "AI/AppData/improv-coach/training/youtube"
WHISPER = pathlib.Path.home() / "AI/Apps/whisper.cpp/build/bin/whisper-cli"
MODEL = pathlib.Path.home() / "AI/Models/Whisper/ggml-large-v3-turbo.bin"

VIDEO_ID = re.compile(r"(?:v=|youtu\.be/|/shorts/|/embed/)([A-Za-z0-9_-]{11})")


def read_urls(path):
    """URLs from a text file, one per line (a bare 'www.' address gets https://), no repeats."""
    urls, seen = [], set()
    for line in pathlib.Path(path).read_text().splitlines():
        line = line.split(" #")[0].strip()  # a trailing "  # note" is ignored
        if not line or line.startswith("#"):
            continue
        if line.startswith("www."):
            line = "https://" + line
        if line not in seen:
            seen.add(line)
            urls.append(line)
    return urls


def video_id(url):
    """The 11-character video id, or None for a channel, playlist or anything else."""
    m = VIDEO_ID.search(url)
    return m.group(1) if m else None


def fetch_info(url, cookies_from_browser=None):
    """Title, channel, length and so on, without downloading."""
    import yt_dlp

    opts = {"quiet": True, "no_warnings": True, "skip_download": True}
    if cookies_from_browser:
        opts["cookiesfrombrowser"] = (cookies_from_browser,)
    with yt_dlp.YoutubeDL(opts) as ydl:
        return ydl.extract_info(url, download=False)


def download_audio(url, dest_dir, cookies_from_browser=None):
    """Downloads the best audio as 16 kHz mono WAV into dest_dir; returns (wav path, info)."""
    import yt_dlp

    dest_dir.mkdir(parents=True, exist_ok=True)
    opts = {
        "quiet": True,
        "no_warnings": True,
        "noprogress": True,
        "format": "bestaudio/best",
        "outtmpl": str(dest_dir / "%(id)s.%(ext)s"),
        "postprocessors": [{"key": "FFmpegExtractAudio", "preferredcodec": "wav"}],
        # whisper.cpp wants 16 kHz mono
        "postprocessor_args": {"extractaudio": ["-ar", "16000", "-ac", "1"]},
    }
    if cookies_from_browser:
        opts["cookiesfrombrowser"] = (cookies_from_browser,)
    with yt_dlp.YoutubeDL(opts) as ydl:
        info = ydl.extract_info(url, download=True)
    wav = dest_dir / f"{info['id']}.wav"
    if not wav.exists():
        raise RuntimeError(f"expected {wav} after the download")
    return wav, info


def transcribe_audio(wav, workdir, language="en", threads=8):
    """Runs whisper-cli on a WAV file; returns [{"start": s, "end": s, "text": str}] in seconds."""
    prefix = workdir / wav.stem
    cmd = [
        str(WHISPER), "-m", str(MODEL), "-f", str(wav), "-l", language,
        "-t", str(threads), "-oj", "-of", str(prefix),
    ]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    raw = json.loads(prefix.with_suffix(".json").read_text())
    prefix.with_suffix(".json").unlink()  # whisper's own file; ours is written by save_transcript
    segments = []
    for seg in raw.get("transcription", []):
        text = seg["text"].strip()
        if text:
            segments.append({
                "start": seg["offsets"]["from"] / 1000.0,
                "end": seg["offsets"]["to"] / 1000.0,
                "text": text,
            })
    return segments


def clock(seconds):
    s = int(seconds)
    return f"{s // 3600}:{s % 3600 // 60:02d}:{s % 60:02d}" if s >= 3600 else f"{s // 60}:{s % 60:02d}"


def save_transcript(out_dir, info, url, segments):
    """Writes <id>.json and <id>.txt; returns the json path."""
    out_dir.mkdir(parents=True, exist_ok=True)
    vid = info["id"]
    doc = {
        "source": {
            "url": url,
            "id": vid,
            "title": info.get("title"),
            "channel": info.get("uploader") or info.get("channel"),
            "duration_s": info.get("duration"),
            "upload_date": info.get("upload_date"),
        },
        "transcribed_with": f"whisper.cpp {MODEL.name}",
        "segments": segments,
    }
    path = out_dir / f"{vid}.json"
    path.write_text(json.dumps(doc, indent=1, ensure_ascii=False))
    lines = [f"# {doc['source']['title']} ({doc['source']['channel']}) {url}"]
    lines += [f"[{clock(s['start'])}] {s['text']}" for s in segments]
    (out_dir / f"{vid}.txt").write_text("\n".join(lines) + "\n")
    return path


def transcribe_url(url, out_dir=OUT, keep_audio=False, cookies_from_browser=None):
    """Download, transcribe and save one video. Returns the transcript path, or None if skipped."""
    vid = video_id(url)
    if vid is None:
        print(f"  skipped (not a single video): {url}")
        return None
    if (out_dir / f"{vid}.json").exists():
        print(f"  already done: {vid}")
        return None
    audio_dir = out_dir / "audio"
    wav, info = download_audio(url, audio_dir, cookies_from_browser)
    print(f"  downloaded {info.get('title')!r} ({clock(info.get('duration') or 0)}); transcribing")
    try:
        segments = transcribe_audio(wav, audio_dir)
    finally:
        if not keep_audio:
            wav.unlink(missing_ok=True)
    path = save_transcript(out_dir, info, url, segments)
    words = sum(len(s["text"].split()) for s in segments)
    print(f"  {len(segments)} segments, {words} words -> {path}")
    return path


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("urls", nargs="*", help="video URLs (default: every video in examples.md)")
    ap.add_argument("--list", default=str(ROOT / "examples.md"), help="file with one URL per line")
    ap.add_argument("--out", default=str(OUT), help="output directory")
    ap.add_argument("--info", action="store_true", help="only show titles and lengths")
    ap.add_argument("--keep-audio", action="store_true", help="keep the WAV files")
    ap.add_argument("--cookies-from-browser", metavar="BROWSER", help="e.g. chrome, firefox")
    args = ap.parse_args()

    if not args.info:
        for need, what in ((WHISPER, "whisper-cli"), (MODEL, "the whisper model")):
            if not need.exists():
                sys.exit(f"{what} not found at {need}")
        if not shutil.which("ffmpeg"):
            sys.exit("ffmpeg not found")
    urls = args.urls or read_urls(args.list)
    out_dir = pathlib.Path(args.out)
    failed, total_s = [], 0
    for url in urls:
        print(url)
        try:
            if args.info:
                if video_id(url) is None:
                    print("  skipped (not a single video)")
                    continue
                info = fetch_info(url, args.cookies_from_browser)
                total_s += info.get("duration") or 0
                print(f"  {info.get('title')!r} | {info.get('uploader')} | {clock(info.get('duration') or 0)}")
            else:
                transcribe_url(url, out_dir, args.keep_audio, args.cookies_from_browser)
        except Exception as e:  # one bad video must not stop the rest
            failed.append(url)
            print(f"  FAILED: {e}")
    if args.info:
        print(f"\ntotal length: {clock(total_s)}")
    if failed:
        print(f"\n{len(failed)} failed:\n  " + "\n  ".join(failed))
        sys.exit(1)


if __name__ == "__main__":
    main()
