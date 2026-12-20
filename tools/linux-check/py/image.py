"""Pixel statistics for the check screenshots.

usage: image.py <command> FILE [FILE]
  blank FILE        print size, colour count and spread; exit 1 when the picture is blank
  compare A B       print the share of pixels that differ clearly; exit 1 above 4 %
  edges FILE        print how many pixels at the edge of the light blue star fills of
                    `paths` blend the fill into the background; exit 1 below 10 %
"""

import sys
from collections import Counter

from PIL import Image, ImageChops, ImageStat


def load(path):
    return Image.open(path).convert("RGB")


def blank(path):
    image = load(path)
    colours = len(image.getcolors(1 << 24) or [])
    spread = max(ImageStat.Stat(image).stddev)
    print(f"{image.width}x{image.height} colours={colours} spread={spread:.1f}")
    return colours >= 16 and spread >= 4.0


def compare(path_a, path_b):
    a, b = load(path_a), load(path_b)
    if a.size != b.size:
        # A window a few pixels apart in size still compares on what both show.
        size = (min(a.width, b.width), min(a.height, b.height))
        a, b = a.crop((0, 0, *size)), b.crop((0, 0, *size))
    difference = ImageChops.difference(a, b).convert("L")
    clear = sum(count for level, count in enumerate(difference.histogram()) if level > 48)
    share = clear / (a.width * a.height)
    print(f"{share * 100:.2f}% of {a.width}x{a.height} pixels differ by more than 48")
    return share <= 0.04


FILL = (56, 189, 248)


def edges(path):
    image = load(path)
    background = Counter(image.getdata()).most_common(1)[0][0]
    span = [f - b for f, b in zip(FILL, background)]
    length = sum(s * s for s in span)
    full = blended = 0
    for pixel in image.getdata():
        offset = [p - b for p, b in zip(pixel, background)]
        t = sum(o * s for o, s in zip(offset, span)) / length
        off_line = max(abs(o - t * s) for o, s in zip(offset, span))
        if off_line > 10:
            continue
        if t > 0.9:
            full += 1
        elif 0.15 < t < 0.85:
            blended += 1
    share = blended / max(full, 1)
    print(f"fill pixels={full} blended edge pixels={blended} ratio={share:.3f} background={background}")
    return full > 200 and share >= 0.10


def main():
    command, files = sys.argv[1], sys.argv[2:]
    ok = {"blank": blank, "compare": compare, "edges": edges}[command](*files)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
