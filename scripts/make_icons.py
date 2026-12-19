#!/usr/bin/env python3
"""Copies Netalp's app icons from the NidusByte brand kit into assets/ and
traces the emblem and wordmark to the SVG paths the desktop app draws.
Developer tool only (needs Pillow + NumPy); the outputs are committed, so
normal builds need neither the kit nor this script.

  assets/icon/netalp.ico        Windows executables (build.rs)
  assets/icon/netalp-256.png    window/taskbar icon (GUI), Linux package
  assets/icon/netalp.icns       macOS app bundle (CI)
  assets/banner.png             README banner
  assets/logo.svg               emblem, traced (README)
  src/bin/netalp-gui/brand.rs   emblem and wordmark paths for the app

The app can't draw PNG images (Blitz is built without its image feature, to
add no dependency), so the logo is traced from the kit's monochrome PNGs:
pixel-edge contours, simplified with Ramer-Douglas-Peucker.

Run: python scripts/make_icons.py [path/to/netalp-brand-kit]
"""
import shutil
import sys
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
KIT = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "netalp-brand-kit"
NAVY = "#072043"


def loops(mask):
    """Closed outlines along pixel edges, filled area on the left."""
    m = np.pad(mask, 1)
    edges = {}
    ys, xs = np.nonzero(m[1:-1, 1:-1])
    for y, x in zip(ys + 1, xs + 1):
        X, Y = int(x) - 1, int(y) - 1
        if not m[y - 1, x]:
            edges.setdefault((X + 1, Y), []).append((X, Y))
        if not m[y + 1, x]:
            edges.setdefault((X, Y + 1), []).append((X + 1, Y + 1))
        if not m[y, x - 1]:
            edges.setdefault((X, Y), []).append((X, Y + 1))
        if not m[y, x + 1]:
            edges.setdefault((X + 1, Y + 1), []).append((X + 1, Y))
    out = []
    while edges:
        start = next(iter(edges))
        pts, cur = [start], start
        while True:
            nxt = edges[cur].pop()
            if not edges[cur]:
                del edges[cur]
            if nxt == start:
                break
            pts.append(nxt)
            cur = nxt
            if cur not in edges:
                break
        if len(pts) > 8:
            out.append(np.array(pts, float))
    return out


def rdp(p, eps):
    if len(p) < 3:
        return p
    a, b = p[0], p[-1]
    d = b - a
    n = np.hypot(*d)
    rel = p - a
    dist = np.abs(d[0] * rel[:, 1] - d[1] * rel[:, 0]) / n if n else np.hypot(rel[:, 0], rel[:, 1])
    i = int(np.argmax(dist))
    if dist[i] > eps:
        return np.vstack([rdp(p[: i + 1], eps)[:-1], rdp(p[i:], eps)])
    return np.array([a, b])


def trace(png, eps):
    """Returns (width, height, path data) for a transparent PNG."""
    a = np.array(Image.open(png).convert("RGBA"))[:, :, 3] > 127
    ys, xs = np.nonzero(a)
    a = a[ys.min() : ys.max() + 1, xs.min() : xs.max() + 1]
    parts = []
    for loop in loops(a):
        i = int(np.argmax(np.hypot(*(loop - loop[0]).T)))
        s = np.vstack([rdp(loop[: i + 1], eps)[:-1], rdp(np.vstack([loop[i:], loop[:1]]), eps)[:-1]])
        if len(s) >= 3:
            parts.append("M" + " ".join(f"{x:.0f} {y:.0f}" for x, y in s) + "Z")
    return a.shape[1], a.shape[0], "".join(parts)


def main():
    if not KIT.is_dir():
        sys.exit(f"brand kit not found: {KIT}")
    icons = ROOT / "assets" / "icon"
    icons.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(KIT / "02-app-icons/windows/netalp.ico", icons / "netalp.ico")
    shutil.copyfile(KIT / "02-app-icons/linux/hicolor/netalp-256x256.png", icons / "netalp-256.png")
    shutil.copyfile(KIT / "02-app-icons/macos/netalp.icns", icons / "netalp.icns")
    shutil.copyfile(KIT / "04-github-and-social/github-repository-banner-dark.png", ROOT / "assets/banner.png")

    ew, eh, emblem = trace(KIT / "01-logos/emblem/netalp-emblem-transparent-black.png", 2.0)
    ww, wh, word = trace(KIT / "01-logos/wordmark/netalp-wordmark-transparent-black.png", 1.0)
    (ROOT / "assets/logo.svg").write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {ew} {eh}">'
        f'<title>Netalp</title><path fill="{NAVY}" fill-rule="evenodd" d="{emblem}"/></svg>\n'
    )
    (ROOT / "src/bin/netalp-gui/brand.rs").write_text(
        "//! Netalp's emblem and wordmark as SVG paths (even-odd fill), traced from\n"
        "//! the NidusByte brand kit by scripts/make_icons.py. Generated: don't edit.\n\n"
        f'pub const EMBLEM_VIEW: &str = "0 0 {ew} {eh}";\n'
        f'pub const EMBLEM: &str = "{emblem}";\n'
        f'pub const WORDMARK_VIEW: &str = "0 0 {ww} {wh}";\n'
        f"pub const WORDMARK_RATIO: f32 = {ww / wh:.4f};\n"
        f'pub const WORDMARK: &str = "{word}";\n'
    )
    print("assets and src/bin/netalp-gui/brand.rs updated")


if __name__ == "__main__":
    main()
