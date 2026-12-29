#!/usr/bin/env python3
"""Makes the pictures of Ographis from their drawings in crates/og-gui/assets/brand:

- ographis.ico, the icon of ographis.exe and og.exe, in 16, 24, 32, 48, 64 and 256 pixels
  (the two smallest from ographis-small.svg, which has fewer bands so that it stays clear)
- ographis-256.png, the icon of the window
- about.png, the picture at the top of the About window, at twice its size on the screen

Run it from the top folder after changing a drawing:

    python tools/make_icons.py

It needs rsvg-convert (librsvg) and Pillow.
"""

import io
import os
import subprocess

from PIL import Image

DIR = os.path.join("crates", "og-gui", "assets", "brand")


def render(svg, width):
    png = subprocess.check_output(["rsvg-convert", "-w", str(width), os.path.join(DIR, svg)])
    return Image.open(io.BytesIO(png)).convert("RGBA")


def main():
    sizes = [16, 24, 32, 48, 64, 256]
    icons = [render("ographis-small.svg" if s <= 24 else "ographis.svg", s) for s in sizes]
    # The largest first; Pillow writes each size from the image of that size.
    icons[-1].save(os.path.join(DIR, "ographis.ico"), sizes=[(s, s) for s in sizes], append_images=icons[:-1])
    icons[-1].save(os.path.join(DIR, "ographis-256.png"))
    render("about.svg", 760).save(os.path.join(DIR, "about.png"))
    print("Made ographis.ico, ographis-256.png and about.png in", DIR)


if __name__ == "__main__":
    main()
