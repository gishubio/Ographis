"""Makes the data of the example jungfrau_aletsch.ographis: the Bernese Alps around the
Jungfrau and the Great Aletsch Glacier, 34 by 48 km in the Swiss coordinate system LV95 (EPSG:2056).

    python3 tools/make_jungfrau.py [folder]

writes to examples/jungfrau/ or the folder given. It needs the GDAL command line tools
(gdalbuildvrt, gdalwarp), and the Python packages duckdb and shapely; duckdb fetches its
extensions httpfs and spatial the first time. Everything is read over the internet from open
data on Amazon S3:

- heights.tif: Copernicus DEM GLO-30, resampled to cells of 25 m. Produced using Copernicus
  WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided
  under COPERNICUS by the European Union and ESA; all rights reserved.
- the rest: Overture Maps (release below), from OpenStreetMap, © OpenStreetMap contributors,
  under the Open Database License (ODbL):
  - glaciers.geojson, rock.geojson, forest.geojson: glaciers with their names, bare rock and
    scree, forest, joined and simplified.
  - lakes.geojson, rivers.geojson: lakes, reservoirs and the water of wide rivers, with
    their names and kind lake or river; rivers and streams as lines, with kind river or stream.
  - roads.geojson: roads, tracks and paths with kind major, road, minor, track or path, and
    tunnel and bridge yes or no.
  - railways.geojson: railways with kind standard, narrow or funicular, and tunnel yes or no.
  - lifts.geojson: cable cars and gondolas, with their names.
  - stations.geojson: railway stations and halts, with their names.
  - peaks.geojson: named peaks with their heights in metres.
  - places.geojson: towns, villages and hamlets, with kind and population.
  - border.geojson: the border between the cantons of Bern and Valais.
  - profile.geojson: a line from Interlaken over Kleine Scheidegg and the Jungfraujoch down
    the Great Aletsch Glacier, for the height profile, drawn by hand from the coordinates
    below.
- overview.geojson: Switzerland and its neighbours for the overview map, in degrees, from
  Natural Earth (public domain), read from its repository on GitHub.
"""

import json
import os
import subprocess
import sys
import tempfile
import urllib.request

import duckdb
from shapely import make_valid, set_precision, wkt as w
from shapely.geometry import LineString, box, mapping, shape
from shapely.ops import unary_union

RELEASE = "2026-12-16.0"
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "examples", "jungfrau")
# The map in LV95, and around it in degrees, a little wider.
W, S, E, N = 2622000, 1130000, 2656000, 1178000
LON0, LAT0, LON1, LAT1 = 7.68, 46.27, 8.20, 46.75
os.makedirs(OUT, exist_ok=True)

# ---------- Heights ----------
DEM = "/vsicurl/https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N46_00_E00{0}_00_DEM/Copernicus_DSM_COG_10_N46_00_E00{0}_00_DEM.tif"
with tempfile.TemporaryDirectory() as tmp:
    vrt = os.path.join(tmp, "dem.vrt")
    subprocess.run(["gdalbuildvrt", "-q", vrt, DEM.format(7), DEM.format(8)], check=True)
    subprocess.run(
        ["gdalwarp", "-q", "-overwrite", "-t_srs", "EPSG:2056", "-te", str(W), str(S), str(E), str(N), "-tr", "25", "25", "-r", "cubic",
         "-ot", "Int16", "-co", "COMPRESS=DEFLATE", "-co", "PREDICTOR=2", "-co", "ZLEVEL=9", vrt, os.path.join(OUT, "heights.tif")],
        check=True,
    )

# ---------- Overture Maps ----------
con = duckdb.connect()
for ext in ["httpfs", "spatial"]:
    con.install_extension(ext)
    con.load_extension(ext)
con.execute("SET s3_region = 'us-west-2'")
con.execute("SET geometry_always_xy = true")


def overture(theme, kind, columns, where=""):
    """Features of a theme of Overture within the area, in LV95, with their columns."""
    rows = con.execute(
        f"""SELECT {columns}, ST_AsText(ST_Transform(geometry, 'EPSG:4326', 'EPSG:2056', always_xy := true)) AS wkt
        FROM read_parquet('s3://overturemaps-us-west-2/release/{RELEASE}/theme={theme}/type={kind}/*')
        WHERE bbox.xmin < {LON1} AND bbox.xmax > {LON0} AND bbox.ymin < {LAT1} AND bbox.ymax > {LAT0} {where}"""
    ).fetchall()
    names = [d[0] for d in con.description]
    return [dict(zip(names[:-1], r[:-1]), geom=w.loads(r[-1])) for r in rows]


AREA = box(W, S, E, N)
r1 = lambda g: set_precision(g, 1.0)


def feature(geom, **props):
    return {"type": "Feature", "properties": props, "geometry": mapping(geom)}


def write(name, feats):
    with open(os.path.join(OUT, name + ".geojson"), "w", encoding="utf-8") as f:
        json.dump({"type": "FeatureCollection", "name": name, "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::2056"}},
                   "features": feats}, f, ensure_ascii=False, separators=(",", ":"))
    print(name, len(feats))


def clipped(g, tolerance):
    """A geometry cut to the map and simplified, or None when nothing is left."""
    g = make_valid(g).intersection(AREA)
    if g.is_empty:
        return None
    g = r1(g.simplify(tolerance))
    return None if g.is_empty else g


def areas(g, least):
    """The polygons of a geometry larger than `least` square metres."""
    parts = [p for p in getattr(g, "geoms", [g]) if p.geom_type == "Polygon" and p.area >= least]
    return parts


# Land cover from OpenStreetMap: glaciers keep their names; rock and forest are joined.
land = overture("base", "land", "subtype, class, names.primary AS name, elevation")
glaciers = []
for f in land:
    if f["class"] == "glacier" and f["geom"].geom_type in ("Polygon", "MultiPolygon"):
        g = clipped(f["geom"], 8)
        for p in areas(g, 20000) if g else []:
            glaciers.append(feature(p, name=f["name"] or ""))
write("glaciers", glaciers)
for name, classes, least in [("rock", {"bare_rock", "scree", "shingle", "rock", "stone"}, 20000), ("forest", {"forest", "wood"}, 30000)]:
    parts = [make_valid(f["geom"]) for f in land if f["class"] in classes and f["geom"].geom_type in ("Polygon", "MultiPolygon")]
    joined = unary_union(parts).intersection(AREA).buffer(10).buffer(-10)
    joined = r1(joined.simplify(12))
    write(name, [feature(p, kind=name) for p in areas(joined, least)])
peaks = []
for f in land:
    n = (f["name"] or "").strip()
    # Without the names that are only a height, such as P3981.
    if f["class"] != "peak" or not n or not f["elevation"] or not f["geom"].within(AREA) or (n[0] == "P" and n[1:].isdigit()):
        continue
    peaks.append(feature(r1(f["geom"]), name=n.split(" / ")[0], height=int(f["elevation"])))
write("peaks", peaks)

# Water.
water = overture("base", "water", "subtype, class, names.primary AS name")
lakes, rivers = [], []
for f in water:
    g = f["geom"]
    if f["subtype"] in ("lake", "reservoir", "water", "river", "pond") and g.geom_type in ("Polygon", "MultiPolygon"):
        g = clipped(g, 5)
        # Named water that is not a river is a lake, such as the small lakes called -seeli.
        kind = "lake" if f["subtype"] in ("lake", "reservoir", "pond") or (f["subtype"] == "water" and f["name"]) else "river"
        for p in areas(g, 15000) if g else []:
            lakes.append(feature(p, name=f["name"] or "", kind=kind))
    elif f["subtype"] in ("river", "stream") and g.geom_type in ("LineString", "MultiLineString"):
        g = clipped(g, 8)
        if g is not None and g.length > 200:
            rivers.append(feature(g, name=f["name"] or "", kind=f["subtype"]))
write("lakes", lakes)
write("rivers", rivers)

# Roads and railways, with tunnels and bridges.
seg = overture("transportation", "segment", "subtype, class, names.primary AS name, CAST(road_flags AS VARCHAR) AS rf, CAST(rail_flags AS VARCHAR) AS lf")
ROADS = {"motorway": "major", "trunk": "major", "primary": "major", "secondary": "road", "tertiary": "road", "unclassified": "minor",
         "residential": "minor", "living_street": "minor", "track": "track", "path": "path", "bridleway": "path"}
RAILS = {"standard_gauge": "standard", "narrow_gauge": "narrow", "funicular": "funicular"}
roads, rails = [], []
for f in seg:
    flags = (f["rf"] or "") + (f["lf"] or "")
    whole = "'between': NULL" in flags
    tunnel = "yes" if "is_tunnel" in flags and whole else "no"
    bridge = "yes" if "is_bridge" in flags and whole else "no"
    if f["subtype"] == "road" and f["class"] in ROADS:
        g = clipped(f["geom"], 4)
        if g is not None:
            roads.append(feature(g, kind=ROADS[f["class"]], name=f["name"] or "", tunnel=tunnel, bridge=bridge))
    elif f["subtype"] == "rail" and f["class"] in RAILS and "is_abandoned" not in flags and "is_disused" not in flags:
        g = clipped(f["geom"], 3)
        if g is not None:
            rails.append(feature(g, kind=RAILS[f["class"]], name=f["name"] or "", tunnel=tunnel))
# Pieces of the same kind and name joined, so that the file is smaller.
from shapely.ops import linemerge

joined = {}
for r in roads:
    p = r["properties"]
    joined.setdefault((p["kind"], p["name"], p["tunnel"], p["bridge"]), []).append(shape(r["geometry"]))
roads = []
for (kind, name, tunnel, bridge), lines in joined.items():
    merged = linemerge([part for g in lines for part in getattr(g, "geoms", [g])])
    for part in getattr(merged, "geoms", [merged]):
        # Tracks and paths a little simpler, and without the shortest bits.
        rough = kind in ("track", "path")
        if rough and part.length < 120:
            continue
        roads.append(feature(r1(part.simplify(8 if rough else 4)), kind=kind, name=name, tunnel=tunnel, bridge=bridge))
write("roads", roads)
write("railways", rails)

# Cable cars and gondolas, and the stations of the railways.
infra = overture("base", "infrastructure", "subtype, class, names.primary AS name", "AND subtype IN ('aerialway', 'transit')")
stations = []
for f in infra:
    if f["class"] in ("railway_station", "railway_halt") and f["name"] and f["geom"].geom_type == "Point" and f["geom"].within(AREA):
        stations.append(feature(r1(f["geom"]), name=f["name"], kind=f["class"].split("_")[1]))
write("stations", stations)
lifts = []
for f in infra:
    if f["class"] in ("cable_car", "gondola") and f["geom"].geom_type == "LineString":
        g = clipped(f["geom"], 2)
        if g is not None:
            lifts.append(feature(g, name=f["name"] or "", kind=f["class"]))
write("lifts", lifts)

# Towns, villages and hamlets.
div = overture("divisions", "division", "subtype, class, names.primary AS name, population", "AND subtype = 'locality'")
places = []
for f in div:
    if f["class"] in ("town", "village", "hamlet") and f["geom"].geom_type == "Point" and f["geom"].within(AREA):
        name = f["name"].replace(" BE", "").replace(" (Lötschen)", "")
        places.append(feature(r1(f["geom"]), name=name, kind=f["class"], population=f["population"] or 0))
write("places", places)

# The border of the cantons.
bounds = overture("divisions", "division_boundary", "subtype, class", "AND subtype = 'region'")
border = [feature(g, kind="canton") for g in (clipped(f["geom"], 10) for f in bounds) if g is not None]
write("border", border)

# The line of the height profile: Interlaken Ost, Lauterbrunnen, Wengen, Kleine Scheidegg and
# the Jungfraujoch by railway, then over Konkordiaplatz down the Great Aletsch Glacier to its
# tongue.
route = LineString([(2632920, 1171116), (2635968, 1160896), (2636946, 1161641), (2640028, 1159447), (2641729, 1155278), (2646400, 1150000),
                    (2648070, 1147500), (2648790, 1146000), (2649090, 1144500), (2648600, 1143000), (2647740, 1141500), (2646900, 1140000), (2646300, 1139300)])
write("profile", [feature(route, name="Interlaken – Great Aletsch Glacier")])

# Switzerland and its neighbours, for the overview map.
NE = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_50m_admin_0_countries.geojson"
with urllib.request.urlopen(NE) as r:
    countries = json.load(r)["features"]
around = box(4.5, 44.6, 12.0, 49.0)
out = []
for c in countries:
    g = shape(c["geometry"]).intersection(around)
    if not g.is_empty:
        out.append({"type": "Feature", "properties": {"name": c["properties"]["NAME"]}, "geometry": mapping(set_precision(g.simplify(0.01), 0.001))})
with open(os.path.join(OUT, "overview.geojson"), "w", encoding="utf-8") as f:
    json.dump({"type": "FeatureCollection", "name": "overview", "features": out}, f, ensure_ascii=False, separators=(",", ":"))
print("overview", len(out))
