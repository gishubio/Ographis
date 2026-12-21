"""Makes the data of the example bruges.ographis: the old town of Bruges within its ring of
canals, in the Belgian Lambert 72 (EPSG:31370).

    python3 tools/make_brugge.py [folder]

writes to examples/bruges/ or the folder given. It needs the Python packages duckdb and
shapely; duckdb fetches its extensions httpfs and spatial the first time. The data is read
over the internet from Overture Maps (the release below) on Amazon S3, and is all from
OpenStreetMap, © OpenStreetMap contributors, under the Open Database License (ODbL):

- town.geojson: the old town, Brugge-Centrum, and its quarters, with their names.
- buildings.geojson: the buildings, with kind landmark, church, tower or building, the names
  of the landmarks and a height in metres, to half a metre; the plain buildings of a height
  together in squares of 250 m. The height is that of OpenStreetMap, or 3.2 m a floor and
  2.5 m of roof, or else an estimate by the kind and size of the building: 6 to 12 m for a
  house, 18 m for a church. Towers that are parts of buildings with their own heights, such
  as those of the Belfort and of the Onze-Lieve-Vrouwekerk, are features of their own.
- water.geojson, canals.geojson: the canals, the Minnewater and the ponds, with their names;
  and the middle lines of the canals with their names, for the names along them.
- green.geojson: parks, gardens, grass and woods, with kind park, garden or wood.
- squares.geojson: squares and other places for those on foot, with their names.
- streets.geojson: streets, lanes and paths, with kind main, street, lane or path and their
  names, joined piece by piece.
- bridges.geojson: the bridges over the canals.
- trees.geojson, hedges.geojson: the trees one by one, and hedges and rows of trees.
- railways.geojson: the railways around the station.
"""

import json
import os
import sys

import duckdb
from shapely import make_valid, set_precision, wkt
from shapely.geometry import box, mapping, shape
from shapely.ops import linemerge, unary_union

RELEASE = "2026-12-16.0"
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "examples", "bruges")
# Around the old town, in degrees, a little wide; the map is cut to AREA in Lambert 72, which
# is set to the old town and a little around it once the old town is read.
LON0, LAT0, LON1, LAT1 = 3.200, 51.193, 3.256, 51.227
AREA = box(68000, 209500, 72500, 213800)
os.makedirs(OUT, exist_ok=True)

con = duckdb.connect()
for ext in ["httpfs", "spatial"]:
    con.install_extension(ext)
    con.load_extension(ext)
con.execute("SET s3_region = 'us-west-2'")
con.execute("SET geometry_always_xy = true")


def overture(theme, kind, columns, where=""):
    """Features of a theme of Overture around the old town, in Lambert 72, with their columns."""
    rows = con.execute(
        f"""SELECT {columns}, ST_AsText(ST_Transform(geometry, 'EPSG:4326', 'EPSG:31370', always_xy := true)) AS wkt
        FROM read_parquet('s3://overturemaps-us-west-2/release/{RELEASE}/theme={theme}/type={kind}/*')
        WHERE bbox.xmin < {LON1} AND bbox.xmax > {LON0} AND bbox.ymin < {LAT1} AND bbox.ymax > {LAT0} {where}"""
    ).fetchall()
    names = [d[0] for d in con.description]
    return [dict(zip(names[:-1], r[:-1]), geom=wkt.loads(r[-1])) for r in rows]


def feature(geom, **props):
    return {"type": "Feature", "properties": props, "geometry": mapping(geom)}


def compact(c):
    """Coordinates with whole numbers written without decimals, so that the files are smaller."""
    if isinstance(c, (list, tuple)):
        return [compact(x) for x in c]
    return int(c) if isinstance(c, float) and c.is_integer() else round(c, 1) if isinstance(c, float) else c


def write(name, feats):
    for f in feats:
        f["geometry"]["coordinates"] = compact(f["geometry"]["coordinates"])
    with open(os.path.join(OUT, name + ".geojson"), "w", encoding="utf-8") as f:
        json.dump({"type": "FeatureCollection", "name": name, "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::31370"}},
                   "features": feats}, f, ensure_ascii=False, separators=(",", ":"))
    print(name, len(feats))


def cut(g, tolerance, grid=0.1):
    """A geometry cut to the map, simplified and rounded, or None when nothing is left."""
    g = make_valid(g).intersection(AREA)
    if g.is_empty:
        return None
    g = set_precision(g.simplify(tolerance), grid)
    return None if g.is_empty else g


def polygons(g, least=0.0):
    return [p for p in getattr(g, "geoms", [g]) if p.geom_type == "Polygon" and p.area >= least] if g is not None else []


# ---------- The old town and its quarters ----------
areas = overture("divisions", "division_area", "subtype, names.primary AS name", "AND subtype IN ('macrohood', 'microhood')")
town = []
for f in areas:
    if f["name"] == "Brugge-Centrum" or (f["subtype"] == "microhood" and f["name"].endswith("kwartier")):
        for p in polygons(cut(f["geom"], 1.0)):
            town.append(feature(p, name=f["name"], kind="town" if f["name"] == "Brugge-Centrum" else "quarter"))
write("town", town)
# The map: the old town and 120 m around it.
whole = [shape(t["geometry"]) for t in town if t["properties"]["kind"] == "town"]
x0, y0, x1, y1 = unary_union(whole).bounds
AREA = box(round(x0 - 120, -1), round(y0 - 120, -1), round(x1 + 120, -1), round(y1 + 120, -1))
print("area", AREA.bounds)

# ---------- Buildings ----------
# The landmarks, named on the map, and the churches and chapels, drawn darker.
LANDMARKS = {"Belfort", "Stadhuis Brugge", "Sint-Salvatorskathedraal", "Onze-Lieve-Vrouwekerk", "Sint-Janshospitaal", "Poortersloge",
             "Sint-Jacobskerk", "Sint-Gilliskerk", "Sint-Annakerk", "Sint-Walburgakerk", "Jeruzalemkapel", "Begijnhofkerk Sint-Elisabeth",
             "Ezelpoort", "Smedenpoort", "Gentpoort", "Kruispoort", "Sint Janshuismolen", "Koeleweimolen", "Provinciaal Hof",
             "Gruuthusemuseum", "Gruuthuse", "Concertgebouw", "Basiliek van het Heilig Bloed", "Heilig-Bloedbasiliek", "Engels Klooster Onze Lieve Vrouw van Nazareth",
             "Groeningemuseum", "Brugse Vrije", "Paleis van het Brugse Vrije", "Oud Sint-Jan", "Sint-Magdalenakerk", "Heilige Magdalenakerk"}
CHURCHES = {"church", "cathedral", "chapel", "monastery", "religious"}
bld = overture("buildings", "building", "id, class, names.primary AS name, height, num_floors", "AND sources[1].dataset = 'OpenStreetMap'")
# The parts of buildings taller than the rest of them, such as towers, with their heights.
parts = overture("buildings", "building_part", "building_id, height, num_floors", "AND (height IS NOT NULL OR num_floors IS NOT NULL)")


def height_of(h, floors, kind, area):
    """The height of a building in metres: its own, by its floors, or by its kind and size."""
    if h is not None and h >= 3:
        return round(h, 1)
    if floors:
        return round(floors * 3.2 + 2.5, 1)
    if kind in ("church", "landmark"):
        return 18.0 if kind == "church" else 14.0
    return 6.0 if area < 40 else 9.0 if area < 120 else 10.5 if area < 400 else 12.0


towers_of = {}
for t in parts:
    g = make_valid(t["geom"])
    towers_of.setdefault(t["building_id"], []).append((g, height_of(t["height"], t["num_floors"], "part", g.area)))
buildings = []
for f in bld:
    name = (f["name"] or "").strip()
    kind = "landmark" if name in LANDMARKS else "church" if f["class"] in CHURCHES else "building"
    g = make_valid(f["geom"])
    height = height_of(f["height"], f["num_floors"], kind, g.area)
    # Its towers stand on their own, where they are taller than the building.
    for tg, th in towers_of.get(f["id"], []):
        if th > height + 3:
            for p in polygons(cut(tg, 0.5, 0.5), 4.0):
                buildings.append(feature(p, kind="tower", name="", height=th))
            g = g.difference(tg.buffer(0.3))
    for p in polygons(cut(g, 0.8, 0.5), 4.0):
        buildings.append(feature(p, kind=kind, name=name if kind != "building" else "", height=height))
# The plain buildings of a height together in squares of 250 m, each one feature of many
# polygons, so that the file is smaller; the churches, landmarks and towers each on their
# own, last, so that they are drawn over the rest.
from shapely.geometry import MultiPolygon

squares_of = {}
for b in buildings:
    if b["properties"]["kind"] == "building":
        g = shape(b["geometry"])
        c = g.representative_point()
        squares_of.setdefault((int(c.x // 250), int(c.y // 250), b["properties"]["height"]), []).append(g)
# A landmark of several parts, such as the Belfort, is one feature, so that it is named once,
# as high as its highest part; each tower on its own.
named, heights = {}, {}
for b in buildings:
    if b["properties"]["kind"] != "building":
        key = (b["properties"]["kind"], b["properties"]["name"] or str(len(named)))
        named.setdefault(key, []).append(shape(b["geometry"]))
        heights[key] = max(heights.get(key, 0.0), b["properties"]["height"])
buildings = [feature(MultiPolygon(ps), kind="building", name="", height=h) for (_, _, h), ps in sorted(squares_of.items())] + [
    feature(ps[0] if len(ps) == 1 else MultiPolygon(ps), kind=kind, name="" if name.isdigit() else name, height=heights[(kind, name)]) for (kind, name), ps in named.items()
]
write("buildings", buildings)

# ---------- Water, green, squares ----------
water, canals = [], {}
for f in overture("base", "water", "subtype, class, names.primary AS name"):
    if f["geom"].geom_type in ("Polygon", "MultiPolygon") and f["subtype"] in ("canal", "water", "pond", "river", "stream", "lake", "reservoir"):
        for p in polygons(cut(f["geom"], 0.5), 20.0):
            water.append(feature(p, name=f["name"] or "", kind=f["subtype"]))
    elif f["geom"].geom_type in ("LineString", "MultiLineString") and f["name"] and f["subtype"] in ("canal", "stream", "river"):
        canals.setdefault(f["name"], []).append(f["geom"])
write("water", water)
# The middle lines of the canals with their names, for the names along them.
lines = []
for name, parts in sorted(canals.items()):
    merged = linemerge([q for g in parts for q in getattr(g, "geoms", [g])])
    for part in getattr(merged, "geoms", [merged]):
        c = cut(part, 1.0)
        for piece in getattr(c, "geoms", [c]) if c is not None else []:
            if piece.geom_type == "LineString" and piece.length > 60:
                lines.append(feature(piece, name=name))
write("canals", lines)

GREEN = {("park", "park"): "park", ("park", "village_green"): "park", ("managed", "grass"): "grass", ("horticulture", "garden"): "garden",
         ("horticulture", "flowerbed"): "garden", ("horticulture", "orchard"): "garden", ("agriculture", "meadow"): "grass",
         ("horticulture", "allotments"): "garden", ("recreation", "playground"): "park"}
green, squares = [], []
for f in overture("base", "land_use", "subtype, class, names.primary AS name"):
    if f["geom"].geom_type not in ("Polygon", "MultiPolygon"):
        continue
    kind = GREEN.get((f["subtype"], f["class"]))
    if kind:
        for p in polygons(cut(f["geom"], 0.5), 15.0):
            green.append(feature(p, kind=kind, name=f["name"] or ""))
    elif f["subtype"] == "pedestrian":
        for p in polygons(cut(f["geom"], 0.5), 50.0):
            squares.append(feature(p, name=f["name"] or ""))
trees, hedges = [], []
for f in overture("base", "land", "subtype, class, names.primary AS name"):
    g = f["geom"]
    if f["class"] in ("forest", "wood", "grass", "scrub", "shrubbery") and g.geom_type in ("Polygon", "MultiPolygon"):
        for p in polygons(cut(g, 0.5), 15.0):
            green.append(feature(p, kind="wood" if f["class"] in ("forest", "wood") else "grass", name=f["name"] or ""))
    elif f["class"] == "tree" and g.geom_type == "Point" and g.within(AREA):
        trees.append(feature(set_precision(g, 0.1), kind="tree"))
    elif f["class"] == "tree_row" and g.geom_type == "LineString":
        c = cut(g, 0.5)
        if c is not None:
            hedges.append(feature(c, kind="trees"))
write("green", green)
write("squares", squares)
write("trees", trees)

infra = overture("base", "infrastructure", "subtype, class", "AND subtype IN ('barrier', 'bridge')")
bridges = []
for f in infra:
    g = f["geom"]
    if f["class"] == "hedge" and g.geom_type == "LineString":
        c = cut(g, 0.5)
        if c is not None:
            hedges.append(feature(c, kind="hedge"))
    elif f["class"] == "bridge" and g.geom_type in ("Polygon", "MultiPolygon"):
        for p in polygons(cut(g, 0.3), 10.0):
            bridges.append(feature(p, kind="bridge"))
write("hedges", hedges)
write("bridges", bridges)

# ---------- Streets and railways ----------
KINDS = {"primary": "main", "secondary": "main", "tertiary": "main", "trunk": "main", "residential": "street", "unclassified": "street",
         "living_street": "street", "pedestrian": "street", "unknown": "street", "service": "lane", "footway": "path", "cycleway": "path",
         "path": "path", "steps": "path"}
seg = overture("transportation", "segment", "subtype, class, names.primary AS name")
joined, rails = {}, []
for f in seg:
    if f["subtype"] == "road" and f["class"] in KINDS:
        joined.setdefault((KINDS[f["class"]], f["name"] or ""), []).append(f["geom"])
    elif f["subtype"] == "rail":
        c = cut(f["geom"], 0.5)
        if c is not None:
            rails.append(feature(c, kind="rail"))
streets = []
for (kind, name), lines in joined.items():
    merged = linemerge([part for g in lines for part in getattr(g, "geoms", [g])])
    for part in getattr(merged, "geoms", [merged]):
        c = cut(part, 0.5)
        for piece in getattr(c, "geoms", [c]) if c is not None else []:
            if piece.geom_type == "LineString" and piece.length > 4:
                streets.append(feature(piece, kind=kind, name=name))
write("streets", streets)
write("railways", rails)
