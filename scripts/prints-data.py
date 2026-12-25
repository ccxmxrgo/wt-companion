"""Rebuild ui/src/prints-data.ts: how the app knows which map it is on and which
WarDevOps layout fits, so it can show their in-game pictures (ui/src/prints.ts).

Per layout that has pictures it keeps a small fingerprint of the map drawing
(24x24 brightness, slow changes removed), where each side starts, and, when
several layouts share one drawing, their capture points. No picture is stored.

Usage (needs Pillow, numpy, scipy): python scripts/prints-data.py <empty work folder>
"""
import base64, json, pathlib, re, sys, urllib.parse, urllib.request
import numpy as np
from PIL import Image, ImageFilter
from scipy import ndimage as nd

SITE = "https://wardevops.github.io/"
N, SIGMA = 24, 3
OUT = pathlib.Path(__file__).resolve().parent.parent / "ui/src/prints-data.ts"
work = pathlib.Path(sys.argv[1])
work.mkdir(parents=True, exist_ok=True)


def get(path):
    f = work / re.sub(r"[^\w.]+", "_", path)
    if not f.exists():
        f.write_bytes(urllib.request.urlopen(SITE + urllib.parse.quote(path), timeout=60).read())
    return f


def fingerprint(im):
    a = np.asarray(im.convert("L").resize((N, N), Image.BOX), float)
    a = (a - nd.gaussian_filter(a, SIGMA))[1:-1, 1:-1]
    a -= a.mean()
    return base64.b64encode(np.round(a / np.abs(a).max() * 127).astype(np.int8).tobytes()).decode()


def blobs(mask, grow, lo, hi):
    lab, n = nd.label(nd.binary_dilation(mask, iterations=grow))
    if not n:
        return []
    size = nd.sum(mask, lab, range(1, n + 1))
    k = 100 / mask.shape[0]
    return [[round(x * k, 1), round(y * k, 1)] for (y, x), s in zip(nd.center_of_mass(mask, lab, range(1, n + 1)), size) if lo < s < hi]


def starts(im):
    """Where the red and the blue tanks are drawn: each side's tank spawns."""
    r, g, b = np.moveaxis(np.asarray(im.convert("RGB"), int), -1, 0)
    return blobs((r > 200) & (g < 50) & (b < 50), 3, 400, 600), blobs((b > 200) & (r < 70) & (g < 100), 3, 400, 600)


# Capture points of the layouts that share one drawing, read off the drawings
# (they are the only thing that differs between them), as % of the grid.
CAPS = {
    "American Desert::domination-1": [[75.8, 30.6], [48.8, 51.4], [29.3, 68.4]],
    "American Desert::battle-1": [[53.3, 43.2], [41.0, 65.3]],
    "American Desert::conquest-1": [[29.3, 68.4]],
    "American Desert::conquest-2": [[48.8, 51.4]],
    "American Desert::conquest-3": [[75.8, 30.6]],
    "Sun City::domination-1": [[16.1, 48.2], [47.6, 48.1], [79.9, 48.1]],
    "Sun City::battle-1": [[61.1, 33.7], [35.0, 64.4]],
    "Sun City::conquest-1": [[16.1, 48.2]],
    "Sun City::conquest-2": [[47.6, 48.1]],
    "Sun City::conquest-3": [[79.9, 48.1]],
    "Darwin Hill::domination-1": [[17.9, 51.9], [47.4, 51.1], [85.9, 48.5]],
    "Darwin Hill::battle-1": [[52.9, 37.4], [41.6, 66.4]],
    "Darwin Hill::conquest-1": [[17.9, 51.9]],
    "Darwin Hill::conquest-2": [[47.4, 51.1]],
    "Darwin Hill::conquest-3": [[85.9, 48.5]],
    "Eastern Europe::domination-1": [[38.0, 64.0], [51.0, 58.9], [65.7, 61.7]],
    "Eastern Europe::domination-2": [[46.2, 46.5], [57.1, 54.5], [46.9, 59.0]],
}

files = {t["path"] for t in json.loads(urllib.request.urlopen(
    "https://api.github.com/repos/WarDevOps/WarDevOps.github.io/git/trees/HEAD?recursive=1", timeout=60).read())["tree"]}
layout = json.loads(get("assets/data/maptactic.json").read_text(encoding="utf-8"))["markers"]
slugs = {m["name"]: m["slug"] for m in json.loads(get("assets/data/map-catalog.json").read_text(encoding="utf-8"))["maps"]}

rows = []
for key in sorted({k.split("|")[0] for k, v in layout.items() if any(i.endswith(".webp") for m in v for i in m.get("commentImages", []))}):
    name, mode = key.split("::")
    kind, no = mode.rsplit("-", 1)
    folder = f"img/{name}/{kind.capitalize()} #{no}/"
    drawing = next(p for p in (f"{folder}{name}.webp", f"img/{name}/{name} new.webp", f"img/{name}/{name}.webp") if p in files)
    im = Image.open(get(drawing))
    red, blue = starts(im)
    assert red and blue, f"no tank spawns found on {drawing}"
    rows.append({"name": name, "slug": slugs[name], "mode": mode, "sig": fingerprint(im), "red": red, "blue": blue, "caps": CAPS.get(key)})
    print(key, red, blue, len(rows[-1]["sig"]))

# One fingerprint per drawing: the layouts of a tied group reuse the first one's.
first = {}
for r in rows:
    if r["caps"]:
        r["sig"] = first.setdefault(r["name"], r["sig"])
OUT.write_text(
    "// Made by scripts/prints-data.py; run it again when WarDevOps adds pictures for a map.\n"
    'import type { Layout } from "./prints";\n\nexport const LAYOUTS: Layout[] = [\n'
    + "".join("  " + json.dumps({k: v for k, v in r.items() if v}, ensure_ascii=False) + ",\n" for r in rows) + "];\n",
    encoding="utf-8", newline="\n")
print(len(rows), "layouts,", OUT.stat().st_size // 1024, "KB")
