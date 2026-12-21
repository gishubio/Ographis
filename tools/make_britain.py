"""Makes the data of the example britain_bedrock.ographis: the bedrock of Great Britain, Northern
Ireland and the Isle of Man, in the British National Grid (EPSG:27700).

    python3 tools/make_britain.py [folder] [cache]

writes to examples/britain/ or the folder given, and keeps what it reads from the internet in
the cache folder (a folder in the temporary folder when none is given), so that it is read
once. It needs the GDAL command line tools (ogr2ogr, gdalbuildvrt, gdalwarp) and the Python
package shapely. It reads:

- the bedrock, the dykes and the faults of BGS Geology 625k, of Great Britain, Northern Ireland
  and the Isle of Man, (DiGMapGB-625) from the OGC API of
  the British Geological Survey, under the Open Government Licence: "Contains British
  Geological Survey materials © UKRI 2026";
- the heights of Copernicus GLO-90 (© DLR e.V. 2010–2014 and © Airbus Defence and Space GmbH
  2014–2018, provided under COPERNICUS by the European Union and ESA) from Amazon S3;
- the countries and towns of Natural Earth (public domain) from GitHub.

It writes:

- bedrock.geojson: the bedrock, the areas of a unit that touch made one, each part on its
  own, with `unit` (a code such as J1), `period` (its name in the legend), `kind`
  (sedimentary, metamorphic, volcanic or intrusive), `rock` (limestone, volcanic, granite or
  empty, for the patterns), `ma_old` and `ma_young` (its age in millions of years). The unit
  is the age of the rock, as the period in the middle of its range of ages; intrusions are
  units of their own by their rock. To 10 m, simplified to 150 m all together, so that the
  areas still meet.
- dykes.geojson: the dykes on the land, with their period.
- faults.geojson: the faults on the land, with `kind` fault or thrust.
- heights.tif: the heights, 500 m cells, in metres; the sea is 0, a height, so that a section
  crosses it at sea level.
- land.geojson: the land around: Ireland and France.
- places.geojson: towns of Natural Earth in the United Kingdom, with `name` and `rank`.
- profile.geojson: the line of the section across Great Britain, from Lewis to Kent.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request

from shapely import coverage_simplify, make_valid, union_all
from shapely.geometry import LineString, box, mapping, shape

OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "examples", "britain")
CACHE = sys.argv[2] if len(sys.argv) > 2 else os.path.join(tempfile.gettempdir(), "og-britain-cache")
os.makedirs(OUT, exist_ok=True)
os.makedirs(CACHE, exist_ok=True)
# The map: Great Britain with Orkney, without Shetland, in metres of the National Grid.
AREA = box(-60000, -20000, 700000, 1060000)


def page(coll, off, size):
    """A page of features of a collection of the OGC API of the BGS, from the cache if read before."""
    path = os.path.join(CACHE, f"{coll}_{off}_{size}.json")
    if os.path.exists(path):
        return json.load(open(path))
    for _ in range(3):
        try:
            time.sleep(1.0)
            url = f"https://ogcapi.bgs.ac.uk/collections/{coll}/items?f=json&limit={size}&offset={off}"
            data = urllib.request.urlopen(url, timeout=300).read()
            d = json.loads(data)
            open(path, "wb").write(data)
            return d
        except Exception as e:  # a page too large for one answer, or the service busy
            print("again:", coll, off, size, e)
            time.sleep(20 if getattr(e, "code", 0) in (429, 503) else 3)
    return None


def collection(coll, size=500):
    """All features of a collection, in pages; a page too large is read in smaller ones."""
    out, off = [], 0
    while True:
        d = page(coll, off, size)
        if d is None:
            got = 0
            step = max(1, size // 10)
            for sub in range(off, off + size, step):
                e = page(coll, sub, step)
                parts = e["features"] if e else [f for one in range(sub, sub + step) for f in ((page(coll, one, 1) or {}).get("features", []))]
                out += parts
                got += len(parts)
            if got < size:
                return out
        else:
            out += d["features"]
            if d.get("numberReturned", 0) < size:
                return out
        off += size


def to_grid(features, name, simplify=100):
    """Features in WGS 84 in the National Grid, through ogr2ogr, simplified to so many metres."""
    src = os.path.join(CACHE, name + "_wgs84.geojson")
    dst = os.path.join(CACHE, name + "_bng.geojson")
    json.dump({"type": "FeatureCollection", "features": features}, open(src, "w"))
    if os.path.exists(dst):
        os.remove(dst)
    subprocess.run(["ogr2ogr", "-q", "-f", "GeoJSON", "-s_srs", "EPSG:4326", "-t_srs", "EPSG:27700", dst, src], check=True)
    out = json.load(open(dst))["features"]
    if simplify > 0:
        for f in out:
            if f["geometry"]:
                f["geometry"] = mapping(shape(f["geometry"]).simplify(simplify))
    return out


def rounded(c):
    if isinstance(c, (list, tuple)):
        return [rounded(x) for x in c]
    return int(round(c / 10.0) * 10)


def write(name, feats):
    for f in feats:
        f["geometry"]["coordinates"] = rounded(f["geometry"]["coordinates"])
    with open(os.path.join(OUT, name + ".geojson"), "w", encoding="utf-8") as fh:
        json.dump({"type": "FeatureCollection", "name": name, "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::27700"}},
                   "features": feats}, fh, ensure_ascii=False, separators=(",", ":"))
    print(name, len(feats))


# ---------- The units of the legend, from the youngest, with the colours of the International
# Commission on Stratigraphy and their ages in millions of years. ----------
PERIODS = [
    ("N", "Neogene and Quaternary", 0, 23.0),
    ("Pg", "Palaeogene", 23.0, 66.0),
    ("K2", "Late Cretaceous: the Chalk", 66.0, 100.5),
    ("K1", "Early Cretaceous", 100.5, 145.0),
    ("J3", "Late Jurassic", 145.0, 161.5),
    ("J2", "Middle Jurassic", 161.5, 174.7),
    ("J1", "Early Jurassic", 174.7, 201.4),
    ("T", "Triassic", 201.4, 251.9),
    ("P", "Permian", 251.9, 298.9),
    ("C2", "Late Carboniferous: Coal Measures", 298.9, 323.2),
    ("C1", "Early Carboniferous: Carboniferous Limestone", 323.2, 358.9),
    ("D", "Devonian: Old Red Sandstone", 358.9, 419.2),
    ("S", "Silurian", 419.2, 443.8),
    ("O", "Ordovician", 443.8, 485.4),
    ("Cm", "Cambrian", 485.4, 538.8),
]
DALRADIAN = ("GRAMPIAN GROUP", "APPIN GROUP", "ARGYLL GROUP", "SOUTHERN HIGHLAND GROUP", "BOUNDARY ZONE COMPLEX", "DALRADIAN")
MOINE = ("MORAR GROUP", "GLENFINNAN GROUP", "LOCH EIL GROUP", "MOINE SUPERGROUP", "QUEYFIRTH GROUP")
TORRIDONIAN = ("TORRIDON GROUP", "SLEAT GROUP", "STOER GROUP")
PRECAMBRIAN = [
    ("Ndr", "Dalradian", 538.8, 800.0),
    ("Nmo", "Moine", 800.0, 1000.0),
    ("Mto", "Torridonian", 1000.0, 1200.0),
    ("Ppr", "Palaeoproterozoic", 1600.0, 2500.0),
    ("Ale", "Lewisian gneiss", 2500.0, 3100.0),
]


def number(v):
    try:
        return float(v)
    except (TypeError, ValueError):
        return None


def unit_of(p):
    """The unit of an area of bedrock, its kind and the rock its pattern shows."""
    rock = p["rcs_d"] or ""
    lex = p["lex_d"] or ""
    intrusion = p["rank"] == "INTRUSION" or lex.startswith("UNNAMED IGNEOUS INTRUSION")
    volcanic = any(w in rock for w in ("LAVA", "TUFF", "PYROCLASTIC", "VOLCANICLASTIC")) or lex.startswith("UNNAMED EXTRUSIVE")
    limestone = rock.startswith(("LIMESTONE", "METALIMESTONE", "DOLOMIT"))
    if intrusion and not volcanic:
        if "ULTRAMAF" in rock:
            return "Ium", "intrusive", ""
        if "FELSIC" in rock or "SYENITIC" in rock:
            return "Ife", "intrusive", "granite"
        return "Ima", "intrusive", ""
    pattern = "volcanic" if volcanic else "limestone" if limestone else ""
    if p["max_period"] == "UNDIFF":
        return "F", "metamorphic", ""
    old, young = number(p["max_time_y"]), number(p["min_time_y"])
    if p["max_period"].strip():
        mid = ((old or 0) + (young or old or 0)) / 2e6 if old and old > 0 else None
        kind = "volcanic" if volcanic else "sedimentary"
        if mid is not None:
            for code, _, lo, hi in PERIODS:
                if lo <= mid < hi:
                    return code, kind, pattern
        for code, name, _, _ in PERIODS:
            if p["max_period"].startswith(name.split(":")[0].split(" ")[-1].upper()):
                return code, kind, pattern
        return "Cm", kind, pattern
    # The Precambrian, by its groups.
    if any(g in lex for g in TORRIDONIAN):
        return "Mto", "sedimentary", ""
    if any(g in lex for g in DALRADIAN) or p["min_era"] == "PALAEOZOIC" and p["max_era"] == "NEOPROTEROZOIC":
        return "Ndr", "metamorphic", pattern
    if p["max_eon"] == "ARCHAEAN" or "LEWISIAN" in lex:
        return "Ale", "metamorphic", ""
    if p["max_era"] == "PALAEOPROTEROZOIC":
        return "Ppr", "metamorphic", pattern
    if p["max_era"] == "MESOPROTEROZOIC":
        return "Mto", "sedimentary", ""
    return "Nmo", "metamorphic", pattern


NAMES = {c: (n, lo, hi) for c, n, lo, hi in PERIODS + PRECAMBRIAN}
NAMES.update({"Ife": ("Granite and other felsic intrusions", 0, 0), "Ima": ("Gabbro, dolerite and other mafic intrusions", 0, 0),
              "Ium": ("Ultramafic rocks", 0, 0), "F": ("Fault rocks", 0, 0)})

# ---------- Bedrock ----------
bed = collection("bgsgeology625kbedrock")
print("bedrock read", len(bed))
for f in bed:
    unit, kind, rock = unit_of(f["properties"])
    f["properties"] = {"unit": unit, "kind": kind, "rock": rock}
bed = to_grid(bed, "bedrock", 0)
groups = {}
for f in bed:
    p = f["properties"]
    g = make_valid(shape(f["geometry"]))
    if not g.is_empty:
        groups.setdefault((p["unit"], p["kind"], p["rock"]), []).append(g)
keys, parts = [], []
for key, gs in sorted(groups.items()):
    whole = make_valid(union_all(gs, grid_size=1).intersection(AREA))
    for part in getattr(whole, "geoms", [whole]):
        if part.geom_type == "Polygon" and part.area >= 20000:
            keys.append(key)
            parts.append(part)
# Simplified all together, so that the areas still meet without gaps or overlaps.
parts = coverage_simplify(parts, 150)
out = []
for (unit, kind, rock), part in zip(keys, parts):
    part = make_valid(part)
    name, young, old = NAMES[unit]
    for piece in getattr(part, "geoms", [part]):
        if piece.geom_type == "Polygon" and piece.area >= 20000:
            out.append({"type": "Feature", "properties": {"unit": unit, "period": name, "kind": kind, "rock": rock, "ma_old": old, "ma_young": young},
                        "geometry": mapping(piece)})
write("bedrock", out)

# ---------- Dykes and faults, on the land of the map ----------
britain = union_all([shape(f["geometry"]) for f in out], grid_size=10).buffer(300)


def on_land(features, props):
    kept = []
    for f in features:
        if not f["geometry"]:
            continue
        g = make_valid(shape(f["geometry"])).intersection(britain)
        for part in getattr(g, "geoms", [g]):
            if not part.is_empty and part.geom_type in ("LineString", "Polygon"):
                kept.append({"type": "Feature", "properties": props(f["properties"]), "geometry": mapping(part)})
    return kept


dykes = to_grid(collection("bgsgeology625kdykes"), "dykes", 60)
write("dykes", on_land(dykes, lambda p: {"period": p["max_period"].strip().title() or "Precambrian"}))
faults = to_grid(collection("bgsgeology625kfaults"), "faults", 100)
write("faults", on_land(faults, lambda p: {"kind": "thrust" if "Thrust" in p["feature_d"] else "fault"}))

# ---------- Heights ----------
tiles = []
for lat in range(49, 61) if not os.path.exists(os.path.join(CACHE, "heights.tif")) else []:
    for lon in range(-9, 2):
        ns, ew = f"N{lat:02d}", (f"W{-lon:03d}" if lon < 0 else f"E{lon:03d}")
        name = f"Copernicus_DSM_COG_30_{ns}_00_{ew}_00_DEM"
        url = f"https://copernicus-dem-90m.s3.amazonaws.com/{name}/{name}.tif"
        try:
            urllib.request.urlopen(urllib.request.Request(url, method="HEAD"), timeout=60)
            tiles.append("/vsicurl/" + url)
        except Exception:
            pass  # the sea has no tile
print("height tiles", len(tiles))
vrt = os.path.join(CACHE, "heights.vrt")
if tiles:
    subprocess.run(["gdalbuildvrt", "-q", "-overwrite", vrt] + tiles, check=True)
x0, y0, x1, y1 = AREA.bounds
heights = os.path.join(CACHE, "heights.tif")
if not os.path.exists(heights):
    subprocess.run(["gdalwarp", "-q", "-overwrite", "-t_srs", "EPSG:27700", "-te", str(x0), str(y0), str(x1), str(y1), "-tr", "500", "500",
                    "-r", "average", "-ot", "Int16", "-co", "COMPRESS=DEFLATE", "-co", "PREDICTOR=2", vrt, heights], check=True)
shutil.copyfile(heights, os.path.join(OUT, "heights.tif"))
aux = os.path.join(OUT, "heights.tif.aux.xml")
if os.path.exists(aux):
    os.remove(aux)


# ---------- The land around, the towns and the line of the section ----------
def natural_earth(name):
    path = os.path.join(CACHE, name)
    if not os.path.exists(path):
        url = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/" + name
        open(path, "wb").write(urllib.request.urlopen(url, timeout=300).read())
    return json.load(open(path))["features"]


# Ireland and France: Great Britain, Northern Ireland and the Isle of Man are drawn by their rocks.
around = [f for f in natural_earth("ne_10m_admin_0_map_units.geojson") if f["properties"]["ADM0_A3"] in ("IRL", "FRA")]
around = to_grid([{"type": "Feature", "properties": {"name": f["properties"]["NAME"]}, "geometry": f["geometry"]} for f in around], "land", 200)
land = []
for f in around:
    g = make_valid(shape(f["geometry"])).intersection(AREA).difference(britain)
    for part in getattr(g, "geoms", [g]):
        if part.geom_type == "Polygon" and part.area > 4e6:
            land.append({"type": "Feature", "properties": {"name": f["properties"]["name"]}, "geometry": mapping(part)})
write("land", land)

towns = [f for f in natural_earth("ne_10m_populated_places_simple.geojson")
         if f["properties"]["adm0name"] == "United Kingdom" and f["properties"]["scalerank"] <= 7]
towns = to_grid([{"type": "Feature", "properties": {"name": f["properties"]["name"], "rank": 10 - f["properties"]["scalerank"]}, "geometry": f["geometry"]}
                 for f in towns], "towns", 0)
write("places", [f for f in towns if AREA.contains(shape(f["geometry"]))])

# From the Butt of Lewis to the white cliffs of Kent, across 3 000 million years.
write("profile", [{"type": "Feature", "properties": {"name": "Lewis to Kent"},
                   "geometry": mapping(LineString([(150000, 960000), (320000, 760000), (420000, 520000), (510000, 300000), (630000, 150000)]))}])
