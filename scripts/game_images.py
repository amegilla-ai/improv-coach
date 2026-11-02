#!/usr/bin/env python3
"""Turn ComfyUI renders into game card images.

For each game (games/*.toml), takes the newest ~/AI/Outputs/ComfyUI/<id>_*.png (set the Save Image
filename prefix to the game id; prompts in docs/game-image-prompts.md), crops it to 3:2 and writes
static/images/games/<id>.webp at 750 x 500 (render at 1152 x 864: the crop trims only a sliver). A
drill's levels share one image: name it after any of them. Restart the app to show a new image (a
replaced one shows on reload).

    python3 -I scripts/game_images.py            # every game with a render
    python3 -I scripts/game_images.py yes-and    # only these games
"""

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
RENDERS = Path.home() / "AI/Outputs/ComfyUI"
OUT = ROOT / "static/images/games"
SIZE = (750, 500)  # 3:2


def main(ids):
    games = sorted(p.stem for p in (ROOT / "games").glob("*.toml"))
    unknown = [i for i in ids if i not in games]
    if unknown:
        sys.exit(f"no such game: {', '.join(unknown)}")
    OUT.mkdir(parents=True, exist_ok=True)
    for gid in ids or games:
        renders = sorted(RENDERS.glob(f"{gid}_*.png"), key=lambda p: p.stat().st_mtime)
        if not renders:
            if ids:
                print(f"{gid}: no render in {RENDERS}")
            continue
        img = Image.open(renders[-1]).convert("RGB")
        # centre-crop to 3:2, then scale
        w, h = img.size
        if 2 * w > 3 * h:
            cw, ch = h * 3 // 2, h
        else:
            cw, ch = w, w * 2 // 3
        left, top = (w - cw) // 2, (h - ch) // 2
        img = img.crop((left, top, left + cw, top + ch)).resize(SIZE, Image.LANCZOS)
        out = OUT / f"{gid}.webp"
        img.save(out, "WEBP", quality=82, method=6)
        print(f"{gid}: {renders[-1].name} -> {out.relative_to(ROOT)} ({out.stat().st_size // 1024} KB)")


if __name__ == "__main__":
    main(sys.argv[1:])
