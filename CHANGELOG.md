# Changes

What changed in each version, the newest first. Models from earlier versions open and run
in later ones; where a tool changed what it does, it says so here.

## 0.97.7

- **Service areas for a whole country.** The area of each limit is now the one before with
  the area around what is new within it, so that each piece of road is buffered once
  however many limits there are, rather than once for each. An area every half hour for a
  day, 48 of them, over 175 000 roads took a minute and a half and 750 MB, where it filled the
  memory before. The areas are as before, to within a few metres.
- **Roads out in Service areas**: the roads within each limit as before, a copy for each;
  each piece once, with the limit it is first reached within, to draw the roads coloured by
  the time; or none, for a network as large as a country.
- **Up to 12 columns in a legend**, where there were 6: a legend of 48 classes under the map
  is then five rows high.
- **Regular expressions are made ready once.** regexp_match, regexp_substr and
  regexp_replace made their pattern ready again for every feature, which costs far more
  than using it; on the tags of OpenStreetMap in other_tags they are now some hundred times
  quicker.
- **`og tidy` tells which connections cross.** After laying out a model it lists the
  connections that cross each other, and those drawn under a node they do not belong to,
  so that nodes can be moved or the ports of a node turned around to part them.
- **The picture of a model shows the ports in the order they were moved to.** Ports turned
  around on the canvas were drawn in their first order in `og picture` and in the pictures
  of models.
- **Rasters on a world map no longer fill the corners beyond the Earth.** A grid or a
  picture reprojected to a projection of the whole world, such as Equal Earth, got values
  from elsewhere on the Earth in the corners outside it. Each cell is now checked by going
  back and forth, and those beyond the edge are left empty.
- **A new example, the fishbones of Rondônia**: forest loss in Brazil 2001–2025 from Global
  Forest Change, by the year it fell, with the hectares lost each year.
- **A new example, the strongest El Niño on record**: the sea temperature anomaly of a day in
  December 2026 from NOAA, on a world map with the Pacific in the middle.
- **Overture Maps asks again when it is busy.** The catalog and the lists of files answered
  429, too many requests, when several downloads ran at once, and the download failed. It now
  waits and asks again, up to seven times, as long as the answer says or longer each time,
  and fetches the lists of files four at a time rather than twelve.
- **A new example, drive times across Africa**: `apis/africa_drive_times.ographis` draws how
  far one drives from the capital of each of the ten most populous countries of Africa, an
  area every half hour up to a day, on the roads of OpenStreetMap from Geofabrik, a dark map
  of each country.
- **Two more examples in 3D**: `diorama_vastra_gotaland.ographis`, Västra Götaland as a diorama
  from Lantmäteriet's Topografi 250, and `apis/stockholm_population_3d.ographis`, the people of
  Greater Stockholm in squares of 1 km from SCB's WFS, raised as high as the number living in each.
- **Six more pictures in the gallery of the README**: the heat of the West Coast, the North by
  night, the ice around Antarctica, Gothenburg within its moat and the two above.
- **Icons of your own, from SVG files and pictures.** An icon in Draw map can be a drawing
  beside the model, in an SVG file or a picture in PNG, JPEG or WebP, such as
  `art/leviathan.png`, named in *Icon* or in the attribute of *or by*. It is drawn as the
  icons of Maki are, in the fill colour of the layer. A picture covers as much as it is dark
  and opaque, so a scan of an old print, black ink on white paper, can be used as it is. A
  file that cannot be read is told of by name.
- **Notes in colours of their own**: *Box behind the notes* and *Ink of the notes* in Draw
  map, such as parchment and brown ink on an old map; before, they were always white.
- **An old sea chart of the search for Atlantis** among the examples,
  `apis/the_search_for_atlantis.ographis`: fifteen places, from Thera to Old Uppsala, each
  with the odds that it is Plato's island, on Natural Earth, with the horrors of the sea after
  the Carta Marina of Olaus Magnus, printed worn and coloured by hand, as it were: the whale
  with two spouts rising at a ship, the serpent coiled about another, a harpooned sea unicorn,
  the sea swine of 1537, a ship going down, and the whirlpool where the sea goes down to the
  underworld.
  Each colour is a picture of its own laid under the ink with *Multiply*. Stains, foxing,
  worn edges and folds are made of noise from *Make up terrain*.
- **No warning of colours hard to tell apart on a layer left out of the legend.** Its colours
  tell nothing, as the hand colouring of a picture; before, Draw map warned of them all the same.
- **Colours for the press through its ICC profile.** With *Printing profile (ICC)*, a PDF from
  Draw map gets the inks that press needs for each colour, worked out through the profile, as
  a printer's software does, rather than by a simple rule that knew nothing of the press;
  pictures in the map too. Greys and black stay in black ink only, so text and thin lines keep
  sharp edges, and black can still be printed over. A profile that is not of a press in CMYK,
  such as one of a screen, is refused with why: it made a PDF/X that was not valid.
- **A proof of how the map will look in print.** *Proof picture* in the PDF writer writes a
  PNG beside the PDF, `…_proof.png`, with the colours as the press will give them, and the
  writer warns of the colours of lines and areas that will look plainly otherwise, such as a
  bright cyan of a screen, with what each prints as.
- **The SBOM and THIRD-PARTY-LICENSES.md list only what is built.** They took the crates from
  cargo metadata, which also names optional dependencies that no feature turns on, such as
  sirocco and adler32furious through flate2; they now keep only what cargo tree says is built
  for Windows, 28 crates fewer.
- zbus 5.19.3 and zvariant 5.15.2, for RUSTSEC-2026-0740 and RUSTSEC-2026-0741 (a message to
  D-Bus that cuts a program off or uses up memory) and RUSTSEC-2026-0752 (a D-Bus service
  that stops answering). They are only in the program for Linux, through the accessibility
  of the window.
- Libraries brought up to date within their versions: arrow and parquet 60.3, which read and
  write GeoParquet, flate2 1.2, ureq 3.6.1 and p12-keystore 0.4.4. The SBOM and
  THIRD-PARTY-LICENSES.md follow them.

## 0.97.6

- **Six posters among the examples**, in `examples/landscapes` and `examples/apis`, all
  read from the web in every run: the soils of Kinnekulle from SGU, where the rain runs
  around it, what covers its land, the Eye of the Sahara in Sentinel-2 laid on its heights,
  London edit by edit as a film and a poster, and the weather coming over Scandinavia as a
  film of every hour and a poster of every sixth.
- **Four more posters from satellites**, in `examples/apis`: the heat of the ground of the
  West Coast on a summer day from the thermal band of Landsat, the sea ice around Antarctica
  every month since 1979 from NSIDC as a film and a poster of every February, the day the
  Brunt Ice Shelf broke in 2023 as radar of Sentinel-1 before and after in red and cyan, and
  the North by night from NASA's Black Marble.
- **STAC search signs the addresses of Microsoft Planetary Computer**: the files of its
  collections, such as Landsat and Sentinel-1, can only be read with a token, which the tool
  now fetches for each collection and adds to each address, so that *Scene reader* reads
  them as it reads those of Earth Search.
- **Grids apart, named by** in *Read*: rasters read from many paths, such as one for each month, are
  kept apart, each with its time from an attribute of its row, as rasters over time, rather
  than laid together as one. *Raster calculator* and *Contour lines* work on each.
- **A DuckDB query without a file** in *Read*: with a query and no path, the query is run on
  its own, such as `SELECT * FROM range(...)` to make a row for each month.
- **Raster calculator works on rasters over time**: an expression on A is worked out for each
  raster of a series, which keeps its time.
- **Up to 64 maps side by side**, not 36, such as one for each year since 1979.
- **A long legend under maps side by side is drawn whole**: it was cut off at the height of
  one small map.
- **Light words in a dark legend box**, also for the ramp of a raster.
- **Light on dark over a dark background map**: when the background map itself is dark, such
  as the lights of the earth at night, the notes, the scale bar and the other boxes are drawn
  light on dark, as on a dark background colour.
- **Picture from bands**, a new tool under Raster: three bands of a satellite picture, such
  as from *Composite over time*, made a picture in colour: natural colours, or false colours
  such as near infrared as red. The values are stretched from dark to light with the darkest
  and lightest few left out, all three together so that grey stays grey, or each apart; a
  gamma lightens the dark parts and the strength of the colours can be raised. The picture
  has coordinates: on a map, laid on the terrain by *Shade terrain* and *Quick terrain view*,
  and as GeoTIFF.
- **A raster for each** in *Interpolate points to raster*: a raster for each value of an
  attribute, such as each hour of a forecast, all on the same cells, as pictures over time.
  *Contour lines* makes the lines or areas of each, with its value in `time`, and *Draw map*
  with *Frames by* `time` draws a frame of each, for a film of the weather.
- **Areas between contour lines span one interval each**: GDAL gave the lowest area the base
  as its lower limit, so that values from 6 to 8 with the base at 0 came out as an area from
  0 to 8 and were coloured as 0.
- **When edited** in *OpenStreetMap download*: each feature gets the time of its last edit
  in `edited`, its year in `edited_year`, its `version` and its `changeset`. Who edited it is
  not fetched.
- **Rings with shares on maps**: *Ring with shares* among the charts of a layer of *Draw map*
  is a pie with a hole, with the name and share of each slice written beside it. Each slice,
  of a pie, a ring or bars, can have a colour of its own (`chart_colours`).
- **The grid goes under the boxes on the map**: the lines of a grid and of latitude and
  longitude are drawn under the title, the notes, the inset, the section and the other boxes,
  not across them; in a PDF or an SVG they are a layer of their own, Grid.
- **Light on dark**: on a map with a dark background the notes, the scale bar, the north arrow,
  the grid, the line of sources and the names over maps side by side are drawn light on
  dark, and a legend in a dark box has light words.
- **Classes stay classes when reprojected**: a raster of classes, such as land cover, takes
  the class of the nearest cell when *Reproject* warps it, as it did with a cell size given.
  Before, it was read between the cells, which gave values that are no class.
- **Years are written as years in the legend**: classes of an attribute of years, such as
  `edited_year` or `byggår`, are 2014 – 2018, not 2 014 – 2 018. The rows of *Show over
  time* that tell the time of each frame no longer add *No value* to the legend.
- **OGC API Features asks for its coordinates in degrees** (CRS84), which every service
  answers in the same order: SGU's soil maps came back empty when asked in SWEREF 99 TM.
- **The check names an empty choice**: a setting with a value that is not among its choices
  lists the empty one as *empty*, and does not suggest it.

- **Folding a node in or out is a step to undo**: the arrow in a node's header folds it like
  any other change, so Ctrl+Z folds it back and Ctrl+Y again, and undoing a change made after
  it no longer folds the node as well. The model counts as changed, since the fold is saved.
- **The canvas zooms out further**, to a tenth of the size rather than a third, and *Zoom to
  fit* goes as far, so that a large model can be seen whole.
- **Junction**, a new tool under Workflow, that gathers wires and does nothing else: what
  comes in on its wires goes out as it is, to as many tools as are connected. Many wires can
  go into one junction and one on from it, or one stream out to many, so that a model with
  many connections has fewer wires and is easier to follow. It is drawn small and without
  words, with its two ports side by side so that the wires pass straight through, also in
  pictures of the model; pointed at, it tells its name, and a click beside its output shows
  what passes. It can be dropped on a wire like any tool.
  A stream led through junctions is still the stream of the tool it comes from: a layer of
  Draw map, or a part of a report, keeps its look, its name and its settings when its wire
  goes through one. A junction that gathers several wires is a stream of its own.
- **Departures from GTFS**, a new tool: counts the timetables of public transport for a day
  and hours of it, straight from the .zip of GTFS, such as GTFS Sverige 2 of Trafiklab. The
  departures of each station, or each stop, with how many an hour, the minutes between them,
  the first and the last, and the routes and modes; the departures hour by hour; each stretch
  between two stations next to each other with its trips both ways and how often in the
  busier way, for maps of where a bus comes every quarter of an hour; and each route along its
  shape. calendar.txt and calendar_dates.txt decide what runs on the day, and the trips of the
  day before that run past midnight count too. The files are read as they come, so the
  timetables of all of Sweden need little memory. `examples/gtfs_departures.ographis` counts
  the made-up timetables of the town of Lindvik.
- **A tool that reads a file runs again when the file has changed**, as Input did: such as
  Departures from GTFS when a new .zip is put in place of the old.
- **Gather in grid cells**, a new tool: points in squares or hexagons of a size, a cell wherever
  there are points, with how many they are and figures of their attributes as in Aggregate,
  such as the sum of the people of a population grid in cells of 2 km. Squares start at
  multiples of the size, so they fit the squares of SCB. *Cells for each* gives a cell on a
  border one for each municipality, and each cell gets the middle of its points, weighed by
  the people if asked: on *Middles* as points, where its journeys can start.
- **Breaks of one's own on Draw map**: *Colour by* a number can have classes where you say,
  such as 15, 30, 45, 60 and 90 minutes, the same on every map whatever the values: Up to 15,
  15 – 30 … and Over 90, all in the legend. A *Unit* is written after the numbers of the
  classes, as in 15 – 30 min, and *No value* gives the features without a value a name of
  their own in the legend, such as No trip, a colour, or leaves them out. A ramp of your own
  can have more than two colours, such as #2d1e5e, #9a3b8f, #f28a5b, and goes through each in
  turn. Where a model wrote the classes with CASE, the map can now make them itself.
- **OpenFreeMap as a background map**, beside OpenStreetMap: under the map, under Draw map
  and as the map to start with in the settings. OpenFreeMap gives vector tiles, which
  Ographis draws itself in light colours that leave room for the data: water, woods and
  parks, buildings, roads by class, railways, borders and the names of places. Nearer than
  level 14 the pictures are drawn from the tiles of level 14, so they stay sharp. A
  background map of one's own can be of vector tiles in the OpenMapTiles schema too, by the
  address of its TileJSON or with {z}, {x} and {y}.
- **Model → Tidy the layout**: the layout of `og tidy` on the canvas, so that no node,
  comment, note or group lies over another, in the same order; one step to undo. A model
  laid out once is laid out the same again, so a tidy model is left as it is.
- **Maps side by side** (*A map for each value* of Draw map) have the background map or
  picture under each of them, fetched for the size of one, where they had none before. The
  line under the title no longer runs into the names over the maps, a legend that would be
  alone in a row of its own goes in a band under the maps, and *In the order* can keep the
  values as they come, such as a Tuesday before a Sunday, rather than by name.
- **A file from the web without a name**, such as the GeoTIFF a service makes when it is
  asked, gets its ending from what the server says it is (image/tiff, image/png and more), or
  else from what the file begins with, so that it is read as a raster and not as vector data.
- **Example**: `apis/skovde_restaurants.ographis`, the restaurants within reach of Skövde
  resecentrum by public transport on a Tuesday morning and a Sunday evening, with
  planConnection of OpenTripPlanner 2.10 for a grid of points and for each restaurant of
  OpenStreetMap, with maps of zones of 15 minutes.
- **Examples**: `apis/cinemas_reach.ographis`, the travel time by public transport from where
  people live in Västra Götaland to the nearest cinema, with the share of each municipality
  within 30, 60 and 90 minutes, and `apis/cinemas_transit_vs_car.ographis`, how many times
  longer the same trips take than by car. Inhabitants from the open squares of 1 km of SCB,
  municipalities from DeSO, cinemas from OpenStreetMap and the trips from planConnection of
  OpenTripPlanner 2.10.
- **No warning for a tool with nothing to work on**: a tool with several inputs, such as Join
  by location, that gets nothing on its first, the stream it works on, no longer warns that
  the features on its other inputs came in and nothing went out. A second join that catches
  what the first missed is then quiet when the first missed nothing.
- **`og tidy` names what still lies over something** when it cannot lay out a model without
  it, so that it can be moved by hand.
- **WCS 2.0 with latitude first**, as EMODnet Bathymetry gives it: when GDAL asks for an empty
  part because it took the axes in the wrong order, the service is asked again with them the
  other way, and the way that worked is kept for the service; what GDAL said of the first
  try is no longer a warning of the run.
- **An icon of its own**: an island in contour bands with a pin on its top, in the title bar,
  the taskbar and on `ographis.exe` and `og.exe`, where there was none before.
- **A picture in the About window**: hills in contour bands, a river to the sea, a village,
  a lighthouse and a map, in the same flat style. Both are drawn as SVG in
  `crates/og-gui/assets/brand`, and `tools/make_icons.py` makes the pictures from them.
- **Dependencies brought up to date** within their versions: zip 9.10, las 0.11.3 with
  laz 0.14 for point clouds, and p12-keystore 0.4.3; and to new ones: h3o 0.12 for H3 cells,
  rvt 0.31 for Revit files, quick-xml 0.43, and i_overlay 9.5 with i_float 5.1.
- **zbus 5.19.1**, which the program uses on Linux to speak with screen readers: 5.19.0 stopped
  reading from D-Bus at a message with a header field it did not know (RUSTSEC-2026-0724).

## 0.97.5

- **Old maps in Draw map.** Heights as **hills seen from the side** (molehills), larger the
  higher the ground, each covering those behind, or as **hachures in rows**, engraved from
  each contour down to the next, closer and thicker where it is steeper. **Compass roses**
  at the points of a layer, with their **rhumb lines** out over the map in the 32 winds
  (or as many as asked), drawn where the layer lies among the others, so that the lines can
  go under the land. A **frame with dark and light fields** between the lines of the grid.
  **Degrees and minutes** in the edge, such as 5°15′E, with seconds where the lines need
  them. A box for the title with a **double edge**, as a cartouche.
- **A raster only above a value** (*Only above* under the raster of a layer): cells at or
  below it are not drawn, such as the sea of a grid of heights, without cutting it to the
  land first.
- **A font for each layer** of labels, such as small capitals for the names of mountains,
  found beside the model as the font of the map is. A letter the font lacks, such as ′ in
  an old typeface, is taken from the built-in font rather than shown as a box.
- **Names in the legend for icons**: *Called* under Icons, such as castle=City,
  church=Town, in place of the values of the attribute.
- **Cost distance finds the way.** Places on the new input *To* get the way of least cost
  there on the new output *Paths*, from the nearest place on *From*, as a line with what it
  costs and their attributes, such as roads over the easiest ground. A place on an empty
  cell, such as a town on the coast of a raster cut to the land, starts from the nearest
  cell that is not.
- **Make up terrain** (`TerrainMaker`), a new tool: a grid of heights from noise, with
  hills, ridges and winding valleys, as land all over, an island or islands in a sea. The
  same seed gives the same terrain. The new example `made_up_island.ographis` draws one.
- **og check warns about an opacity from 0 to 1** on a layer of Draw map, which is given
  from 0 to 100, so that 0.9 is almost nothing.
- The frame around a map now takes the colour of its background rather than white.
- **Sharper maps for print** (found while drawing the Jungfrau): a raster ramp of **colours
  of one's own** at values of one's own (*Colours of my own*), such as greens in the
  valleys and white on the tops; rasters **smooth between the cells** when asked, values
  read between them and the edges of classes curved rather than squares; a **legend beside
  or under the map** in a space of its own, the picture larger by it; **notes that keep
  clear** of the legend, the inset and each other; an **overview where an area stands out**
  (*Overview stands out*, such as `name = 'Switzerland'`); an **inset of a rectangle** of
  the map as well as of what an expression picks out; and the patterns **glacier** and
  **scree**.
- For print, the legend, the scale bar, the north arrow, notes, the frame and the rest are
  **as large on any paper**, by the pixels to the inch, rather than growing with the
  picture: on an A2 sheet they are now about half as large as before, and on an A4 sheet as
  before.
- The names that had no room are counted also when the map has an inset; before, the inset
  made the map forget them.
- **Names along lines with repeats** (*again and again*) were left off lines shorter than
  half the distance between them, such as most streets of a town; such a line now gets its
  one name.
- A **title in a box** of its own colour is written without a halo.
- The **check before print** names a layer by its name in the legend.
- *Reclassify raster* tells how many cells were in no range rather than warning about it,
  as they are made empty as chosen, and Draw map writes the width on paper rounded to a
  tenth of a millimetre.
- **Town maps** (found while drawing Bruges): areas **raised by their heights** (*raised by*
  under the finer settings of a layer), as buildings seen at a slant from the south, the
  walls lit from the west, the roofs of the tall ones a little lighter and a soft **shadow
  on the ground**; raised layers next to each other are drawn together, so that a house in
  front covers a tower behind it whatever layer each is in. **The index printed with the
  map** (*Index printed*), beside it or under it in columns, of the layers chosen, each name
  with its squares. Labels that **shrink before they are left out** (*shrink to*), and the
  **same name not again** close by (*not again within*), such as a street named as its
  square. **Variable fonts** have their weights: bold is heavier in the font itself, a
  layer of labels can have a weight of its own, such as 300 or 600, and a font whose own weight
  is lighter than regular, as Source Sans 3 is, is written at the regular weight. The line around **the
  areas the map is about** in a colour and width of its own, or none, and its **shadow falls
  outwards** only, over the rest of the map, so that nothing within the areas is darker.
  **Waterlines inside** areas along their shores, as along the quays of a canal: they run on
  where two pieces of a canal meet, the shore goes around the pieces as one, and neither
  is broken under the labels. A **compass
  rose** in a corner as the north arrow. The hint of the *rank* of labels says that the
  highest is placed first.
- **Geological maps** (found while drawing the rocks of Britain): **colours of one's own** for
  the values of a layer (*Colours of my own* under Values), each value with its colour and its
  name in the legend in the order given, such as the periods of a time scale, and rows with no
  colour that are **headings in the legend**, such as the eras over their periods; the patterns
  **lavas and tuffs** (v's), **granite** (crosses) and **limestone** (bricks); lines drawn as
  **thrusts**, with teeth on the left or the right; a height profile with **its ground coloured
  by the areas it crosses** (*Profile coloured by*), such as the rocks at the surface, as a
  simple section with their names where there is room; the **legend** and the **notes larger**
  for a poster (*Legend size in %*, *Notes size in %*). A long note is **wrapped**, the words
  before its first colon in bold on a line of their own.
- A height profile takes its heights from the grid as it is, also where the grid is drawn
  only above a value, so that it crosses the sea at sea level; and land a little below the
  sea, as the Fens, no longer makes the profile reach down to -500 m.
- **Reading from the web, steadier** (found while reading the rocks of Britain from the
  British Geological Survey): OGC API Features in longitude and latitude (CRS84) is read as
  WGS 84 rather than stopping with an unknown coordinate system; a hundred features a page
  rather than a thousand, so that a page of large areas is not too long an answer; a service
  that is busy for a moment is asked again; and a page that never comes, or an answer that
  breaks off, is an error rather than fewer features without a word. *Keep the download*
  keeps what was read from a service too, and reads the copy in later runs.
- **Input with a stream on Paths reads addresses on the web**: other files are fetched, and
  GeoTIFFs read where they are, from their overviews at the *Cell size* asked, such as the
  tiles of a terrain model for each square degree. An address that cannot be had, such as a
  tile where there is only sea, is left out and named rather than stopping the run.
- A PDF or SVG of a map with **lines broken under the labels** keeps for each line only the
  labels it reaches, which makes the file of a detailed map much smaller and quicker to
  write, a third of the size for Bruges.
- **A node is made wider or narrower by its right edge** on the canvas, so that a long
  expression in its settings is written on fewer lines, or a wide node takes less room. The
  width is kept in the model (`width`), drawn alike in the picture of the model and taken into
  account by `og tidy`; *As wide as it needs* in the menu of the node lets it go back.
- **A comment is as wide as its words**: a short comment above a node no longer fills the
  width of the node with empty room; a longer one is wrapped as before, at the width of the
  node, and the box then fits the longest line. The same in the picture of a model.
- **`og tidy model.ographis`** lays a model out so that no node, comment, note or group
  lies over another: the columns are made wider and the rows higher where they need it, in
  the same order, with the room the model already had kept where it was enough. Groups are
  fitted around their nodes again, and notes follow the place they stood in. Only the places
  change in the file. A model an assistant saves through `og mcp` is laid out the same way.
- **All the examples are laid out with room between the nodes**, by `og tidy`, and tested
  for it, on the canvas and in the picture of the model.
- **The example `retro_64.ographis` is now `retro_computer_map.ographis`.** What it does is
  the same.
- **The maps of `britain_bedrock`, `bruges`, `gothenburg` and `jungfrau_aletsch` are also
  written as WebP**, next to the PNG and the PDF.
- **The picture of a model** (`og picture`) breaks a web address in the settings of a node
  where it must, as the canvas does, instead of drawing the node as wide as the address.
- **The buttons on the start screen** (*Open a model…* and *An empty model*) are as wide as
  their words, and no longer stretch across the whole column.
- **A new example, `britain_bedrock.ographis`**: the rocks of Great Britain, Northern Ireland and
  the Isle of Man for print on A1, from the bedrock of BGS Geology 625k: each area by the age
  of its rock in the colours of the International Commission on Stratigraphy, intrusions by
  their rock, lavas, granites and limestones in their patterns, dykes, faults and thrusts,
  soft relief, a legend that is a time scale, notes on what geologists come to see, and a
  section from Lewis to Kent coloured by the rocks it crosses. The letters are Source Sans 3
  (SIL Open Font License). Its data is made by `tools/make_britain.py`.
- **A new example, `britain_bedrock_live.ographis`**: the same map with no data of its own: it
  reads the bedrock, dykes and faults from the OGC API of the British Geological Survey, works
  out the unit of each area by an expression, makes the areas of a unit one and simplifies
  them without gaps, reads the heights from the tiles of Copernicus GLO-90 on Amazon S3 and
  the land and towns from Natural Earth, and keeps what it read after the first run.
- **A new example, `lofoten.ographis`**: Moskenesøya in Lofoten in 2D and 3D, read in every
  run from the web: the heights of Kartverket's terrain model in cells of 10 m and the depths of
  EMODnet Bathymetry as one grid, relief over land and sea floor, rock walls, contours above and
  below the sea, Overture Maps for the rest, a section from the open sea to the deep of
  Vestfjorden, and Reine in 3D in a low evening sun.
- **Render 3D scene looks where you say**: *Look at* takes a point, x and y, such as a village
  in a large terrain, and the camera looks at it instead of at the middle of the scene.
- **A terrain in 3D is finer**: up to 2.5 million cells of it are made triangles, where it was
  600 on a side, and so the map laid over it shows more of itself and the ridges are sharper.
- **Merge rasters keeps every row** of tiles whose cells are wider than they are high, as tiles
  in degrees are in the far north. It made the cells square, lost every other row, and the
  terrain came out in steps.
- **A coverage of a WCS read with larger cells** is asked of the server at those cells, in strips
  of rows, as GDAL's own tools do. It was averaged here, so that GDAL asked for every cell of the
  coverage in the rectangle at once, which failed.
- **Services and files on the web are asked again** when they do not answer in time or fail for
  a moment (429, 500, 502, 503, 504), twice, after a while; a file on the web is waited for up to
  five minutes, as a server that cuts a coverage out of a large one may think a long time.
- **The height profile of a map** is drawn from the first grid of heights among the layers, not
  from a grid drawn as classes above them, such as slopes in bands.
- **A new example, `gothenburg.ographis`**: Göteborg inom Vallgraven, the old town within its
  moat, in the manner of the map of Brugge and read in every run from Overture Maps: every
  building standing up by its height, the landmarks and churches in green copper and named,
  the ships of the maritime museum in the harbour, the river, the moat and the canals with
  their names, the tram lines, the parts of the town around it named, an inset of Gustaf
  Adolfs torg and an index of the streets and squares, for print on A2.
- **A new example, `bruges_live.ographis`**: Brugge with no data of its own, read in every run
  from the latest release of Overture Maps: the landmarks and churches found by their names and
  kinds, a height for each building by an expression, the towers that are taller than their
  buildings standing on their own, the streets and canals joined piece by piece, and all of it
  cut to the old town and 120 m around it.
- **A new example, `bruges.ographis`**: a detailed map of the old town of Bruges within its
  canals, from OpenStreetMap, for print on A1: every building standing up by its height with
  its shadow, the towers of the Belfort and the churches above the roofs, landmarks named
  beside them, gardens, parks and trees one by one, the canals with lines along their quays
  and the streets with their names, the quarters in spaced small capitals, the town around
  paler, an inset of the Markt and an index of the streets and squares beside the map. The
  letters are EB Garamond (SIL Open Font License). Its data is made by
  `tools/make_brugge.py`.
- **A new example, `jungfrau_aletsch.ographis`**: a modern topographic map of the Bernese
  Alps around the Jungfrau and the Great Aletsch Glacier on A2, from real data (Copernicus
  DEM, OpenStreetMap through Overture Maps), with nearly everything Draw map can do: relief
  over heights in colours of its own, contours cut by ice and rock, slope classes, crevasses,
  a height profile, an overview map with Switzerland standing out, an inset, notes, a legend
  under the map and a PDF for print. Its data is made by `tools/make_jungfrau.py`.
- **A new example, `isle_of_valda.ographis`**: a detailed map in the old style of a made-up
  island, with hills and hachures, forests and marsh in their old symbols, rivers found
  from the heights and named after their mouths, roads the way of least cost, seas named
  along curves, compass roses with their rhumb lines, a cartouche and the letters of IM
  FELL English, a typeface of the 1670s (SIL Open Font License). Its data is made by
  `tools/make_valda.py`.

## 0.97.4

- **QGIS styles on layers.** A layer of Draw map, the QGIS project, the web map and SLD
  styles can name a style saved in QGIS (.qml), which is read each time the model runs:
  its colours, lines with an edge, widths, dashes, hatching, opacity, scales, classes
  (categorized, graduated, and simple rules with ELSE) and labels take the place of the
  settings of the layer. What cannot be drawn is said in the log.
- **SLD styles for GeoServer**, a new format of Output: the look of each layer as SLD 1.0.0,
  with a rule for each class, sizes after a number, labels, edges of roads, patterns and
  scales, a file for each layer in a folder.
- **Files larger than the memory.** An input can read its file in chunks of 100 000
  features (*Read in parts*: Auto, Always or Never), which go through the model one at a
  time when the tools after it each take one feature at a time and the outputs write
  GeoPackage or CSV. GeoPackage, Shapefile, FlatGeobuf, GeoJSON, GML, SQLite, MapInfo and
  CSV can be read so. A type that would change after the first chunk stops the run rather
  than being written wrong, and the counts in the log and on the connections are those of
  the whole file. When a file is read whole that was to go in chunks, the log says what
  in the model needs it all at once.
- **Check geometry in 3D.** The objects of IFC, CityGML, CityJSON, OBJ and glTF are checked
  as bodies or surfaces: closed, edges of two faces, turned outwards, no faces that cross,
  each problem with its number from ISO 19107 and val3dity. Faces turned the wrong way and
  faces without area are repaired, and the volume of each object can be written to an
  attribute. The IFC reader now shares the corners of each part, which also makes the
  models smaller in memory.
- **Buffer in 3D.** By the heights of the geometry, points become spheres, lines tubes
  that turn round their corners, and areas and 3D models grow by the distance on every
  side, as one closed body each, such as the space a pipe needs or 5 cm around a wall. A
  closed model is filled, so that its buffer is not a shell. The area on the map is the 2D
  buffer.
- **Join by attribute with similar keys.** *Keys match: Similar* joins names written
  differently in two registers, such as Göteborgs kommun and Göteborg, or Storgatan 12 A
  and storgatan 12a: the keys are made plain (lower case, without accents, punctuation and
  words to leave out) and compared by Jaro–Winkler, in any word order. Numbers must be the
  same, so Storgatan 12 never meets Storgatan 14. How similar each match was is written to
  an attribute, and matches that are less sure, or have a rival nearly as similar, also go
  to a new port, Uncertain, to look over.
- **Test with several tests in order**, each with an output of its own: a feature goes to
  the first whose test it meets, and to Other when it meets none, as CASE WHEN.
- **Check attributes**: the shape of a value, such as `### ##` for a postcode or a regular
  expression between slashes; values that must be unique; rules that every feature must
  meet, each with what to say when it does not, such as a date when the status is Done; and
  values that must be among the codes of a list connected to a new port, Codes.
- **Shortest route**: points can be kept off lines they cannot be reached from, such as
  motorways (*Points are put only on lines where*), and are never put on a line that may not
  be travelled. Each route can name the lines its ends were put on (`start_link`,
  `end_link`), and features on To too far from the network go to a new port, UnreachedTo,
  with the reason, rather than only being counted in the log.
- **Generalize by Visvalingam–Whyatt**, beside Douglas–Peucker: the smallest bends go first,
  which gives calmer coasts and borders at small scales. Also with *Keep neighbours
  together*.
- **Generalize evenly with neighbours kept together.** Where a simplified boundary would
  cross an island or another boundary, vertices are put back on that stretch only, rather
  than the whole boundary being simplified less, so that one skerry near the shore no
  longer keeps a whole coast as it was: the city districts of Gothenburg at 500 m went from
  215 000 vertices to 31 000. *Rounded* rounds corner by corner where the whole boundary cannot be, so that a coast among skerries is as round as the rest. *Smallest area to keep* leaves out islands and lakes smaller
  than an area, as a map at a small scale does; each area keeps its largest part, and what
  touches a neighbour stays.
- **Interpolate points to raster by thin plate spline and kriging.** The spline is smooth and
  goes through the points, or beside them with *Smoothing*; over more than 1 000 points each
  cell gets a spline of its nearest. Kriging fits a variogram to the points (spherical,
  exponential or Gaussian, the best or the one chosen, as the log says) and gives how
  uncertain each cell is on a new port, Variance.
- **Degrees, minutes and seconds both ways.** The expression functions `from_dms` and
  `to_dms`: `from_dms('57°42''31"N')` gives 57.70861, and reads N 57° 42.517', 57 42 31 and
  57:42:31 too, or the latitude or longitude of a text with both; `to_dms(lat, 'lat')`
  gives 57°42'31.2"N, with the decimals and a style asked for: degrees and decimal minutes,
  Ö and V, a minus sign, the letter first, ′ and ″, a decimal comma, zeros before the
  degrees. Extract coordinates from point writes decimal degrees, or degrees, minutes and
  seconds as text, reprojected to WGS 84 when the points are in another system. Rounding
  never gives 60 seconds, and south and west keep their letter at 0 degrees. A new example,
  `degrees_minutes_seconds.ographis`.
- **A new example, `stockholm_is_built.ographis`**: the buildings of Stockholm light up in
  the year they were built, as an animation written to MP4.
- `og check` checks the output ports of tools whose ports follow their settings, such as
  Test with several tests, also when other settings hold variables.
- Libraries brought up to date: resvg 0.51, which draws the map icons, rvt-rs 0.29, which
  reads Revit projects, i_overlay 9.3, chrono 0.4.46, h3o 0.11.2, roxmltree 0.21.3 and
  rustls 0.23.49. `THIRD-PARTY-LICENSES.md` and the SBOM follow them.

## 0.97.3

- **Show over time**, a new tool: features that come and go at their times, such as houses by
  the year they were built and pulled down, or events by their dates, as frames for Draw map
  and Render 3D scene. On a map each fades in and out over a few frames, in 3D it rises from
  the ground and sinks back. A new example, `examples/village_over_time.ographis`, lets the
  made-up village grow from 1890 to 2020, as a GIF, an MP4 and a film in 3D.
- **Films in 3D**: *Quality* has Draft of a film, half the size with 2 rays, to see how a
  film moves before the fine one is made; and each pixel has random numbers of its own, so
  that its grain stays still from frame to frame where nothing in it moves, rather than
  shimmering along the row of something that moved.
- **Minecraft world**, a new tool: a real place as a world for Minecraft Java Edition, to walk
  and build in. A terrain model becomes the ground block by block, areas what covers it by
  words in English or Swedish (forest with trees, water, fields, sand, rock, marsh, built
  land) or blocks of one's own, roads paths, buildings walls with windows and roofs as high
  as an expression, and points trees, with the sea by the coast. Written as a world folder
  for Minecraft 1.21.1 and later, with the world seen from above as a picture. A new example,
  `examples/minecraft_world.ographis`, makes the made-up village into one.
- **Light or dark.** Settings → General → *Theme*: Light, which is where the program starts,
  Dark, or As the system, which follows Windows as before. It changes at once. In the dark
  theme the pictures of before and after are a little dimmer and have an edge.
- **An SBOM in CycloneDX 1.6.** `ographis.cdx.json` lists every crate Ographis is built from,
  with version, licence, package URL, checksum and what uses what, and the fonts, web
  libraries and grids of the geoid that are shipped. `tools/sbom.py` makes it, the *Security*
  workflow checks that it is up to date and valid, and `build.cmd -Package` adds the DLLs of
  GDAL, PROJ and their libraries by the packages of OSGeo4W they are from, and writes the
  SBOM of the release beside the zip file. See SECURITY.md.
- **Pictures of before and after for 52 tools.** The help pages of the tools for geometry
  and rasters show what goes in and what comes out, drawn by Ographis from the data of the
  examples: from Buffer, Clip and Dissolve to Split lines, Snap, Overlay areas, Check
  topology, Heat map, Cost distance and Classify image. The cases are in
  `crates/og-gdal/tests/help_pictures.json`, and the program lists the pictures it finds,
  so a new case needs no code. Tools whose work does not show on a map, such as Set
  coordinate system or Calculate area and length, have none.
- **Pages in the body of a request.** HTTP request follows pages by an offset or a page
  number also where they go in the body, as Trafikverket's open API wants them in the XML
  that is sent: write the names, such as `skip="{{skip}}" limit="{{limit}}"`, where the values
  go, and each page is asked for with them filled in. Without them in the body, they go in
  the address as before.
- **Overlay along lines**, a new tool for linear referencing: two kinds of stretches along
  the same lines made into one, such as the speed limits and the road classes of NVDB. Each
  stretch is cut where the other kind begins or ends on the same line, by the line key and
  the measures, and each piece gets the attributes of what covers it. The pieces keep their
  measures, so a third kind can be laid on after.
- **Roads from NVDB into PostGIS**, a new example (`examples/apis/nvdb_roads_postgis.ographis`):
  speed limits, functional road classes, forbidden directions, street names, road managers
  and the type of network around Borås from Trafikverket's open API, a thousand at a time,
  laid on each other with Overlay along lines, with the names of NVDB kept and the
  forbidden directions forward and backward, into one PostGIS table that each run
  updates by the piece, with the pieces no longer in NVDB deleted. The road barriers, points on the links, go into
  a table of their own.
- **Rows updated by the primary key.** PostGIS output with *Update the rows by a key* and
  the same attribute as the primary key of the new table made the table the first time, but
  then said there was no such attribute to update by. The attribute is now kept when the
  table is there.
- **Primary key in every mode.** PostGIS output hid *Primary key* when rows are updated by a
  key, though the first run makes the table with it when the table is not there yet. It now
  shows in every mode.
- **Statistics for the planner** in PostGIS output says *Updated when done*; the hint tells
  that it is ANALYZE in PostgreSQL and UPDATE STATISTICS in SQL Server, rather than the
  choice naming SQL Server also when the connection is to PostgreSQL.
- **The time of the build** in Help → About follows changes in the engine and the GDAL part
  too, not only in the program's own window, so that a new build no longer shows the time of
  an older one.
- **Events on the roads from Trafikverket** asks for Situation 1.6, as 1.5 is no longer
  in the data model of the API.
- **Releases are built on GitHub.** A tag with the version starts the new *Release*
  workflow, which builds the Windows version with `build.ps1 -Package` on a Windows runner of
  GitHub and makes a draft release with the zip file, the extension of Claude Desktop, the
  SBOM, `server.json` and `SHA256SUMS`, with attestations of the build and the SBOM. The first
  step towards signed releases through SignPath Foundation: see CODE_SIGNING.md.
- **Version information in the programs**: `ographis.exe` and `og.exe` carry the product
  Ographis and its version, as *Properties* → *Details* shows them.
- **CODE_SIGNING.md and PRIVACY.md**: how releases are to be signed and checked, and what
  Ographis sends over the network, and when. The README says how to remove Ographis.
- `tools/sbom.py` reads the output of Cargo as UTF-8, so that it runs on Windows, and says
  which package to install when the check of the schema cannot run.

## 0.97.2

- **AR on the table**, a new format of Output: a folder to put on GitHub Pages or another
  web server with https, with a page that puts the 3D model on a table through the camera of
  a phone or a tablet. The phone does the AR, by AR Quick Look on iPhone and iPad and Scene
  Viewer or WebXR on Android, reached through <model-viewer> 4.4.0 from Google (Apache 2.0),
  which comes with the folder. The model is made as small as *Size on the table*, 50 cm from
  the start, or kept at real size, with its middle at the bottom so that it stands on the
  table, and lighter when it has more than *Triangles at most*; it is written as glTF and as
  USDZ with Y up. The page shows a picture while the model loads, the size and the scale,
  such as 1:400, and on a computer a QR code to *Address on the web*; the QR code is also
  written beside it as SVG and PNG, for slides and print. Firefox on Android, which cannot
  start AR, is told to open the page in Chrome. See `examples/ar_on_the_table.ographis`.
- **OpenUSD with Y up**, as the AR of Apple wants it, for AR on the table.
- **Fetch a place covers the whole place with the picture.** A place on the edge of the
  Sentinel-2 tiles, such as the Matterhorn, got its least cloudy pictures from a tile that
  covered only part of it, and the rest was black. The pictures are now put in order by
  their clouds and by how much of the place their footprint covers, and when some of the
  place is still without a clear value, more are read until it is filled. The log tells
  apart what lies outside a picture from what lies under clouds.
- **Matterhorn on the table**, a new example (`examples/apis/matterhorn_ar.ographis`): the
  Matterhorn with Fetch a place, as a block of terrain with the picture of late summer, in
  AR on the table, 40 cm across.
- **AR on a printed marker**: with *Printed marker* set to its side in centimetres, AR on
  the table writes a second page, marker.html, that puts the model on a printed Hiro marker
  through the camera, in any browser that may use it: Firefox on Android, which cannot start
  the AR of the phone, and iPhones too. North is at the top of the marker. marker.svg is the
  marker to print at its size. It is done by AR.js 3.4.8 and three.js 0.164 (both MIT), which
  come with the folder. The page for the table leads to it.
- **Bivariate maps in four colour squares**: two attributes at once, *Color by* and *and
  by*, each in thirds, now in teal and pink, red and blue, gold and purple, or blue and
  green, after Joshua Stevens. See `examples/bivariate.ographis`.
- **Split lines by length**: *Split at* also cuts each line every so many metres from its
  start, the last piece what is left, or in as many parts of the same length.
- **Eliminate slivers fills gaps**: *Fill gaps smaller than* gives each small hole between
  areas that should meet, such as after *Snap*, to the neighbour it shares the longest
  border with, or the largest.
- **Check against XSD**, a new tool: XML files, such as GML or a delivery to an authority,
  checked against an XML Schema by libxml2 through GDAL, the schema given or the one each
  file names beside it. *Files* tells whether each follows its schema; *Remarks* has a row
  for each fault, with its line and what is wrong.
- **Reproject warns far beyond the area of a coordinate system**, such as the world in
  SWEREF 99 TM, where shapes are stretched and coordinates wrong: how many features reach
  more than 5° beyond where it is made to be used, and the area. They are reprojected all the
  same.
- **og check checks the layers of a map**: a setting of a layer of *Draw map*, a web map or a
  PDF with layers that the map does not know, such as a misspelt one, is an error with the
  nearest name. It found three examples whose trails were meant to stay out of the legend
  and were not; they are mended.
- **AR on the table**: the USDZ is binary USD (.usdc), written by openusd (MIT), less than
  half the size of the text and checked against Pixar's own validators; *Seen from* chooses
  where the page first shows the model from.
- **Windows in the gables** of *Make buildings*, under the ridge, smaller where the gable is
  low; and the lawn under a sky has drifts of yellower and bluer grass and dark tufts.
- **Lists in expressions**: six new functions. `list_count(list, separator)` and
  `list_sort(list, separator, order)` count and sort the items; `list_contains(list, value)`
  is true when an item is the value, whole, so that a filter on skola does not take
  förskola; `list_get(list, n)` gives the item at n, -1 for the last; `list_unique(list)`
  leaves out the items that came before, as after *Aggregate*; and `list_join(list,
  separator)` writes a list as text for a label or a sheet. A list is a list
  in JSON, as JSON and web services give them, or text with a separator, a comma when none
  is given. Sorted as *Sort* does, numbers by their value and Väg 2 before Väg 10, with
  `'desc'` for the largest first; a list in JSON stays JSON, and text is joined as it was.
- **Interpolate points to raster says how far it has come.** At once, before the work: how
  many points to how many cells, and by which method; for the triangles, when they are
  made; then a line for every tenth of the cells, with about how long is left. Stop and Pause
  reach it while it works, where before it went on to the end.
- **A disabled tool keeps its width.** That it is disabled is said under it, where a run
  tells how it went, instead of in its header, which made the node wider.
- **Rust 1.100**: Ographis is built and checked with the version of Rust in
  `rust-toolchain.toml`, on every computer and on GitHub alike, so that the lints of clippy
  are the same everywhere. `build.cmd` fetches it the first time. The code is clean for
  the lints of clippy that Rust 1.98 to 1.100 brought, and the grids of the geoid that come
  with Ographis are found by the tests too, which Rust 1.100 builds in a folder further down.
- **serde 1.0.230**, as 1.0.229 was withdrawn from crates.io.
- **serde_json 1.0.157**, which mends two holes found in December 2026: JSON from the web
  nested deeply enough could overflow the stack, and a RawValue read from a map skipped its
  check (RUSTSEC-2026-0649 and -0650).
- **Dependencies brought up to date** within their versions: among them acadrust 0.6.9,
  e57 0.11.15, zip 9.9, rustls 0.23.48 and ureq 3.6.
- **geo 0.34, rstar 0.14 and i_overlay 9**, the geometry, the spatial index and the
  overlays: the same versions as geo itself now uses, so that each is built once, not twice.
- **build.cmd asks for 10 GB of free disk when `Cargo.lock` has changed** since the last
  build, not only the first time: DuckDB may then be compiled again, next to the old build.
  The message names `cargo clean` as a way to make room.
- **TLS with aws-lc-rs instead of ring**, as rustls and ureq now have it: connections over
  HTTPS and the websockets of AIS exchange their keys in a way that holds against quantum
  computers too (X25519MLKEM768), where the servers offer it. rustls 0.23.48 marks ring as
  outdated for TLS. aws-lc-rs is built with the C compiler that Ographis already needs.

## 0.97.1

In short: BIM, with IFC files checked against their specification and against IDS, issues
as BCF and Revit projects read; animations of vehicles and ships as MP4 and GIF; and a port
for what a tool rejects.

- **IFC files are checked against their specification**, in Input with *Check the file*:
  the syntax of STEP (ISO 10303-21), the schema of the version the file names, IFC2X3 TC1,
  IFC4 ADD2 TC1 or IFC4.3 ADD2 as buildingSMART publishes them (classes, attributes and
  their types, required values, enumerations, lists, how many records may point back), and
  with *Also the rules* every rule of the schema, run from its EXPRESS as it is written, with
  the functions it uses: some 360 rules in IFC2X3, 680 in IFC4 and 780 in IFC4.3. Also
  GlobalIds that are malformed or not unique, and good practice: units and a place on the
  map. What a file does not keep comes out on the new port *Remarks*, a row for each with
  the file, the record, its line, class and GlobalId, the rule, error or warning, and why,
  to filter, count or write to Excel; the log sums up each file. *When the file has errors*
  can stop the run. A rule that cannot be worked out is said to be not checked rather than
  kept.
- **Examples**: `sea_temperature.ographis`, the sea surface temperature of the latest day in
  the Mediterranean and the North Atlantic with isotherms, and `fires_now.ographis`, a map
  of where in the world it burns the most now, from NASA FIRMS.
- **Examples**: `life_expectancy.ographis`, a world map from the World Bank's API;
  `aircraft_now.ographis`, the aircraft over Scandinavia now as arrows; and
  `lynx_sweden.ographis`, observations of lynx from GBIF in hexagons.
- **Example** `church.ographis`: the church of the made-up village rendered as a photo of
  an autumn evening.
- **Make buildings**: a church, chapel, mosque or temple without storeys of its own has
  windows as tall as its walls, up to some 8 m, rather than a row of them every 3 m as a
  block of flats.
- **Render 3D scene**: leafy trees have crowns of five lumpy clumps of leaves on a trunk
  that reaches into them, and conifers three tiers of branches, rather than a ball and a
  cone; their leaves are no longer taken for roof tiles where they slope; and the gravel
  goes around the buildings only, not around the foot of each tree.
- **CARTO's background maps are no longer built in.** Since August 2026 CARTO asks a key
  of its own for Positron, Voyager and Dark Matter, and draws "API key required" over the
  map without one. Draw map, Web map and QGIS project offer OpenStreetMap, one's own
  background maps and addresses; a model that chose CARTO gets OpenStreetMap. To keep CARTO,
  add it under Settings → Background maps with the key, such as
  `https://basemaps.cartocdn.com/light_all/{z}/{x}/{y}.png`.
- **Draw map**: an **icon turned by Arrow by**: a layer with both an icon and *Arrow by*
  turns each icon the way of its point, such as `airport` for aircraft the way they fly,
  and coloured by a value the legend shows the icon in each colour.
- **`og check`** no longer takes the order of the ports that the window keeps after they
  are moved (`_port_order`) for a setting the node does not have.
- **Draw map**: a title or a subtitle in a light colour gets a dark halo, so that it can be
  read on a dark map, and `"label_halo": false` in a model leaves the labels without one.
- **Draw map**: a map of the whole world with *Frame along the degrees* is edged by the
  meridians of 180°, curved as Equal Earth, Robinson and the like have them, and the grid
  ends there: the parallels no longer reach past the earth, and no meridian is cut in two
  at the equator. The equator and the prime meridian are written 0°.
- **Draw map**: a layer with a name of its own no longer has the attribute it is coloured
  or sized by after the name in the legend, such as "· value"; classes of whole numbers,
  such as counts, have whole limits, 1 – 7 rather than 1 – 6,8; and *Classes* by `jenks`,
  as Classify values names them, are natural breaks, as `natural` is, and not equal ones.
- **Revit projects** (.rvt) are read by Input without Revit: rvt-rs (Apache-2.0) reads the
  file and writes its building as IFC4, which is then read as any IFC file, with its storeys,
  elements, materials and property sets, and can be checked, against an IDS too, and written
  as BCF; the check of a Revit project is of the IFC that rvt-rs wrote from it, which the log
  and the error say, as what is wrong there is rather rvt-rs's than the project's. The log
  says the release of Revit and how well it is read (best Revit 2024 and
  2025; 2023 partly, with elements as their bounding boxes; 2026 and 2027 experimentally),
  how many elements came out and which only as boxes, and what was left out. Revit keeps
  no place on the map that rvt-rs reads, so the origin is given in Input as for an IFC file
  without one. Families (.rfa) are not read.
- **`og check-ifc`** checks IFC files and folders of them the same way from the command
  line, also as JSON, with exit code 1 when a file has an error.
- **The same as ifcopenshell**: `tools/compare_ifc_checks.py` breaks the example files on
  purpose and checks that Ographis and ifcopenshell find the same rules broken, at every
  push. On buildingSMART's 35 sample files and 140 broken copies of them, the two find
  the same rules broken in every file that ifcopenshell could check.
- **Render 3D scene looks more like a photo**:
  - Surfaces show what they are made of, by the names of their materials (for IFC the
    class, so that a sloping IfcSlab is a roof) and how they lie: roof tiles in rows that
    stand out over each other, sheet metal with its seams, brick in courses, wooden boards
    with their gaps and grain, plaster with its splashes at the foot of the wall, concrete;
    each with its relief and play of tone. Surfaces with a texture of their own keep it.
  - Glass shows a dim room behind it and what it mirrors, as windows by day, rather than
    the far side of a model without rooms.
  - Sharp outer edges are rounded a little, so that they catch the light.
  - Upright lines stay upright when the camera is lower than 20°, as with the shifted lens
    of an architect's camera (*Upright lines*).
  - Under a sky, without a terrain: a lawn of mown grass in patches, a strip of gravel with
    a stone edge around the buildings (*Gravel around the buildings*), and woods on the
    horizon.
  - The grain that few rays leave is smoothed, keeping edges, textures and shadows
    (*Smooth the grain*), so that Good gives a smooth picture.
  - *Finish* as a photo: a glow around the brightest, a little more depth and darker
    corners.
  - Each can be turned off, for the look of earlier versions.
- **Make diorama**: the own colours have a colour picker beside them, which starts from the
  colour the diorama would otherwise have.
- **Check against IDS checks the whole of IDS 1.0** on the IFC model itself, with *IFC model*
  chosen: classifications, with the values of their parents, what objects are part of
  (aggregates, groups and systems, spatial structure, nesting, openings), data types,
  values in the units of the project, what occurrences have from their types, predefined
  types as the user defines them, and the least and most objects a specification asks for.
  All 334 of buildingSMART's test cases for IDS 1.0 pass, and are checked at every push.
  The new port *Specifications* tells for each how many objects it applies to, how many
  fail and whether the model meets it. **`og check-ids`** does the same from the command line.
- **BCF**: Output writes issues as BCF 2.1 (.bcf), a topic for each feature with the object
  selected by its GlobalId and a viewpoint on it, for Solibri, BIMcollab, Revit and other
  BIM viewers: what fails Check against IDS, or the remarks of the IFC check.
  `og check-ids --bcf` writes them too.
- **Rejected**: any tool can be set to *Send what it fails on to Rejected*. The
  features it stops on, such as a text in a calculation, go to the port Rejected with why
  in rejected_why, and the tool works on the rest, rather than the run stopping.
- **Animations**: where vehicles and ships are, collected and played as a moving picture.
  - **Collect positions** reads them for a while: a web API in JSON again and again, such as
    the vehicle positions of Västtrafik; GTFS Realtime vehicle positions; AIS of ships from
    aisstream.io over a websocket; or AIS as NMEA from a receiver over TCP or a file, with
    the name, kind, length and width each ship tells of itself. Each position is a point with
    who, when, speed and heading, kept once, to save with Output and add to with each run. The log
    tells of each reading as it comes, and of a stream every 15 seconds.
  - **Animate positions** makes frames of them: each one moved smoothly between its
    positions, turning the way it goes, with a trail behind; as points for Draw map to draw
    as arrows coloured by kind, or as simple 3D shapes of buses, trams, trains, cars and
    ships as long and wide as AIS says.
  - **Frames by** in Draw map and Render 3D scene draws a picture a frame, with the map or
    the camera still, and Output writes them as **MP4** (AV1, free of royalties) or
    GIF at so many frames a second.
  - The map and 3D views **play the frames**, with a bar to play, pause, step and drag.
  - A stream takes messages of at most 16 MB: a websocket frame or a TCP line said or found
    to be larger, or a websocket message whose pieces come out of order, is refused before
    it fills the memory, and the stream is opened again with a warning in the log.
  - Examples: made-up ships in the made-up archipelago (`ships.ographis`), and the vehicles of
    Västtrafik and the ships off Göteborg live (`apis/`).
- **API connections with OAuth2** send the client id and the secret as Basic first, and in
  the form only when the service will not take them so: some services, as Västtrafik,
  refuse a token when they come both ways.
- **Large files take less memory**: XML from 32 MB on is read record by record as it
  streams by, a quarter of the memory it took; JSON and XML keep the names of their
  attributes once rather than with each value; and the IFC check holds its records in a
  third less.

## 0.97.0

In short: what leaves the computer, logging in and patience with web services; new tools
for places, such as Filter by location, and for XML; Run for each; Lantmäteriet's heights;
and finer settings in many tools.

- **What leaves the computer**: Model → What leaves the computer… lists where the model
  sends requests when it runs, host by host, with the nodes and why, found in their
  settings: web addresses, files on the web, web services, databases on other computers and
  the hosts of API connections; addresses built from the data are named as such. A node that
  reaches beyond the computer has a ↗ beside its name, with the hosts when pointed at, and the
  log of a run says at the start where it reaches.
- **Run offline**, in the Model menu, and `og run --offline`: no request leaves the computer.
  A node that would reach the web or a database on another computer stops with an error that
  says so, the map in the window shows only the tiles it has kept, and answers kept in
  http-cache are still used. It is kept for the next time, and *Offline* in the bar above the
  canvas says it is on; a click there goes online again.
- **Clear the web cache and logs…**, in the Model menu: the answers kept in http-cache, the
  logs of requests and the history of runs beside the model, each with its size, deleted
  after asking.
- **Logging in in the browser** (OAuth2 with an authorization code and PKCE), a new kind of
  API connection, with ArcGIS Online, Microsoft and Google ready to choose: Log in in the
  browser opens the login of the service, the browser comes back to Ographis, and runs then
  fetch their tokens with what the login gave, kept in the vault of Windows, until it runs
  out or is taken back. The client id comes from registering Ographis with the service.
- **Client certificates** (mTLS) for any API connection, for services that ask for one: a
  .pem with the certificate and its key, or a .pfx or .p12 with its password, kept in the
  vault.
- **A call from an API description**: HTTP request has *From an API description…*, which
  reads the description of an API as OpenAPI or Swagger writes it, in JSON or YAML, from an
  address or a file, and fills in the address, method, content type and headers of the call
  chosen; the parameters of the path and those the query needs are taken from attributes of
  the same names.
- **Patience with web services**: HTTP request, STAC search, Fetch geodata and Fetch a place
  have *Timeout*, *Tries again*, *First wait*, doubled for each try, *Also when the service
  fails (500)* and *Give up after*. A service that answers 500 now and then, as SCB's does, is
  asked again: 500 and the other errors of 5xx are tried again unless that is turned off,
  where before only 429, 502, 503 and 504 were.
- **Fetch geodata can show what is there**: *Only show what is there*, or the button *Show
  what is there* in its form, lists the files or items in the area on *Files*, with their
  years and sizes, and the sum in the log, and fetches nothing; *Fetch them* turns it off and
  runs.
- **H3 cells**, a new tool: each feature gets its cell in H3, the grid of hexagons over the
  whole earth, at a resolution from 0 to 15, as an attribute, as the hexagon itself, or each
  cell once with how many features are in it.
- **Overlay areas, Check topology and Eliminate slivers on every core**: on two cores the new
  performance cases took 7.6, 1.7 and 0.9 s rather than 12.7, 2.8 and 1.2 s. The results are
  the same as before.
- **The expression field shows more**: the result for each of the first five features rather
  than only the first, and for a condition how many of all the features it holds for; and
  while the cursor is in a function, its help and which argument it is at.
- **Pictures of before and after** on the help pages of 14 tools, such as Buffer, Dissolve,
  Generalize, Clip, Contour lines and H3 cells, made by running each tool on the data of the
  examples.
- **Heights as XYZ text** (.xyz), as Lantmäteriet gives Markhöjdmodell Nedladdning, grid 50+:
  a point per line, east, north and height, with a decimal point or a decimal comma as
  Lantmäteriet writes them. Points on a regular grid are read as a raster;
  points that are not, as in the HDB version, which was moved from RT 90 point by point, are
  read as points with their heights, with a note that says so, or with *Cells as* a grid of
  heights as a grid of their own spacing, 50 m, each cell the mean of its points and a cell
  without one from its neighbours. A folder of zip files, as Lantmäteriet gives the tiles,
  with the filter `*.zip` and *File in the zip* `*.xyz`, then becomes one grid. The
  coordinate system is set in the input, since the files do not say it.
- **Zip files in zip files**: the input looks into the zip files inside a zip file, three
  deep, as Lantmäteriet gives its products, a zip file with folders of zip files. *File in
  the zip* finds a file there by its name, its path or a pattern. Rasters that a pattern such
  as `*.xyz` matches are read side by side as one raster, and a zip file of rasters and
  nothing else is read whole.
- **Generalize keeps neighbours together for real**: with *Keep neighbours together*, a
  simplified boundary no longer crosses another boundary or passes over one, such as an
  island in a bay; where it would, it is simplified less. Before, such crossings left white
  wedges between the areas at a large tolerance. Neighbours whose shared boundary differs by
  a hair, or has a vertex on the other's edge, as after Clip and Dissolve, are first made to
  share it.
- **Generalize rounds the corners** if asked: *Corners* Rounded or Very rounded cuts each
  corner off in small steps, so that the shapes are soft rather than angular, also with
  *Keep neighbours together*, where each shared boundary is rounded once and left straight
  where rounding would make it cross another.
- **Rain and falling snow over a large scene**: their haze is measured against the size of
  the scene, so that a little rain over a county seen from 400 km no longer turns the whole
  picture grey, and the sky clouds over more the more it rains or snows rather than at once.
- **Lightning is seen when the camera looks down**: the bolts struck beyond what the camera
  looks at, which for a camera looking down lay above the picture, so that only their flash
  was seen; they now strike where the ground is seen in the upper part of the picture.
- **SQL on a Parquet file**: *Query* in Input now also works on a Parquet file, which DuckDB
  reaches as the table `data`, such as
  `SELECT PULocationID, DOLocationID, count(*) AS trips FROM data GROUP BY ALL`. A large
  file, such as a month of New York's taxi trips, is summed up as it is read, and only the
  answer is kept in memory.
  A *Query* set on a file that is neither, as a CSV file, is now said in the log rather
  than left out without a word.
- **A folder of many files is followed in the log**: each file as it is read, with what came
  of it and how long it took, such as `3 of 15, 64_5.zip: 4 019 021 points with heights as
  a grid of 2000 × 2000 cells of 50 m (12 s)`, and how far the folder has come, with the time
  left.
- **The search among the tools finds every word**, in any order: raster points finds
  Interpolate points to raster.
- **Make diorama is told what the land is**: *Sea is*, *Lakes and rivers are*, *Coniferous
  forest is*, *Other forest is*, *Open land is* and *Built-up land is*, first in the form, give
  the kinds their colours, trees, houses and animals, and *Know the others by their names*
  turned off stops all guessing. Lakes and rivers are cut out after the land is rounded,
  rounded less, so that they stay. Gaps between the areas are closed before the land is
  rounded, which before could eat most of the land and leave water in its place.
  The water of lakes lies near the edge of the land, a quarter of its height below it, so
  that it shows also from the side; *Lakes below the land in metres* sets how far.
  *Colours* has a third choice, *Own*, with a colour for each part: water, coniferous
  forest, other forest, open land, built-up land, other land, the beach and the edges of the
  land and the board.
- **Finer settings**: Buffer has *Corners* (round, sharp or cut off), square *Ends of lines*
  and *Segments in a quarter circle*. Join by attribute has *Keys match* without regard to
  case or spaces at the ends. Sort has *Numbers in text by their value*, so that Väg 2 comes
  before Väg 10. Input of CSV has *Decimals*, *Lines before the names*, *Quote character* and
  *Date format*, which makes dates such as 31/12/2024 into 2024-12-31. Aggregate has
  *Figures of attributes*: sum, min, max, mean, median, percentiles, the number of different
  values, the first and a list, such as `population: sum, median, p90`. Every Output has
  *If it is already there*, which can also stop the run, or keep the file and go on.
- **Filter by location**, a new tool: lets through the features that touch, do not touch,
  lie within, contain, have the same shape as, cross, only touch, overlap or lie within a
  distance of those in *Filter*, to *Passed*, and the others to *Failed*, each once and with
  nothing added. *Turn around* lets through those that do not. Those in *Filter* count one
  by one, or all together as one shape, so that a road across two counties is within them.
  Join by location has *Have the same shape* among its relations too.
- **Run for each**, a new tool: runs another model once for each feature, or once for each
  different value, with attributes as variables of that model, such as a map for each county.
  *Result* has a row for each run.
- **More new tools**: *Split areas with lines*, *Line crossings* (a point where lines cross,
  with the attributes of both), *Add vertices* (no segment longer than a distance), *Random
  sample* (a number, a share or every nth, by a seed) and *Random points in areas* (a number
  in each, or from an attribute, for a dot map).
- **The example IFC files pass the rules of IFC**: hospital.ifc and villa.ifc had placements
  with a direction along the ground but none up, which IFC does not allow
  (AxisAndRefDirProvision), so FME refused them; and villa.ifc had GlobalIds that are not
  128-bit numbers. Both now pass a check of the schema and its rules without a remark,
  which the check of each push now runs with ifcopenshell (`tools/check_ifc.py`); the tests
  hold the files to the rules that were broken, without Python.
- **XML**: *Build XML*, a new tool, writes attributes as XML in an attribute, as Build JSON
  writes JSON, such as the body of a SOAP request: names with a dot as elements within
  elements, names starting with @ as XML attributes, lists as the element again, and
  namespaces. Output writes XML the same way, with namespaces. *Explode XML list*, a new
  tool, makes a feature of each element of the same name, such as each in a list in the
  answer of a web service. The XML tools have a category of their own. Input and Extract XML values can keep
  the prefixes of namespaces, so that gml:name and name are not taken for one another.
- **More settings**: Find nearest gives *How many nearest*, each with its rank, and with the
  same stream on both, each feature is not its own nearest. Dissolve has *Figures of
  attributes* as in Aggregate. Remove duplicates keeps the first, the last, or the one with
  the largest or smallest value, such as the newest. Create points from x and y takes a
  height from a *z attribute*. Contour lines has *Smoothing*.
- **Ographis fills the screen at start on Windows**, now that it is asked for once the window
  is shown: on Windows a window made hidden came up at its plain size while it still counted
  as filling the screen.

## 0.96.9

In short: a release of speed, and of memory kept in hand, with the world as a globe.

- **More tools on every core**: Check geometry, Reproject, Change height system, and the
  tools of point clouds: Classify ground points, Height above ground, Filter point cloud,
  Thin point cloud, Building heights from points and LoD2 buildings from points. The results
  are the same as before.
- **Service areas, Allocate to nearest, Find nearest and Overlay points on areas** on every core
  too: on two cores Service areas for 40 facilities took 4.3 s rather than 7.8 s.
- **Contour lines, Hot spots, Spatial autocorrelation, Round shapes, Generalize, Generalize
  buildings and Snap** on every core too. Generalize buildings finds the buildings in each
  block through an index rather than among all of them. The p-values of Spatial
  autocorrelation differ a little from before, as each permutation now has a random order of
  its own, the same on any number of cores.
- **GeoPackage is written faster**, with a larger cache for SQLite: a million points in
  2.3 s rather than about 3.
- **#66: Lighten 3D model can make one material of each look**: materials of the same colour,
  shine and texture become one whatever their names, for fewer draw calls and one colour to
  change in Blender. Materials that are the same in name and look are now always one when
  streams are joined.
- **A new example, finishing_touches**, of the new finishing touches for print.
- **Thin point cloud** by cells is four times as fast, on one core as well, and Height above
  ground fills large holes in the ground, such as under buildings, faster.
- **Fifteen new cases of performance**, for the tools above: see docs/PERFORMANCE.md.
- **Charts in any colour**: Draw chart takes, beside the named colours, a colour of your own
  for the bars, the second colour and the background, from the colour picker beside the list
  or written as its code, such as #6a3d9a.
- **Finer maps**, each a setting of its own in Draw map, off until chosen:
  - *Names that make way*: a label without room is tried again on two lines, a little
    smaller, and shortened by a list of short forms, such as Norra=N., before it is left out,
    and the log names those left out.
  - *Names along borders*: the names of areas also along the borders they share, inside each
    area, so that each border has the names of both sides, as on a printed map.
  - *Spot heights and depths*: the heights of the tops of a grid of heights, the most marked
    first, with a dot; and depths over the water, the shallowest in each square, rounded
    down, as on a sea chart.
  - *Cliffs*: slopes steeper than a set angle drawn as a line along the top with teeth down
    the slope.
  - *Simplify to the scale* can simplify the shapes too, to half a pixel: a coast of 60 000
    points became 1 462 and its PDF 11 KB rather than 562 KB, with nothing to see.
  - *Check before print* warns of labels under 6 pt, lines under 0.1 mm, classes too alike in
    colour, and names left out.
- **A map about one area stands out more**: with The map is about, the rest can be veiled in a
  colour of one's own, such as a dark grey, rather than only paler, and the names outside the
  area are veiled as much as the rest, so that they do not draw the eye from it.
- **Finer settings for networks of one's own**, in Shortest route, Service areas, Allocate to
  nearest and Choose locations:
  - *Cheapest: a cost of my own*, from an attribute or expression of each line, along and
    against it, such as a time already worked out, a toll, or the length weighed by how steep
    or unsafe the road is.
  - *Added to each line*: such as the minutes of waiting for a ferry, beside the length, time
    or cost.
  - *Barriers*, a new input: points such as gates close the lines near them, and areas such
    as a flooded road close the lines they cross, for one run, without changing the network.
- **Colours of the parts** of a chart: the lines, the parts of stacked or grouped bars, the
  groups of points and the two sides of a pyramid can be in different colours as before, in
  shades of the colour chosen, from light to dark, as for years, or in colours of one's own.
  The setting of the parts is called after the kind of chart, rather than always A line for
  each.
- **A copy is numbered**: a copied or pasted node is called Large towns 2, then Large towns 3,
  rather than Large towns copy. So are copied connections.
- **Group selected holds the comments** of the nodes too, unless the box would then take in
  other nodes.
- **A run makes room rather than take the program down when memory runs short**: a new run
  waits until the data of the last one is freed, and lets go of the map's and the table's
  copies of it too, so that the two are never in memory together. Should memory still run
  short, what came out of the nodes that are done is let go of as the run goes on, keeping
  the counts on the canvas, and the log says so; with almost nothing left, the run stops
  before the next node, with an error, rather than the program closing.
- **Ographis fills the screen at start on Windows too**, where the window could come up at
  its plain size in a corner.
- **A map drawn as a globe**: Draw map has Drawn as, a flat map or a globe seen from above
  a place, given by its latitude and longitude, or the middle of the layers. The far side
  is cut away along the horizon, also of areas that reach round it; the sea is a disc with
  the lines of longitude and latitude on it, shaded towards its edge so that it looks
  round. A globe has no scale bar, north arrow, grid or background map, and the log says
  so of those that were set. Rasters are not drawn on it yet. Example `globe.ographis`.
- **Example `many_files.ographis`**: many files read as one by a pattern with `*`, with the
  file each feature came from as an attribute.
- **Zoom to feature** with the secondary button on a row of the table: the map shows the
  feature, picked and filling the view.
- **og check accepts the layers of a Reader as a list**, as the program saves several; such a
  model was said to be wrong though it ran.
- **The example of population from SCB uses PxWebApi v2**, as v1 stops at the turn of the
  year 2026/2027: table TAB638 asked with GET, the query in the address.

## 0.96.8

In short: a release of finish, for maps and for 3D.

- **Maps as a mapmaker draws them**: lit contours, Swiss relief, hachures, texture shading
  and depths in blues; names along rivers, coasts and long lakes, in small caps and spaced;
  lines of borders, road signs, bridges and tunnels; a height profile, a globe and the grids
  of UTM and map sheets; and a style drawn by hand.
- **Maps for print**: CMYK and PDF/X-4, black printed over the colours, sheets to put
  together and folds.
- **The weather and the seasons in 3D**: snow, rain, fog, wind and lightning; frost, ice,
  icicles and smoke; rays of sun, the shadows of clouds and rainbows.
- **Evening and night in 3D**: the moon, stars and northern lights; lit windows with advent
  lights, lamps with cones of light, the trails of cars and fireworks.
- **The sea floor**: depths in blues with relief and the land as paper, depths in steps as on
  an atlas or as layers of paper, a band of colours in the legend, and sea floors in 3D in
  the colours of a sonar survey or in steps cut from card.
- **New tools**: Make a cartogram, Generalize buildings and Move away from lines; and
  pictures **one after another as a GIF**, for a day of sun or a map series.
- **Fewer tools, each doing more**: ten tools are now choices in the tools they belong
  with, Clip raster and Intersect in Clip among them, and Clip clips by each area on its
  own, 3D models too. Models from earlier versions are read as they were meant.
- **Every model in a folder checked in one go**, with a report of what went wrong, node by
  node: for testing before a release.

### Added

- **Clip by each clip area on its own** (#65). *Clip areas: Each on its own, with its
  attributes* in *Clip* cuts what lies in several clip areas, such as the squares of a
  grid, into a piece for each, and gives each piece the attributes of its area, with a
  prefix if you like. Points, lines, areas and 3D models alike: a mesh from a DWG is cut
  into an object for each square, which can then be written to a file for each square
  with `{square_cell_id}` in the name of the file. What lies in no area goes to Outside.
- **Surface** in *Filter by geometry type*: the objects of a 3D model, such as the meshes
  of a DWG, a TIN or buildings, go there with their triangles. Before, they went to Area
  and lost their triangles on the way.
- **Ographis starts maximized**, filling the screen.
- **Every model in a folder checked in one go**, before a release for example:
  `og run <folder> --recursive --quiet --no-history --report check.html`. At the end it
  says what went wrong in each model, node by node, without the rest of the logs, and the
  report is a web page, Markdown or JSON. `--recursive` takes the folders in it too,
  `--quiet` prints a line for each model as it is done.
- **Names that follow long areas.** *Curved along long areas* under the labels of a layer in
  *Draw map* writes the name of a long lake, a valley or a fjord along a line through its
  middle, bent as the area bends and spread out over it.
- **Index contours.** *Index contours by* an attribute, such as the height, and *every* 50:
  those contours are drawn heavier and only they are named, as on a topographic map.
- **A band inside borders**, as wide as you say, in the colour of the line and pale, as
  mapmakers draw the borders of countries and nature reserves.
- **Waterlines**: thin lines along the shore outside areas of water, fainter further out, as
  on old maps.
- **Relief in Draw map**: a terrain read as a grid can be drawn as *soft grey relief* lit
  from several sides, or as *heights in colours, with relief*: green lowland to brown and
  white heights, lit the same way.
- **An index of squares** across the map, with letters along the top and numbers down the
  side in the frame, and a new output *Register* of every name and the square it is in, as
  for a town map with a list of streets.
- **Which labels first.** A *rank* for each layer: layers with a higher rank place their
  labels first, so that the names of towns win over the names of lakes. *Corners first*
  places the labels of points up to the right of them first, then the other corners, as
  mapmakers do.
- **The scale in figures**, such as 1:50 000, under the scale bar or instead of it.
- **PDF for print**: the colours as CMYK, and with an ICC profile such as one of FOGRA or
  ISO Coated, a PDF/X-4 with the profile as its output intent and a trim box.
- **Weather in 3D.** *Render 3D scene* has **falling snow**, **snow on the ground**, the
  roofs and the trees (on what is flat first, in drifts), **rain** with wet streets and
  puddles that mirror the buildings, **lightning** whose flash lights the scene, or a whole
  **thunderstorm**, and **valley fog** that lies in the low parts, so that hills and tall
  buildings stand out of it.
- **Night in 3D**: the moon where the sun would stand, stars, and **northern lights** over
  the north, with lit windows and street lamps.
- **Trees in four seasons**: light green and blossom in spring, yellow, orange and red in
  autumn, and bare branches in winter, the conifers still green.
- **A drawing.** The models *as a drawing*: paper white, with **lines along the edges** where
  one thing stands in front of another and where a surface turns. The lines can be had on
  their own look too.
- **Names over places in 3D**, from the points on the new input *Names*, floating over each
  place on a thin line down to it, larger the nearer they are, where the camera sees them.
- **A map from Draw map on the terrain is as sharp as the map**: it is looked up where each
  ray meets the terrain, not at the corners of its triangles, so that contours and names
  draped over the terrain stay crisp.
- The examples `relief_map.ographis` (relief in colours, index contours, an index of squares
  with its register, and the map draped over the terrain with mist) and
  `weather_3d.ographis` (a village in snow, on a night with northern lights, in a
  thunderstorm, on an autumn morning with mist, and as a drawing).
- More examples: `sea_chart.ographis`, an old sea chart of the islands with soundings;
  `retro_64.ographis`, the terrain in 16 colours as on a home computer of the 1980s;
  `village_through_the_year.ographis`, the village in five seasons and lights as a slide
  deck; and `toy_island_night.ographis`, the toy island on a winter night under the
  northern lights.
- API examples for Bolagsverket (companies from the free high-value datasets, with OAuth2),
  driving licence holders from the register of Transportstyrelsen (through Trafikanalys,
  as charts), trains on time and deaths on the roads from Trafikanalys, and the power flows
  over the borders from Svenska kraftnät.

- **The finer craft**, in *Draw map*:
  - **Lit contours** (Tanaka): the edges of the areas between contours light towards the
    north-west and dark away from it, so that the land rises from the paper.
  - **Swiss relief**: hazy, pale lowland and clear heights, warm light and blue-grey
    shadows; and **hachures**, strokes down the slopes, thicker where it is steeper.
  - **Rivers that widen downstream**, and lines **as wide as a value**, such as the order
    of a stream or the traffic on a road; names **spread out along lines**.
  - **Bridges, tunnels and one-way streets** by expressions: bridges with dark edges and
    wings, tunnels dashed and pale, arrows along one-way streets.
  - **Road signs** with the numbers of roads along them: E roads green, national roads
    blue, others white.
  - The symbols of **marsh, conifers, deciduous trees, orchards, rock and sand** as
    patterns of areas.
  - Labels **in capitals where** an expression is true, such as for the large towns, and
    **as large as their area**, as the names of lakes; the names of **points that have no
    room** are put further out with a line in to them.
  - Areas **faint by a value** (value by alpha): the colour by one value and the
    faintness by another, so that what concerns few is not as loud.
  - The map **as the colour-blind see it** (deuteranopia, protanopia, tritanopia) or in
    grey, and a **look at the labels** that warns of those that stand out too little from
    what is under them.
  - The inset gets **its own scale bar**.
  - **Black printed over the colours** in a PDF in inks, so that black text and lines get
    no white edges when the plates are a little out of register.
  - A ramp **Heights: green to brown** for maps of heights.
- **Make a cartogram** (`CartogramMaker`), a new tool: circles as large as a value pushed
  apart from where the areas are (Dorling), or a square for each area on a grid (a tile map).
- **GTOPO30**, SRTM30 and GMTED are read as their tiles come: a .dem or .bil with its .hdr.
- The example `finer_cartography.ographis`, and marsh and forest symbols on the sea chart.

- **Still finer cartography**, in *Draw map*:
  - **Texture shading** of a terrain (*Texture: ridges and valleys*): every ridge and
    valley at every size, large and small alike, as engraved, rather than lit from one side.
  - **Depths in blues**: heights and depths together, the sea in blues that darken with the
    depth and the land in greens and browns.
  - **A height profile** of a line, such as a trail, from the grid of heights in the map,
    drawn in a corner with its highest and lowest point and its length.
  - **Contour numbers that read uphill**, the top of the figures towards the higher ground,
    and no numbers on small rings and short pieces.
  - **Names along the coast**: the names of islands and lakes written along the inside of
    their shore, bending with it.
  - **Letter spacing and small caps** for labels.
  - **Lines of borders**: country (dash and dot), county (dash and two dots) and
    municipality (short dashes), each fitted to its corners so that a dash runs through
    each, and a border between two areas drawn once.
  - **Drawn by hand**: a style of ink and watercolour, the lines a little unsteady.
  - **The grid of UTM and MGRS**, its lines named as `33V VE 18`, and **the sheets** of a
    10 km grid of SWEREF 99 TM with their names, such as `6470 410`, in each.
  - **A frame along the degrees**: with a grid of degrees, the map cut along its outermost
    lines of latitude and longitude, as maps of large areas are.
  - **A globe in a corner** with the land of the world (Natural Earth, public domain) and
    the place of the map on it in red.
  - The lines of the grid end at the curved edge of a frame along the degrees, and are
    named there; a height profile and its line on the map are marked A and B at their ends;
    and the legend shows a border as its line.
- **Maps of the sea floor**, as bathymetric posters are drawn:
  - *Sea floor* for a raster: the depths in blues from pale turquoise to deep navy, lit so
    that ridges, canyons and seamounts show, and the land as paper with a soft relief.
    Relief over cells of kilometres is lifted so that its slopes show, and relief drawn
    larger than its cells is blended between them rather than stepped.
  - **A band of colours in the legend** with values under it, for depths, heights and ramps.
  - **A described label**: *Lines after the first smaller* sets a line of description,
    such as "summit 510 m below sea level", under a name in bold.
  - **A richer height profile**: its own title, the places along the line written over it
    (*Places along the profile*), heights at round steps with faint lines across, the
    water in the blues of its depth, how much the heights are exaggerated, and its width.
  - **A band along the bottom** of the map, with the sources on the left and the credit on
    the right.
  - A layer can be left out of the legend.
  - **Steps of depth**: a colour from each value down to the next, as on an atlas map,
    each with its name in the legend. Empty gives the depths of an atlas, at 200 m,
    1 000 m and every 1 000 m down, from pale lilac through blues to black.
  - **Steps as layers of paper**: the same, each step casting a soft shadow on the
    deeper ones.
  - **Land and sea in a colour each**, both with a strong relief, as a model seen from
    above.
  - **The sea alone** in blues with relief, the land see-through, over a land of grey
    relief or anything else.
  - Relief over cells of kilometres stands out also in *Soft grey relief*, *Heights in
    colours* and *Land and sea*, and the floor of the sea in *Land and sea* has relief.
- **Sea floors in 3D** in *Quick terrain view* and *Shade terrain*:
  - The colours *Rainbow*, violet in the deep through blue, green and yellow to red on
    the tops, as sonar surveys are shown, and *Sea*, navy through turquoise and green to
    pale yellow. Both are also ramps for maps and blocks.
  - **Steps every**: the heights in flat steps, as layers cut from card, whose sides on
    the block show the layers in their colours.
  - A background of one colour, on which the block casts a soft shadow.
  - **Heights in degrees**, as GEBCO gives them, are seen with their cells in metres
    where they lie, rather than as a thin needle with only a warning. A relief seen from
    above keeps the coordinates in degrees.
- **Blocks coloured by a value** in *Extrude*: *Colour by* a number, such as the population
  of each square, gives each block its colour from a ramp, evenly from the smallest to the
  largest or in quantiles, with its top a little lighter; a value such as `#4a7fb0` gives a
  colour of its own.
- **A GIF from Output**: a map series, or any picture, written as .gif shows its pages one
  after another.
- **Generalize buildings** (`BuildingGeneralizer`), a new tool: houses close together become
  blocks, small corners are taken away and the smallest are left out, for a smaller scale.
- **Move away from lines** (`FeatureDisplacer`), a new tool: houses and the like are moved
  straight away from the nearest road until they are clear of it as it is drawn.
- **PDF in sheets and with folds**: *Sheets* such as 2x2 cuts a map into pages to be put
  together, each a little over its neighbours and with its neighbours named in its heading;
  *Folds* such as 4x2 marks where a map is to be folded.
- **Winter, light and lens in 3D.** *Render 3D scene* has, in sections of their own:
  - **Frost and rime** on everything out in the cold, glinting, and **ferns of ice** on the
    windows; **ice on the water** with cracks and snow blown over it; **icicles** under
    the eaves; and **smoke from chimneys**, straight up in still air and laid down by wind.
  - **Advent lights**: candlesticks on the sills and stars in some of the lit windows.
  - **Rays of sun** through cloud and mist, **the shadows of clouds** over the land, and a
    **rainbow** opposite a low sun, with its fainter second bow.
  - **Light cones under the lamps**, stronger in fog and snow, and the **trails of car
    lights** along roads at night: lines on *Lights* are roads.
  - **Wind**, from where you say: it slants the rain and the snow, raises waves, lays down
    the smoke, bends the trees and moves the shadows of the clouds.
  - **Fireworks** over the scene, whose light colours what is below them.
  - **Tilt-shift**, so that a town looks like a model of itself.
  - **A whole day**: a picture every so many hours from sunrise to sunset of a date, as a
    sheet, and the pictures of a day or a sun study **as a moving picture** (GIF).
  - The windows of the buildings from *Make buildings* are lit too, not only plain walls.
  - Rays of sun come from the glare of the sun, so that what stands in front of it casts
    its ray of shade; rainbows and light cones are drawn on all the cores.
  - The settings of *Render 3D scene* are in sections: the picture and the camera, the
    background and the look, the sun, a series of pictures, materials, trees, water, rain,
    wind and fog, light in the air, winter and cold, evening and night, the lens and names.
- The example `inner_sea_floor.ographis`: the floor of a made-up inland sea as a
  bathymetric poster, with seamounts, basins, a profile from A to B and a band of sources.
- The example `sea_floor_styles.ographis`: the same sea in five manners of bathymetric
  maps: steps as layers of paper, land and sea in two colours, an atlas map, the sea over
  a grey land with a frame of coordinates, and heights and depths in colours.
- The example `sea_floor_in_3d.ographis`: a made-up seamount in the colours of a sonar
  survey, and a rough sea floor in steps on a block over a dark blue ground.
- The examples `even_finer_cartography.ographis` (an archipelago in depth tints with names
  along the coasts, a height profile and a globe; a valley in texture shading on a sheet
  grid; districts drawn by hand with county borders; a village generalized and moved off
  its road on a UTM grid; and the islands as PDF sheets and folded) and
  `winter_village.ographis` (a frosty morning, sunrise in the mist, an advent evening, New
  Year's Eve, a rainbow, an autumn gale, a model village and a December day as a GIF).

### Changed

- **Nine tools are now choices in others**, so that there is one place for each thing.
  Models with them are read as the tool they are part of, with their settings and
  connections, and a search for the old name finds the new place:
  - *Intersect* is *Clip* with *Each on its own*, which also cuts 3D models and keeps the
    heights of the pieces. Intersection is Inside.
  - *Count points in polygons* is *Join by location*, *Counted only*. A line among the
    polygons now counts the points that lie on it.
  - *Classify by range* is *Classify values*, *Ranges of my own, each with its value*.
    One that made equal intervals or as many in each writes the name of the class where
    it did, and the number of the class beside it, in `<name>_number`.
  - *Generalize raster* is *Resample raster*, *Or cells into one*. Resample raster also
    takes the median, the smallest, the largest or the sum of the cells within.
  - *Bounding box of all* is *Replace with bounding box*, *A box around: All together*.
  - *Calculate length* is *Calculate area*, *Calculate: The length*, and the tool is
    called *Calculate area and length*. It can write both at once.
  - *Zonal statistics* is *Values from raster*, *Areas get: Statistics*.
  - *Flatten JSON* is *Extract JSON values* without any path.
  - *Split lines into segments* is *Split lines*, *Every corner*. Points and areas that
    are not split go to Other.
- **Clip raster is now part of Clip.** A raster, a grid or a picture, connected to
  *Clippee* keeps the cells inside the areas on Inside, cut to the areas or as large as it
  was, and the rest on Outside. Before, a raster connected to *Clip* was dropped without a
  word. Models with *Clip raster* are read as *Clip*, with their connections; one that kept
  the cells outside takes them from Outside. A search for "clip raster" finds *Clip*.

### Fixed

- **Every area in the 3D view.** A stream with more corners than the view draws at once,
  such as the 290 municipalities of Sweden, lost every other area, so that the country
  looked full of holes. Lines and areas are now drawn simpler instead, every one of them,
  and the view says so; only points, as of a cloud, are still drawn every n-th.
- **A label said twice** in *Draw map*: where two lines with the same name cross, such as
  the equator and the prime meridian of Natural Earth's graticules, both named 0, the
  second line's label was moved along it to a place of its own, far from the others. Now
  a line whose place for its label already shows the same words is left without.
- **Lantmäteriet's orthophotos** in *Fetch geodata*: the latest collection was taken even
  when it did not cover the area, so that a place outside it gave "orto-h-2010 has nothing in
  the area". Now every collection that matches is searched, and the newest picture that
  covers the area is taken. The error lists the collections searched.
- The dependency parquet is updated to 60.2.0 (RUSTSEC-2026-0595).
- Labels spread out along a straight line at an angle were set as if at another angle.
- **The photos of Lantmäteriet are fetched much faster**: a photo is read from the overview
  of its file that is as fine as the cell size asks, rather than in full and made smaller
  after, so that cells of 0.5 m from photos of 25 cm take a quarter of the data and cells
  of 2 m a sixty-fourth. Files on the web are also read with fewer requests. The historical
  black-and-white photos are no longer searched unless chosen under Collection, and the
  log names the first 30 collections and how many more, not all of them.
- **The whole log can be marked**: it is one text, so that Ctrl+A marks all of it, and
  marking with the mouse past its top or bottom scrolls it along. A click on a line about
  a node still goes to the node.
- A rainbow is also seen in a studio, on the room behind the models, and stands out on a
  light sky or wall.
- The glow around lightning fades smoothly into the air, with no edges where it ended, and
  the cloud lit by a bolt is no longer cut off at the horizon.
- Small caps are set as small caps: capitals for the capitals, and smaller capitals for the
  small letters.
- Wet ground in a low sun mirrored so much that a field looked like a lake; rime glittered
  as noise in a draft picture.
- A grid of UTM or sheets no longer also draws the grid of the map's own coordinates.
- The `image` dependency also reads and writes GIF, for the moving pictures.

## 0.96.7

### Added

- **Labels of several lines.** The label of a layer in *Draw map* can have a line for each
  attribute or expression, such as the name of a subregion and its area under it: Shift+Enter
  in the form, or `newline()` in an expression. The lines are centred under each other.
- **Numbers as people write them.** `format_number(x)` in expressions writes `7 937`, with
  decimals if asked, `format_number(1234.5, 1)` as `1 234,5`, and `'en'` as a third value
  for `1,234.5`.
- **Labels as a mapmaker sets them**: in *italics*, as water is named; *bold where* an
  expression holds, such as `population > 50000`; names of areas only on areas from a number
  of pixels, or **beside them with a thin line** when they do not fit; names **again and
  again** along long lines, such as a road or a river, every so many pixels; and the names
  of areas move within their area to make room for the names of towns.
- **Lines break under labels.** Roads, borders and outlines stop where a label is, so that
  the names stand clear, in the picture and as clipping in a PDF and an SVG.
- **Colour ramps the other way**, and a ramp **between two colours of your own**, chosen with
  the colour picker.
- **A fixed scale on paper.** *Size* in *Draw map* can be *At a scale on a paper*, such as
  1:50 000 on A3 landscape (A4 to A1, landscape or portrait): the map is centred on the data,
  and a warning says if the data reaches outside the paper.
- **Title, subtitle and logo.** Written large at the top left, and a picture of your own in a
  corner, as a share of the width. The scale bar and the north arrow move aside for it.
- **An inset.** *Inset of* takes an expression, such as `name = 'Göteborg'`: what it picks
  out is drawn larger in a corner, and a frame on the map shows where it is.
- **Simpler lines at the scale.** *Simplify to the scale* leaves out corners closer than a
  pixel to the one before, so that large layers draw faster and make smaller PDFs.
- **Flow maps.** *Flow lines* (`FlowLines`) makes a curve between two places for each row of
  a table of flows, such as commuters, bent to its right so that flows both ways lie side by
  side. With *Size by* in *Draw map* the lines are as wide as their value, also in the legend.
- **Arrow heads on lines**, at the end, the start or both, as long as a number of widths of
  the line, for flows, one-way streets or routes; the line stops under the head, and the
  legend shows it too. Lines can also stop a few pixels short of their ends, so that a flow
  ends beside its town rather than under it.
- **Railways and tramways.** Two new line styles: *Railway*, black and white in turn, and
  *Tram, with ticks*, a thin line with short marks across it.
- **Even class limits.** *even numbers* beside the classes rounds the limits, as 1 000 – 2 000
  rather than 1 237 – 2 191, as far as each stays near where it was.
- **Bivariate maps.** *and by* a second attribute colours areas by both at once, each in
  thirds, in a square of nine colours, with the square and its two arrows in the legend.
- **Dot density maps.** *Dots by* strews a dot for every so many of a value over each area,
  the same each time the map is drawn, with "1 dot = …" in the legend.
- **Nested circles in the legend.** *within each other* shows the sizes of points as circles
  standing within each other, each with a line to its value.
- **Bars in the legend.** Under the classes, a bar for each, as high as how many features it
  has, so that an uneven classification shows at once.
- **What the map is about.** *The map is about* takes an expression, such as a county: the
  rest is paler, the areas are outlined, and they can have a soft shadow or lines along their
  coast.
- **Layers by scale.** A layer can be drawn only between two scales, such as small roads from
  1:50 000 and closer. It leaves the legend too when it is not drawn.
- **Small multiples.** *A map for each value of* draws the map once for each value of an
  attribute, such as a year, side by side at one scale, each named, with one legend.
- **Map series.** *A page for each feature, named by* draws a map of each feature of a layer,
  such as each municipality, centred on it, named by it and with the rest paler: the pages of
  one PDF, or a PNG or an SVG each. `examples/map_series.ographis` makes one of the subregions.
- **Things around the map keep clear of each other.** The legend, the overview map, the scale
  bar, the north arrow, the logo and the inset are placed before anything is drawn: those
  that share a corner are stacked, in a column beside them when there is no more room, and
  the labels keep clear of them all.
- **In the middle of the top or the bottom.** *Upper middle* and *Lower middle* beside the
  four corners, for the legend, the scale bar, the north arrow, the overview map, the logo and
  the inset.
- **Clear of the coordinates.** With a grid, what goes along the top and the left edge begins
  past the coordinates written there, and the coordinates keep clear of the title, the legend
  and the rest.
- **The title where you want it.** *Title in the* places the title and the subtitle in a
  corner or in the middle of the top or the bottom, lined up with that side. It can have a
  box behind it, with an edge, its own font from a TTF or an OTF file, sizes and colours, and
  bold or not.
- **One font for the whole map.** *Font of the map* takes a TTF or an OTF for the labels,
  the legend, the scale bar, the coordinates and the title, such as the font of an
  organisation.
- **A frame with the coordinates outside.** *Frame* draws a line around the map with a white
  margin, and the coordinates of the grid are written in the margin on all four sides, with
  ticks, as on a printed map. At a scale, the map keeps its size and the margin comes
  outside it.
- **The legend as you want it.** The colour of its box and of its edge, or none, and its rows
  in up to six columns, each begun at a heading when one is near.
- **Scale bar and north arrow in more styles.** The scale bar as fields dark and light or as
  a line with ticks, with 1 to 10 fields and in kilometres or metres; the north arrow as an
  arrow half dark, a thin arrow or a compass star.
- **Layers laid on in other ways.** *laid on* under a layer: multiply, screen, darken, lighten
  or overlay, so that shaded relief or an aerial photo shows through the colours. Kept as
  such in a PDF and an SVG.
- **Only the area itself.** *The rest* under *The map is about* can be *Left out*: only the
  areas are drawn, in their own shape, background map and labels too, rather than a
  rectangle.
- **Smooth lines and areas.** *smooth* under a layer rounds off its corners, so that coarse
  data looks smooth at small scales.
- **A glow or a shadow.** *around* under a layer gives its features a soft glow around them or
  a shadow under them, in a colour of your own.
- **Notes on the map.** *Notes on the map*, one to a line: east, north and the text. Each is
  written in a box with a line to its place, where it keeps clear of the rest; the labels
  keep clear of it.
- **Map templates.** *Save as a template…* keeps the look of a map, all but its layers,
  title, notes and what it is about, in a .ogmap file; *Use a template…* gives a map that
  look, and *Template* takes from the file whatever the map does not set itself, so that
  a change to the template changes every map that uses it.
- **Bleed and crop marks.** A PDF can reach a few millimetres past where it is cut, with
  marks outside that show the printer where to cut, and the page as cut and the bleed named
  in the PDF.
- **Settings in sections.** The settings of *Draw map* are in sections that fold: layers, size
  and paper, background, title, legend, grid, overview map and inset, what the map is about,
  several maps or pages, and lines and labels. A section is open when anything in it is set.
- **A colour picker** beside every setting that is a colour, such as the colour of the
  background or of the frame of the overview map.
- **The look of the overview map.** The colours of its areas and lines, of its frame and of
  the box that shows where the map is.
- **Checked for print.** When a map is made for paper, a logo that would be enlarged, a raster
  whose cells become blocks and lines thinner than 0.1 mm get a warning.
- `examples/cartography.ographis` shows them: commuting between the towns of Västra Götaland
  (made-up numbers) at 1:1 300 000 on A4.

## 0.96.6

### Added

- **More charts** in *Draw chart*: a *histogram* of how values are spread; a *scatter plot*
  of one number against another, coloured by group, with a trend line, its equation and
  R²; *box plots* of the spread in each group; *stacked* bars, also as shares of 100 %, and
  *grouped* bars, with a legend; and a *population pyramid*. All are drawn as the bars and
  lines are, as shapes in a PDF.
- **Small multiples.** *One chart for each* in *Draw chart* draws a small chart for each
  value of an attribute, such as each municipality, side by side on one shared scale, so
  that they can be compared at a glance, or each on a scale of its own. Bars and lines too.
- **Charts on the map.** A layer of *Draw map* can have a pie or a few bars on each area or
  point, of the values of the attributes ticked under *Charts*, all as large, as large as
  their total or as an attribute, with the colours in the legend.
- **Dashboard web page** (`DashboardWriter`): one .html with a map of the areas coloured by
  a value and a bar for each area beside it, linked: the pointer on a bar lights up its
  area, and on an area its bar.
- **Classify values** (`Classifier`): natural breaks (Jenks), quantiles, equal intervals,
  standard deviations or breaks of your own, with the class and its name for the legend of
  each feature, and a table of the classes.
- **Shares, ranks and running totals** (`RunningStatistics`): the share of the total, the
  rank, the running total and share, and a moving mean, for all or for each group.
- **Change over time** (`ChangeOverTime`): the change since the time before, in numbers and
  percent, an index with a base time of 100, and the mean yearly growth.
- **Rates** (`RateCalculator`): cases per inhabitant, with small numbers hidden, a rate
  smoothed towards the mean for small populations (empirical Bayes), and rates directly
  standardised by age to a standard population.
- **Heat map** (`KernelDensity`): how dense points are, as a raster, weighed by an attribute
  if asked, per km², per hectare or within the radius.
- **Linear regression** (`Regression`): coefficients with their standard errors, t and p,
  R² and adjusted R², and what the model gives and misses for each feature.
- **More figures in *Calculate statistics***: under *Also*, the standard deviation, the
  coefficient of variation, the range, the number of different values and a weighted mean.
  What it gave before is unchanged.
- `examples/statistics.ographis` shows them on the towns and subregions of the examples.
- **Help in the program.** Help → *Ographis help*, or F1, opens a window with a few pages on
  getting started and a page for every tool: what it does, what comes in and goes out, each
  setting with its help, its choices and what it is when not set, and the examples that use
  it. The pages are made from the tools themselves, so they always tell what this version
  does. F1 with a node selected, or *Help* at the top of its form, opens the page of its tool.
- **From error to error.** F8 goes to the next node with an error in the latest run, and
  Shift+F8 to the one before; a click on the errors at the top, or on an error in the log,
  goes there too, and moves the canvas to it. *Next error* is above the log.
- **To what is wrong.** Under the error in the form, a button leads to what it is most likely
  about: *Open the connection …* opens the database or API connection in the settings, and
  *Go to …* marks the setting, such as a path to a file that is not there, or a setting the
  error names.
- **Places in API answers as features.** *Places in the answer* in *HTTP request* makes an
  answer of GeoJSON, a list of objects with `lat` and `lon` (as Nominatim gives them), or a
  list of coordinates into a feature for each place, with its values as attributes, without
  a Flatten JSON and a Make points after it.
- **A grid of degrees.** *Grid* in *Draw map* can be *Latitude and longitude, in degrees*:
  the lines of WGS 84 over a map in another coordinate system, such as SWEREF 99 TM, where
  they curve and lean, with their degrees, such as 58°N and 12°E, in the edge. *Grid every*
  then counts degrees.
- **Colours all can read.** *Draw map* and *Draw chart* warn when two colours of a legend are
  easy to tell apart for most but hard for those who see red and green alike, about one man
  in twelve, and say what to choose instead. The ramps and the colours that are given out
  from the start pass the test.
- **Legends of classes in their order.** A map coloured by `class` from *Classify values* gets
  the names of the classes from `class_label` in its legend, in the order of the classes, also
  with more classes than the theme has. Coloured by the names themselves, those that begin
  with a number, such as 10 – 50, come in the order of their numbers.

### Changed

- Dependabot leaves rstar to follow geo, which still uses rstar 0.12.
- url 2.5.9, for RUSTSEC-2026-0592; base64 0.23, wkt 0.15 and bytes 1.12.2.

## 0.96.5

### Added

- **Find changes** (`ChangeDetector`): compares two versions of the same data by a key, such
  as last month's register and this month's: *Added*, *Changed* (with an attribute that
  names what changed, such as `beds, geometry`), *Removed* and *Unchanged*. The attributes
  compared are chosen or all that both have, numbers may differ by a tolerance, and the
  geometry can be left out; without a key the features are compared whole. To keep a copy
  elsewhere up to date, only what changed needs to be written. See `examples/changes.ographis`.
- **The command palette.** Ctrl+K (or Ctrl+Shift+P) opens one search box for every command
  of the menus, the nodes of the model, the tools to add, the latest models and the
  examples: a few letters, the arrow keys and Enter. Each command shows its menu and keys.
- **A model described as a web page.** File → *Document the model as a web page…*, and
  `og doc`, write one page with a picture of the model, what it reads and writes, its
  variables and connections, and each step in the order the data goes through it, with its
  comment and settings, for handing over, reviews and intranets. Passwords and keys are
  left out.
- **DuckDB databases**, with DuckDB built in. *Input* reads their tables as layers, or a
  *Query* in their place, which can also read Parquet, CSV and JSON files with DuckDB's own
  functions; *Output* writes a table, written over or added to. The geometry is GEOMETRY,
  which DuckDB keeps without any extension, with the coordinate system as the comment of
  its column.
- **GeoArrow.** Arrow IPC files and streams (.arrow, .feather, .arrows), as data science
  tools pass tables between them, are read with the geometry as WKB or in the native
  layouts of GeoArrow, also compressed, and written with Zstandard, the geometry as WKB and
  the coordinate system in the metadata.
- **WebP pictures.** *Output* writes maps, charts and 3D scenes as WebP (.webp): smaller
  than PNG and JPEG, with the see-through parts kept. *Picture quality* (until now *JPEG
  quality*) sets how much is given up for size, and at 100 every pixel is kept. A picture
  with coordinates gets a world file (.wpw) and its coordinate system beside it. *Input*
  reads WebP as a raster, also when only a world file says where it lies, *Draw map* takes
  one as its background picture, a picture fetched by *HTTP request* is named .webp, and a
  model can be saved as a WebP picture.
- **Detailed plans of Göteborg and Kungsbacka**: `examples/apis/ngp_detailed_plans.ographis`
  fetches every detailed plan of the national geodata platform within a rectangle around
  each municipality, and keeps their files in a folder when asked. The comprehensive plans
  example now fetches Göteborg and Kungsbacka too.
- **A hospital in IFC** to try and show the reading of IFC with: `examples/hospital/hospital.ifc`,
  made by `tools/make_hospital_ifc.py`, five floors with about 800 elements and 162 rooms,
  and `examples/hospital.ographis`, which lists them and draws the building in 3D.
- **Heights of Göteborg from a WCS**: `examples/apis/goteborg_heights_wcs.ographis` reads
  the height model of the City of Gothenburg within a rectangle at a cell size chosen, and
  shades it.
- **Workplaces from the business register of SCB**: `examples/apis/scb_workplaces.ographis`
  fetches every variable of the workplaces in Sweden, 5 000 to a page by a cursor, and keeps
  those of a municipality as points where their addresses lie, with the key in an API
  connection.

### Changed

- **The formats of an output in groups.** The list of formats in *Output* is in groups
  under headings: tables, GIS data, maps and pictures, web maps and projects, 3D, point
  clouds, and CAD and 3D printing, the common ones first in each.
- **The address of a Google sheet.** With *Google Sheets* as the format, the field is
  named *Address of the sheet*, shows what such an address looks like and has no button to
  browse for a file. The format is named *Google Sheets* only.
- **Pages say how far they have come.** A request that follows many pages says in the
  status line how many it has fetched, *HTTP request: 12 pages so far*, instead of only
  that it is running.

- **The documents of plans, one row each.** For plans and other items, *Files* of *Fetch
  geodata* has a row for each document, however many items refer to it: its title, its
  type, its roles, its address, how many items refer to it and, when the files are kept,
  where it lies. A PDF or a map of a plan is found by its title, not among the addresses
  of every provision.

- **A path finds a value in a list.** `providers[roles=producer].kod` finds the provider
  whose roles, a list such as `["producer", "licensor"]`, hold producer, as
  `links[rel=next]` finds the link whose rel is next.

### Security

- **Keys are taken out of the logs.** The log of each run and the log of requests to web
  services, which lie beside the model, wrote an address as it was, so that a key given in
  it, such as `?api_key=…`, could be read there. They are now written with
  `api_key=(taken out)`, as the reports of problems already were.
- **Libraries with known holes are updated.** rustls, rustls-webpki and the root
  certificates (the checking of certificates in HTTPS), zip to 9 and quick-xml to 0.42 (files
  crafted to take much memory or time), ctutils, rustix and tokio. `cargo audit` finds no
  known hole in what Ographis uses; what is left is in parts of two libraries for
  spreadsheets that Ographis does not reach, listed with the reasons in `deny.toml`.
- **Checked every week.** A *Security* workflow on GitHub checks the libraries against the
  RustSec database with cargo-deny at every change and every Monday, together with their
  licences and sources, and Dependabot proposes updates as pull requests. `SECURITY.md`
  says how to tell about a hole and what is checked.

### Fixed

- **A picture of a model looks as the canvas does.** *Save the model as a picture*, *Copy
  the model as a picture*, `og picture` and the page of `og doc` draw the nodes as the
  canvas lays them out: the inputs, then how the node is set up, then the outputs, each node
  as wide as what it holds, the ports in letters of one width, comments in yellow boxes with
  a line to their node, group boxes with their names in a strip and in all their colours,
  such as teal and grey, and the grid of the canvas.
- **Plans from the national geodata platform are found.** Its search takes the rectangle
  in SWEREF 99 TM, not in degrees as other catalogues do, so *Detaljplan* and
  *Översiktsplan* found nothing. A search for items such as plans now goes on past 2 000,
  as a city has thousands, and a search that finds nothing names the product.
- **Pages by a cursor ask for their size.** *Parameter of the page size* and *Page size*
  are sent with every request, the first too, when the pages follow a cursor; they were
  left out, so a service gave its own, often small, pages. *At most pages* is shown for a
  cursor too.

## 0.96.4

### Added

- **Fetch geodata**, one tool for the products of a national mapping agency, chosen from a
  list. From Lantmäteriet: Markhöjdmodell as a grid of heights, Ortofoto as a picture,
  Laserdata skog as a point cloud, Belägenhetsadress, Kommun, Län och Rike and Topografi 10, 50, 250 and 1M as features,
  NMK 50 and NMK 250, the national military maps, as pictures in their colours, and from the
  national geodata platform Detaljplan and Översiktsplan, the plans with what is said of
  each as attributes and their documents kept when asked for. The area
  is a rectangle, chosen on the map, or what comes in on Extent. The files are found in the
  provider's STAC catalogue; heights and photos are read only where they reach into the
  area, at the cell size asked for, and where several years cover a place the latest is
  used. The login is an API connection: the user and password of Geotorget, or OAuth2
  with a key and secret of Lantmäteriet's API portal, whose address for tokens is filled in. *Files* gives each file
  with where it lies. A new product or provider is a line in its list, not a new tool.
  Example: `examples/apis/lantmateriet.ographis`.
  - *Keep the files in* keeps every file of the area whole in a folder, all the provider
    offers with each, such as pictures and PDF, under their own names by collection. A file
    that is there already is not fetched again, and *Files* says where each is kept.
    Without it, only what is needed is read, and files that must be fetched whole are kept
    for a while in the temporary folder of the computer.
  - Point clouds are counted from the headers of the files before anything is fetched, and
    the run stops with a word at *Most points*, 50 million unless raised, rather than fill
    the memory. *Every n-th point* and *Spacing between points* thin them.
  - A photo is put together as colours, a quarter of the memory of before.
- **HTTP request follows a cursor**: the pages of a service that gives a value such as
  `nextCursorId` in each answer, sent back as a parameter of the next request, until it is
  missing.
- **Try one request** in HTTP request sends only the first request and shows the answer:
  the status, the time, the headers and the JSON as a tree. A value clicked in the tree
  becomes *Cursor at* or *Next page at*, with the pages set to match, or *Items at* for a
  list, or is taken out by a new *Extract JSON values* after the node. A link among links
  is told by its rel, as `links[rel=next].href`.
- **Test the connection** among the API connections in the settings: a new token for
  OAuth2 and Google service accounts, and a request to a *Test address*, or else the
  address the connection is for. It says what went wrong, such as a key that was not
  accepted or an address with nothing at it.
- **Fetch geodata for each area on its own.** *Several on Extent* → *Each on its own*
  fetches for each feature that comes in, such as a municipality at a time, each with its
  own rectangle and largest area, and what is fetched gets the attributes of its area.
- **GeoJSON kept whole in Explode JSON list.** *Objects in an element* → *An attribute per
  value, but GeoJSON kept whole* leaves an area such as those of SMHI's warnings as one
  attribute, which *Geometry from text* reads as it is; *Kept whole* keeps every object as
  JSON.
- **`url_encode(text)`** makes a value safe to put in a web address, also with &, # and
  å, ä and ö.
- **Ten models for Swedish public APIs** in `examples/apis`: comprehensive plans from
  the national geodata platform, Visit Sweden, Krisinformation.se, job ads from Arbetsförmedlingen, events of the police,
  Trafikanalys, the vehicle register of Transportstyrelsen, Boverket, Skolverket and the
  warnings of SMHI. See EXAMPLES.
- **Settings to another computer.** Settings → *General* → *Export settings…* writes the
  database and API connections, the background maps and the other settings to a file,
  without any password, key or secret, for a colleague or another computer. *Import
  settings…* takes them in: those with a name that is there already take its place but
  keep its password, and it says how many still need one written in.
- **WCS in Input.** A coverage service is read as a raster: an address with
  `service=WCS`, or *WCS* under *The address is*. The coverages are its layers. Only
  the part within the rectangle is asked for, at the cell size asked for, as a grid, a
  picture, points or squares; without a rectangle, only the outline. An API connection
  gives it a login.

### Changed

- **How long is left.** A long step says about how long it has left, from how long the
  part done took, in the status line and the log: *Fetch geodata: 3 of 12 files (25 %) ·
  about 30 s left*. Files from the web are counted one by one, and a step that counts
  files, tiles or rounds names them instead of calling them features.
- **The error of a node can be copied**, with its name and its warnings, by *Copy* in
  its form, and the message under the canvas by right-clicking it.
- **How many rows are selected** in the table is shown beside the filter.
- **No value in the table is an empty cell**, no longer a dash, and an empty text is
  shown as `''`, so that the two are told apart.
- **The arrow keys in the table.** Once the table under the canvas is clicked, up and down
  pick the row before or after, and left and right scroll the attributes to the side,
  instead of moving the selected node. Buttons ◀ ▶ beside the filter scroll it too, for
  tables with many attributes.
- **A run does not change the size of the nodes.** How long a node took, how it went,
  whether it is cached and *▸ n attributes* are shown under the node instead of in it, and
  the counts on the ports have their room before the run. Nodes lined up in a group stay
  as they were put. From 100 000 a count on a port is written short, as *120 k*, and in
  full when pointed at.

### Fixed

- **Pages and http-cache.** An answer kept in http-cache with its pages is only taken again
  with the same settings for the pages: a changed *Cursor at* or *Items at* asks anew,
  instead of giving the pages that were followed before.
- **The help of a setting shows once** when the pointer rests on its name, not twice.
- **A crash when showing a few features with very many corners**, such as the borders of
  the whole country: the map asked the graphics card for more than it takes in one go.
  Above 400 000 corners in view the features are drawn as an image, as many features are.
- **A long error** under the canvas is cut beside the buttons of the map, and shown whole
  when pointed at and in the log, instead of pushing the panel over the settings of the
  node.
- **Walk-through:** flying goes where one looks, also up and down, not only along the
  ground. In a model higher than a kilometre, such as a volcano, the walk starts on the
  ground and not under it at the bottom of the model.
- **Ctrl+Shift+C** puts a picture of the model on the clipboard again. On Windows the
  shortcut came as *Copy*, so the selected nodes were copied instead.
- **Model → Schedule** shows what the Task Scheduler says with å, ä and ö, and *Is it
  there?* and *Remove it* say plainly when there is no task of that name.

## 0.96.3

Any place on Earth in 3D, a walk-through in the browser, buildings that look real, lighter
models for realtime, drawings for CAD and models for 3D printing, and Dissolve on land
cover on every core.

**Assistants: `og mcp`**

- `og mcp` makes Ographis a server of the Model Context Protocol, for Claude Desktop, Claude
  Code and editors. An assistant describes files and services in short, finds the tools and
  their settings, builds a model that the user sees on the canvas as it grows, checks it,
  tries it on the first 100 features of each input without writing anything, looks at the
  rows of a node a page at a time and at a map, 3D view or chart of what came out, and runs
  it in full once the trial went well. It can read the model open in Ographis, with its
  changes and the node selected.
- It uses only the folders it is given, never sees passwords or keys, never writes over a
  file it did not make, and reaches the web or writes to a database only when allowed.
- The guide to the model file, the reference of every node, the examples and the models in
  the folders are resources; *Build a model*, *Describe data*, *Fix a model* and *Explain a
  model* are prompts.
- `build.cmd -Package` also makes an extension of Claude Desktop (`.mcpb`) and the entry of
  the MCP registry. `tools/mcp-eval` gives typical tasks to real assistants, several models
  at a time, and judges their work. See `docs/MCP.md`.
- A model file changed outside Ographis is read again in the window when it has no changes
  there.

**Any place on Earth**

- **Fetch a place** is a new tool: heights and a picture from above of any place, by its
  name or its latitude and longitude, a square of the size you give in its UTM zone. The
  heights come from the Copernicus DEM GLO-30, and the picture is made of the least cloudy
  Sentinel-2 pictures of a time you choose, the clouds taken away. Both are read over the
  web, only the part that is needed. `examples/apis/volcano_hawaii.ographis` fetches
  Kīlauea. The log says what it does as it goes: the place found, the area, each file of
  heights and each picture as it is read, how cloudy it was and how long it took. The
  values of the pictures become reflectance by the scale and offset of the catalogue, also
  for pictures made since 2022, whose values have an offset added, and not twice where the
  catalogue has taken it away already; the dark ground of forest and lava is lifted by a
  curve, so that it is not black.
- Input reads heights from **SRTM** (.hgt), **DTED** (.dt0, .dt1, .dt2) and **ASCII grids**
  (.asc).

**3D in the browser**

- Output writes a **3D walk-through**: a folder with a page that opens in a browser, with
  the model inside it. Walk at the height of the eyes, following the ground and stopped by
  walls, run with Shift or fly with F; click an object for its attributes; move the sun and
  the shadows with a date and a time. The speed is 3 m/s to begin with and is changed with
  the wheel or + and − in the page; flying goes across a fortieth of a large model a second.
  See `examples/walk.ographis`.

**Buildings that look real**

- **Make buildings** is a new tool: footprints raised to their height or storeys, with the
  roof their attributes give, flat, shed, gable or hipped, along or across, facades with a
  window in every bay of every storey, and the colours and materials of their kind:
  plaster for houses, glass for offices and shops, sheet metal for industry, stone for
  churches and plain walls for garages, or those the attributes give. The attributes of
  OpenStreetMap, Overture and the property map are recognised by themselves. See
  `examples/buildings.ographis`.

**Lighter models for realtime**

- **Lighten 3D model** is a new tool: fewer triangles, by meshoptimizer, to a number or a
  largest change in metres, with the edges of each object kept; textures no larger than
  needed; and plain colours and textures put together into one texture, an atlas.
- glTF, 3D Tiles and the walk-through can be **packed** by meshoptimizer
  (EXT_meshopt_compression), with opaque textures as JPEG.
- **3D Tiles are coarser further away**: tiles of tiles, each with a lighter model of what
  they hold, so that a viewer such as Cesium shows a large model at once and streams the
  detail as one comes near. A single large object, such as a terrain, is split as well.

**CAD and 3D printing**

- Output writes **DXF and DWG** (2010, 2013 and 2018), by acadrust, also from a template
  drawing whose layers, line types, text styles and blocks are used: the CAD layer, colour,
  line type and block by attributes, points as blocks with their attributes filled in, and
  text from an attribute.
- Output writes **STL, 3MF and STEP**, in millimetres at a scale or as large as a printer
  plate; 3MF with its colours and STEP as faceted solids with colours. Input reads them: STL,
  3MF with its colours and units, and STEP where its faces are flat.

**Fixed**

- The 3D view shows a picture draped over a model, such as a satellite picture or a shaded
  relief on a terrain, where each triangle lies on it, rather than one colour for all.
- A 3D model, such as one read from IFC, keeps its shapes through tools that change only
  the attributes, such as *Keep attributes*, and so through filters after them: a storey of
  a building can be picked and walked through.
- A terrain with a picture is no longer tinted green in *Render 3D scene*, and the facades
  of *Make buildings* not darkened by their colour twice.

**Faster**

- *Dissolve* puts the areas into clusters that touch, found on every core, and merges many
  small clusters at once. Land cover, where every area touches others, is merged on all
  cores: a test of 24 000 areas of eight kinds takes 1.5 s on two cores, from 2.4 s.

## 0.96.2

Faster on many cores, XML and LandXML, IFC checked against IDS, Gaussian splats, real
places for game engines, OpenUSD, ready rules of the road, and smaller things for
databases, 3D and web developers, before 0.97.

**Faster**

- *Dissolve* spreads its work over the cores, also when there are only a few groups: the
  largest groups go first, and a group of more than 128 areas is merged in pieces of
  neighbours, one on each core, that are then joined two by two along their seams. Areas
  that stay apart find what they were made of by their boxes first, which was the slow
  part with many parts.
- *Buffer*, *Clip*, *Intersect* and *Join by location* work feature by feature on every
  core.

**XML and LandXML**

- Input reads **XML** as records, as JSON is: the elements that come again become
  features, found by themselves or at a path, with elements within elements as adress.ort.
- **Extract XML values** is a new tool: values out of XML in an attribute, by their paths.
- Output writes **XML**: an element for each feature and for each attribute.
- Input reads **LandXML**: surfaces as triangles, points and alignments with their arcs,
  each a layer. Output writes a TIN and points as LandXML.

**IFC**

- **Check against IDS** is a new tool: the objects of an IFC model checked against an
  Information Delivery Specification, by class, attributes, property sets, material and
  storey, with what each object lacks.
- *Outline from above* has a setting to show the cut in 3D or not.

**Routes on roads**

- *Shortest route*, *Service areas*, *Choose locations* and *Allocate to nearest* have ready
  **rules of the road** for OpenStreetMap and NVDB: one-way streets, roundabouts, speed
  limits and the roads that may be used by car, by bicycle or on foot, without conditions
  written by hand. Motorways, ferries, gravel roads and tolls can be kept away from.

**3D for other programs**

- **Real place for a game engine** is a new tool: a heightmap of 16 bits in the sizes of
  Unreal Engine, Unity and Godot, masks for forest, water, roads and fields, positions of
  trees, poles and houses to place as instances, and the roads as splines, with a file that
  says how to import them.
- Output writes **OpenUSD**, .usda and .usdz, with a layer for each value of an attribute,
  variants by another, and the coordinate system and origin in its metadata, for Houdini,
  Blender, NVIDIA Omniverse and the viewers of Apple.

**Gaussian splats**

- Input reads **Gaussian splats** from PLY and SPZ, and places them on the map, such as in
  SWEREF 99, by the axis that points up, a scale, an origin and a turn. Output writes them.
- The **3D view draws splats**, soft and in their colours, also with buildings and other
  map data in a View.
- **Make Gaussian splats** is a new tool: a point cloud from a scanner or a drone made
  splats, flat along the surfaces.
- Input reads a **PLY of points**, as scanners and drones give.

**Web**

- *HTTP request* can **write every request to a text file**: when, where, what came back
  and how long it took, for documentation and to look back on.

**Databases**

- Output to PostGIS writes **comments** on the table and its columns (COMMENT ON).
- Input from PostGIS reads **only the columns** named, so that a wide table is read faster.

**More**

- **Clip** closes a 3D model cut by the edge with a new wall along it.
- Output writes a **JSON Schema and TypeScript types** beside GeoJSON and JSON.
- A **start folder** in Settings, where Open and Save as begin.

## 0.96.1

Maps and 3D for the examples of 1.0, JSON and Google Sheets, before 0.97 takes on more CAD
and BIM.

**Draw map**

- **Ready styles** for the whole map: Light, Dark, Old topographic and Print in black and
  white. The colours of the layers, the labels and the rasters are made to fit, each layer
  keeping its own hue, and a background of a colour gets the paper of the style.
- **Patterns** over the fill of areas: hatched, cross-hatched, lines, squares or dots, in the
  colour of the line or one of their own, also in the legend and as lines in a PDF.
- An **opacity** for each layer, so that a background map or relief shows through.
- An **overview map** in a corner, with the map as a red frame: of what is connected to the
  new port *Overview*, such as the outline of the county, or of the map seen from further
  away, with its background map.

**Render 3D scene**

- **Ready places for the camera**: bird's eye, axonometric or straight down.
- **Roofs by their kind** from an attribute, such as roof_type of LoD2 buildings: flat,
  gable, hipped, shed and mansard, in English or Swedish, or a colour of their own.
- **Trees** on the points on the new port *Trees*: leafy with a round crown, or conifers as
  cones by an attribute with words such as gran, tall or barr, standing on the terrain.

**Outline from above**

- In 3D the node shows the model that comes in, with the height of the cut as a
  see-through plane.

**JSON**

- **JSON** is a format of Output: a list of objects, JSON Lines or one object, names with a
  dot as objects within objects, JSON in attributes as JSON, and the geometry as GeoJSON or
  WKT if asked.
- *Build JSON* gathers features into **lists**: one of all of them, or one for each value of
  an attribute, such as the rooms of each storey.

**Google Sheets**

- Input reads a **Google sheet** by its address: one shared with a link at once, and a
  private one through an API connection of the new kind *A Google service account*, whose
  key file is read in Settings.
- Output writes to a Google sheet, over what is there or after it, and adds the sheet when
  it is not there.

**Changed**

- `CONTRIBUTING.md` and `AGENTS.md` say that Ographis is described in its own words, without
  comparing it with other ETL programs.

## 0.96

Tools of your own made of other tools, variables that are asked for, no data that vanishes
without a word, and maps for print as sharp PDFs with coordinates and layers. The betas
below say all that came in; these are the last changes since beta 3.

**PDF and SVG of shapes, placed and in layers**

- A map from *Draw map* written to PDF as shapes now says where it lies, as a PDF of pixels
  does: QGIS and other programs that read GeoSpatial PDF place it on the map, and it stays
  sharp at any size.
- Each layer of the map is a **layer of the PDF**, by its name in the form or that of its
  stream, with its labels in a layer of their own, and the background and the frame in
  theirs: turned off and on in Acrobat Reader, and kept as layers in QGIS. An SVG gets the
  same layers, as Inkscape shows them.

**Fixed**

- *Manage attributes*: with many attributes ticked and removed at once, the panel on the
  right could grow over the whole model and not be dragged back. Each row now keeps to the
  width of the form, with its lists on a line under the name when the form is narrow, and
  the panel is at most 60 % of the window.

## 0.96 beta 3

Maps for print, before 0.98 takes the rest of the cartography.

**Draw map**

- **Lines** solid, dashed, dotted or dash and dot, and an **edge** under a line in a colour
  of its own, as roads have on a road map. Edges are drawn under all the lines of a layer,
  so that roads that meet run into each other.
- **Names that bend** along roads and rivers, letter by letter, where the line does not
  turn too sharply; *straight along lines* keeps the old way. Names **spread out** over an
  area, as the name of a lake or a district.
- **A scale bar**, **a north arrow** and **a grid** of lines or marks in the edge, with the
  coordinates written in it, each in a corner of one's choice; the coordinates keep clear
  of the scale bar and the arrow.
- **Source**: a text such as © Lantmäteriet, written small in the corner after the credit
  of the background map.
- The legend shows lines with their edge and dashes.

**PDF and SVG of shapes**

- A map from *Draw map*, and a chart, is kept as shapes as it is drawn, and Output writes
  it to **PDF as lines, areas and text**, sharp at any size and editable in Inkscape or
  Illustrator. Rasters, background maps, icons and heatmaps are pictures in it, and the
  letters are their outlines. A PDF of pixels placed on the map is a choice.
- Output writes the same as **SVG**.

**Terrain**

- *Shade terrain* and *Quick terrain view* can light the terrain from **several
  directions**, as a multidirectional hillshade: slopes turned from the sun keep their
  form. The shadows are still cast by the sun.

**Examples**

- `print_map.ographis`: the made-up town as a map for print, A3, with relief lit from
  several directions, roads with edges and their names along them, districts spread out,
  a scale bar, a north arrow and coordinates in the edge.

## 0.96 beta 2

What came up when beta 1 was tried.

**Nothing vanishes without a word**

- When features come in and nothing goes out, when an input reads nothing, or when an output
  gets nothing to write, and the tool has not said why, the log now says so, at the node
  where it happens.
- *Service areas* warns when the limits are in metres but look like minutes, such as the
  5, 10, 15 it starts with when *By* is the length, which gave areas too small to see. It
  says how much road was reached, and warns when nothing was. By time without a speed,
  every road is at the speed where none is given, such as 5 km/h for walking, instead of
  stopping.
- A test runs every tool on a mixed stream and fails if one gives nothing without saying
  why; `CONTRIBUTING.md` and `AGENTS.md` say that every tool, also new ones, tells what it
  left out.

**Changed**

- *Dissolve* keeps areas that do not touch apart, each a feature of its own with the
  number merged into it. Before, everything in a group became one multi-area; that is now a
  choice. Models that rely on the old way should choose *One multi-area for each group*.
- GeoJSON is written in WGS 84, as RFC 7946 says, and as web maps take for granted. The
  coordinate system of the stream can be kept as a choice.

**Faster IFC**

- A file with many cut-outs, such as pipes and fittings from Tekla, read about forty times
  faster: whether a point lies inside a solid is looked up in a grid of its triangles
  instead of against all of them.
- Revolved solids (`IfcRevolvedAreaSolid`), such as the elbows of pipes, are read.

**New**

- *Sum line lengths in areas* (`LineLengthInAreas`): the length of the lines in each area,
  such as the road network in each municipality, in all or for each kind of road.
- *Calculate length* has mm, cm, dm, Swedish miles, inches, feet, yards, miles and nautical
  miles; *Calculate area* ares, square feet, acres and square miles.
- *Concatenate attributes* can use fixed texts as separators of their own, so that
  different ones go between different attributes, such as *12 - Main street, Skövde*.
- *Make zip file* takes its other files and folders one on each row, with buttons to
  choose them, and a new row comes when one is filled in.
- *Draw map* gives a number with no more values than classes, such as 5, 10 and 15 minutes,
  a class for each value instead of ranges between them.

**Examples**

- `apis/osm_service_areas.ographis`: how far one walks to the nearest school in Skövde, on
  streets and paths from OpenStreetMap, fetched when it runs.
- `cost_distance.ographis`: minutes on foot across the made-up terrain from the health
  centres, by the slope and Tobler's hiking function.

## 0.96 beta 1

A beta: everything of 0.96 is in, to be tried before 0.96 is released.

**Tools of your own**

- **Make into a tool**: selected nodes become one node, a *Tool* with a model inside. What
  came into them from other nodes comes in on its ports, and what went out goes out on its
  ports, named after the nodes. A double-click on the tool, or Enter, opens the model inside
  on the canvas, with the path back above it; *Back*, the names in the path or Escape go out
  again, and what was changed inside is one step to undo. Saving and running take the whole
  model also while a tool is open.
- A tool runs once, **once for each value** of an attribute, with `$(value)` inside, or
  **repeated** a number of times with what comes out going in again, with `$(round)` inside.
  The variables of the model count inside.
- *Tool input* and *Tool output* are its ports inside, in the order they lie from the top.
- **Unpack** puts the nodes of a tool back in the model, connected as before, in a group box
  with its name. Group boxes stay boxes: nodes become a tool only when asked.
- `og check` checks the model inside a tool too.

**The model**

- **Asked before the run**: a variable with *Ask* ticked is asked for when Run is pressed,
  with its value offered, and the value given is kept for the next time.
- **A setting can take its value from data**: `$(node.attribute)` is the value of the
  attribute in the first feature the node with that id gives, such as
  `population > $(limits.least)`. The node runs after it, as if connected, and the cache
  knows when the value has changed.
- **Point at a connection** to see what went through it in the latest run: how many
  features, of which kind, the coordinate system and the attributes.
- **Ports that do not fit**: a connection between ports that surely do not go together, such
  as features into a tool that needs a raster, or a raster into one for point clouds, is drawn
  in orange before the run and says why when pointed at. `og check` warns of it too. A GeoTIFF
  read as points counts as features.

**Analysis**

- **Hot spots** (`HotSpots`): Getis-Ord Gi*, with gi_z, gi_p, hot_spot and hot_class from
  -3 to 3 for a map.
- **Spatial autocorrelation** (`SpatialAutocorrelation`): Moran's I with a p-value from
  permutations, and Local Moran (LISA) for each feature.
- **Point clusters** (`PointClusters`): DBSCAN, with an area around each cluster.
- **Reallocate areas** (`AreaReallocator`): counts moved from one set of areas to another by
  the share of the area, such as people in squares to districts.
- **Tracks and stops** (`TrackBuilder`): GPS points into tracks by device and time, jumps
  left out, and the stops with when and how long.
- **Choose locations** (`LocationChooser`): the best places among candidates for a number of
  facilities along a network, as least travel in all or as many as possible within a limit,
  with places that must be kept.
- **Classify image** (`ImageClassifier`): the cells of a raster or picture into classes, by
  themselves (k-means) or from example areas.
- **Hollows** (`Depressions`): where water collects on a terrain model, with depth, volume
  and area.
- *Service areas* can give an **outline** of what is reached instead of the roads, with or
  without holes: isochrones on a network of one's own.
- *Zonal statistics* counts a series of rasters over time: a row for each zone and time.
- *Draw map* draws **arrows** turned by an attribute, such as wind, and sized by another, and
  a **heatmap** of points, each counting by an attribute when one is given. The legend shows
  both.

**Databases**

- Output to PostGIS can **update the rows by a key** and add the new ones, and delete those
  not in the stream as a choice, in one transaction. A key that is empty or comes twice is an
  error before anything is written.

**Smaller things**

- A tool that gets nothing in now lets nothing out, with a note in the log, instead of
  stopping because an attribute is missing, such as *Create attribute* after a test that
  passed nothing.
- The help of a setting is shown when the pointer is on its name, so the forms are shorter.
  *Show the help under every setting* in the settings shows it as before.
- *Filter point cloud* says from which run the classes it lists come.
- Output has **Open folder** and **Open**, or *Open in browser* for a web page, once it has
  written its file.
- Arrows and other signs that the font of the program lacks are drawn from Hack, so that no
  boxes are shown on any system.
- Help → *Report a problem…* can **save a zip to attach**, with the model without its
  passwords and keys; `og report` makes the same from the command line.
- `.github/labels.json` and `tools/github_labels.py` set the labels of the issues on GitHub.

**Examples**

- `proximity.ographis`: proximity to care in a made-up town, with service areas, the
  minutes to the nearest health centre, the share within 20 minutes per district, and three
  new health centres chosen.
- `analysis.ographis`: hot spots, Moran's I, a GPS walk into tracks and stops, clusters, wind
  as arrows, hollows and *Classify image*, on the same town (`examples/analysis`, made by
  `tools/make_analysis_example.py`).
- `apis/github_statistics.ographis` draws charts of a repository on GitHub, its issues,
  stars, forks, downloads per release, clones, views and referrers, and adds the counts to
  history files at each run; `apis/github_history.ographis` draws them over time.

## 0.95.3

- **Save as a connection**: a PostGIS input or output with the server, database, user and
  password written in it, as models from before 0.63 have, moves them to a connection in the
  settings with one click, and then names only the connection. The password leaves the
  model. A connection that is the same is used again.
- **More**: the settings that are seldom changed wait under *More* at the end of the form, in
  PostGIS output (transaction, geometry column, primary key, SQL before and after,
  statistics), PostGIS input (coordinate system, largest number), Output (primary key,
  GeoPackage version, JPEG quality, how a GeoTIFF or PDF is packed, 3D Tiles) and *Draw
  map* (margin, paler background). *More* is open when one of them is set, and says how many.
- *Draw map* for print says, before it is run, how many pixels wide the map becomes, such as
  180 mm at 300 to the inch gives 2 126, and warns when it is wider than a map can be. The
  node on the canvas shows 180 mm at 300 dpi instead of the width in pixels.
- Fixed: Ographis could crash, as a double free, when a GeoPackage was closed while another
  part of the run read GML, KML or another XML at the same moment. GDAL loaded libspatialite
  into every GeoPackage, and libspatialite cleans up libxml2 for the whole program when one is
  closed. Ographis no longer loads libspatialite; SpatiaLite files are read as before, by GDAL
  itself. The check on GitHub stopped on this.

## 0.95.2

- **Outline from above** is a new tool: 3D objects, such as walls and doors read from IFC,
  as areas in 2D, the shadow each casts when lit from straight above, with all that sticks
  out, such as the handle of a door. Seen from a height, such as 1 m above the floor of the
  storey, what lies above is left out, so that the wall over a door leaves a gap, as in a
  plan; or only what the cut goes through. The height counts from the storey, the lowest
  point of the object or the coordinate system, and parts smaller than an area can be left
  out.
- Objects read from IFC get the height of the floor of their storey, `storey_z`.
- The names of the attributes under *Data types and sizes* of Output are shown whole, such
  as pixel_size of a raster; only very long names are cut, and shown whole on hover.
- *Filter point cloud* gives each class ticked a port of its own from the start, named by
  its number and name, such as 2 - ground; a class without a name by its number. Ticked all
  on *Points* is still a choice, and a model saved earlier with a connection from *Points*
  keeps it.
- Databases, PostGIS and SQL Server:
  - Output can run **SQL before** and **SQL after** the write, such as a DELETE of the rows
    of one municipality before they are written again, or a GRANT and a view after it.
    `{table}` stands for the table written, with its schema. The SQL runs in the same
    transaction as the write, so if it fails nothing is written.
  - The table gets new statistics (ANALYZE, or UPDATE STATISTICS on SQL Server) after the
    write, so the database plans the next query well; it can be turned off.
  - Under *Table* the form shows the names the table and the columns get in the database,
    such as Towns 2026 → towns_2026, and warns of names over 63 characters, which
    PostgreSQL would cut.
  - Input from a database can read **only within** a rectangle, chosen on the map as for a
    download, so that the database sends only the features there.
  - A password written in the model is warned of in the form and by `og check`; a connection
    from the settings, or $(password), keeps it out of the file.

## 0.95.1

- *Filter point cloud* lists the classes of the points that came in at the latest run, with
  how many of each, to tick, and can give each class ticked a port of its own, such as Ground
  and Building, with the rest on Other.
- Point clouds are drawn in 3D in their own colours, as an E57 or a LAS file with colours
  has them, and by class, height or intensity when chosen beside *heights ×*. Points without
  colours of their own are coloured by height, as before.
- *Draw map* draws for print: a width in mm and pixels to the inch, such as 180 mm at 300.
  The map gets as many pixels as that takes, lines, points and labels keep the size they have
  on the screen, measured on paper, and Output writes the resolution into the file by itself.
  *Pixels to the inch* in Output only says how large a picture prints, which its help now says.
- Choosing the rectangle of a download on the map: Sweden is no longer covered by a blue
  area when no rectangle is set; two small points at its corners frame the map instead, and a
  rectangle that is set is drawn as its outline.
- One Enter takes the rectangle drawn on the map. The first went to the canvas before.
- Once the rectangle is taken, the map stays with it drawn, while the download is selected;
  before, the map went blank. This holds for both OpenStreetMap and Overture Maps download.

## 0.95

Web maps, 3D clipping and large data

- **Web map** is a new format of Output: a folder with index.html, drawn with Leaflet or
  MapLibre GL, to open in a browser or put on a web server. The layers look as they do in
  *Draw map*, with classes of colour, sizes after a number and labels; a legend turns them on
  and off, a click on a feature shows its attributes, and the map starts zoomed to the data
  over a background map of your choice. The features go beside the page in WGS 84, as GeoJSON
  that also opens from the disk, or with MapLibre as PMTiles for large layers. A background
  map that needs a password or a key is left out, so that it is not written into the page.
- **Clip cuts TINs, surfaces and 3D models** (issue #38): each triangle the boundary crosses
  is cut in its own plane, with its heights, normals and texture coordinates, and walls are
  cut by upright planes along the boundary. Areas and lines with heights keep them too: a new
  corner gets its height from the edge or the plane it lies on. Clipping against a long
  boundary is several times faster, for flat features as well.
- **E57**, as laser scanners on the ground give them, is read as a point cloud: every scan
  placed by its pose, with colours and intensity.
- **Less memory for large vector data**: CSV is read with about a third less, GeoPackage and
  PostGIS are written without a copy of the table, CSV is written a part at a time, and
  `og run` lets go of what a step made once the steps after it have used it. 1 000 000 points
  joined to areas and written to GeoPackage took 1 112 MB and now take 675 MB.

The canvas

- Each node shows how long it took at the last run, and the one that took most of it stands
  out.
- The ports show what came out of them: a circle for features, a square for a raster or a
  picture, a triangle for a 3D model and a star for a point cloud.
- A line drawn with Ctrl and the right button cuts the connections it crosses.
- F connects the selected nodes from left to right.
- A node dragged with Alt held is lifted out of its connections, and what came in goes on to
  where it went.
- A node folds to its title with the arrow in its header, and stays folded in the file.

Output

- *GeoPackage version*: 1.2, 1.3 or 1.4 for a new file, for programs that read only older ones.
- *Pixels to the inch* for PNG, JPEG and GeoTIFF, kept in the file for printing; *JPEG quality*;
  and how a GeoTIFF is packed: Deflate, LZW, JPEG or not at all.

## 0.94.1

- The scroll bars of the canvas stop at the edge of the model. Before, dragging one went on
  past it, as far as it was dragged.
- KML and KMZ keep every attribute, in the data of each placemark: GDAL's driver, which
  wrote them in 0.94, put them in the wrong places by their order and lost all but the name.
  They are now written by Ographis, and a KMZ is laid out so that QGIS finds its attributes too.
- *Origin* of Output applies to OBJ as well as glTF (issue #37): `none`, or `0, 0, 0`, writes
  the coordinates as they are, without moving the model; a point of your own writes it around
  that; empty, as before, near its middle. A glTF that reaches far from its origin, such as in
  SWEREF 99 TM without one, gets a warning, since glTF keeps coordinates to about seven digits.

## 0.94

Heights, sea and formats

- **Change height system**: heights above the ellipsoid, as GNSS and many point clouds give
  them, to RH 2000 and back, or between NN2000, N2000, DVR90, DHHN2016, EGM96, EGM2008, NAVD88
  and others, with the grid of the geoid. For the heights of coordinates, point clouds, grids
  and 3D models. The grids for Sweden, Norway and EGM96 come along (about 5 MB, in
  `data/proj-grids`); others are fetched from cdn.proj.org when allowed. Without the grid it
  says so, rather than leave the heights as they were. `og doctor` checks it.
- **Nautical charts in S-57** (.000, with updates applied) are read with every object class
  named to be read, and **BAG and S-102** with depth and uncertainty as two named bands. A
  GeoTIFF of several bands read as a grid keeps them all, with their names.
- **KML, KMZ, GML 3.2 and GPX** are written. KML and GPX in WGS 84 degrees; GPX with points as
  waypoints, lines as tracks, heights as ele and the other attributes in extensions.

New tools

- *Parse coordinates*: points from coordinates written as text, in degrees, minutes and
  seconds, degrees and minutes, decimal degrees or metres, with or without N and E.
- *Profile along line*: the height of a surface along lines, as points for a chart and as 3D
  lines with their length over the ground, climb and descent.
- *Volume between surfaces*: cut and fill between a surface and a reference or a level, per
  area, and the difference as a raster.

Changed

- **Input reads the files a stream names** when a stream is connected to its new port Paths,
  such as the answers HTTP request keeps as files. This did *Read files named in an
  attribute*, which is gone from the list; models that have it open with an Input in its
  place.
- *Check topology* takes a boundary, such as the municipality the areas should fill: then
  gaps that open to the outside are found too, and what reaches beyond it comes out on Beyond.
- **DWG**: the round faces of 3D solids (cylinders, cones, spheres and tori), regions and
  surfaces are read as a 3D model too. What a drawing has that is not read, such as pictures
  and references to other drawings, is said in the log.
- *Encoding* of Input also applies to DXF, with more encodings to choose (Windows-1250, -1251
  and -1257, ISO-8859-15). Text with characters that could not be read, shown as �, is said in
  the log, with whether another encoding may help. In the drawing of issue #34 they were lost
  already in the file.
- *Manage attributes*: several attributes can be ticked and kept, removed or given a type at
  once.
- *Concatenate attributes* takes fixed texts in single quotes beside the attributes: `'0', kod`.
- *Report*: the tables can have one of a few colours, and in the web page a click on a column
  heading sorts by it.
- *STAC search* sends the time as full timestamps, which Earth Search insists on:
  2025-06-01/2025-08-31 was refused with *datetime value is invalid*. A month or a year, such
  as 2025-06, is understood as the whole of it.
- *Read satellite bands* picks the pictures spread over the whole time, the least cloudy in each
  part, when there are more than *At most pictures*. Before, it took the first by time, and
  with the latest first from the catalogue a summer could be only August. Paths in a catalogue
  of your own are found beside the model, and when no picture can be read, the error says why.
  The example `sentinel_ndvi.ographis` asks for up to 100 items.
- With a series of rasters, the map shows the picture of the row picked in the table.

Fixed

- The settings window keeps its size whichever tab is chosen, also with a connection in a
  form wider than the others.
- A node that is removed takes what it read with it: a new Input given the same id showed the
  data of the old one on the map.
- The wheel zooms around the pointer in the 3D view too, as on the map.
- `build.cmd` removes the files an earlier version had when a new one is unpacked over it, and
  stops with a clear message if a file has become a folder: unpacking 0.93 over 0.92 left
  `nodes\output.rs` beside the new `nodes\output\`, and the build stopped with errors that did
  not say why.

Tests and documents

- **Performance tests**: four cases of made-up data, a million points joined to squares,
  200 000 areas buffered, the slope of 16 million heights and 5 million points made a terrain
  model, run in a release build with their time and peak memory. See docs/PERFORMANCE.md.
- What the computer needs is written down in the README and docs/GUIDE.md.

## 0.93

Large data

- **Point clouds are kept as columns**, about 30 bytes a point instead of some 1 000, and
  every point is read: the limit of two million is gone. A tile of 4 million points, of
  which 0.92 read half in over 2 GB, now takes about 120 MB, and a whole run with it some 700 MB. Height above ground, Filter
  point cloud, Thin point cloud, Point cloud to raster, Classify ground points, Building
  heights, LoD2 buildings and Reproject work on the columns; other tools get the points as
  features, with a warning when they are many. Clouds put together, such as the tiles of a
  folder, become one cloud. The map shows every n-th point, up to half a million.
- The log says how much memory a node keeps when it is over half a gigabyte.

Remote sensing

- **Read satellite bands**: the bands of the pictures that STAC search found, read onto one
  grid over the area, a picture for each time, with the names of the bands; only the part of
  each file that covers the area is fetched.
- **Mask clouds** by the scene classes of Sentinel-2 or QA_PIXEL of Landsat.
- **Spectral index**: NDVI, NDWI, NDMI, NDBI, NBR, EVI, SAVI or an expression of your own.
- **Composite over time**: the median, mean, highest, lowest or greenest, for the whole time
  or each month, season or year, with how many clear values each cell had.
- A series of pictures is written as a GeoTIFF for each time, and bands keep their names.

Vector tools

- **Check topology** (overlaps and gaps between areas) and **Eliminate slivers**.
- **Merge lines**, **Points along lines** and **Offset lines**.
- **Locate along lines** and **Place along lines**: linear referencing, as roads in NVDB.
- **Pivot** and **Unpivot**: tables from long to wide and back.

Fixed and changed

- DWG and DXF: **meshes, polyface meshes, 3D faces and the flat faces of 3D solids** are read
  as a 3D model, which was asked for in issue #34. Curved faces of solids are not yet.
- The settings window no longer moves when another tab is chosen, *General* is the first tab,
  and the background map the map under the canvas starts with can be chosen there.
- *Stylize picture*: the style that was named after a home computer of the 1980s is now *8 bit
  retro style*. Models that use it are unchanged.
- *Report* and *Slides* take the comment of a tool as its heading when it has no name.
- The example models keep the names of their tools, with what each does in its comment. New
  examples: `vector_tools.ographis` and `apis/sentinel_ndvi.ographis`. The interface tests use their own copies of the models they open (see docs/TESTING.md).

## 0.92

Maps

- **Draw map on a background**: a colour of one's own, a **picture** (PNG or JPG, placed by
  its world file or covering the map), or a **background map** of tiles such as
  OpenStreetMap, CARTO Positron, Voyager and Dark Matter, or one's own from the settings. The
  tiles are kept for a month, can be made paler so the layers stand out, and the map says
  who made them in a corner.
- **OpenStreetMap and Overture download** give each kind on a port of its own, such as
  *buildings* and *roads*, with only the attributes that kind has, and all of it on *Output*
  as before. *Choose on the map* draws the rectangle to fetch within on the map.

Formats

- **QGIS project** as a format of Output (*QGIS project with its layers*): the layers, in their
  order and on or off, with the look they have in the form — colours, widths, classes of a
  number or a colour for each text, sizes after a number and labels — the features in a
  GeoPackage beside the project and pictures as GeoTIFF, and a background map if asked.
- **3D Tiles 1.1** are written: a folder with tileset.json and glTF tiles, placed on the globe
  for Cesium, deck.gl and the 3D views of QGIS and ArcGIS, with a height to add for the
  geoid.
- **CityGML 2.0** is written: buildings from Extrude in LoD1, or LoD2 with ground, walls and
  roofs, with their attributes.
- **Cloud Optimized GeoTIFF** is written, for pictures and grids.
- **GTFS** timetables are read, from a zip or a folder: stops, routes, trips as lines,
  shapes, stop times and calendars.
- **NetCDF and Zarr** data cubes are read, such as climate and weather data: each variable a
  layer, the steps of time as attributes named after their dates (`time_2026_07_01`), or one
  step as a grid or a picture by its number or its date.

Tools

- **Report**: a web page or a PDF of A4 pages with a title, a text of one's own first and
  last, and a section for each stream connected: maps, charts and 3D scenes as pictures, the
  rest as tables.
- **Filter by value**: tick values in the list and remove them all at once, or keep only
  those.

Fixed

- DWG: arcs in the hatches of some drawings, such as the old centre of Krasnoyarsk, were
  drawn as large circles across the drawing. The layer names of drawings in Cyrillic and
  other code pages came out garbled.
- A time of day in a file, as in GTFS, could not be read.

## 0.91.1

- **Geometry from text** reads HERE's flexible polyline, as a line or an area, and JSON
  lists of points with latitude and longitude, as TomTom gives routes and reachable ranges.
- An encoded polyline that began with `{` was taken for JSON and failed, as many routes of
  OpenTripPlanner around Göteborg do. Now the kind chosen is always used.
- Web addresses with å, ä, ö, spaces or brackets in them, such as `range[type]` of HERE,
  are sent %-coded, as servers expect.
- New examples in `examples/apis`: `here_examples.ographis`, `tomtom_routing.ographis` and
  `otp_to_drottningtorget.ographis`, with a hundred made-up start points around Göteborg.

## 0.91

For Blender and 3D

- **LoD2 buildings from points**: buildings with roofs fitted to the point cloud (flat, shed,
  gable or hipped) and walls up to their edge, with how well the roof fits.
- **Terrain to 3D model**: the heights of a raster as a surface with an orthophoto or a map
  draped over it, and a block under it if asked.
- **glTF for Blender**, as settings of Output: the objects named and grouped by attributes,
  materials named by an attribute, where the model lies kept for BlenderGIS, and a sun and a
  camera. Lines and points without a 3D model are written as glTF lines and points.

Networks

- **Build network**: ends joined, lines split where they cross on the same level, doubles
  taken away, with the loose ends and the parts not joined on *Problems*.
- **Service areas** within minutes or metres, and **Allocate to nearest**: the catchment of
  each facility along the roads.

Formats

- **PMTiles are written**: vector tiles in one file, for maps on a web server without a tile
  server.
- **GeoParquet within a rectangle** reads only the row groups that reach into it, also from
  any web address, fetching only those parts.
- **GPX** (tracks, routes, waypoints) and **photos** as points where they were taken, from
  their Exif.
- **Overture Maps and OpenStreetMap download** take several kinds at once, ticked in a list,
  and only what reaches into the area: features whose box only reaches in are left out, and
  large ones, such as land cover along a mountain range, are cut at its edge.
- **DWG and DXF keep their colours** on the map under the canvas, and Draw map can draw in
  them. Before, everything was drawn in the colour of the layer.
- **PostGIS**: *Empty it and fill it again* keeps the table with its indexes, rights and
  views, in one transaction; and very large writes can be committed in parts.

Tools

- **Create raster**, **Focal statistics** and **Cost distance**.
- **Thin point cloud**: a point in each cube, or none closer than a distance, per class.
- **Buffer** on one side of a line, and with flat ends. **Remove holes**, all or those smaller
  than an area.
- **Draw chart** draws **line charts** too, over numbers or dates.
- **Stylize picture**: as on a Commodore 64, or as LEGO plates with the list of plates.

Running

- Model → **Schedule…** sets up runs in the Task Scheduler of Windows.
- A **lineage** of each run, beside the history: what was read and written, with sizes,
  times and fingerprints, and which inputs each output came from.
- A **notice when a long run is done**, if asked for in the settings.

Working in the program

- The canvas by the **keyboard**: Tab between nodes, the arrows to move them, Enter to the
  form, Ctrl+L to connect, **Ctrl+F to find a node**.
- **A map of the model** in the corner of the canvas.
- **Values suggested** in expressions after `=` and a quote.
- Screen readers are told what each node is and what it is connected to; errors and
  warnings have a sign as well as a colour; Ctrl and + or − make everything larger, and stay
  so; and *Reduce motion* in the settings.

## 0.90

Rasters on maps

- **Draw map draws rasters**: a picture as it is, and a grid of values by a colour ramp, with a
  colour of one's own for each value (such as green for seen and nothing for not seen), or as
  grey relief; with an opacity, and in the legend. Before, a raster was drawn as its outline.
- The map under the canvas shows grids in colours: classes a colour each, other values by a
  ramp over relief, rather than all in grey.

For someone new

- **A start screen** with the latest models and examples to open with a click.
- **Measure** above the map, beside Zoom to data.
- Help → **Check for updates** and **Report a problem…**, which writes a report with the
  version and the latest errors, to send as an issue on GitHub.

Rasters and terrain

- **Interpolate points to raster**: TIN, natural neighbours, inverse distance or the nearest.
- **Catchments and streams**: catchments above outlets or of all that drains off the terrain,
  streams with their Strahler order, and the flow as a raster.
- **Resample raster** and **Fill empty cells**. *Reproject* can give a raster a cell size.

Point clouds

- **Classify ground points** (SMRF) for clouds without classes, as from a drone.
- **Building heights from points**: the height of each building, and the shape, slope and ridge
  direction of its roof.
- A made-up drone point cloud and `point_cloud.ographis` among the examples.

Formats and data

- **Overture Maps download**: buildings, places, addresses, roads, land use, water and
  borders, only within a rectangle, fetching only the parts of the files that hold it.
- **DWG drawings** are read, made DXF by acadrust and read as DXF is.
- **GeoParquet is written**, as GeoParquet 1.1 with Zstandard and a box column for each row.

## 0.89

Rasters

- **Values from raster** gives each feature the value where it lies: the height at each
  address, the land cover under each tree.
- **Zonal statistics** counts the cells within each area: mean, min, max, sum, median,
  spread, the most common value, and the share or area of each class.
- **Slope and aspect**: slope in degrees or percent, aspect, position against the
  surroundings (TPI) and roughness.
- **Clip raster** keeps the cells inside or outside areas. (Reproject already warps rasters.)
- **Raster to areas** and **Features to raster** go between rasters and vectors.
- **Reclassify raster** by ranges.
- **Distance raster**: the exact distance to the nearest feature.
- **Visible area** (viewshed) from one or many places, with the eye and what is seen at
  heights above the ground and the curve of the Earth.

Point clouds

- **Point cloud to raster**: surface and terrain models, mean, count and density, with holes
  filled if asked.
- **Height above ground**, from a terrain model or the ground points of the cloud.
- **Filter point cloud** by class, return, height and area.
- **LAS and LAZ are written**, as LAS 1.4 with classes, intensity, returns, colours and the
  coordinate system.

Also

- The dots on a connection into the node at work now move with the data, from the output to
  the input.
- A new example, `raster_tools.ographis`.

## 0.88

For AI assistants

- `og nodes --json` gives every node type with its ports and settings, their keys, kinds,
  choices and defaults, and the expression functions, as JSON; it is also in
  `docs/nodes.json`. `og schema` gives a JSON Schema of the model format
  (`docs/model.schema.json`).
- **`og check`** checks a model, or a folder of models, without running it: unknown node
  types (with the nearest names), ports and settings, choices, expressions, variables that
  are not defined and inputs left open. It says what would be right, and exits with 1 on
  errors.
- `AGENTS.md` tells an assistant how to write a model, with examples to start from.

On the canvas

- **Quick add**: a double click on empty canvas, or `/`, opens a box where a tool is added by
  writing a few letters of its name. A connection let go on empty canvas opens the same box,
  with only the tools that fit.
- **Align and spread out** selected nodes (Edit → Align, or the menu of a node).
- **Scrollbars** at the right and bottom edges of the canvas.
- Dots move along the connections of the node at work while a model runs.
- **A description of the model** (Model → Description…), shown on the canvas and in the
  picture of the model.
- **Copy the model as a picture** (Ctrl+Shift+C).
- **Trial run** (Ctrl+Shift+F5, and `og run --sample N`): every input reads only its first
  features, 1000 unless Settings → General says otherwise.
- **Suggestions in expressions**: attributes and functions that begin with the word being
  written, taken with Tab or Enter. They can be turned off in Settings → General.

Data and map

- **Filter** above the table, by a word or an expression; the map and the statistics follow.
- **Background maps of your own**: XYZ tiles, WMS and WMTS, also with a user and password or
  a key, set up in Settings → Background maps and chosen above the map.
- **Labels** on the map from an attribute.
- Right-click the map to **copy the coordinates** of a point, or to **measure** a distance or
  an area, on the ellipsoid.
- Ctrl and a click picks several features in the 3D view.

New tool and formats

- **Create duplicate** (`Duplicator`) makes copies of each feature, a number of them or as
  many as an expression says, numbered.
- **Vector tiles**: .mbtiles, .pmtiles (also on the web), a folder of tiles and
  `{z}/{x}/{y}.pbf` addresses on the web, at a zoom level, with features cut by the tiles put
  together again. Not yet the MapLibre Tile format (MLT).
- A .zip with several data files, also on the web, reads the first and lists the others in
  the log; *File in the zip* chooses another.

## 0.87.1

- **Explode JSON list** no longer copies the whole answer it explodes into every element.
  With every stop of an OpenTripPlanner, megabytes times thousands of stops, that took all
  the memory there was, and the system stopped the program without a word: the example for
  OpenTripPlanner did so. *Explode lists in step* and *JSON-stat to table* had the same
  fault. The example now runs in 0.5 GB with 15 000 stops.
- A run in the program writes its log beside the model as it goes, in `<model>.runs\logs`,
  as runs from the command line do, so that it is there also when the program stops.
- The statistics of a column of long texts show the beginning of the smallest and largest.

## 0.87 — the first public preview

New tools

- **OpenStreetMap download** fetches buildings, roads, water, land use, places, railways or a
  filter of your own from an Overpass server, within a rectangle or what comes to *Extent*.
  A rectangle larger than allowed (25 km² by default) is made smaller, with a warning.
- **Extract bounds** gives xmin, ymin, xmax and ymax (and zmin, zmax) of each geometry.
- **First and last point** makes points where lines begin and end.
- **Reproject coordinate attributes** reprojects an x and a y kept in attributes.
- **Random number** with the decimals you choose, or whole numbers.

Databases and passwords

- **SQL Server**: Input and Output read and write tables with geometry through ODBC, with a
  user or the login of Windows, a spatial index and a primary key. A connection's kind is
  chosen in the settings.
- **Passwords and API keys** are kept in the Windows Credential Manager. Those in the
  settings file are moved there the first time the settings are read.

Changed

- *Reverse lines* is now **Reverse geometry**, and turns the outlines of areas too, unless
  asked not to.
- *Extract coordinates* is now **Extract coordinates from point**.
- **Geometry to 2D** drops the heights and a 3D model the stream carries, so that the map
  and the 3D view show the data flat. It used to only state that the data was 2D.
- **Make diorama** takes a list of animals, such as `sheep 8, pigs 4, 2 horses, dinosaur 1`:
  sheep, pigs, cows, horses, rabbits, dogs, cats, bears, elephants, giraffes and dinosaurs,
  each where it belongs. The form says what *Heights* wants: a terrain model read as a grid
  of heights.
- **Render 3D scene**: a background colour given, such as `#57cfda`, is used without first
  choosing *colour* as the background, and colour settings get a colour swatch.
- **Draw chart** as interactive HTML is in English.
- **HTTP request** writes over `_response` and `_status` when they are there already, as when
  the answer of one request is asked again, instead of failing with two of the same name.
- Reading IFC tells in the log how many entities and elements there are, how long the
  parsing took, and each element that takes two seconds or more.

The window

- **Several rows** are picked with Ctrl and Shift in the table, and with Ctrl in the map;
  the map draws them all, and *Copy the picked rows* copies them for a spreadsheet.
- Dragging a node near the edge of the canvas **moves the canvas** along.
- A click on a building from IFC in the 2D map picks its row also where its parts overlap.
- A row with megabytes of text, such as the answer of an API, no longer takes the program
  down when clicked: the cell shows the first 300 characters and how many there are.
- A frame of the window slower than 0.7 s is told in the log, with what took the time.

Examples and documentation

- `examples/apis/otp_routes_and_departures.ographis`: OpenTripPlanner 2.4 — stops, a
  planned trip with its legs as lines, the departures of a stop, and a count of the
  departures from one stop that reach another between two times.
- A short README; the details are in `docs/` (GUIDE, TOOLS, EXAMPLES, DESIGN, TESTING) and
  this file.

## 0.86

Terraces from a terrain model in Make diorama; Raise points (lollipops); joins inner, left
and full with the first or all matches; Geometry to text; duplicates by geometry; charts as
interactive HTML; Slides to PowerPoint and Impress; the model as a picture or PDF
(`og picture`); `og formats` and `docs/FORMATS.html`.

## 0.85

Make diorama: a round board, clouds, trees, houses, sheep and boats, moods of light, a
background colour and a title. 0.85.1 added the lists of values for trees, houses and sheep.

## 0.84

Make diorama, Round shapes, Filter 2D/3D, TIN to raster, Create features; Render 3D scene
with a parallel projection and without a floor.

## 0.83

3D models follow their features through filters.

## 0.82 and earlier

The versions before this file was kept. Ographis was called GeoBobbo up to 0.74.
