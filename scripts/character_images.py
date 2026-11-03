#!/usr/bin/env python3
"""Render the character portraits with FLUX.2 Klein 9B in ComfyUI and shrink them for the page.

Reads the prompts in docs/character-image-prompts.md, queues each on ComfyUI (:8188) with the same
model, sampler and seed as the game cards (the "Klein 9B NVFP4 - improv-cards" workflow), waits for
the render in ~/AI/Outputs/ComfyUI/char-<id>_*.png, then centre-crops it square and writes
static/images/characters/<id>.webp at 384 x 384. Restart the app to show new images.

    python3 -I scripts/character_images.py                 # characters with no render yet
    python3 -I scripts/character_images.py gaz kelly       # (re)render just these
    python3 -I scripts/character_images.py --seed 42 sue   # another seed, if one comes out wrong
    python3 -I scripts/character_images.py --shrink-only   # only redo the webp files
"""
import argparse
import json
import re
import sys
import time
import urllib.request
import uuid
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
PROMPTS = ROOT / "docs/character-image-prompts.md"
RENDERS = Path.home() / "AI/Outputs/ComfyUI"  # ComfyUI's output folder
OUT = ROOT / "static/images/characters"
COMFY = "http://127.0.0.1:8188"
SEED = 703231208289604  # the game cards' seed, so both sets share one style
RENDER_SIZE = 1024
SIZE = 384
# With cfg 1 the negative prompt has no effect; kept as in the game-card workflow.
NEGATIVE = "many objects, small details. lettering,  words,  graffiti tags,  signatures, logos. \n"


def prompts() -> dict[str, str]:
    """char-<id> heading -> prompt text, in file order."""
    found = re.findall(r"^## [^\n]*\(`char-([a-z0-9-]+)`\)\n\n```\n(.+?)\n```", PROMPTS.read_text(),
                       flags=re.M | re.S)
    return dict(found)


def workflow(text: str, seed: int, prefix: str) -> dict:
    """The improv-cards workflow (a UI subgraph there) in ComfyUI's API format."""
    n = RENDER_SIZE
    return {
        "70": {"class_type": "UNETLoader",
               "inputs": {"unet_name": "flux2-klein-9b-nvfp4.safetensors", "weight_dtype": "default"}},
        "71": {"class_type": "CLIPLoader",
               "inputs": {"clip_name": "qwen_3_8b_fp8mixed.safetensors", "type": "flux2",
                          "device": "default"}},
        "72": {"class_type": "VAELoader", "inputs": {"vae_name": "flux2-vae.safetensors"}},
        "74": {"class_type": "CLIPTextEncode", "inputs": {"text": text, "clip": ["71", 0]}},
        "67": {"class_type": "CLIPTextEncode", "inputs": {"text": NEGATIVE, "clip": ["71", 0]}},
        "63": {"class_type": "CFGGuider",
               "inputs": {"model": ["70", 0], "positive": ["74", 0], "negative": ["67", 0], "cfg": 1}},
        "73": {"class_type": "RandomNoise", "inputs": {"noise_seed": seed}},
        "61": {"class_type": "KSamplerSelect", "inputs": {"sampler_name": "euler"}},
        "62": {"class_type": "Flux2Scheduler", "inputs": {"steps": 6, "width": n, "height": n}},
        "66": {"class_type": "EmptyFlux2LatentImage", "inputs": {"width": n, "height": n, "batch_size": 1}},
        "64": {"class_type": "SamplerCustomAdvanced",
               "inputs": {"noise": ["73", 0], "guider": ["63", 0], "sampler": ["61", 0],
                          "sigmas": ["62", 0], "latent_image": ["66", 0]}},
        "65": {"class_type": "VAEDecode", "inputs": {"samples": ["64", 0], "vae": ["72", 0]}},
        "9": {"class_type": "SaveImage", "inputs": {"images": ["65", 0], "filename_prefix": prefix}},
    }


def call(path: str, body: dict | None = None) -> dict:
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(COMFY + path, data=data, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)


def render(cid: str, text: str, seed: int) -> Path:
    """Queues one render and waits for ComfyUI to save it; returns the PNG path."""
    queued = call("/prompt", {"prompt": workflow(text, seed, f"char-{cid}"), "client_id": str(uuid.uuid4())})
    pid = queued["prompt_id"]
    deadline = time.time() + 600
    while time.time() < deadline:
        entry = call(f"/history/{pid}").get(pid)
        if entry:
            status = entry.get("status", {})
            if status.get("status_str") == "error":
                sys.exit(f"{cid}: ComfyUI error: {json.dumps(status.get('messages'))[:500]}")
            images = [i for out in entry.get("outputs", {}).values() for i in out.get("images", [])]
            if images:
                return RENDERS / images[0].get("subfolder", "") / images[0]["filename"]
        time.sleep(1)
    sys.exit(f"{cid}: no render after 10 minutes")


def shrink(cid: str, png: Path) -> None:
    img = Image.open(png).convert("RGB")
    w, h = img.size
    s = min(w, h)
    img = img.crop(((w - s) // 2, (h - s) // 2, (w + s) // 2, (h + s) // 2)).resize((SIZE, SIZE), Image.LANCZOS)
    out = OUT / f"{cid}.webp"
    img.save(out, "WEBP", quality=82, method=6)
    print(f"{cid}: {png.name} -> {out.relative_to(ROOT)} ({out.stat().st_size // 1024} KB)")


def newest_render(cid: str) -> Path | None:
    renders = sorted(RENDERS.glob(f"char-{cid}_*.png"), key=lambda p: p.stat().st_mtime)
    return renders[-1] if renders else None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("ids", nargs="*", help="character ids (default: every one with no render yet)")
    ap.add_argument("--seed", type=int, default=SEED)
    ap.add_argument("--shrink-only", action="store_true", help="only make webp files from existing renders")
    args = ap.parse_args()
    all_prompts = prompts()
    characters = {p.stem for p in (ROOT / "characters").glob("*.toml")}
    if missing := sorted(characters - set(all_prompts)):
        print(f"no prompt yet for: {', '.join(missing)}", file=sys.stderr)
    if unknown := [i for i in args.ids if i not in all_prompts]:
        sys.exit(f"no prompt for: {', '.join(unknown)}")
    OUT.mkdir(parents=True, exist_ok=True)
    for cid, text in all_prompts.items():
        if args.ids and cid not in args.ids:
            continue
        png = newest_render(cid)
        if not args.shrink_only and (args.ids or png is None):
            t0 = time.time()
            png = render(cid, text, args.seed)
            print(f"{cid}: rendered in {time.time() - t0:.0f} s")
        if png is not None:
            shrink(cid, png)
    return 0


if __name__ == "__main__":
    sys.exit(main())
