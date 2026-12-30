"""Regenerate software previews from black/white renders (requires Pillow).

PLUGBAY_CAPTURE=dist/posters PLUGBAY_POSTERS=1 cargo run --features capture -- --mock
python3 tools/models/posters.py
"""
import argparse
from pathlib import Path

from PIL import Image, ImageChops, ImageOps

ROOT = Path(__file__).resolve().parents[2]
DEST = ROOT / 'crates/plugbay-ui/assets/devices'


def load(path):
    w, h = map(int, path.stem.split('-')[-1].split('x'))
    radius = round(w * 250 / 1120)
    buffer = Image.frombytes('RGBA', (w, h), path.read_bytes())
    return buffer.crop((w//2-radius, h//2-radius, w//2+radius, h//2+radius)).convert('RGB')


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('directory', nargs='?', type=Path, default=ROOT / 'dist/posters')
parser.add_argument('--prefix', default='')
args = parser.parse_args()
for path in sorted(args.directory.glob(args.prefix + '*-0-*.rgba')):
    name, size = path.stem.split('-0-')
    black = load(path)
    white = load(path.with_name(f'{name}-1-{size}.rgba'))
    # Reconstruct alpha in the same linear space as the MSAA resolve.
    linear = [round(255 * (x/255)**2.2) for x in range(256)]
    diff = ImageChops.subtract(white.point(linear*3), black.point(linear*3))
    alpha = ImageOps.invert(diff.convert('L'))
    assert 0 < alpha.getbbox()[0] < black.width//2 and alpha.getextrema() == (0, 255), name
    coverage = alpha.point(lambda a: round(255*(a/255)**(1/2.2)))
    result = Image.merge('RGBa', (*black.split(), coverage)).convert('RGBA')
    result.putalpha(alpha)
    result.thumbnail((640, 640), Image.Resampling.LANCZOS)
    result.save(DEST / f'{name}.webp', quality=95, method=6)
    print(name, result.size, result.getbbox())
