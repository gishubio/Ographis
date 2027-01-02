# Choices and limitations

Why Ographis works as it does, and what it does not do yet.

## Choices that were made

- **Planar geometry in the model's own coordinate system.** Clipping, buffering and
  overlay are done in the coordinates the stream has. Area and length are planar in
  metre-based systems and geodesic in degrees.
- **Distances are in metres.** Buffer refuses a stream in degrees and asks for a
  Reproject before it.
- **Points on a boundary count as inside**, in Clip and Join by location. A point on the boundary between two areas therefore matches both. It is
  counted in both, gets the attributes of the first, and is reported in a warning.
- **Join by location does not overwrite.** An attribute of the polygon with a name the
  feature already has is not fetched, and the node says which. Give a prefix to get it
  under another name. A line or an area is placed by a point that lies on it, and keeps
  its own geometry.
- **Join by location counts what it finds.** Counted only, it gives each feature the
  number of features in Join that it touches or overlaps, as *Count points in polygons*
  did before 0.96.8: a polygon with no points gets 0, and a line counts the points on it.
- **Tools are named by what they do, types keep their names.** *Sort* is `Sorter` in the
  file, as before. A node that still has the name the program gave it, such as `Sorter` or
  `Sorter_2`, is shown as *Sort* and *Sort 2* when an older model is opened. A name
  you chose is left alone. The ports have the names they had.
- **GeoJSON is written in the coordinate system of the stream.** The file says which, and
  GDAL and QGIS read it right, but programs that expect WGS 84 will not. The output says so
  in the log when the stream is in something else. Put Reproject to WGS 84 before the
  output for a file to use on the web. Coordinates are written with millimetres in metre
  systems and seven decimals in degrees.
- **Rounding is a setting of the tools that measure.** Empty keeps all decimals, 0 gives
  whole numbers.
- **Sheets and CSV get no geometry unless asked.** Excel, LibreOffice and CSV have no
  geometry of their own, so the output leaves it out. *Geometry* in its form can write
  points as x and y columns, or any geometry as WKT.
- **Overwrite is the default; append adds after what is there.** In a GeoPackage the
  table, in a workbook the sheet, otherwise the file. New features are matched to what is
  there by the names of the attributes. An attribute the table or sheet lacks is added as
  a new field or column, except in CSV, where it is left out with a warning. A stream in
  another coordinate system than the layer is refused. GeoJSON is read and written again
  whole; the other formats are added to where they are.
- **Variables are text put in place.** `$(name)` is replaced by the value before the node
  runs, in every setting of every node: paths, expressions, names and values. A number in
  an expression is written as it is, `pop > $(least)`; a text in quotes, `'$(region)'`. A
  name that is not defined is an error on the node that uses it. Variables are kept in the
  model file, and `og run --var` gives a value for one run without changing the file.
- **A web request is sent once per address in a run.** Features with the same address share
  the answer. Requests go one at a time. Status 400 and above, no answer within the time
  limit, and an address that cannot be reached all go to Failed, with the reason in
  `_error`. The answer is kept as text, up to 50 MB; reading JSON in it is for later.
- **Progress is reported for large reads.** An input that reads 100,000 features or more
  writes a line in the log every tenth of the way, when the format knows the number
  beforehand, as GeoPackage, Shapefile and CSV do. Otherwise every 500,000. Web requests
  are reported every tenth from 20.
- **Counts have a space between the thousands**: 4 303 726. Coordinates and other numbers
  are written as before.
- **The map draws everything**, as shapes up to 40,000 in view and as an image above. The
  image has no smoothing, and is drawn again when the view stands still.
- **CSV the way European files tend to look.** Semicolons and decimal commas are detected.
  Files that are not UTF-8 are read as Windows-1252. `0114` stays text.
- **A missing coordinate system is only guessed for CSV**, and the guess is logged. For
  GeoPackage, Shapefile and GeoParquet without one it is an error that asks you to set
  `crs`. Drawings and models, DXF, city models, OBJ, glTF and IFC, which seldom say, are
  read without one, with a warning: they can be looked at in 3D and written, but not
  reprojected or put on a background map until `crs` is set.
- **The output overwrites.** In a GeoPackage only its own layer is replaced.
- **The limits of Shapefiles are handled openly.** Field names are cut to ten bytes and
  logged. Mixed geometry types are split into `_point`, `_line` and `_area`.
- **Dropped files are stored by relative path** once the model has been saved in a
  folder above them, so that the folder can be moved as a whole. Otherwise by absolute path.
- **A 3D model goes with its features.** A tool that keeps some features as they were, or
  puts them in another order, such as Test, Filter by value, Remove duplicates, Sort or
  Take, keeps their part of the 3D model too, so that the buildings of a city model that
  pass a test can be rendered. A tool that changes the features gives no model, unless it
  makes one.
- **Many files, one stream.** An input of a folder reads the files in name order. The
  attributes are the union of what the files have, and a file that lacks one gets empty
  values. A file in another coordinate system is reprojected to that of the first, with a
  warning. An error names the file it came from.
- **The file name is a setting of the input**, not a tool. Further down the
  stream nothing knows which file a feature came from.
- **The date and time are those of the start of the run**, the same for every feature and
  every Stamp date and time in it. They are written as text: `2026-10-11` and `14:05:09`.
- **Excel has no geometry.** The output puts points in the columns `x` and `y` and other
  geometries in `wkt`, or leaves the geometry out. The input gives a table without geometry.
- **The first row of a sheet is taken as the column names.** The input has a setting for
  sheets where it is data.
- **Workbooks are written by the program, not by GDAL**, so that they can be styled. An
  output replaces its own sheet, in the place it had, and keeps the other sheets with their
  formatting. GDAL still reads the files. Formulas and charts in the other sheets have not
  been tried.
- **A styled sheet has its colours in the cells.** Every second row is filled when it is
  written. Sorted in Excel afterwards, the bands move with the rows. Columns are as wide as
  the name or the longest value among the first thousand rows, at most 60 characters.
- **A bold, locked top row is the default** for a workbook. Set them to No for plain data.
- **A raster becomes features.** Each cell with a value is a point in its middle or a
  square, with `col`, `row` and one attribute per band, named after the band when it has a
  description. Cells without a value in any band are left out. A raster with more than
  five million cells is only read with a limit, or as its outline.
- **The parts of a split attribute are typed like a CSV column**: whole numbers, decimal
  numbers or text, and a code with a leading zero stays text. A feature with nothing to
  split comes out once, with an empty part.
- **Filter by value compares as text, and numbers as numbers**: 2 and 2.0 are the same in
  a column of numbers, but `01` is not `1` in a column of text. Empty values go to Other.
  Removing a value removes its output and the connection from it. The other connections
  follow their values.
- **Manage attributes keeps what it does not know about**, unless *Attributes that are not
  listed* says Remove them. Once something in the list has been changed, every attribute
  that came in is in the list, and the setting only decides what happens to attributes
  that appear later. New attributes are calculated from what comes in, by the names it
  has there.
- **Neighbours are kept together by shared vertices.** With *Keep neighbours together*,
  Generalize finds what areas and lines share by vertices that are exactly the same, and
  simplifies each shared piece once. Where neighbours do not share vertices, as when one
  has a vertex the other lacks, each is simplified on its own there. Where a simplified
  piece would cross another or itself, or pass over another, the vertex farthest from the
  simplified line is put back on that stretch, round after round, up to 200 rounds, after
  which the piece is kept as it was (0.97.4; before, the tolerance of the whole piece was
  halved). Rounding is tried for the whole piece and otherwise corner by corner, from the
  middle of the segment before to the middle of the one after, and a corner that would
  cross something stays sharp.
- **Aggregate keeps the geometries, Dissolve merges them.** Points, lines and areas are not
  put into one geometry: a group with several kinds becomes one feature for each.
- **The cells of a raster are marked as such** through the tools, so that Filter by geometry
  type can send them to Raster. Mixed with features from elsewhere they lose the mark.
- **The latest models are remembered** in `%APPDATA%\Ographis\recent.json`.
- **The map draws lines without sharp mitres.** Points that fall on the same pixel and
  points where a line turns straight back are left out of the drawing, since such corners
  were drawn as long spikes. The data is not changed.
- **An output with nothing connected does not run**, so that it does not write an empty
  file over a good one.
- **A disabled node lets nothing through.** A node that is fed only from disabled nodes is
  skipped, and so on downstream, so that an output does not replace a good file with an
  empty one. A port that also gets something from elsewhere runs on that. None of this
  counts as an error or a warning.
- **A file from the web is fetched to this computer and then read like any other.** It is
  kept in a folder per address under the temporary folder of the system, and fetched again
  in every run unless the input is told to keep it. An address without a file name gets
  one from what the server says it sends, so the JSON or CSV from a WFS request is read
  as that. The system proxy and certificates are used.
- **A zip file is read without unpacking**: the Shapefiles in it as layers, or else the
  first data file in it.
- **The limit of an input counts features for the input as a whole**, in the order the
  files and layers are read. What is above the limit is never read from GeoPackage,
  Shapefile and Excel. A CSV file is read in full and then cut.
- **An output that is told a format gives the file that extension.** In the program the
  list and the file name follow each other, so that the name always says what the file is.
- **An output changes types only in what it writes.** Text that is not a number becomes
  empty when written as a number, text longer than its length is cut, and both are
  counted in a warning. The stream itself is left as it was.
- **Undo goes back through the states of the model.** A drag is one step, and so is
  what is typed in a field before the field is left. The result of the latest run is kept
  and marked as out of date. Opening a model starts a new history.
- **Sorting the table is for looking.** It does not change the stream, and the number of
  a row stays its place in the stream.
- **A group box holds what lies in it**, decided by where the middle of each node is. What
  follows a box is settled when the drag starts, so a box does not sweep up what it passes.
- **A box follows its contents when all of it is dragged.** With several nodes selected, a
  box goes along if every node in it is among them, and with everything selected all
  boxes do. One node dragged alone leaves its box, which is how it is taken out of it.

- **A model is cut from above.** Clip cuts 3D models by the clip areas as seen from above:
  each triangle in its own plane, and walls by upright planes, so a building cut in two is
  left open where it was cut rather than closed with a new wall. Whatever is cut keeps the
  heights, normals and texture coordinates of what it came from. The clip areas are kept in
  tiles of a grid, so that a triangle near a long boundary is cut against a few corners
  rather than all.
- **A web map is a folder of plain files.** The page and the data are written beside each
  other, the data as scripts rather than as GeoJSON files, since a browser lets a page read
  scripts from the disk but not files. The libraries are loaded from unpkg.com at a fixed
  version, so that the folder stays small. PMTiles need a web server, since they are read in
  parts; MapLibre is then the one to use.
- **No data vanishes without a word.** Every tool says what it made and warns about what it
  left out, and when its settings are allowed but surely not meant. Where a tool has not
  said why features came in and nothing went out, the runner says so, and a test runs every
  tool on a mixed stream to find those that give nothing without a word.
- **A map is kept as shapes as it is drawn.** Draw map and the charts draw on a surface that
  keeps each path, colour and picture as well as the pixels, so that the same map becomes a
  PNG, a PDF of shapes or an SVG with one drawing. The PDF is written by Ographis itself,
  without GDAL, with the corners of the map in degrees as ISO 32000-2 says, so that it is
  placed on the map, and each layer of the map as a layer of the PDF. A map too large to keep, beyond some twenty million pieces, is kept as
  pixels only.
- **GeoJSON is in WGS 84.** RFC 7946 says so and web maps take it for granted; keeping
  another coordinate system is a choice, named in the file in the older way.
- **A tool of one's own is a model inside a node.** The model inside is kept whole in the
  setting `tool` of a `CustomTool` node, so that a model file is still one file and can be
  read without the program. Its ports are its Tool input and Tool output nodes, in the order
  they lie from the top. A group box stays only a box: nodes become a tool only when that is
  asked for, and a tool can be unpacked into a box again. While the inside of a tool is on
  the canvas, saving and running take the whole model, so nothing is lost by forgetting to go
  out first.
- **A connection is judged only when it is sure.** Before a run, a connection is marked when
  its ports surely do not go together, such as features into a tool that needs a raster. A
  port that passes on what came in, or an input whose path is a pattern or a variable, is not
  judged, so the mark is never wrong, only sometimes missing.
- **A setting can take a value from data.** `$(node.attribute)` is the value of the attribute
  in the first feature the node gives. It is put in as a variable is, and the node runs after
  the one it takes it from, as if they were connected. A connection is not drawn for it.
- **The command line lets go of what it has used.** `og run` drops what a step made once
  every step after it has used it, so that the largest step, not all of them, sets the peak
  of memory. The program keeps everything, to show it.

- **Google Sheets with a service account, not a login.** A service account is a key that
  is kept as an API connection and shared with the sheet, and works the same in a scheduled
  run as on the screen. A login with a Google account in the browser would need Ographis to
  be registered and reviewed by Google. A sheet shared with a link needs neither.
- **A ready map style changes the colours, not the layers.** Light, Dark, Old topographic
  and black and white are made from the colours each layer has, so that layers stay apart
  in every style and the model keeps one set of colours.
- **.json stays GeoJSON.** A file named .json with the format left to the file name is
  written as GeoJSON, as before 0.96.1; plain JSON is the format JSON chosen in the list.

- **Heavy vector tools use all the cores.** Dissolve merges its groups at once, and a large
  group in pieces of neighbours that are then merged two by two; Buffer, Clip, Intersect
  and Join by location work feature by feature on every core. Reading and writing files
  still go one after the other.
- **XML is read as JSON is.** An XML file or text is made into the JSON the JSON tools
  read, so that records are found, flattened and picked by path in one way for both.
  Elements that come again are lists, XML attributes values under their names.
- **IDS is checked against what is read of IFC.** Class, attributes, property sets,
  material and storey are what an IFC object becomes in Ographis, and the requirements are
  checked against them; classifications are not read, and are left out with a word in the
  log rather than counted as missing.

- **Splats are points with more to them.** A scene of Gaussian splats is a point cloud whose
  points are the middles of the splats, with their size, turn, opacity and colour beside,
  so that the tools for point clouds filter, thin and reproject them, and the map and the
  table show them as points. The 3D view draws them soft, from far to near, over the
  surfaces it has drawn.
- **Ready rules of the road read the attributes as the data names them.** OpenStreetMap has
  its tags; NVDB has names that differ between exports, so they are found by a part of
  their name, and the log says which were used.

- **An assistant works through the tools of Ographis, not around them.** `og mcp` gives it
  what a person at the canvas has: the data in short, the tools, a model it can check, try
  and look at. What it makes is an ordinary model, which stays and runs without it. It
  gets summaries, pages of rows and pictures, not whole files, so that large data works and
  stays on the computer; and it works within limits set by the user when the server is
  started, not by asking the assistant to be careful: folders, no secrets, nothing written
  over, a trial first, the web and databases only when allowed.
- **Dissolve merges what touches, not what is near.** The areas are put in clusters that
  touch, found on every core, and small clusters are merged many at once while a large one
  is merged in pieces of neighbours. Land cover, where every area touches others, is merged
  on all cores, and the count of each part is found from where its members lie.
- **DXF and DWG are written by acadrust.** It is in Rust and under MPL-2.0, writes DWG of
  2010, 2013 and 2018 without a library from Autodesk or the ODA, and reads the template,
  so that the tables, styles and blocks of a client are kept as they are.
- **STEP is written as faceted solids.** Each triangle is a face of a closed solid, which
  CAD programs read as a body they can measure and cut; curved surfaces are not made.
- **A place is fetched from open data on the web.** The Copernicus DEM and Sentinel-2 are
  read where they lie, only the part that is needed, without an account; the picture is
  made of several clear dates, cloud by cloud.
- **The walk-through is one page.** The model is inside it, so that it opens from the disk
  without a server; three.js comes from unpkg. The sun is worked out in the page, so that
  the time can be moved there.
- **AR on the table is done by the phone.** The page hands the model to AR Quick Look on
  iPhone and iPad and to Scene Viewer or WebXR on Android, through <model-viewer> from
  Google, which comes with the folder. They find the table, keep the model still as one
  walks around it and light it as the room is lit, better than a library in the page could.
  Ographis makes what is its own: the model small, with its middle at the bottom, as glTF and
  as USDZ with Y up, which Apple wants, the page and the QR code.
- **Buildings are made from their attributes, not from a library of models.** A roof shape,
  a height and a kind give a building that looks like one at a distance of a street, and a
  facade is one texture of a bay and a storey, repeated, so that it costs little to draw.
- **Lighter models are made by meshoptimizer.** It is the library that game engines and the
  glTF tools use; its simplification keeps the edges of each piece, and its packing is the
  EXT_meshopt_compression that web viewers read. Textures are not made KTX2, which needs an
  encoder of its own; JPEG is what packed models get.

## Known limitations

- GeoParquet: only geometry in WKB is read, not the native GeoArrow encoding. Within a
  rectangle only the row groups whose box statistics reach into it are read (and from the web
  only fetched); a file without a box column (the covering of GeoParquet 1.1, or `bbox`) is
  read whole. Ographis writes the rows in the order they come, so its own files are only as
  quick to read in parts as that order is close in space.
- DXF: solids from ACIS (3DSOLID, REGION, BODY) are not read, nor the header of a binary
  DXF; dimensions become their lines and texts. Colours are those GDAL gives, with ByLayer
  taken from the layer; the map under the canvas draws a drawing in them, and Draw map can
  (*The colours written in it*). Hatches become areas.
- Vector tiles: Mapbox Vector Tiles are read, not yet the newer MapLibre Tile format (MLT).
  The Rust library for it needs a newer compiler than Ographis is built with, and changes
  from week to week; it will come when it has settled. Tiles are written as PMTiles, one
  layer to a file, without simplifying beyond the grid of the tiles and without dropping
  features at low zoom levels: start from a zoom level where the features are not too many,
  or generalize them first. Features are
  only as exact as the tiles at the zoom level read, and a feature cut by the tiles is put
  together by its id and attributes, so two features alike in both become one.
- Rasters: the tools that measure from cells take a cell as inside an area when its middle
  is, and work on rasters whose rows run east and west, not turned ones. Visible area follows
  rays to the edge of a square around each place, with the height of the cell each ray passes
  through: quick, and a little rougher than tracing every cell on its own.
- Point clouds: Height above ground makes its ground of the lowest ground point in each cell,
  with holes filled from around; a real terrain model on *Ground* is better where it exists.
  Classify ground points is a simple morphological filter: it finds most of the ground on
  ordinary land, but steep slopes need a larger slope, and the largest object must be larger
  than the largest building. Building heights tells flat, shed and gable roofs; hipped roofs
  and roofs with dormers or many planes are told as other. LoD2 buildings fit one of flat,
  shed, gable (along or across) or hipped to the whole roof of a building, on its smallest
  rotated rectangle: an L-shaped house or a roof with dormers gets the one that fits best,
  and *roof_fit* says how well.
- Networks: Build network joins ends and splits lines within a tolerance; it does not know
  turns that are forbidden or tunnels without a level attribute. Service areas are drawn
  around the roads reached, as wide as asked, not as a hull of the points reached.
  Allocate to nearest gives a piece of road to the facility nearest its middle.
- Schedule uses the Task Scheduler as the user who makes the task, running while that user
  is logged in. A run at night with no one logged in needs the task changed in the Task
  Scheduler to *Run whether user is logged on or not*, which asks for the password there.
- The lineage fingerprints files of up to 200 MB (FNV-1a, quick and not cryptographic):
  it tells that a file has changed, not that it has not been tampered with.
- DWG is read through acadrust, a young library that is held at one version. It writes the
  drawing as DXF, which is then read as DXF is; what acadrust cannot read is left out with a
  warning, or the drawing cannot be read. Writing DWG is not offered. acadrust 0.6.8 reads the
  angles of clockwise arcs in hatch boundaries mirrored and writes them mirrored again, which
  drew large circles; Ographis turns them back before the DXF is written, and this has to be
  taken away when acadrust mends it. The DXF it writes is read as UTF-8, whatever code page the
  drawing was made in.
- A point cloud is kept as columns (`Cloud` in cloud.rs) rather than a feature for each
  point. The tools for point clouds work on the columns and give a cloud back, or features
  when they got features. Every other tool gets the points as features, made when it runs:
  that is where memory can run out, and the log warns. Extra attributes of a cloud, such as
  the height above ground, are kept as values of their own and take more memory than the
  coordinates.
- A series of pictures over time is the stream's `series`, a grid for each time with the
  names of its bands; the first is also its grid, so the other raster tools take that one.
  Read satellite bands reads every picture onto one grid with GDAL's warper and holds all of
  them in memory: an area of 10 × 10 km at 10 m and three bands is about 12 MB a picture (4 bytes a cell and band).
  Scale and offset are given by hand, not read from the catalogue.
- Check topology finds gaps as the holes of all the areas put together, unless a boundary is
  given: then a gap that opens to the outside is found as the part of the boundary no area
  covers. Without a boundary, such a gap cannot be told from the outside.
- 3D solids, regions and surfaces of DWG and DXF are made into triangles from their ACIS
  faces: flat faces, also with arcs and holes, and faces on cylinders, cones, spheres and tori,
  laid out on the parameters of their surface (round the axis and along it), filled with
  triangles of a 32nd of a turn and taken back onto it (dwg_curved.rs). A face whose edges go
  round more than twice, or round a torus both ways, and free-form (spline) faces are counted
  and left out. Bodies inside blocks are not read yet. Pictures, references to other
  drawings, underlays, OLE objects and tables are not read, and the log says how many.
- Heights are changed between height systems by PROJ with the grid of the geoid, and never
  with a "ballpark" change, which PROJ otherwise makes without a word when the grid is
  missing: it moves the heights by nothing. Grids for Sweden, Norway and EGM96 come along in
  `data/proj-grids`; PROJ may fetch others only while Change height system runs, and only when
  it is allowed to. A stream keeps one coordinate system, an EPSG code for the places; which
  height system its heights are in is not kept with it, and is said in the tool.
- GPX and KML are written by Ographis itself, not by GDAL's drivers, which put attributes
  in the wrong places by their order: in KML they lost all but the name. A KMZ is laid out as
  GDAL's own, doc.kml linking to the layer in layers/, since QGIS and GDAL otherwise do not
  find the attributes in it. GML is written by GDAL as GML 3.2; a stream that mixes
  features with heights and without is valid GML, but GDAL reads the flat ones of such a
  file wrongly.
- S-57 is read with GDAL's options for charts: updates applied, soundings as points of their
  own with their depth, texts in the national characters of the chart. The names to read of
  the object classes are the 80 or so most charts have; others keep their code.
- GTFS, NetCDF and Zarr are read through GDAL. A cube is read through the classic rasters of
  GDAL, where the steps along the other dimensions (time, height) are bands; a variable of
  four dimensions has a band for each combination. Only variables on a regular grid can be
  read: curvilinear grids, with latitude and longitude in arrays of their own, are not placed.
  Calendars other than the usual one (360 days, no leap years) are named as if they were it.
- The QGIS project is written as QGIS 3.34 writes one, and has been opened and drawn with that version. Icons, clusters and the order of
  drawing are not carried over, and an expression of Ographis in a label is handed to QGIS as
  it is, which reads most of them the same.
- Check geometry checks the objects of a 3D model in 3D (0.97.4), on their triangles: the
  corners of each body are made one within the tolerance, an edge with a corner of
  another face on it is cut there, and each edge must then have two faces going opposite
  ways along it. Faces that cross are found by a sweep over their boxes, within each body;
  faces that share a corner are not compared. The bodies of an object are the parts that
  share corners in the file and are closed on their own; parts that are open and meet are
  one. The IFC reader shares the corners of each part of an object for this. A face of the
  file that is not plane cannot be seen, as the faces are triangles by then. In the IFC
  examples, walls whose openings Ographis cuts out may get faces without area and edges
  of more than two faces, which come from the cutting and not from the file.
- Buffer in 3D (0.97.4) draws spheres and tubes directly, and the buffer of an area or a 3D
  model on a grid of cells: the distance from each corner of a cell to the nearest
  triangle, then the surface at the buffer distance by marching tetrahedra, six to a cell
  and cut the same way in every cell, so that the body is closed. The cells are about a
  quarter of the distance across, and at most 8 million corners for one object; a larger
  one is drawn coarser. A closed model is filled by counting how often a line along x
  crosses it. A tube turns round its corners by rings about the corner, so that on the
  inside of a sharp turn its surface folds into itself.
- Join by attribute compares similar keys by Jaro–Winkler on keys made plain, every key of
  Requestor against every distinct key of Supplier, on all cores; above 30 million
  comparisons, only keys that begin with the same letter are compared.
- Kriging in Interpolate points to raster fits its variogram to at most 1 500 of the points,
  in 15 classes of distance up to half the extent, and kriges each cell from its nearest
  points. A thin plate spline over more than 1 000 points is fitted again for each set of
  nearest points, which the cells of a row often share.
- A large file goes through the model in chunks (0.97.4) when its input and everything
  after it allow it: an input of one file in a format that is read in parts, tools that
  each take one feature at a time, as a list in `chunks.rs` says, and outputs to GeoPackage
  or CSV. The run then reads 100 000 features, lets them through the chain, and the outputs
  add them to what the first chunk wrote; the input keeps its file open between them. A
  CSV file is read through once first, a block of 32 MB at a time, for the types of its
  columns, so that every chunk has those of a whole read. The first chunk sets the types of
  what the tools make; whole numbers among decimals become decimals, anything among text
  becomes text, and a change the other way stops the run. A chunk is a little slower than
  all at once, as a GeoPackage is opened again for each chunk and its spatial index grows
  row by row: 3 million areas took 43 s in chunks and 28 s whole, and 0.8 GB of memory
  instead of 2.6 GB.
- A QGIS style (.qml) is read for points, lines and areas, as QGIS 3 writes it, with options
  or the older props. Classes become classes of Ographis, coloured as in QGIS, but each
  class takes only its colour from its symbol: the widths and the outline are those of the
  first class. Styles of rasters are not read. Styles saved by QGIS 3.34 are among the
  tests.
- SLD is written as version 1.0.0, which GeoServer, MapServer and QGIS read. Patterns, lines
  that labels follow and labels that may overlap use what GeoServer knows beyond the
  standard (the marks `shape://…` and vendor options), which other servers leave out. The
  styles have been read back by QGIS 3.34, with their classes, colours, scales and labels;
  QGIS leaves out sizes after a value (`Interpolate`), which GeoServer draws.
- The PDF of Report is set in Helvetica, which every PDF reader has, so it is small and needs
  no font in it; letters outside Windows-1252 become question marks there. The web page has
  them all.
- 3D Tiles are placed on the globe by a frame at the middle of the model, turned as the grid
  of its coordinate system: over tens of kilometres the curve of the earth is not followed.
  The tiles are all at one level of detail, split by how many triangles they hold.
- Overture Maps: the catalog and the files are read as Overture lays them out. When it changes
  that, the tool may need to follow. A part (row group) of a file holds tens of thousands of
  features, so even a small rectangle fetches some megabytes. A release is kept by Overture
  for a few months; models that name one stop working after that.
- Catchments and streams use D8 (each cell drains to one neighbour), which draws streams in
  steps of 45°. Hollows are filled, so lakes drain through their lowest outlet.
- Background maps: WMS is asked for in Web Mercator (EPSG:3857), and WMTS only with a tile
  matrix set in Web Mercator, as the tiles of the map are.
- City models: textures and other appearances of CityGML and CityJSON are not read; the
  surfaces are coloured by what they are. Geometry that an object only points to with an
  XLink elsewhere in the file is not followed. A TIN relief has no level of detail of its
  own.
- The run history is kept beside the model, so the folder of the model must be writable
  for it; when it is not, the model runs without history and lock. Locks on a shared drive
  are not checked across computers for a process that has ended, only by their age.

- 3D Tiles: tiles compressed with Draco, as Google's photorealistic tiles and many on Cesium
  ion are, are not read yet, nor instanced models (.i3dm), features told apart by a texture
  (EXT_mesh_features), or the metadata of tiles and contents in tileset.json. A tileset with
  both models and point clouds gives the models. Heights are above the ellipsoid; *Move the
  heights by* takes the geoid away as one number for the whole tileset. Reading 3DBAG has
  not been tried against its own server.
- Point clouds: each point is a feature, so at most two million are read unless more are
  allowed; thin with *Every n-th point*, or read only some classes or a rectangle. COPC is
  read as plain LAZ, from the start.
- Raster calculator counts with grids, not with pictures of colours, and with rasters that
  are not turned.
- Render 3D scene: clouds are painted on the sky and cast no shadows of their own, and the
  water shows nothing beneath its surface. Lamps light what they shine on directly, but
  not by light bounced on, and are not seen in mirrors and water; lit windows glow, but
  their light does not fall on the street. The windows drawn on plain walls are a pattern
  of 2.6 by 3 m from the bottom of each building, not the real windows. Outlines are not
  there yet. Without a denoiser, low sun, haze, depth of field and few rays give a grainy
  picture: *Best* quality smooths it.
- Extrude makes flat tops: no pitched roofs. Generate TIN from a raster places the corners
  on the middles of cells, and leaves out triangles over cells without a value by their
  middle, so the edge along such cells is ragged.
- libspatialite is not loaded (SPATIALITE_LOAD=FALSE). When a GeoPackage or SQLite file is
  closed it cleans up libxml2 for the whole process, which crashes another thread reading
  XML. GDAL reads SpatiaLite files without it; only its SQL functions are lost.
- Outline from above: the shadow of each object is the union of its triangles seen from
  above, so a surface open at the top, such as a mesh without a top face, still gives its
  whole area; a section only gives areas where the cut goes through closed solids. Objects
  without a storey count their height from the bottom of the object when the storey is chosen.
- SQL before and after run as they are written, in the transaction of the write; Ographis
  does not check them, and a statement that commits or changes the transaction itself, such
  as VACUUM, fails there.
- IFC: swept disks and solids swept along curves, surfaces of extrusion and revolution,
  and unions that are to be melted into one are not read; a union keeps both parts as they
  are. Curved faces are made of triangles within 2 mm of the surface, or 1 % of the face.
  Edges along trimmed curves are drawn straight. IFC as XML (.ifcXML) and zipped (.ifcZIP)
  are not read. Very large files (several hundred MB) are held in memory while they are
  read.
- Labels: one line each, in Inter, the built-in font. Labels of lines are straight, along
  the line where it is at its middle, not bent with it. A label may cover the symbols of
  other points; only labels keep clear of one another.
- 3D models are written as OBJ and glTF, not as 3D Tiles. A model with more than 20 000
  objects, such as a large TIN, is one node in glTF.
- PDF: a map from Draw map is written as lines and areas, a layer each, in RGB or for a
  printer in CMYK, with bleed and crop marks. With the ICC profile of the press it is a
  PDF/X-4 whose colours are turned into the inks of that press through the profile (moxcms),
  greys and black in black ink only; text is kept as the outlines of its letters, not as text.
- The primary key is set when a table or a layer is made. Added to one that is there, the
  rows get the key it has.
- A Cloud Optimized GeoTIFF on the web is read with the rectangle as an image or a grid.
  Read as points or squares, the whole file is read.

- Web APIs: pages that are asked for with POST and a body, as some STAC catalogues do, are
  not followed. STAC search finds items; their files are read with Input one at a time, by
  their address. Only EPSG coordinate systems can be chosen, not ESRI or IGNF codes. GTFS
  realtime (protobuf) and XML answers other than through WFS are not read.
- Everything is held in memory, also by the map, which keeps its own copy of the
  coordinates. A stream of 4 million road links needs several GB.
- Areas that cross the boundary of the clip area are clipped against the whole clip area,
  one at a time. That can be slow with many areas against a detailed boundary. Points and
  lines have an index.
- Dissolve keeps only the group-by attributes and a count.
- Join by location cannot take the feature in Join that a feature overlaps most.
- Join by location cannot join to the nearest feature: Find nearest does that.
- Dates are read as text, from Excel as `2026-10-11`. An output can write text, whole
  numbers and decimal numbers, not dates.
- The attributes at each step are known after a run, not before. A new node shows them
  once the model has been run with it.
- The counts fill in node by node during a run. Within a node only reading and web
  requests tell how far they have come.
- Stop and Pause act at once in reading, web requests, drawing a map and Generate TIN.
  Other tools are left to finish on their own three seconds after Stop: the run ends, but
  the tool goes on using the processor beside it until it is done, and an output that was
  writing may finish its file.
  The time a node was paused counts in its time in the log.
- What is reused is kept in memory, not on disk, and is gone when the model is closed. A
  node is run again when its settings, the variables, what is connected to it or the date
  of the file it reads have changed, but not when a file on the web has: use *Run everything
  again* (Ctrl+F5) for that. Outputs and Run model always run. *Run from here* does not run outputs and branches that are not after the
  node.
- Thiessen polygons are made from single points. Points in the same place share an area,
  with a warning. The cut against Boundary needs both streams in one coordinate system.
- Lines to polygons joins the parts of one feature, not lines from different features, and
  makes each ring an area of its own: a ring inside another does not become a hole.
- Extend lines goes straight on from the last piece of each end. It does not stop at
  other lines, as an extension to the nearest line would.
- The menus are worked from the keyboard with Alt, F10 and the arrows, but the letters are
  not underlined, and items within a menu have no letters of their own.
- The command line runs the whole model. *Run to here* and *Run from here* are in the
  window only.
- PDF has a picture and a title, nothing more: no legend, scale bar, text boxes or
  vector graphics. Features without a map are not written to PDF. The title is in
  Helvetica, which has å, ä and ö but not every letter.
- A file from the web is fetched whole before it is read, also when the input has a
  limit. Addresses that need a login are not supported. Fetched files are left in the
  temporary folder of the system.
- The files of a folder are read one after another, and all of them are read again in
  every run.
- The length of a field is only kept by formats that have such a thing: Shapefile and
  GeoPackage. The text is cut in every format.
- The input opens everything GDAL can open as vector data, but only GeoPackage,
  Shapefile, GeoJSON, Excel, LibreOffice Calc, CSV, txt and GeoTIFF are tested, and zip
  files with Shapefiles in them.
- A GeoJSON file holds one layer, and nested values in it are read as text. Newline
  delimited GeoJSON and TopoJSON have not been tried.
  `.xls` from before Excel 2007 is read only if the GDAL build has that driver.
- A tool goes into a connection by its first input and its first output, and only when
  both are free.
- Undo does not reach back before the model was opened, and does not cover what is
  not part of the model: the selection, what is folded out, and the zoom.
- Copy and paste carries nodes, notes and the connections between them, not group boxes
  or the variables of the model.
- Find nearest finds one feature, the nearest. Distances are in the units of the
  coordinate system, so a stream in degrees gives degrees, with a warning.
- Overlay areas takes the parts of the Overlay as they are. Where the Overlay areas overlap
  each other, Both gets a part for each of them.
- Split lines splits at crossings between all lines that come in, also of the same
  feature, but not where a line touches itself at a corner it already has.
- Statistics are of the stream as it came out of the latest run. The smallest and largest
  text go by the codes of the characters, not by the Swedish alphabet: upper case comes
  before lower case, and Ä before Å.
- With the attributes folded out on all nodes, nodes that stand close cover each other.
- The map has no labels, and no setting to turn them on. With many features in view it
  shows an image, where a click finds the feature but nothing is lit up under the pointer.
- The line under the top row of a sheet with *Lock the top row* is drawn by Excel and
  LibreOffice to show where the lock is. It cannot be taken away while the row is locked.
- Names from the data are for files, layers and sheets of Output, not for the PDF, PostGIS
  or a picture. `now()` is the time of the run.
- Heights (Z) are read from and written to formats that GDAL reads and writes with Z, such
  as GeoPackage, Shapefile and GeoJSON, but not to CSV, Excel or PostGIS. A tool that changes
  the geometry, such as Buffer, Clip or Simplify, makes it flat. Measures (M) are dropped.
  The 3D view draws at most 400 000 coordinates (of more, every n-th feature, spread over
  all of them, so that a point cloud shows its whole tile), 1.5 million triangles of a model
  (the smallest are left out of larger ones) and a grid at most 160 cells on a side.
- OBJ and glTF are read, not written: a model is written as its objects, with Z, to the
  formats that take them. Bump maps, normal maps, reflection maps and see-through parts of
  textures are not used; NURBS and curves in OBJ files are left out. glTF compressed with
  Draco or meshopt is not read, nor are skins, animations or cameras; a glTF placed on the
  globe through an extension, as from Cesium, is placed by the input like any other.
  Textures that are moved, turned or scaled (KHR_texture_transform) are read, but sheen,
  clearcoat and material variants are not: a velvet chair gets its colour and pattern,
  not the shimmer of the cloth.
- Render 3D scene follows one bounce of light from nearby surfaces, not more, and mirrors
  only in glass. Its pictures have no coordinates. Large pictures take time: 1600 × 1000 at
  16 rays per pixel is some seconds on eight cores for a house, more for a block.
- Read only within a rectangle is for features. A raster is still read whole.
- Shortest route keeps the whole network in memory, so a whole county of NVDB needs a
  good deal of it; it has not yet been tried on one. Turn restrictions and the cost of turns
  are not counted, and a point goes to the nearest road even when it is a motorway without
  an exit there; limit the network with Test first if that matters.
- Make zip file packs the files the outputs wrote in the same run.
- HTTP request sends one request at a time, and no login other than what fits in a header.
  GET requests to the same address are sent once a run; POST and the others every time.
- Variables are edited in the model. There is no window that asks for them when the model
  is run.
- Rasters are read, and written only as pictures: a map from *Draw map*, shaded terrain,
  or a raster read as an image. Cell values are not written. Apart from Shade terrain and
  Render 3D view there are no raster tools.
- A grid of heights is the first band of the raster. Reproject warps grids and pictures
  cell by cell, with the values between cells taken from the four nearest. A grid holds at
  most 40 million cells; a larger raster is read with coarser cells, with a warning. A
  folder of tiles becomes one grid, with the cells of the coarsest tile.
- Database and API connections are kept in `settings.json` in the folder for settings of the
  user, `%APPDATA%\Ographis` on Windows, and their passwords, keys and secrets in the
  Credential Manager of Windows, as generic credentials named `Ographis/db:<name>` and
  `Ographis/api:<name>`. Settings from before 0.9 have their passwords moved there the first
  time they are read. On other systems the passwords stay in the file, which only the user
  can read. A model names the connection, so it runs on
  another computer only where a connection has the same name; `og connections` lists them.
  Models from 0.61 and 0.62 keep their own connection settings and still run.
- The window lists tables that have geometry, not views or plain tables.
- Output to PostGIS does not create a schema; it must be there. A table that is replaced
  is dropped and created again, so views on it and rights given on it go with it. Adding
  to a table matches the attributes to its columns by name and adds those it lacks.
- OpenStreetMap is read by GDAL a layer at a time, and each layer reads the whole file. A
  country is slow; a clipped extract of a municipality or a region is quick.
- Check geometry finds what the geometry library geo finds, and repairs with GDAL, which
  needs GEOS; OSGeo4W has it. A repair that would turn an area into a line, or a line into a
  point, is not taken.
- JSON is read whole into memory, and a list of records is found among the values at the
  top or one level down. Newline delimited JSON (`.ndjson`, `.jsonl`) is read too. Paging
  through a service that sends its records a page at a time is not done: the first page is
  what is read.
- Build JSON writes numbers, text, true and false and empty as JSON has them. A date is
  written as the text it is.
- A disabled connection is drawn faint, not dashed. Moving a connection to another input
  makes it enabled.
- Draw chart draws bars, one value per name. There are no lines, pies, stacked or grouped
  bars, and no axis title other than the unit.
- GeoSpatial PDF draws areas, lines and round points with the colours of each layer. A
  layer with nothing to draw is left out. There are no labels, legend or scale bar.
- Shade terrain and Render 3D view run on the processor, on all its cores. Soft shadows on
  a grid of 4000 × 3000 cells took about 15 seconds on two cores; without shadows about 2.
  A picture wider than the grid has its light from the grid, spread over the pixels, which
  is quick.
- The 3D view is drawn from a surface of at most 1000 cells across, with the shaded relief
  of at most 3000 pixels laid on it. There is no reflection on water, no trees or buildings,
  and the camera always looks at the middle of the terrain. A raster read as an image with one band is shown in grey from its lowest to its
  highest value.
- *Draw map* has no labels, scale bar or north arrow, no symbols other than round points
  and no dashed lines. Sizes and colours by value are for Draw map, not yet for the
  GeoSpatial PDF. Gathered points are gathered by a distance on the picture, not around
  fixed centres, so the groups can change when the map is drawn wider. Very large maps are
  limited to 20,000 pixels on a side.
- Tanaka contours are drawn from the grid as it is read, piece by piece through the cells;
  lines are not joined into long lines.
- PNG and JPG are written with a world file (`.pgw`, `.jgw`) and a `.aux.xml` with the
  coordinate system. JPG has no transparency, so a see-through background becomes white.
- A LibreOffice sheet without a locked top row can be read back with Field1, Field2 …
  as names when every column is text: GDAL then cannot tell the names from the values.
  Lock the top row when it is written, or set *First row has names* to Yes in the input.
- The look of a sheet is one of a few choices. There are no borders, number formats beyond
  the decimals of the output, or conditional colours.
- In a LibreOffice sheet the widths of the columns are a guess from the number of characters.
- The values of Filter by value are compared as they are written. There is no match on
  case, ranges or patterns: use Test for that.
- Manage attributes changes the order by arrows, one step at a time, and so do the ports.
- Generalize keeps neighbours from parting, but can still let a simplified boundary cross
  another one nearby.
- The icons are drawn by the program in one style. They do not follow a theme of Windows.
- Which lists on the left are folded out is not remembered between sessions.
- A value taken from data, `$(node.attribute)`, is that of the first feature only; to use a
  sum or a mean, make it first with *Calculate statistics*. Such a dependency is not drawn on
  the canvas.
- The inside of a tool shows no results of its own after a run: the run is of the whole
  model, and the tool is shown as one node.
- *Choose locations* is greedy with swaps, not an exact solver: on large problems it finds a
  good answer, not always the best.
- A PDF of shapes is placed on the map, as ISO 32000-2 says, and has the layers of the map
  as optional content; what is in a layer is drawn, not kept as features with attributes,
  which the format *GeoSpatial PDF with layers* gives, drawn by GDAL.
  The letters in it are outlines, so the text cannot be searched or copied.
- Names bend along a line letter by letter, without kerning between the letters.
- Google Sheets is tested against a server on this computer that answers as Google does,
  not against Google itself. Values are written as they are (RAW), so a formula written as
  text stays text. The trees of Render 3D scene are simple shapes of a few triangles.
- The overview map shows its background map only when the map has one; otherwise the lines
  and areas of the map, or what is connected to Overview.
- IDS: classifications, predefined types and part-of relations other than the storey are
  not checked. LandXML: spirals are taken as straight lines between their ends, and
  alignments are read in plan, without their profiles.
- Gaussian splats: the colours by the side they are seen from are kept only while the
  splats are written in the axes they were made in; turned on the map, only the colour of
  each is kept. The 3D view draws the colour of each and not those by side. SPZ is written
  as version 2.
- Rules of the road: turns are not forbidden or allowed one by one, and a route may turn
  back at a junction.
- OpenUSD is written, not read. Game engines: the heightmap is square, over the whole
  terrain model; outside it, the lowest height.
- STEP is read where its faces are flat with straight edges or are triangles; curved faces,
  such as cylinders and B-splines, are left out with a word in the log. DXF and DWG are
  written with the entities of 2D and 3D that features become, not with hatches or
  dimensions.
- *Fetch a place*: the clouds are found by the scene classification of Sentinel-2, which
  misses thin clouds and their shadows now and then. The heights of the Copernicus DEM are
  those of the surface, with trees and buildings, and 0 over the sea.
- The walk-through needs a browser with WebGL and three.js from unpkg, so it needs the web
  the first time it is opened. Walking is stopped by walls at the knees and the chest, not
  by what hangs lower or higher.
- *AR on the table* needs the folder on a web server with https: a page opened from the
  disk shows only the picture, and AR does not start. On Android, AR starts in Chrome, not
  in Firefox, which the page says.
- *Make buildings*: roofs other than flat, shed, gable and hipped (mansard, dome, onion and
  others) are made as gable or hipped, with a word in the log. Buildings are made one by
  one: parts that stand on each other, as building:part of OpenStreetMap, are not put
  together.
- *Lighten 3D model*: textures that repeat, such as facades, and see-through materials
  keep their own and are not put into the atlas.
