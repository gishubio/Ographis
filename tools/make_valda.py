"""Writes examples/valda: the made-up Isle of Valda, for the old map of
examples/isle_of_valda.ographis. In UTM zone 32N (EPSG:32632), out in the North Sea where
there is no land, and nothing in it is real.

- heights.asc: heights in metres on cells of 80 m, the sea 0, a little rough. Turn it into
  heights.tif with Ographis: Input with the coordinate system EPSG:32632 and Output to
  heights.tif.
- land.geojson and sea.geojson: the island and its skerries, and the sea around them.
- cover.geojson: rock, conifer forest, deciduous woods and marsh, by height, slope and noise.
- lakes.geojson: lakes in basins.
- mouths.geojson: the mouths of the six largest rivers, with their names. The rivers
  themselves are found from the heights by Catchments and streams in the model.
- towns.geojson: towns at river mouths, lakes and valleys, whether each is on the mainland.
  The roads between them are found by Cost distance in the model.
- names.geojson: curves in the sea and along the fells, for their names to bend along.
- roses.geojson: two points out at sea, where the map draws compass roses and their lines.

Needs numpy, scipy, scikit-image and shapely.
"""
import json, math, os, sys
import numpy as np
from scipy import ndimage as ndi
from skimage import measure
from shapely.geometry import Polygon, MultiPolygon, LineString, Point, mapping
from shapely.ops import unary_union
from shapely.validation import make_valid

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "examples", "valda")
rng = np.random.default_rng(1726)
W, H, CELL = 800, 580, 80.0
X0, Y0 = 268000.0, 6352000.0  # lower left corner
gx = lambda c: X0 + (c + 0.5) * CELL
gy = lambda r: Y0 + (H - r - 0.5) * CELL


def fbm(beta, seed):
    """Noise with a power spectrum of 1/f^beta, scaled to -1..1."""
    r = np.random.default_rng(seed)
    fy = np.fft.fftfreq(H)[:, None]
    fx = np.fft.fftfreq(W)[None, :]
    f = np.sqrt(fx * fx + fy * fy)
    f[0, 0] = 1
    spec = (r.normal(size=(H, W)) + 1j * r.normal(size=(H, W))) / f ** (beta / 2)
    spec[0, 0] = 0
    n = np.real(np.fft.ifft2(spec))
    return n / np.abs(n).max()


yy, xx = np.mgrid[0:H, 0:W]
u, v = xx / W, yy / H
# The outline of the island: an ellipse leaning a little, warped by noise.
warp1, warp2 = fbm(2.3, 11), fbm(2.3, 12)
uw, vw = u + 0.13 * warp1, v + 0.13 * warp2
ang = math.radians(-18)
cx, cy = 0.50, 0.52
du, dv = (uw - cx), (vw - cy) * H / W
ru = du * math.cos(ang) - dv * math.sin(ang)
rv = du * math.sin(ang) + dv * math.cos(ang)
d = np.sqrt((ru / 0.40) ** 2 + (rv / 0.25) ** 2)
base = 1.0 - d  # > 0 inside the ellipse
# A bay cut into the south-west and a sound in the north-east.
for (bx, by, br, depth) in [(0.30, 0.80, 0.10, 0.60), (0.74, 0.20, 0.07, 0.55), (0.13, 0.42, 0.06, 0.45), (0.58, 0.86, 0.05, 0.45)]:
    base -= depth * np.exp(-(((u - bx) ** 2 + ((v - by) * H / W) ** 2) / br ** 2))
# Islands off the coast.
for (bx, by, br, hgt) in [(0.08, 0.20, 0.025, 0.5), (0.11, 0.26, 0.015, 0.45), (0.90, 0.75, 0.03, 0.55), (0.94, 0.68, 0.015, 0.4), (0.46, 0.92, 0.02, 0.45), (0.86, 0.12, 0.02, 0.4), (0.05, 0.62, 0.018, 0.45)]:
    base = np.maximum(base, hgt - (np.sqrt((u - bx) ** 2 + ((v - by) * H / W) ** 2) / br) * 0.5 + 0.06 * fbm(2.0, int(bx * 100)))

# A range of fells along a curve from the north-west to the east.
t = np.linspace(0, 1, 400)
ridge_x = 0.22 + 0.55 * t
ridge_y = 0.40 - 0.10 * np.sin(t * math.pi) + 0.08 * t
pts = np.stack([ridge_x * W, ridge_y * H], 1)
dist = ndi.distance_transform_edt(np.ones((H, W)))  # placeholder size
mask = np.ones((H, W), bool)
for px, py in pts:
    mask[int(py), int(px)] = False
dist = ndi.distance_transform_edt(mask) * CELL  # metres from the ridge line
ridge = np.exp(-(dist / 3600.0) ** 2) * (0.7 + 0.3 * fbm(2.0, 24))
ridged = (1 - np.abs(fbm(2.0, 21))) ** 2  # sharp crests
detail = fbm(2.0, 22)
land = np.clip(base, -1, 1)
h = 420 * np.sign(land) * np.abs(land) ** 1.4 + 1250 * ridge * (0.45 + 0.7 * ridged) * np.clip(base * 3, 0, 1) + 110 * detail
h += 60 * fbm(1.6, 23) * np.clip(base * 4, 0, 1)
h = ndi.gaussian_filter(h, 0.8)
# Lowlands rolling gently, so that only hills and fells get hachures.
soft = ndi.gaussian_filter(h, 3.0)
wgt = np.clip((h - 250) / 350, 0, 1)
h = np.where(h > 0, wgt * h + (1 - wgt) * np.maximum(soft, 1), h)
# Slopes that run evenly, so that the hachures follow them in rows.
h = np.where(h > 0, np.maximum(ndi.gaussian_filter(h, 1.6), 1), h)
# The sea floor: gently down from the coast.
sea = h <= 0
h[sea] = np.maximum(h[sea] * 0.25, -120)

# Lakes: basins at chosen places, flat at their level.
lake_sites = [(0.42, 0.62, 18, 10, 20), (0.62, 0.55, 14, 7, -15), (0.33, 0.30, 9, 6, 40), (0.80, 0.48, 10, 6, 60), (0.55, 0.70, 8, 5, 0)]
lakes_mask = np.zeros((H, W), bool)
lake_polys = []
for (lx, ly, ax, ay, rot) in lake_sites:
    c0, r0 = lx * W, ly * H
    a = math.radians(rot)
    ex = ((xx - c0) * math.cos(a) + (yy - r0) * math.sin(a)) / ax
    ey = (-(xx - c0) * math.sin(a) + (yy - r0) * math.cos(a)) / ay
    blob = (ex ** 2 + ey ** 2) < 1 + 0.35 * fbm(2.4, int(lx * 1000))
    blob &= h > 5
    if blob.sum() < 20:
        continue
    level = np.percentile(h[blob], 20)
    h[blob] = level - 3
    lakes_mask |= blob
h_land = h.copy()

# ---------- Polygons from masks ----------
def to_xy(rings):
    return [(gx(c), gy(r)) for r, c in rings]


def polygons(mask, smooth=0.0, min_area=0.0, simplify=30.0):
    m = mask.astype(float)
    if smooth > 0:
        m = ndi.gaussian_filter(m, smooth)
    m = np.pad(m, 1)
    rings = measure.find_contours(m, 0.5)
    outer, holes = [], []
    for ring in rings:
        ring = ring - 1
        if len(ring) < 4:
            continue
        p = Polygon(to_xy(ring))
        if not p.is_valid:
            p = make_valid(p).buffer(0)
        if p.is_empty:
            continue
        # A ring around land, or around a hole in it: by what lies inside.
        rp = p.representative_point()
        c = int(round((rp.x - X0) / CELL - 0.5))
        r = int(round(H - (rp.y - Y0) / CELL - 0.5))
        inside = m[min(max(r + 1, 0), H + 1), min(max(c + 1, 0), W + 1)] > 0.5
        (outer if inside else holes).append(p)
    result = []
    for o in outer:
        hs = [hh for hh in holes if o.contains(hh.representative_point()) and hh.area < o.area]
        poly = o
        for hh in hs:
            poly = poly.difference(hh)
        result.append(poly)
    geoms = []
    for g in result:
        for p in getattr(g, "geoms", [g]):
            if p.area >= min_area:
                geoms.append(p.simplify(simplify, preserve_topology=True))
    return geoms


def chaikin(coords, n=2):
    pts = list(coords)
    for _ in range(n):
        out = [pts[0]]
        for a, b in zip(pts[:-1], pts[1:]):
            out.append((0.75 * a[0] + 0.25 * b[0], 0.75 * a[1] + 0.25 * b[1]))
            out.append((0.25 * a[0] + 0.75 * b[0], 0.25 * a[1] + 0.75 * b[1]))
        out.append(pts[-1])
        pts = out
    return pts


def feature(geom, **props):
    return {"type": "Feature", "properties": props, "geometry": mapping(geom)}


def write(name, feats):
    fc = {"type": "FeatureCollection", "name": name,
          "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32632"}}, "features": feats}
    s = json.dumps(fc, ensure_ascii=False)
    # Coordinates to whole metres, to keep the file small.
    import re
    s = re.sub(r"(\d+\.\d)\d+", lambda m: str(round(float(m.group(0)))), s)
    open(f"{OUT}/{name}.geojson", "w", encoding="utf-8").write(s + "\n")
    print(name, len(feats), len(s) // 1024, "KB")


land_mask = h > 0
land_polys = polygons(land_mask | lakes_mask, smooth=0.7, min_area=150000, simplify=25)
land_geom = unary_union(land_polys)
mainland = max(land_polys, key=lambda p: p.area)

# Land cover, by height, slope and noise.
slope = np.hypot(*np.gradient(h, CELL)) * 100
n1, n2, n3 = fbm(2.3, 31), fbm(2.5, 32), fbm(2.4, 33)
inland = land_mask & ~lakes_mask
ndist = ndi.distance_transform_edt(inland) * CELL
rock = inland & (h > 760 + 120 * n1)
conifer = inland & ~rock & (h > 190 + 90 * n2) & (h < 700) & (n1 > -0.15) & (ndist > 400)
decid = inland & ~rock & ~conifer & (h < 260) & (n2 > 0.08) & (ndist > 300)
marsh = inland & ~rock & ~conifer & ~decid & (h < 80) & (slope < 4) & (n3 > 0.2) & (ndist > 150)
cover = []
for kind, m, sm in [("rock", rock, 1.0), ("conifer", conifer, 1.2), ("deciduous", decid, 1.2), ("marsh", marsh, 1.0)]:
    for p in polygons(m, smooth=sm, min_area=400000, simplify=40):
        p = p.intersection(land_geom)
        for q in getattr(p, "geoms", [p]):
            if q.geom_type == "Polygon" and q.area > 300000:
                cover.append((kind, q))

lake_geoms = polygons(lakes_mask, smooth=0.8, min_area=100000, simplify=20)

# ---------- Rivers ----------
# Fill pits, then let water run to the lowest neighbour.
from heapq import heappush, heappop
# A little roughness on the land, so that rivers wind over flat ground: it goes into the
# heights that are written, so that Catchments and streams finds the same rivers.
rough = np.where(h > 0, np.maximum(h + 6 * fbm(1.8, 41), 1), 0)
filled = rough.copy()
seen = np.zeros((H, W), bool)
pq = []
for r in range(H):
    for c in range(W):
        if r in (0, H - 1) or c in (0, W - 1) or h[r, c] <= 0:
            heappush(pq, (h[r, c], r, c))
            seen[r, c] = True
nb = [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)]
while pq:
    z, r, c = heappop(pq)
    for dr, dc in nb:
        rr, cc = r + dr, c + dc
        if 0 <= rr < H and 0 <= cc < W and not seen[rr, cc]:
            seen[rr, cc] = True
            filled[rr, cc] = max(filled[rr, cc], z + 0.01)
            heappush(pq, (filled[rr, cc], rr, cc))
down = np.full((H, W, 2), -1, int)
order = np.argsort(-filled, axis=None)
acc = np.ones((H, W))
for idx in order:
    r, c = divmod(int(idx), W)
    if h[r, c] <= 0:
        continue
    best, br, bc = filled[r, c], -1, -1
    for dr, dc in nb:
        rr, cc = r + dr, c + dc
        if 0 <= rr < H and 0 <= cc < W:
            dz = (filled[r, c] - filled[rr, cc]) / (1.414 if dr and dc else 1)
            if filled[rr, cc] < best or (br < 0 and filled[rr, cc] <= best):
                if filled[rr, cc] < best:
                    best, br, bc = filled[rr, cc], rr, cc
    if br >= 0:
        down[r, c] = (br, bc)
        acc[br, bc] += acc[r, c]
T = 900  # cells upstream for a river
stream = (acc >= T) & (h > 0)
# Lines from each source down to the sea or a larger river.
ups = np.zeros((H, W), int)
for r, c in zip(*np.nonzero(stream)):
    br, bc = down[r, c]
    if br >= 0 and stream[br, bc]:
        ups[br, bc] += 1
done = np.zeros((H, W), bool)
rivers = []
sources = sorted(zip(*np.nonzero(stream & (ups == 0))), key=lambda rc: -acc[rc])
# Strahler order.
strahler = np.zeros((H, W), int)
for idx in order:
    r, c = divmod(int(idx), W)
    if not stream[r, c]:
        continue
    if strahler[r, c] == 0:
        strahler[r, c] = 1
    br, bc = down[r, c]
    if br >= 0 and stream[br, bc]:
        s0 = strahler[br, bc]
        s1 = strahler[r, c]
        strahler[br, bc] = s1 + 1 if s0 == s1 else max(s0, s1)
segments = []
for r, c in sources:
    path = [(r, c)]
    cur = (r, c)
    while True:
        br, bc = down[cur]
        if br < 0:
            break
        path.append((br, bc))
        if h[br, bc] <= 0 or done[br, bc]:
            break
        done[br, bc] = True
        cur = (br, bc)
    if len(path) >= 6:
        segments.append(path)
river_feats = []
for path in segments:
    coords = [(gx(c), gy(r)) for r, c in path]
    line = LineString(chaikin(LineString(coords).simplify(60).coords, 3))
    # Out of lakes: the parts inside a lake are left out.
    for lk in lake_geoms:
        line = line.difference(lk)
    o = int(max(strahler[r, c] for r, c in path))
    for part in getattr(line, "geoms", [line]):
        if part.length > 1500:
            river_feats.append((part, o, float(acc[path[-2]])))

# The mouths of the largest rivers, with their names: Catchments and streams finds the
# rivers themselves from the heights, and gives each the name of its mouth.
river_names = ["River Wend", "Silverburn", "River Ash", "Black Water", "River Lyme", "Fellbeck"]
outlets = []
for r, c in zip(*np.nonzero(stream)):
    br, bc = down[r, c]
    if br >= 0 and h[br, bc] <= 0:
        outlets.append((float(acc[r, c]), r, c))
outlets.sort(reverse=True)
river_mouths = []
for a, r, c in outlets:
    p = Point(gx(c), gy(r))
    if all(p.distance(q) > 5000 for q, _ in river_mouths):
        river_mouths.append((p, river_names[len(river_mouths)]))
    if len(river_mouths) == len(river_names):
        break

# ---------- Towns ----------
coast = mainland.exterior
mouths = []
for i, (ln, o, a) in enumerate(river_feats):
    end = Point(ln.coords[-1])
    if end.distance(land_geom.boundary) < 400 and a > 2500:
        mouths.append(end)
town_names = ["Kingsharbour", "Saltby", "Northwick", "Westerhaven", "Ravensholm", "Oakmere", "Fellbridge",
              "Marsham", "Eastmouth", "Hollowdale", "Stormness", "Brightwater", "Gullscar", "Thornby"]
sites = []
for m in mouths:
    if all(m.distance(s) > 7000 for s in sites):
        sites.append(m)
# Lake shores and inland valleys.
for lk in lake_geoms:
    p = Point(lk.exterior.coords[0])
    if all(p.distance(s) > 6000 for s in sites):
        sites.append(p)
cand = list(zip(*np.nonzero(inland & (h < 160) & (slope < 4))))
rng.shuffle(cand)
for r, c in cand:
    p = Point(gx(c), gy(r))
    if len(sites) >= len(town_names):
        break
    if all(p.distance(s) > 9000 for s in sites) and p.within(mainland.buffer(-800)):
        sites.append(p)
sites = sites[: len(town_names)]
# The largest town on the biggest river mouth.
towns = []
for i, p in enumerate(sites):
    pop = int(18000 / (1 + i * 0.9) + rng.integers(200, 900))
    kind = "city" if i == 0 else ("town" if i < 6 else "village")
    towns.append((town_names[i], kind, pop, p))

# ---------- Names to write ----------
minx, miny, maxx, maxy = X0, Y0, X0 + W * CELL, Y0 + H * CELL
def curve(points):
    return LineString(chaikin(points, 4))
names = [
    ("THE NORTHERN OCEAN", "sea", curve([(minx + 9000, maxy - 2600), (minx + 24000, maxy - 600), (minx + 40000, maxy - 700), (minx + 55000, maxy - 3600)])),
    ("THE SOUTHERN DEEPS", "sea", curve([(minx + 40000, miny + 2200), (minx + 50000, miny + 4200), (minx + 60000, miny + 8000)])),
    ("THE WESTERN SOUND", "sea", curve([(minx + 2500, miny + 31000), (minx + 4000, miny + 20000), (minx + 8500, miny + 11500)])),
    ("Bay of Storms", "bay", None),
    ("THE GREY FELLS", "range", LineString(chaikin([(gx(x * W), gy(y * H)) for x, y in zip(ridge_x[40:380:40], ridge_y[40:380:40])], 3))),
]
sea_poly = Polygon([(minx, miny), (maxx, miny), (maxx, maxy), (minx, maxy)]).difference(land_geom)
# Two compass roses out at sea, as on old sea charts: the map draws them and their lines.
roses = [Point(minx + 6500, maxy - 6500), Point(maxx - 9000, miny + 9000)]

# Features out.
write("land", [feature(p, kind="land") for p in land_polys])
write("sea", [feature(sea_poly, kind="sea", name="The Northern Ocean")])
write("cover", [feature(p, kind=k) for k, p in cover])
write("lakes", [feature(p, kind="lake", name=nm) for p, nm in zip(sorted(lake_geoms, key=lambda g: -g.area), ["Long Mere", "Oakmere Water", "Ravens Tarn", "Still Water", "Brightwater"])])
write("mouths", [feature(p, kind="mouth", name=n) for p, n in river_mouths])
symbols = {"city": "castle", "town": "religious-christian", "village": "village"}
on_mainland = lambda p: "yes" if p.within(mainland.buffer(200)) else "no"
write("towns", [feature(p, name=n, kind=k, population=pop, symbol=symbols[k], mainland=on_mainland(p)) for n, k, pop, p in towns])
write("roses", [feature(p, kind="rose") for p in roses])
write("names", [feature(g, name=n, kind=k) for n, k, g in names if g is not None])

# The heights, as an ASCII grid (sea 0), to be turned into a GeoTIFF by Ographis.
hh = rough.round().astype(int)
with open(f"{OUT}/heights.asc", "w") as f:
    f.write(f"ncols {W}\nnrows {H}\nxllcorner {X0}\nyllcorner {Y0}\ncellsize {CELL}\nNODATA_value -9999\n")
    for row in hh:
        f.write(" ".join(map(str, row)) + "\n")
print("height", int(h.max()), "land share", round(land_mask.mean(), 2), "towns", len(towns), "mouths", len(river_mouths), "cover", {k: sum(1 for kk, _ in cover if kk == k) for k in ["rock", "conifer", "deciduous", "marsh"]})
