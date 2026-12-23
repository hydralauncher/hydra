"""Makes the smaller copies of the profile widget pictures.

Usage: python tools/widget-art.py <art.json> <folder>

<art.json> is the list the web app builds its `srcset` from, such as
web/src/pages/profile/profile-widgets/widgets/re4/re4-art.json: each picture
with its size and the widths it is also served in. <folder> is a local copy of
the CDN folder those paths are in. `name.webp` gives `name-640w.webp` next to
it; the original is only read. Needs Pillow.

The CDN keeps files for months, so never upload another picture under a name it
already has: use a new version folder.
"""

import json
import sys
from pathlib import Path

from PIL import Image

QUALITY = 82
LOSSLESS_ALPHA_QUALITY = 100
SLOWEST_SMALLEST_METHOD = 6


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    # A developer runs this by hand and picks the file, so any path is fine.
    pictures = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))  # NOSONAR
    folder = Path(sys.argv[2])
    before = after = 0
    for name, art in pictures.items():
        source = folder / name
        with Image.open(source) as opened:
            image = opened.convert("RGBA" if opened.has_transparency_data else "RGB")
        if image.size != (art["width"], art["height"]):
            sys.exit(f"{name} is {image.size}, not the size in the list")
        before += source.stat().st_size
        for width in art["widths"]:
            if width >= image.width:
                sys.exit(f"{name}: {width} is not smaller than the original")
            height = round(image.height * width / image.width)
            target = source.with_name(f"{source.stem}-{width}w.webp")
            copy = image.resize((width, height), Image.Resampling.LANCZOS)
            copy.save(
                target,
                "WEBP",
                quality=QUALITY,
                alpha_quality=LOSSLESS_ALPHA_QUALITY,
                method=SLOWEST_SMALLEST_METHOD,
            )
            after += target.stat().st_size
            print(f"{target.relative_to(folder)}  {target.stat().st_size // 1024} KB")
    print(f"originals {before // 1024} KB, copies {after // 1024} KB")


if __name__ == "__main__":
    main()
