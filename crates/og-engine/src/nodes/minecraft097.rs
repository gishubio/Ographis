//! Minecraft world, added in 0.97.3: a real place as a world for Minecraft Java Edition, to
//! walk and build in. The terrain model becomes the ground, block by block, the areas what
//! covers it (grass, forest with trees, water, sand, fields, rock, marsh, built land or a
//! block of one's own), the roads paths of a block, the buildings walls with windows, a floor
//! and a roof, and the points trees. Written as a folder with level.dat and region files in
//! the Anvil format, for Minecraft 1.21.1 and later, which bring the world up to their own
//! version when it is opened.

use super::*;
use crate::model::{err, fmt_count, fmt_real, GbError, RasterImage, Result};
use geo::Geometry;
use std::collections::HashMap;
use std::io::Write;

/// A chunk's place and its NBT bytes, before packing.
type Chunk = ((i32, i32), Vec<u8>);
/// One kind of cover: what it is, its word, and its areas, each with no width as lines have.
type CoverAreas<'a> = (Cover, String, Vec<(&'a Geometry<f64>, f64)>);

/// The version of Minecraft the world is written for: 1.21.1. Later versions bring it up to
/// date themselves when it is opened.
const DATA_VERSION: i32 = 3955;
const VERSION_NAME: &str = "1.21.1";
/// The lowest and highest block of the overworld, and where the sea stands.
const Y_MIN: i32 = -64;
const Y_MAX: i32 = 319;
const SEA_Y: i32 = 62;
/// At most this many blocks on a side, so that the world stays within memory and time.
const MOST: usize = 4096;

const MODES: &[(&str, &str)] = &[("creative", "Creative: fly and build freely"), ("survival", "Survival")];

const PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "folder",
        label: "Folder",
        kind: ParamKind::Text,
        default: "minecraft-world",
        hint: "The world, a folder beside the model or a whole path. Copy it to %APPDATA%\\.minecraft\\saves to play it",
    },
    ParamSpec { key: "name", label: "Name of the world", kind: ParamKind::Text, default: "Ographis", hint: "As Minecraft lists it under Singleplayer" },
    ParamSpec { key: "scale", label: "Metres a block", kind: ParamKind::Text, default: "1", hint: "Across: 1 is real size, 2 a block for every 2 m" },
    ParamSpec {
        key: "height_scale",
        label: "Metres a block in height",
        kind: ParamKind::Text,
        default: "1",
        hint: "Less than across makes hills higher. If the highest place would not fit under the top of the world, heights are pressed together, with a note",
    },
    ParamSpec {
        key: "sea_level",
        label: "Sea up to",
        kind: ParamKind::Text,
        default: "",
        hint: "Such as 0 by the coast: heights at or below this, in metres, are sea, which is how a terrain model shows it, at the level of the sea in Minecraft. Empty: no sea but the water among the areas, and the lowest place at that level",
    },
    ParamSpec {
        key: "kind_by",
        label: "Kind of area",
        kind: ParamKind::Attribute("Areas"),
        default: "",
        hint: "Words such as water, forest, field, sand, rock, marsh, built or grass, in English or Swedish (vatten, skog, åker, sand, berg, myr, bebyggelse, äng), or a block such as minecraft:moss_block. Empty: all grass",
    },
    ParamSpec {
        key: "road_width",
        label: "Width of roads",
        kind: ParamKind::Expression("Roads"),
        default: "6",
        hint: "In metres: a number, or an attribute such as the width in NVDB",
    },
    ParamSpec { key: "road_block", label: "Block of roads", kind: ParamKind::Text, default: "minecraft:gray_concrete", hint: "Such as minecraft:dirt_path for paths" },
    ParamSpec {
        key: "building_height",
        label: "Height of buildings",
        kind: ParamKind::Expression("Buildings"),
        default: "8",
        hint: "In metres: a number, or an attribute such as the height of each building",
    },
    ParamSpec { key: "wall_block", label: "Block of walls", kind: ParamKind::Text, default: "minecraft:bricks", hint: "With windows of glass" },
    ParamSpec { key: "roof_block", label: "Block of roofs", kind: ParamKind::Text, default: "minecraft:spruce_planks", hint: "" },
    ParamSpec { key: "mode", label: "Game mode", kind: ParamKind::Choice(MODES), default: "creative", hint: "The world starts at noon, in peace, without weather" },
];

// ---------------------------------------------------------------------------------- NBT

/// A tag of NBT, the format Minecraft keeps its worlds in.
#[derive(Debug, Clone)]
enum Tag {
    Byte(i8),
    Int(i32),
    Long(i64),
    Float(f32),
    Str(String),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    LongArray(Vec<i64>),
}

impl Tag {
    fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Str(_) => 8,
            Tag::List(_) => 9,
            Tag::Compound(_) => 10,
            Tag::LongArray(_) => 12,
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Tag::Byte(v) => out.push(*v as u8),
            Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Str(s) => write_str(s, out),
            Tag::List(items) => {
                out.push(items.first().map_or(0, Tag::id));
                out.extend_from_slice(&(items.len() as i32).to_be_bytes());
                for i in items {
                    i.write(out);
                }
            }
            Tag::Compound(entries) => {
                for (name, t) in entries {
                    out.push(t.id());
                    write_str(name, out);
                    t.write(out);
                }
                out.push(0);
            }
            Tag::LongArray(v) => {
                out.extend_from_slice(&(v.len() as i32).to_be_bytes());
                for x in v {
                    out.extend_from_slice(&x.to_be_bytes());
                }
            }
        }
    }

    /// The whole file: a compound without a name.
    fn root(self) -> Vec<u8> {
        let mut out = vec![10, 0, 0];
        self.write(&mut out);
        out
    }
}

fn write_str(s: &str, out: &mut Vec<u8>) {
    // Java's modified UTF-8 is UTF-8 for all but the NUL character and characters outside
    // the basic plane, which names of blocks and worlds do not hold.
    let b = s.as_bytes();
    out.extend_from_slice(&(b.len().min(u16::MAX as usize) as u16).to_be_bytes());
    out.extend_from_slice(&b[..b.len().min(u16::MAX as usize)]);
}

fn compound(entries: Vec<(&str, Tag)>) -> Tag {
    Tag::Compound(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn s(v: &str) -> Tag {
    Tag::Str(v.to_string())
}

// ---------------------------------------------------------------------------------- Blocks

/// The blocks of the world: a name and its properties. Their place in the list is how the
/// columns name them.
struct Blocks {
    list: Vec<(String, Vec<(String, String)>)>,
    index: HashMap<String, u16>,
}

impl Blocks {
    fn new() -> Self {
        Blocks { list: Vec::new(), index: HashMap::new() }
    }

    fn add(&mut self, name: &str, props: &[(&str, &str)]) -> u16 {
        let key = format!("{}{:?}", name, props);
        if let Some(i) = self.index.get(&key) {
            return *i;
        }
        let i = self.list.len() as u16;
        self.list.push((name.to_string(), props.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()));
        self.index.insert(key, i);
        i
    }

    fn tag(&self, i: u16) -> Tag {
        let (name, props) = &self.list[i as usize];
        let mut e = vec![("Name".to_string(), s(name))];
        if !props.is_empty() {
            e.push(("Properties".to_string(), Tag::Compound(props.iter().map(|(k, v)| (k.clone(), s(v))).collect())));
        }
        Tag::Compound(e)
    }
}

/// A block named by the user, as minecraft:stone or stone.
fn block_name(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_:./-".contains(c)) {
        return None;
    }
    Some(if t.contains(':') { t } else { format!("minecraft:{}", t) })
}

/// What covers the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Cover {
    Grass,
    Forest,
    Water,
    Sand,
    Field,
    Built,
    Rock,
    Marsh,
    /// A block of one's own, by its place in the list of blocks.
    Own(u16),
}

/// The kind of an area from words in English or Swedish, or a block of one's own.
fn cover_of(text: &str, blocks: &mut Blocks) -> Cover {
    let t = text.trim().to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if t.starts_with("minecraft:") || (t.contains(':') && block_name(&t).is_some()) {
        return Cover::Own(blocks.add(&block_name(&t).unwrap_or(t.clone()), &[]));
    }
    if has(&["water", "vatten", "sjö", "sjo", "hav", "sea", "lake", "river", "vattendrag", "älv", "damm", "pond"]) {
        Cover::Water
    } else if has(&["forest", "skog", "wood", "barr", "löv", "tree"]) {
        Cover::Forest
    } else if has(&["field", "åker", "aker", "farm", "odl", "crop"]) {
        Cover::Field
    } else if has(&["sand", "beach", "strand", "dune"]) {
        Cover::Sand
    } else if has(&["rock", "berg", "häll", "hall", "stone", "sten", "kal", "cliff"]) {
        Cover::Rock
    } else if has(&["marsh", "myr", "mosse", "kärr", "karr", "wetland", "sank", "bog", "swamp"]) {
        Cover::Marsh
    } else if has(&["built", "bebygg", "urban", "town", "tätort", "tatort", "industri", "industry", "city", "paved"]) {
        Cover::Built
    } else {
        Cover::Grass
    }
}

/// The blocks a world is made of, named once.
struct Palette {
    air: u16,
    bedrock: u16,
    stone: u16,
    dirt: u16,
    grass: u16,
    sand: u16,
    water: u16,
    field: u16,
    built: u16,
    marsh: u16,
    road: u16,
    foundation: u16,
    wall: u16,
    glass: u16,
    floor: u16,
    roof: u16,
    oak_log: u16,
    oak_leaves: u16,
    spruce_log: u16,
    spruce_leaves: u16,
}

impl Palette {
    fn new(b: &mut Blocks, road: &str, wall: &str, roof: &str) -> Palette {
        Palette {
            air: b.add("minecraft:air", &[]),
            bedrock: b.add("minecraft:bedrock", &[]),
            stone: b.add("minecraft:stone", &[]),
            dirt: b.add("minecraft:dirt", &[]),
            grass: b.add("minecraft:grass_block", &[("snowy", "false")]),
            sand: b.add("minecraft:sand", &[]),
            water: b.add("minecraft:water", &[("level", "0")]),
            field: b.add("minecraft:coarse_dirt", &[]),
            built: b.add("minecraft:andesite", &[]),
            marsh: b.add("minecraft:mud", &[]),
            road: b.add(road, &[]),
            foundation: b.add("minecraft:stone_bricks", &[]),
            wall: b.add(wall, &[]),
            glass: b.add("minecraft:glass", &[]),
            floor: b.add("minecraft:oak_planks", &[]),
            roof: b.add(roof, &[]),
            oak_log: b.add("minecraft:oak_log", &[("axis", "y")]),
            oak_leaves: b.add("minecraft:oak_leaves", &[("distance", "1"), ("persistent", "true"), ("waterlogged", "false")]),
            spruce_log: b.add("minecraft:spruce_log", &[("axis", "y")]),
            spruce_leaves: b.add("minecraft:spruce_leaves", &[("distance", "1"), ("persistent", "true"), ("waterlogged", "false")]),
        }
    }
}

// ---------------------------------------------------------------------------------- The place

/// The place as columns of blocks: x to the east, z to the south, one column a block.
struct Place {
    width: usize,
    depth: usize,
    /// The block x and z of the first column, so that the middle of the place is at 0, 0.
    x0: i32,
    z0: i32,
    /// The height of the ground in blocks, i16::MIN outside the terrain model.
    ground: Vec<i16>,
    cover: Vec<Cover>,
    road: Vec<bool>,
    /// A building on the column: its floor and its roof, and whether the column is a wall.
    floor: Vec<i16>,
    roof: Vec<i16>,
    wall: Vec<bool>,
    /// Trees of their own, from Trees: the column and how tall.
    trees: Vec<(i32, i32, i32)>,
    sea: bool,
}

impl Place {
    fn at(&self, x: i32, z: i32) -> Option<usize> {
        let (c, r) = (x - self.x0, z - self.z0);
        (c >= 0 && r >= 0 && (c as usize) < self.width && (r as usize) < self.depth).then(|| r as usize * self.width + c as usize)
    }

    /// Whether a tree of the forest stands on a column: on about one in 30, never on a road,
    /// in a building or by water.
    fn forest_tree(&self, x: i32, z: i32) -> Option<bool> {
        let i = self.at(x, z)?;
        if self.cover[i] != Cover::Forest || self.road[i] || self.roof[i] != i16::MIN || self.ground[i] == i16::MIN {
            return None;
        }
        let h = hash(x, z);
        h.is_multiple_of(31).then_some(h.is_multiple_of(3))
    }
}

/// A number from a column, the same each time, to strew trees by.
fn hash(x: i32, z: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h
}

/// Paints areas or lines onto the columns: a byte for each, more than half covered when 128
/// or more.
fn paint(width: usize, depth: usize, west: f64, north: f64, cell: f64, geoms: &[(&Geometry<f64>, f64)]) -> Vec<u8> {
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let Some(mut pix) = Pixmap::new(width as u32, depth as u32) else { return vec![0; width * depth] };
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = false;
    let to_px = |x: f64, y: f64| (((x - west) / cell) as f32, ((north - y) / cell) as f32);
    let ring = |pb: &mut PathBuilder, l: &geo::LineString<f64>, close: bool| {
        for (k, c) in l.0.iter().enumerate() {
            let (x, y) = to_px(c.x, c.y);
            if k == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        if close {
            pb.close();
        }
    };
    for (g, w) in geoms {
        let mut pb = PathBuilder::new();
        let mut lines = false;
        let mut polys: Vec<&geo::Polygon<f64>> = Vec::new();
        match g {
            Geometry::Polygon(p) => polys.push(p),
            Geometry::MultiPolygon(m) => polys.extend(m.0.iter()),
            Geometry::LineString(l) => {
                ring(&mut pb, l, false);
                lines = true;
            }
            Geometry::MultiLineString(m) => {
                for l in &m.0 {
                    ring(&mut pb, l, false);
                }
                lines = true;
            }
            _ => {}
        }
        for p in polys {
            ring(&mut pb, p.exterior(), true);
            for hole in p.interiors() {
                ring(&mut pb, hole, true);
            }
        }
        let Some(path) = pb.finish() else { continue };
        if lines {
            let stroke = Stroke {
                width: ((*w / cell) as f32).max(1.0),
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Stroke::default()
            };
            pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        } else {
            pix.fill_path(&path, &paint, FillRule::EvenOdd, Transform::identity(), None);
        }
    }
    pix.pixels().iter().map(|p| p.alpha()).collect()
}

// ---------------------------------------------------------------------------------- Chunks

/// The blocks of one chunk, 16 by 16 columns from the bottom of the world to the top.
fn chunk_blocks(place: &Place, pal: &Palette, cx: i32, cz: i32) -> Vec<u16> {
    let height = (Y_MAX - Y_MIN + 1) as usize;
    let mut b = vec![pal.air; 16 * 16 * height];
    let idx = |lx: i32, y: i32, lz: i32| ((y - Y_MIN) as usize * 256) + (lz as usize * 16) + lx as usize;
    for lz in 0..16 {
        for lx in 0..16 {
            let (x, z) = (cx * 16 + lx, cz * 16 + lz);
            let Some(i) = place.at(x, z) else { continue };
            let g = place.ground[i];
            if g == i16::MIN {
                continue;
            }
            let g = g as i32;
            let cover = place.cover[i];
            let water = cover == Cover::Water || (place.sea && g <= SEA_Y);
            // From the bottom: bedrock, stone, a few blocks of dirt or sand, and what covers it.
            let under = if water || cover == Cover::Sand { pal.sand } else { pal.dirt };
            for y in Y_MIN..=g {
                let block = if y == Y_MIN {
                    pal.bedrock
                } else if y < g - 3 {
                    pal.stone
                } else if y < g {
                    under
                } else if place.road[i] {
                    pal.road
                } else {
                    match cover {
                        Cover::Grass | Cover::Forest => pal.grass,
                        Cover::Water => pal.water,
                        Cover::Sand => pal.sand,
                        Cover::Field => pal.field,
                        Cover::Built => pal.built,
                        Cover::Rock => pal.stone,
                        Cover::Marsh => pal.marsh,
                        Cover::Own(k) => k,
                    }
                };
                b[idx(lx, y, lz)] = block;
            }
            // Water: the ground is its surface, three blocks deep, on sand.
            if water && !place.road[i] {
                for y in (g - 2).max(Y_MIN + 1)..=g {
                    b[idx(lx, y, lz)] = pal.water;
                }
            }
            // A building: a foundation up to its floor, walls with windows, and a roof.
            let (floor, roof) = (place.floor[i], place.roof[i]);
            if roof != i16::MIN {
                let (floor, roof) = (floor as i32, roof as i32);
                for y in (g + 1)..floor {
                    b[idx(lx, y, lz)] = pal.foundation;
                }
                if floor >= g {
                    b[idx(lx, floor.min(Y_MAX), lz)] = pal.floor;
                }
                for y in (floor + 1)..roof.min(Y_MAX) {
                    b[idx(lx, y, lz)] = if place.wall[i] {
                        let window = (y - floor) % 4 == 2 && (x + z).rem_euclid(3) == 1;
                        if window {
                            pal.glass
                        } else {
                            pal.wall
                        }
                    } else {
                        pal.air
                    };
                }
                b[idx(lx, roof.min(Y_MAX), lz)] = pal.roof;
            }
        }
    }
    // Trees, those of the forest and those of their own, also from just outside the chunk,
    // as their crowns reach over.
    let mut stamp = |x: i32, z: i32, base: i32, tall: i32, spruce: bool| {
        let (log, leaves) = if spruce { (pal.spruce_log, pal.spruce_leaves) } else { (pal.oak_log, pal.oak_leaves) };
        let top = (base + tall).min(Y_MAX - 1);
        let mut put = |bx: i32, y: i32, bz: i32, block: u16, over: bool| {
            let (lx, lz) = (bx - cx * 16, bz - cz * 16);
            if (0..16).contains(&lx) && (0..16).contains(&lz) && (Y_MIN..=Y_MAX).contains(&y) {
                let k = idx(lx, y, lz);
                if over || b[k] == pal.air {
                    b[k] = block;
                }
            }
        };
        for y in (base + 1)..=top {
            put(x, y, z, log, true);
        }
        let crown = if spruce { (top - tall + 3)..=(top + 1) } else { (top - 2)..=(top + 1) };
        for y in crown {
            let r = if spruce {
                (1 + (top + 1 - y) / 2).min(2)
            } else if y > top {
                1
            } else {
                2
            };
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dz * dz <= r * r + 1 && !(dx == 0 && dz == 0 && y <= top) {
                        put(x + dx, y, z + dz, leaves, false);
                    }
                }
            }
        }
    };
    for z in (cz * 16 - 3)..(cz * 16 + 19) {
        for x in (cx * 16 - 3)..(cx * 16 + 19) {
            if let Some(spruce) = place.forest_tree(x, z) {
                if let Some(i) = place.at(x, z) {
                    let tall = 4 + (hash(z, x) % 3) as i32 + if spruce { 2 } else { 0 };
                    stamp(x, z, place.ground[i] as i32, tall, spruce);
                }
            }
        }
    }
    for &(x, z, tall) in &place.trees {
        if (x - cx * 16).abs() < 24 && (z - cz * 16).abs() < 24 {
            if let Some(i) = place.at(x, z) {
                if place.ground[i] != i16::MIN {
                    stamp(x, z, place.ground[i] as i32, tall, false);
                }
            }
        }
    }
    b
}

/// A chunk as NBT, from its blocks.
fn chunk_tag(blocks: &[u16], all: &Blocks, cx: i32, cz: i32) -> Option<Tag> {
    let air = 0u16;
    if blocks.iter().all(|b| *b == air) {
        return None;
    }
    let mut sections = Vec::new();
    for sy in (Y_MIN >> 4)..=(Y_MAX >> 4) {
        let from = ((sy * 16 - Y_MIN) as usize) * 256;
        let part = &blocks[from..from + 4096];
        // The blocks of the section by the order they first come in.
        let mut local: HashMap<u16, u16> = HashMap::new();
        let mut names: Vec<u16> = Vec::new();
        let mut indices = Vec::with_capacity(4096);
        for &bk in part {
            let n = *local.entry(bk).or_insert_with(|| {
                names.push(bk);
                (names.len() - 1) as u16
            });
            indices.push(n);
        }
        let mut states = vec![("palette".to_string(), Tag::List(names.iter().map(|n| all.tag(*n)).collect()))];
        if names.len() > 1 {
            states.push(("data".to_string(), Tag::LongArray(pack(&indices, bits_for(names.len()).max(4)))));
        }
        sections.push(Tag::Compound(vec![
            ("Y".to_string(), Tag::Byte(sy as i8)),
            ("block_states".to_string(), Tag::Compound(states)),
            ("biomes".to_string(), compound(vec![("palette", Tag::List(vec![s("minecraft:plains")]))])),
        ]));
    }
    // The highest block of each column that is not air, for the heightmaps.
    let mut tops = vec![0u16; 256];
    for (c, t) in tops.iter_mut().enumerate() {
        for y in (0..(Y_MAX - Y_MIN + 1) as usize).rev() {
            if blocks[y * 256 + c] != air {
                *t = (y + 1) as u16;
                break;
            }
        }
    }
    let heights = Tag::LongArray(pack(&tops, 9));
    Some(compound(vec![
        ("DataVersion", Tag::Int(DATA_VERSION)),
        ("xPos", Tag::Int(cx)),
        ("yPos", Tag::Int(Y_MIN >> 4)),
        ("zPos", Tag::Int(cz)),
        ("Status", s("minecraft:full")),
        ("LastUpdate", Tag::Long(0)),
        ("InhabitedTime", Tag::Long(0)),
        // The light is worked out by Minecraft when the chunk is first loaded.
        ("isLightOn", Tag::Byte(0)),
        ("sections", Tag::List(sections)),
        ("Heightmaps", compound(vec![("MOTION_BLOCKING", heights.clone()), ("WORLD_SURFACE", heights)])),
        ("block_entities", Tag::List(Vec::new())),
        ("block_ticks", Tag::List(Vec::new())),
        ("fluid_ticks", Tag::List(Vec::new())),
        ("PostProcessing", Tag::List(Vec::new())),
        ("structures", compound(vec![("References", Tag::Compound(Vec::new())), ("starts", Tag::Compound(Vec::new()))])),
    ]))
}

fn bits_for(n: usize) -> usize {
    let mut b = 1;
    while (1usize << b) < n {
        b += 1;
    }
    b
}

/// Values packed into longs, as many as fit whole in each, as Minecraft has since 1.16.
fn pack(values: &[u16], bits: usize) -> Vec<i64> {
    let per = 64 / bits;
    let mut out = vec![0u64; values.len().div_ceil(per)];
    for (i, v) in values.iter().enumerate() {
        out[i / per] |= (*v as u64 & ((1u64 << bits) - 1)) << ((i % per) * bits);
    }
    out.into_iter().map(|v| v as i64).collect()
}

/// Region files: 32 by 32 chunks each, a table of where each chunk is, and the chunks
/// packed with zlib in sectors of 4 KiB.
fn write_regions(folder: &std::path::Path, chunks: Vec<((i32, i32), Vec<u8>)>) -> Result<usize> {
    let mut regions: HashMap<(i32, i32), Vec<Chunk>> = HashMap::new();
    for ((cx, cz), data) in chunks {
        regions.entry((cx.div_euclid(32), cz.div_euclid(32))).or_default().push(((cx, cz), data));
    }
    let dir = folder.join("region");
    std::fs::create_dir_all(&dir).map_err(|e| GbError(format!("Cannot create {}: {}", dir.display(), e)))?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32);
    let count = regions.len();
    for ((rx, rz), list) in regions {
        let mut head = vec![0u8; 8192];
        let mut body: Vec<u8> = Vec::new();
        for ((cx, cz), data) in list {
            let slot = (cx.rem_euclid(32) + cz.rem_euclid(32) * 32) as usize;
            let offset = 2 + body.len() / 4096;
            let mut entry = Vec::with_capacity(data.len() + 5);
            entry.extend_from_slice(&((data.len() + 1) as u32).to_be_bytes());
            entry.push(2);
            entry.extend_from_slice(&data);
            let sectors = entry.len().div_ceil(4096);
            if sectors > 255 {
                return err(format!("A chunk at {}, {} is too large for a region file.", cx, cz));
            }
            entry.resize(sectors * 4096, 0);
            body.extend_from_slice(&entry);
            let loc = ((offset as u32) << 8) | sectors as u32;
            head[slot * 4..slot * 4 + 4].copy_from_slice(&loc.to_be_bytes());
            head[4096 + slot * 4..4096 + slot * 4 + 4].copy_from_slice(&now.to_be_bytes());
        }
        let path = dir.join(format!("r.{}.{}.mca", rx, rz));
        let mut f = std::fs::File::create(&path).map_err(|e| GbError(format!("Cannot write {}: {}", path.display(), e)))?;
        f.write_all(&head).and_then(|_| f.write_all(&body)).map_err(|e| GbError(format!("Cannot write {}: {}", path.display(), e)))?;
    }
    Ok(count)
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

/// level.dat: the name, where one starts, the game mode, and a flat world of bedrock beyond
/// the place, so that nothing else grows up around it.
fn level_dat(name: &str, spawn: (i32, i32, i32), creative: bool) -> Vec<u8> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    let noise = |settings: &str, source: Tag| compound(vec![("type", s("minecraft:noise")), ("settings", s(settings)), ("biome_source", source)]);
    let dimensions = compound(vec![
        (
            "minecraft:overworld",
            compound(vec![
                ("type", s("minecraft:overworld")),
                (
                    "generator",
                    compound(vec![
                        ("type", s("minecraft:flat")),
                        (
                            "settings",
                            compound(vec![
                                ("biome", s("minecraft:plains")),
                                ("features", Tag::Byte(0)),
                                ("lakes", Tag::Byte(0)),
                                ("layers", Tag::List(vec![compound(vec![("block", s("minecraft:bedrock")), ("height", Tag::Int(1))])])),
                                ("structure_overrides", Tag::List(Vec::new())),
                            ]),
                        ),
                    ]),
                ),
            ]),
        ),
        (
            "minecraft:the_nether",
            compound(vec![
                ("type", s("minecraft:the_nether")),
                ("generator", noise("minecraft:nether", compound(vec![("type", s("minecraft:multi_noise")), ("preset", s("minecraft:nether"))]))),
            ]),
        ),
        (
            "minecraft:the_end",
            compound(vec![("type", s("minecraft:the_end")), ("generator", noise("minecraft:end", compound(vec![("type", s("minecraft:the_end"))])))]),
        ),
    ]);
    let rules = compound(vec![
        ("doDaylightCycle", s("false")),
        ("doWeatherCycle", s("false")),
        ("doMobSpawning", s("false")),
        ("doFireTick", s("false")),
        ("mobGriefing", s("false")),
    ]);
    let data = compound(vec![
        ("DataVersion", Tag::Int(DATA_VERSION)),
        ("Version", compound(vec![("Id", Tag::Int(DATA_VERSION)), ("Name", s(VERSION_NAME)), ("Series", s("main")), ("Snapshot", Tag::Byte(0))])),
        ("version", Tag::Int(19133)),
        ("LevelName", s(name)),
        ("GameType", Tag::Int(if creative { 1 } else { 0 })),
        ("Difficulty", Tag::Byte(0)),
        ("DifficultyLocked", Tag::Byte(0)),
        ("hardcore", Tag::Byte(0)),
        ("allowCommands", Tag::Byte(1)),
        ("initialized", Tag::Byte(1)),
        ("SpawnX", Tag::Int(spawn.0)),
        ("SpawnY", Tag::Int(spawn.1)),
        ("SpawnZ", Tag::Int(spawn.2)),
        ("SpawnAngle", Tag::Float(0.0)),
        ("Time", Tag::Long(6000)),
        ("DayTime", Tag::Long(6000)),
        ("LastPlayed", Tag::Long(now)),
        ("raining", Tag::Byte(0)),
        ("rainTime", Tag::Int(0)),
        ("thundering", Tag::Byte(0)),
        ("thunderTime", Tag::Int(0)),
        ("clearWeatherTime", Tag::Int(0)),
        ("WasModded", Tag::Byte(0)),
        ("ServerBrands", Tag::List(vec![s("ographis")])),
        ("GameRules", rules),
        ("DataPacks", compound(vec![("Enabled", Tag::List(vec![s("vanilla")])), ("Disabled", Tag::List(Vec::new()))])),
        ("enabled_features", Tag::List(vec![s("minecraft:vanilla")])),
        (
            "WorldGenSettings",
            compound(vec![("seed", Tag::Long(0)), ("generate_features", Tag::Byte(0)), ("bonus_chest", Tag::Byte(0)), ("dimensions", dimensions)]),
        ),
    ]);
    gzip(&compound(vec![("Data", data)]).root())
}

/// The colour of a column seen from above, as on a map of Minecraft, for the picture.
fn colour(place: &Place, i: usize, x: i32, z: i32) -> [u8; 4] {
    if place.ground[i] == i16::MIN {
        return [0, 0, 0, 0];
    }
    let base: [u8; 3] = if place.roof[i] != i16::MIN {
        [156, 98, 72]
    } else if place.road[i] {
        [96, 98, 104]
    } else if place.forest_tree(x, z).is_some() {
        [38, 92, 36]
    } else {
        let water = place.cover[i] == Cover::Water || (place.sea && place.ground[i] as i32 <= SEA_Y);
        match place.cover[i] {
            _ if water => [64, 100, 205],
            Cover::Grass => [110, 168, 70],
            Cover::Forest => [84, 140, 56],
            Cover::Sand => [219, 207, 160],
            Cover::Field => [134, 100, 70],
            Cover::Built => [150, 150, 150],
            Cover::Rock => [125, 125, 125],
            Cover::Marsh => [92, 82, 66],
            Cover::Water => [64, 100, 205],
            Cover::Own(_) => [190, 190, 190],
        }
    };
    // Lighter up a slope to the north, darker down, as Minecraft draws its maps.
    let up = place.at(x, z - 1).map(|j| place.ground[j]).filter(|g| *g != i16::MIN).unwrap_or(place.ground[i]);
    let f = match place.ground[i].cmp(&up) {
        std::cmp::Ordering::Greater => 1.12,
        std::cmp::Ordering::Less => 0.82,
        std::cmp::Ordering::Equal => 1.0,
    };
    let c = |v: u8| ((v as f64) * f).clamp(0.0, 255.0) as u8;
    [c(base[0]), c(base[1]), c(base[2]), 255]
}

fn number(p: &P, key: &str, label: &str, default: f64) -> Result<f64> {
    match p.get(key).filter(|v| !v.trim().is_empty()) {
        None => Ok(default),
        Some(v) => crate::model::parse_number(&v).ok_or_else(|| GbError(format!("{} is not a number: {}", label, v))),
    }
}

fn run_minecraft(p: &P, inp: &Inputs, ctx: &mut NodeCtx) -> Result<Outputs> {
    let heights = input(inp, "Heights");
    let Some(grid) = heights.grid.as_deref() else {
        return err("Nothing came in on Heights. Connect a terrain model, read by an Input with Cells as heights on a grid, such as a GeoTIFF of Lantmäteriet's elevation model.");
    };
    if grid.is_turned() {
        return err("The terrain model is turned. Warp it to rows that run east and west first.");
    }
    if ctx.geographic(grid.crs) == Some(true) {
        return err("The terrain model is in degrees. Reproject it to metres first, such as to SWEREF 99 TM (EPSG:3006).");
    }
    let scale = number(p, "scale", "Metres a block", 1.0)?;
    let mut vscale = number(p, "height_scale", "Metres a block in height", scale)?;
    if scale <= 0.0 || vscale <= 0.0 {
        return err("Metres a block must be more than 0.");
    }
    let sea_level = p
        .get("sea_level")
        .filter(|v| !v.trim().is_empty())
        .map(|v| crate::model::parse_number(&v).ok_or_else(|| GbError(format!("Sea up to is not a number: {}", v))))
        .transpose()?;
    let g = grid.geotransform;
    let (west, north) = (g[0], g[3]);
    let (width_m, depth_m) = (grid.width as f64 * g[1].abs(), grid.height as f64 * g[5].abs());
    let (width, depth) = ((width_m / scale).floor() as usize, (depth_m / scale).floor() as usize);
    if width == 0 || depth == 0 {
        return err("The terrain model is smaller than a block.");
    }
    if width > MOST || depth > MOST {
        return err(format!(
            "The world would be {} by {} blocks; at most {} on a side. Take more metres a block, such as {}, or a smaller terrain model.",
            fmt_count(width as u64),
            fmt_count(depth as u64),
            MOST,
            fmt_real((width.max(depth) as f64 * scale / MOST as f64).ceil())
        ));
    }
    // The heights at the middle of each column.
    let mut metres = vec![f32::NAN; width * depth];
    {
        use rayon::prelude::*;
        metres.par_chunks_mut(width).enumerate().for_each(|(r, line)| {
            for (c, v) in line.iter_mut().enumerate() {
                let (x, y) = (west + (c as f64 + 0.5) * scale, north - (r as f64 + 0.5) * scale);
                if let Some(h) = grid.bilinear(x, y).filter(|h| h.is_finite()) {
                    *v = h;
                }
            }
        });
    }
    let (lo, hi) = metres.iter().filter(|v| v.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v as f64), b.max(*v as f64)));
    if !lo.is_finite() {
        return err("The terrain model has no heights.");
    }
    // The sea of Minecraft stands at the sea level given, or, without a sea, at the lowest
    // place, so that a place far above the sea fits in the world too.
    let base = sea_level.unwrap_or(lo);
    // The sea at the sea level of Minecraft; the highest place under the top, with room
    // for trees and houses.
    let room = (Y_MAX - 40 - SEA_Y) as f64;
    if (hi - base) / vscale > room {
        let was = vscale;
        vscale = (hi - base) / room;
        ctx.notes.warn(format!(
            "The highest place, {} m, does not fit at {} m a block in height: heights are {} m a block instead.",
            fmt_real(hi.round()),
            fmt_real(was),
            fmt_real((vscale * 100.0).round() / 100.0)
        ));
    }
    let floor_y = (Y_MIN + 8) as f64;
    let ground: Vec<i16> =
        metres.iter().map(|h| if h.is_finite() { (SEA_Y as f64 + ((*h as f64 - base) / vscale).round()).max(floor_y) as i16 } else { i16::MIN }).collect();
    let (x0, z0) = (-(width as i32) / 2, -(depth as i32) / 2);
    let mut blocks = Blocks::new();
    let road_block = block_name(&p.get("road_block").unwrap_or_default()).unwrap_or_else(|| "minecraft:gray_concrete".into());
    let wall_block = block_name(&p.get("wall_block").unwrap_or_default()).unwrap_or_else(|| "minecraft:bricks".into());
    let roof_block = block_name(&p.get("roof_block").unwrap_or_default()).unwrap_or_else(|| "minecraft:spruce_planks".into());
    let pal = Palette::new(&mut blocks, &road_block, &wall_block, &roof_block);
    let mut place = Place {
        width,
        depth,
        x0,
        z0,
        ground,
        cover: vec![Cover::Grass; width * depth],
        road: vec![false; width * depth],
        floor: vec![i16::MIN; width * depth],
        roof: vec![i16::MIN; width * depth],
        wall: vec![false; width * depth],
        trees: Vec::new(),
        sea: sea_level.is_some(),
    };

    // What covers the ground, kind by kind in the order they come, water last.
    let areas = input(inp, "Areas");
    let mut counts: Vec<(String, usize)> = Vec::new();
    if !areas.is_empty() {
        let kind_at = p.get("kind_by").filter(|k| !k.trim().is_empty()).map(|k| areas.need_field(&k)).transpose()?;
        let mut kinds: Vec<CoverAreas> = Vec::new();
        for f in &areas.features {
            let Some(g) = &f.geom else { continue };
            let word = kind_at.map(|k| f.attrs[k].to_text()).unwrap_or_default();
            let cover = if kind_at.is_some() { cover_of(&word, &mut blocks) } else { Cover::Grass };
            match kinds.iter_mut().find(|k| k.0 == cover) {
                Some(k) => k.2.push((g, 0.0)),
                None => kinds.push((cover, word.trim().to_lowercase(), vec![(g, 0.0)])),
            }
        }
        kinds.sort_by_key(|k| k.0 == Cover::Water);
        for (cover, word, geoms) in &kinds {
            let mask = paint(width, depth, west, north, scale, geoms);
            let mut n = 0usize;
            for (m, c) in mask.iter().zip(place.cover.iter_mut()) {
                if *m >= 128 {
                    *c = *cover;
                    n += 1;
                }
            }
            counts.push((if word.is_empty() { "grass".into() } else { word.clone() }, n));
        }
    }
    // Roads, as wide as their expression says.
    let roads = input(inp, "Roads");
    if !roads.is_empty() {
        let names = roads.field_names();
        let width_text = p.get("road_width").filter(|w| !w.trim().is_empty()).unwrap_or_else(|| "6".into());
        let wide = expr::compile(&width_text, &names).map_err(|e| GbError(format!("The width of roads: {}", e.0)))?;
        let mut lines = Vec::new();
        for (i, f) in roads.features.iter().enumerate() {
            let Some(g) = &f.geom else { continue };
            let w = wide.eval(&expr::Row { feature: f, index: i, geographic: Some(false) }).map_err(|e| at_row(e, i))?;
            let w = w.as_f64().or_else(|| crate::model::parse_number(&w.to_text())).filter(|w| *w > 0.0).unwrap_or(6.0);
            lines.push((g, w));
        }
        let mask = paint(width, depth, west, north, scale, &lines);
        for (m, r) in mask.iter().zip(place.road.iter_mut()) {
            *r = *m >= 128;
        }
    }
    // Buildings: each painted on its own, its floor on the highest ground under it.
    let buildings = input(inp, "Buildings");
    let mut houses = 0usize;
    if !buildings.is_empty() {
        let names = buildings.field_names();
        let height_text = p.get("building_height").filter(|w| !w.trim().is_empty()).unwrap_or_else(|| "8".into());
        let tall = expr::compile(&height_text, &names).map_err(|e| GbError(format!("The height of buildings: {}", e.0)))?;
        for (n, f) in buildings.features.iter().enumerate() {
            let Some(g) = &f.geom else { continue };
            let Some(r) = geo::BoundingRect::bounding_rect(g) else { continue };
            let h = tall.eval(&expr::Row { feature: f, index: n, geographic: Some(false) }).map_err(|e| at_row(e, n))?;
            let h = h.as_f64().or_else(|| crate::model::parse_number(&h.to_text())).filter(|h| *h > 0.0).unwrap_or(8.0);
            // The columns of its box, painted.
            let c0 = (((r.min().x - west) / scale).floor() as i64).max(0) as usize;
            let r0 = (((north - r.max().y) / scale).floor() as i64).max(0) as usize;
            let c1 = ((((r.max().x - west) / scale).ceil() as i64).max(0) as usize).min(width);
            let r1 = ((((north - r.min().y) / scale).ceil() as i64).max(0) as usize).min(depth);
            if c1 <= c0 || r1 <= r0 {
                continue;
            }
            let (w, d) = (c1 - c0, r1 - r0);
            let mask = paint(w, d, west + c0 as f64 * scale, north - r0 as f64 * scale, scale, &[(g, 0.0)]);
            let inside = |c: i64, r: i64| c >= 0 && r >= 0 && (c as usize) < w && (r as usize) < d && mask[r as usize * w + c as usize] >= 128;
            let cells: Vec<(usize, usize)> = (0..d).flat_map(|r| (0..w).map(move |c| (c, r))).filter(|(c, r)| inside(*c as i64, *r as i64)).collect();
            let top_ground = cells.iter().map(|(c, r)| place.ground[(r0 + r) * width + c0 + c]).filter(|g| *g != i16::MIN).max();
            let Some(top_ground) = top_ground else { continue };
            let storeys = ((h / vscale).round() as i16).max(3);
            let floor = top_ground;
            let roof = (floor + storeys).min(Y_MAX as i16 - 1);
            for (c, r) in &cells {
                let i = (r0 + r) * width + c0 + c;
                if place.ground[i] == i16::MIN {
                    continue;
                }
                let (ci, ri) = (*c as i64, *r as i64);
                place.floor[i] = floor;
                place.roof[i] = roof;
                place.wall[i] = !(inside(ci - 1, ri) && inside(ci + 1, ri) && inside(ci, ri - 1) && inside(ci, ri + 1));
            }
            houses += 1;
        }
    }
    // Trees of their own, from points.
    let trees = input(inp, "Trees");
    for f in &trees.features {
        let points: Vec<geo::Point<f64>> = match &f.geom {
            Some(Geometry::Point(pt)) => vec![*pt],
            Some(Geometry::MultiPoint(m)) => m.0.clone(),
            _ => Vec::new(),
        };
        for pt in points {
            let (c, r) = (((pt.x() - west) / scale).floor() as i32, ((north - pt.y()) / scale).floor() as i32);
            let (x, z) = (x0 + c, z0 + r);
            if place.at(x, z).is_some() {
                place.trees.push((x, z, 4 + (hash(x, z) % 3) as i32));
            }
        }
    }

    // The chunks, side by side, each packed.
    let (cx0, cz0) = (x0.div_euclid(16), z0.div_euclid(16));
    let (cx1, cz1) = ((x0 + width as i32 - 1).div_euclid(16), (z0 + depth as i32 - 1).div_euclid(16));
    let all: Vec<(i32, i32)> = (cz0..=cz1).flat_map(|cz| (cx0..=cx1).map(move |cx| (cx, cz))).collect();
    let packed: Vec<((i32, i32), Vec<u8>)> = {
        use rayon::prelude::*;
        all.par_iter()
            .filter_map(|&(cx, cz)| {
                let b = chunk_blocks(&place, &pal, cx, cz);
                chunk_tag(&b, &blocks, cx, cz).map(|t| ((cx, cz), zlib(&t.root())))
            })
            .collect()
    };
    if ctx.stopped() {
        return err(crate::model::STOPPED);
    }
    let folder = ctx.resolve(&p.get("folder").filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "minecraft-world".into()));
    std::fs::create_dir_all(&folder).map_err(|e| GbError(format!("Cannot create the folder {}: {}", folder.display(), e)))?;
    // Regions of an earlier run that this one does not write again would stay: they go.
    let _ = std::fs::remove_dir_all(folder.join("region"));
    let chunks = packed.len();
    let regions = write_regions(&folder, packed)?;
    // Where one starts: the middle, on top of what stands there.
    let mid = place.at(0, 0).filter(|i| place.ground[*i] != i16::MIN).or_else(|| place.ground.iter().position(|g| *g != i16::MIN));
    let spawn = mid.map_or((0, SEA_Y + 2, 0), |i| {
        let (x, z) = (x0 + (i % width) as i32, z0 + (i / width) as i32);
        let top = if place.roof[i] != i16::MIN { place.roof[i] } else { place.ground[i] } as i32;
        (x, top + 2, z)
    });
    let name = p.get("name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Ographis".into());
    let creative = p.get("mode").as_deref() != Some("survival");
    let level = folder.join("level.dat");
    std::fs::write(&level, level_dat(&name, spawn, creative)).map_err(|e| GbError(format!("Cannot write {}: {}", level.display(), e)))?;
    ctx.files.push(level);

    // The picture from above: of the map in Ographis, and the icon of the world.
    let mut rgba = vec![0u8; width * depth * 4];
    for r in 0..depth {
        for c in 0..width {
            let i = r * width + c;
            rgba[i * 4..i * 4 + 4].copy_from_slice(&colour(&place, i, x0 + c as i32, z0 + r as i32));
        }
    }
    if let Some(img) = image::RgbaImage::from_raw(width as u32, depth as u32, rgba.clone()) {
        let side = width.min(depth) as u32;
        let square = image::imageops::crop_imm(&img, (width as u32 - side) / 2, (depth as u32 - side) / 2, side, side).to_image();
        let icon = image::imageops::resize(&square, 64, 64, image::imageops::FilterType::Triangle);
        let _ = icon.save(folder.join("icon.png"));
    }
    let readme = folder.join("ABOUT-THIS-WORLD.txt");
    let _ = std::fs::write(
        &readme,
        format!(
            "{name}, a world for Minecraft Java Edition {version} and later, made by Ographis.\r\n\r\n\
             To play it: copy this folder into the folder saves of Minecraft, on Windows\r\n\
             %APPDATA%\\.minecraft\\saves, and choose it under Singleplayer. A later version of\r\n\
             Minecraft brings the world up to date when it opens it.\r\n\r\n\
             A block is {scale} m across and {vscale} m in height. x goes east and z south.\r\n\
             x 0, z 0 is at {cx}, {cy} in the coordinate system of the terrain model{crs}.\r\n\
             The sea is at y {sea}. Beyond the place is a floor of bedrock.\r\n\r\n\
             Start at x {sx}, y {sy}, z {sz}. The commands are on, such as /tp and /gamemode.\r\n",
            name = name,
            version = VERSION_NAME,
            scale = fmt_real(scale),
            vscale = fmt_real((vscale * 100.0).round() / 100.0),
            cx = fmt_real((west - x0 as f64 * scale).round()),
            cy = fmt_real((north + z0 as f64 * scale).round()),
            crs = grid.crs.map(|c| format!(" (EPSG:{})", c)).unwrap_or_default(),
            sea = SEA_Y,
            sx = spawn.0,
            sy = spawn.1,
            sz = spawn.2,
        ),
    );
    ctx.files.push(readme);

    ctx.notes.info(format!(
        "a world of {} by {} blocks, {} chunks in {} region files{}{}, in {}",
        fmt_count(width as u64),
        fmt_count(depth as u64),
        fmt_count(chunks as u64),
        regions,
        if houses > 0 { format!(", {} buildings", fmt_count(houses as u64)) } else { String::new() },
        if counts.is_empty() {
            String::new()
        } else {
            format!(", ground: {}", counts.iter().map(|(k, n)| format!("{} {}", k, fmt_count(*n as u64))).collect::<Vec<_>>().join(", "))
        },
        folder.display()
    ));
    let gt = [west, scale, 0.0, north, 0.0, -scale];
    let picture = RasterImage { width, height: depth, rgba, geotransform: gt, vector: None }.into_table(grid.crs);
    Ok(vec![("Map".into(), picture)])
}

pub(super) const TYPES: &[NodeType] = &[NodeType {
    name: "MinecraftWorld",
    title: "Minecraft world",
    hidden: false,
    group: Group::Transformer,
    category: "3D models and views",
    desc: "Makes a real place into a world for Minecraft Java Edition, to walk and build in. The terrain model on Heights becomes the ground, block by block, with the sea where it is low. The areas on Areas say what covers it, by a word such as forest, water, field, sand, rock, marsh or built, in English or Swedish, or a block of one's own; a forest gets trees. The roads on Roads become paths of a block, the buildings on Buildings walls with windows, a floor and a flat roof, as high as an expression says, and the points on Trees trees. Written as a world folder for Minecraft 1.21.1 and later, to copy to its folder saves; Map is the world seen from above.",
    inputs: &["Heights", "Areas", "Roads", "Buildings", "Trees"],
    outputs: &["Map"],
    ports: None,
    params: PARAMS,
    run: run_minecraft,
    summary: |p| p.get("folder").filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "minecraft-world".into()),
}];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Feature, Field, FieldType, Grid, Table, Value};
    use std::io::Read;

    /// Reads NBT back, enough to find a tag by its path, for the tests.
    fn find<'a>(data: &'a [u8], name: &str) -> Option<&'a [u8]> {
        let mut key = vec![];
        key.extend_from_slice(&(name.len() as u16).to_be_bytes());
        key.extend_from_slice(name.as_bytes());
        data.windows(key.len()).position(|w| w == key.as_slice()).map(|at| &data[at + key.len()..])
    }

    #[test]
    fn values_are_packed_as_minecraft_reads_them() {
        // 4 bits: 16 values a long, the first in the lowest bits.
        let v: Vec<u16> = (0..16).collect();
        let longs = pack(&v, 4);
        assert_eq!(longs.len(), 1);
        assert_eq!(longs[0] as u64, 0xFEDC_BA98_7654_3210);
        // 9 bits for heightmaps: 7 a long, 256 values in 37 longs.
        assert_eq!(pack(&[1u16; 256], 9).len(), 37);
        assert_eq!(bits_for(2), 1);
        assert_eq!(bits_for(17), 5);
    }

    #[test]
    fn words_in_english_and_swedish_give_the_cover() {
        let mut b = Blocks::new();
        assert_eq!(cover_of("Sjö", &mut b), Cover::Water);
        assert_eq!(cover_of("barrskog", &mut b), Cover::Forest);
        assert_eq!(cover_of("Åker", &mut b), Cover::Field);
        assert_eq!(cover_of("myr", &mut b), Cover::Marsh);
        assert_eq!(cover_of("anything", &mut b), Cover::Grass);
        assert!(matches!(cover_of("minecraft:moss_block", &mut b), Cover::Own(_)));
    }

    #[test]
    fn a_place_becomes_a_world() {
        // A hill of 40 by 40 m, from 0 m by the sea in the west to 20 m in the east.
        let mut grid = Grid::blank(40, 40, [1000.0, 1.0, 0.0, 2040.0, 0.0, -1.0], Some(3006));
        for r in 0..40 {
            for c in 0..40 {
                grid.values[r * 40 + c] = c as f32 / 2.0;
            }
        }
        let heights = grid.into_table();
        let square = |x0: f64, y0: f64, x1: f64, y1: f64| {
            Geometry::Polygon(geo::Polygon::new(geo::LineString::from(vec![(x0, y0), (x0, y1), (x1, y1), (x1, y0), (x0, y0)]), vec![]))
        };
        let areas = Table {
            fields: vec![Field::new("kind", FieldType::Text)],
            features: vec![Feature::new(vec![Value::Text("skog".into())], Some(square(1010.0, 2000.0, 1040.0, 2040.0)))],
            crs: Some(3006),
            ..Default::default()
        };
        let houses = Table {
            fields: vec![Field::new("height", FieldType::Real)],
            features: vec![Feature::new(vec![Value::Real(6.0)], Some(square(1020.0, 2010.0, 1028.0, 2018.0)))],
            crs: Some(3006),
            ..Default::default()
        };
        let dir = std::env::temp_dir().join(format!("og-minecraft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("world").to_string_lossy().into_owned();
        let (out, notes) = run_for_test(
            "MinecraftWorld",
            &[("folder", folder.as_str()), ("kind_by", "kind"), ("building_height", "height"), ("name", "Test"), ("sea_level", "0")],
            vec![("Heights", heights), ("Areas", areas), ("Buildings", houses)],
        )
        .unwrap();
        assert!(notes.info.iter().any(|n| n.contains("a world of 40 by 40 blocks") && n.contains("1 buildings")), "{:?}", notes.info);
        let world = dir.join("world");
        // level.dat: gzip, with the name and the version.
        let mut level = Vec::new();
        flate2::read::GzDecoder::new(std::fs::File::open(world.join("level.dat")).unwrap()).read_to_end(&mut level).unwrap();
        assert_eq!(&level[..3], &[10, 0, 0]);
        assert!(find(&level, "LevelName").is_some_and(|r| r[2..6] == *b"Test"));
        assert!(find(&level, "DataVersion").is_some_and(|r| r[..4] == DATA_VERSION.to_be_bytes()));
        // The middle at 0, 0: chunks -2 to 1 each way, in the region 0 and -1.
        let region = std::fs::read(world.join("region/r.-1.-1.mca")).unwrap();
        assert_eq!(region.len() % 4096, 0);
        let slot = (31 + 31 * 32) * 4;
        let loc = u32::from_be_bytes(region[slot..slot + 4].try_into().unwrap());
        let (offset, sectors) = ((loc >> 8) as usize * 4096, (loc & 0xff) as usize);
        assert!(sectors >= 1);
        let len = u32::from_be_bytes(region[offset..offset + 4].try_into().unwrap()) as usize;
        assert_eq!(region[offset + 4], 2, "zlib");
        let mut chunk = Vec::new();
        flate2::read::ZlibDecoder::new(&region[offset + 5..offset + 4 + len]).read_to_end(&mut chunk).unwrap();
        assert!(find(&chunk, "xPos").is_some_and(|r| r[..4] == (-1i32).to_be_bytes()));
        // All the chunks of all the regions: the ground, the sea in the west, the forest
        // and the house, with bricks and glass.
        let mut all = Vec::new();
        for f in std::fs::read_dir(world.join("region")).unwrap().flatten() {
            let region = std::fs::read(f.path()).unwrap();
            for slot in 0..1024 {
                let loc = u32::from_be_bytes(region[slot * 4..slot * 4 + 4].try_into().unwrap());
                if loc == 0 {
                    continue;
                }
                let offset = (loc >> 8) as usize * 4096;
                let len = u32::from_be_bytes(region[offset..offset + 4].try_into().unwrap()) as usize;
                let mut c = Vec::new();
                flate2::read::ZlibDecoder::new(&region[offset + 5..offset + 4 + len]).read_to_end(&mut c).unwrap();
                all.extend(c);
            }
        }
        for name in [
            "minecraft:bedrock",
            "minecraft:stone",
            "minecraft:grass_block",
            "minecraft:water",
            "minecraft:oak_leaves",
            "minecraft:bricks",
            "minecraft:glass",
            "minecraft:spruce_planks",
            "minecraft:oak_planks",
        ] {
            assert!(all.windows(name.len()).any(|w| w == name.as_bytes()), "{} in the world", name);
        }
        assert!(world.join("icon.png").exists());
        let map = &out.iter().find(|o| o.0 == "Map").unwrap().1;
        assert_eq!(map.image.as_ref().map(|i| (i.width, i.height)), Some((40, 40)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
