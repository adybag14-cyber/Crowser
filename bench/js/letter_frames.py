"""Check a warmed language capture benchmark and write its local report."""
from argparse import ArgumentParser
from collections import defaultdict
from hashlib import sha256
import json
import math
from pathlib import Path
import random
from statistics import median
from PIL import Image, ImageChops

NAMES = ['previous', 'crowser', 'blood', 'chrome']
COLS = ['Dev.79', 'Dev.89', 'Blood 0.1.12', 'Chrome 151']
EXPECTED = [
  '4b6fd785b9ec62c6ccce6146154f7f9748741b50b8bf06607831f3328d65520f',
  'a320a12d7d6e4c04e1c926d14beab8dde147215a21a4d9b9b8331e71e78830f4',
  'd524402e482037fadcc42c19e8c83285f8bb3b5443ee7105deafb7d771e08c08',
  '7b719beae531fa7a2d17e07e7f3482052e0e35c4ef763eb5d5c0761a73cd4010'
]


def inspect(path, red):
    blob = path.read_bytes()
    image = Image.open(path).convert('RGB')
    assert image.size == (480, 292)
    assert image.getpixel((240, 289)) == (red, 33, 129), (path, red, image.getpixel((240, 289)))
    image = image.convert('L')
    def ink(row, col):
        x, y = col*48, row*48
        tile = image.crop((x, y, x+48, y+48))
        box = ImageChops.invert(tile).getbbox()
        if not box:
            return None
        cut = tile.crop(box)
        return cut.size, sha256(cut.tobytes()).digest()
    counts = []
    for row in range(6):
        controls = {None, ink(row, 0), ink(row, 9)}
        counts.append(len({ink(row, i) for i in range(1, 9)} - controls))
    return dict(png_sha256=sha256(blob).hexdigest(), counts=counts, valid=min(counts)==8)


def compare(a, b):
    # Resample complete pairs. Trial number identifies the matched observations.
    assert len(a) == len(b) == 12
    rng = random.Random(301)
    ratios = []
    for _ in range(2000):
        indices = rng.choices(range(len(a)), k=len(a))
        ratios.append(median(a[i] for i in indices) / median(b[i] for i in indices))
    ratios.sort()
    low, high = ratios[49], ratios[1949]
    return dict(median=median(a)/median(b), low=low, high=high,
                outcome='faster' if low > 1 else 'slower' if high < 1 else 'unclear')


def verify(src):
    data = json.loads((src/'raw.json').read_bytes())
    assert set(data['identities']) == set(NAMES)
    for name, sha in zip(NAMES, EXPECTED):
        ident = data['identities'][name]
        assert sha in ident.values(), (name, ident)
    pages = data['examples']
    assert len(pages) == len(dict(pages)) == 12
    assert len(data['results']) == 14*12*4
    groups = defaultdict(list)
    for index, rec in enumerate(data['results']):
        turn, pos = divmod(index, 48)
        idx = (turn + pos//4)%12
        lang = pages[idx][0]
        name = NAMES[data['order'][(turn+idx)%4][pos%4]]
        assert rec['id'] == name and rec['turn'] == turn and rec['lang'] == lang
        assert lang.isascii() and lang.replace('-', '').isalpha()
        image = f"{name}-{turn}-{lang}.png"
        assert rec['image'] == image and rec['red'] == 30+12*turn+idx
        assert math.isfinite(rec['elapsed']) and rec['elapsed'] > 0
        rec.update(inspect(src/image, rec['red']))
        groups[lang, name].append(rec)
    summaries = {}
    for tag, _ in pages:
        samples = {key: groups[tag, key] for key in NAMES}
        assert all(len(v)==14 for v in samples.values())
        times = {key:[r['elapsed'] for r in v[2:]] for key, v in samples.items()}
        valid = {key:sum(r['valid'] for r in v) for key, v in samples.items()}
        score = {key:median(v) for key, v in times.items() if valid[key] == 14}
        pairs = {key:compare(times[key], times['crowser']) for key in NAMES
                 if key != 'crowser' and key in score and 'crowser' in score}
        summaries[tag] = dict(valid=valid, score=score, pairs=pairs)
    return data, summaries


def main():
    parser = ArgumentParser()
    parser.add_argument('source', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    data, summaries = verify(args.source)
    if not args.check:
        args.output.mkdir(exist_ok=True)

    def write(path, blob):
        file = args.output/path
        if args.check or file.exists():
            assert blob == file.read_bytes()
        else:
            file.write_bytes(blob)
    text = ['# Live language rendering and PNG capture', '',
        'These are local developer measurements of a warmed tab under Linux. The browser changes the language and 60 text cells, reads geometry and returns a fresh 480 by 292 PNG through DevTools. The time includes both round trips. The same Ubuntu Noto core and CJK files were available at the system font path for each process. A browser can still choose its bundled faces.', '',
        'Each row of eight letters must yield eight distinct cropped pixel patterns after excluding blank cells and the two unmapped controls. Each of the six rows has a different rotation. All 14 frames must pass, including both warmups. The check also verifies a unique frame color and geometry. Missing cells, stale images and repeated boxes cannot qualify for timing credit. Passing this check alone does not establish correct shaping.', '',
        '## Median milliseconds', '',
        'Each measurement uses 12 rounds after two warmups. The order rotates to give each browser three trials in each position for each language. A dash means the rendered samples failed the pixel check. Open a language for the actual captured frame from dev.89.', '',
        '| Language | ' + ' | '.join(COLS) + ' |',
        '| --- | ---: | ---: | ---: | ---: |']
    for lang, r in summaries.items():
        cells = [f"{r['score'][n]:.2f}" if n in r['score'] else '—' for n in NAMES]
        text.append(f"| [{lang}](crowser-2-{lang}.png) | " + ' | '.join(cells) + ' |')
    text.extend(['', '## Valid frames and sample captures', '',
        '| Frames out of 14 | ' + ' | '.join(COLS) + ' |',
        '| --- | ---: | ---: | ---: | ---: |'])
    for lang, r in summaries.items():
        cells = []
        for n in NAMES:
            image = f'{n}-2-{lang}.png'
            write(image, (args.source/image).read_bytes())
            cells.append(f"[{r['valid'][n]}]({image})")
        text.append(f"| {lang} | " + ' | '.join(cells) + ' |')
    text.extend(['', '## Paired comparisons', '',
        'Each ratio is the other browser’s median divided by dev.89’s median. Intervals use 2,000 paired bootstrap samples at 95% for each measurement. Faster and slower both describe dev.89. Inconclusive results remain separate. No result here is a framework benchmark or WPT pass.', '',
        '| Language | Dev.79 | Blood 0.1.12 | Chrome 151 |',
        '| --- | ---: | ---: | ---: |'])
    for lang, r in summaries.items():
        cells = []
        for n in ('previous', 'blood', 'chrome'):
            p = r['pairs'].get(n)
            cells.append(f"{p['median']:.2f} ({p['low']:.2f}–{p['high']:.2f}) {p['outcome']}" if p else '—')
        text.append(f"| {lang} | " + ' | '.join(cells) + ' |')
    text.extend(['', '[All frame times, validated cell counts and image hashes](observations.json) · [Medians and pair intervals](statistics.json)', ''])
    write('observations.json', (json.dumps(data, ensure_ascii=False, indent=2)+'\n').encode())
    write('statistics.json', (json.dumps(summaries, indent=2)+'\n').encode())
    write('README.md', '\n'.join(text).encode())
    for name in NAMES:
        print(name, sum(name in r['score'] for r in summaries.values()), 'languages')
    for name in ('previous', 'blood', 'chrome'):
        print('dev.89 against', name, {kind:sum(r['pairs'].get(name, {}).get('outcome')==kind
            for r in summaries.values()) for kind in ('faster','slower','unclear')})


if __name__ == '__main__':
    main()
