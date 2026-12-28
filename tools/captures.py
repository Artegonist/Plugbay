"""Convert the capture feature's RGBA buffers into reviewable PNG images.

python3 tools/captures.py dist/previews --max-size 1120
Requires Pillow. Originals stay in the capture directory.
"""
import argparse
from pathlib import Path

from PIL import Image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('--max-size', type=int, default=2240)
    args = parser.parse_args()
    if args.max_size < 1:
        parser.error('--max-size must be positive')
    for path in sorted(args.directory.glob('*.rgba')):
        name, size = path.stem.rsplit('-', 1)
        width, height = map(int, size.split('x'))
        shot = Image.frombytes('RGBA', (width, height), path.read_bytes())
        shot.thumbnail((args.max_size, args.max_size), Image.Resampling.LANCZOS)
        dest = path.with_name(name + '.png')
        shot.save(dest, optimize=True)
        print(dest)


if __name__ == '__main__':
    main()
