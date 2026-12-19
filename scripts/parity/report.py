"""Lossless, unscaled visual comparisons for the two debug ports."""

import html
import json

from frames import timeline
from PIL import Image, ImageChops


def read(path):
    with Image.open(path) as image:
        return image.convert("RGB")


def crop(image, rect):
    x, y, w, h = rect
    if min(w, h) <= 0 or min(x, y) < 0 or x+w > image.width or y+h > image.height:
        raise ValueError(f"crop {rect} outside {image.size}")
    return image.crop((x, y, x+w, y+h))


def difference(left, right, threshold):
    if left.size != right.size:
        raise ValueError(f"unscaled sizes differ {left.size} vs {right.size}")
    delta = ImageChops.difference(left, right)
    red, green, blue = delta.split()
    hist = ImageChops.lighter(red, ImageChops.lighter(green, blue)).histogram()
    total = left.width * left.height
    stats = dict(pixels=total, changed=total-hist[0], over=sum(hist[threshold+1:]),
                 mae=round(sum((i % 256)*n for i, n in enumerate(delta.histogram())) / (3*total), 5),
                 bounds=delta.getbbox())
    strip = Image.new("RGB", (3*left.width, left.height))
    for i, panel in enumerate((left, right, delta.point(lambda d: min(255, 4*d)))):
        strip.paste(panel, (i*left.width, 0))
    return stats, strip


def compare(folder, name, threshold, baseline=None):
    a, b = [read(folder / f"{name}-{side}.png") for side in ("ij", "jolt")]
    stats, strip = difference(a, b, threshold)
    strip.save(folder / f"{name}.png")
    if baseline:
        for side, current in (("ij", a), ("jolt", b)):
            old = read(baseline / f"{name}-{side}.png")
            stats[side], strip = difference(old, current, threshold)
            strip.save(folder / f"{name}-{side}-drift.png")
    return stats


def report(folder, manifest, threshold, baseline, budget):
    previous = None
    if baseline:
        previous = json.loads((baseline / "run.json").read_text())
        for key in ("suite", "components", "size", "fixture"):
            if manifest[key] != previous[key]:
                raise ValueError(f"incompatible baseline {key}")
    failed = []
    timed = {frame["name"] for frame in manifest["timing"]}
    rows = []
    results = {}
    for name in manifest["components"]:
        stats = compare(folder, name, threshold, baseline)
        results[name] = stats
        summary = (f"{stats['changed']:,} / {stats['pixels']:,} differ, "
                   f"{stats['over']:,} above {threshold}, MAE {stats['mae']:.3f}")
        print(name, summary)
        links = ""
        if previous:
            for side in ("ij", "jolt"):
                count = stats[side]["over"]
                links += f' <a href="{name}-{side}-drift.png">{side} drift {count}px</a>'
                if count > budget and name not in timed:
                    failed.append(f"{name} {side} drift {count}px")
        rows.append(f'<h2>{name}</h2><p>{summary} {links}</p>'
                    f'<a href="{name}.png"><img src="{name}.png"></a>')
    if previous and manifest["anchors"] != previous["anchors"]:
        failed.append("editor or popup moved relative to the frame")
    # Timing is observational. Rendering and PNG encoding block each port, so a requested
    # time alone would make a slow capture look like a slow animation.
    timing = []
    for frame in manifest["timing"]:
        name = frame["name"]
        def label(side):
            t = frame[side]
            return f"{t['start']}–{t['end']} ms · {t['changed']} px · MAE {t['mae']:.2f}"
        timing.append(f'<tr><td><a href="#{name}">{name}</a></td>'
                      f'<td>{label("ij")}</td><td>{label("jolt")}</td></tr>')
    resize = ""
    if "resize" in manifest:
        checks = manifest["resize"]
        resize = (f'<h2>Jolt resize</h2><p>{checks["draws"]} offscreen draws during ten resize requests, '
                  f'median {checks["median_draw_ms"]:.2f} ms. First draw · settled · difference ×4.</p>')
        for name in ("grow", "step", "shrink"):
            count = checks[name]["over"]
            resize += f'<p><a href="{name}.png">{name}</a> · {count} pixels above {threshold}</p>'
            if count > budget:
                failed.append(f"{name} first draw drift {count}px")
        resize += "<h3>Fixed controls during resize</h3><p>Settled reference · first draw at new size · difference ×4.</p>"
        for key, stats in checks["edges"].items():
            resize += f'<a href="{key}.png">{key} ({stats["changed"]} px)</a> · '
            if stats["over"] > budget:
                failed.append(f"{key} drift {stats['over']}px")
    data = dict(threshold=threshold, budget=budget, results=results, failures=failed,
                baseline=str(baseline) if baseline else None)
    (folder / "results.json").write_text(json.dumps(data, indent=2))
    status = " · ".join(failed) or ("Within baseline budget" if previous else "Reference comparison")
    trace = folder / "frames.json"
    page = f"""<!doctype html><meta charset="utf-8"><title>Jolt parity</title>
<style>body{{background:#18191b;color:#eee;font:15px system-ui;margin:32px}}
a{{color:#88bfff}}img{{display:block}}td,th{{padding:5px 18px;text-align:left}}
section{{overflow:auto}}h2{{font-size:18px;margin-top:32px}}</style>
<h1>Jolt visual parity</h1><p>{html.escape(status)}</p>
<p>Community GPU · Jolt · absolute RGB difference ×4. Native pixels throughout.</p>
<p><a href="run.json">Capture metadata</a> · <a href="results.json">Metrics</a></p>
<p>Selection origins in frame pixels · Community {manifest['anchors']['ij']} · Jolt {manifest['anchors']['jolt']}</p>
{timeline(json.loads(trace.read_text())) if trace.exists() else ""}
{resize}
<h2>Scrollbar hover and exit</h2><p>Capture intervals after each event, pixels above {threshold} and mean absolute error from rest. Samples are observational.</p>
<table><tr><th>Target</th><th>Community</th><th>Jolt</th></tr>{''.join(timing)}</table>"""
    for name, row in zip(manifest["components"], rows):
        page += f'<section id="{name}">{row}</section>'
    (folder / "index.html").write_text(page)
    print(folder / "index.html")
    return failed
