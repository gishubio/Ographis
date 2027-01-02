# Examples and web APIs

The example models in `examples/`, the data they use, and the web services they talk to.

## Example data

`examples/municipalities.csv` holds the municipality codes of Västra Götaland county from
Statistics Sweden. The rest is made up in its shape: the positions and populations of the
towns are approximate, the subregions are schematic, the routes are straight lines
between towns, the bus stops in `examples/stops` are invented, and so are the heights in
`examples/heights.tif`. The timetables of the town of Lindvik in `examples/gtfs` are made up too, as is the town. The small town in `examples/analysis` is made up from start to end:
streets, people in squares, districts, health centres, a walk with a GPS and wind.

| Model | Shows |
| --- | --- |
| `buildtest.ographis` | The smallest useful model: read, reproject, write |
| `skaraborg.ographis` | Clip, test, join, calculate, measure, and write to three formats |
| `globe.ographis` | The world as a globe seen from above Europe: the land of Natural Earth with the far side cut away along the horizon, the lines of longitude and latitude every 15 degrees, a shade towards the edge, and the great circles from Gothenburg to New York, Tokyo and Cape Town (`world_land.geojson`, `world_routes.geojson`, `world_cities.csv`) |
| `many_files.ographis` | Six monthly files of made-up cycle counts read as one by the pattern `counts/2026-*.csv`, each count with the month it came from taken from the file name, while a draft that does not match is left out; the months in a bar chart, a summary for each counter, and every count in a GeoPackage (`counts/`) |
| `changes.ographis` | Two versions of a list of hospitals compared by *Find changes*: what is new, what has changed and how, and what is gone, each as a layer of a GeoPackage |
| `overlay.ographis` | Join by location, count points in polygons, statistics per group, sort, buffer, dissolve and label points |
| `stops.ographis` | A folder of files read as one stream, the file name as an attribute, the text tools, a date stamp, Excel out, and groups, a comment and a note on the canvas |
| `lines.ographis` | Split attribute into one feature per line, Filter by value with an output per line, and styled sheets in Excel and LibreOffice |
| `grid.ographis` | A GeoTIFF read as squares, towns counted in each, and a styled Excel sheet |
| `village.ographis` | A made-up village in OpenStreetMap's format: areas, roads and places read from `village.osm.pbf`, the places checked and given coordinates, and all of it as a PDF with layers |
| `terrain.ographis` | A made-up terrain model with a table mountain, a river and a lake: shaded relief with haze written as GeoTIFF, and a 3D view from the south-west as PNG, both with the water from a GeoJSON drawn on them with Draw map, and contour lines every 10 m |
| `nearest_and_grid.ographis` | The nearest route for each town, the routes split where they cross, hexagons of 10 km with the number of towns in each, short names for the subregions with Map values, and a zone 5 km from the routes overlaid with the subregions |
| `thiessen.ographis` | The area nearest each town, cut by the subregions, numbered with Count, with the borders as lines and the extent of the subregions |
| `earthquakes.ographis` | The earthquakes of the last day from USGS on the countries of the world, sized by magnitude with the largest underneath, and a legend. Needs the internet |
| `sea_temperature.ographis` | The sea surface temperature of the latest day in the Mediterranean and the North Atlantic, from MUR of NASA JPL through NOAA's ERDDAP as NetCDF, from blue to red with isotherms; another sea by the latitudes and longitudes at the end of the address. Needs the internet |
| `life_expectancy.ographis` | Life expectancy at birth in each country, the latest year from the World Bank's API joined to Natural Earth's countries by ISO code, in seven classes of natural breaks on a map of the world in Equal Earth, edged by the meridians of 180° with a grid of degrees. Needs the internet |
| `aircraft_now.ographis` | The aircraft within 250 nautical miles of Gothenburg now, from adsb.lol (ODbL 1.0), each the aircraft icon turned the way it flies, coloured by its height and named by its flight, on the land of Natural Earth in SWEREF 99 TM. Needs the internet |
| `gtfs_departures.ographis` | The made-up timetables of the town of Lindvik in `examples/gtfs/lindvik`, written as GTFS, counted with *Departures from GTFS* for a Tuesday: the stretches between stations by how many minutes there are between the trips in the morning peak, in classes of our own (up to 5, 5 – 10 … over 30 min) and as wide as the trips, the departures of the stations gathered in hexagons of 1 km with *Gather in grid cells*, the departures from the central station hour by hour, and the stations as a table |
| `lynx_sweden.ographis` | Where lynx have been seen in Sweden, all the observations in GBIF fetched page by page, counted in hexagons of 30 km over Sweden. Needs the internet |
| `church.ographis` | The church of the made-up village as a photo of an autumn evening: raised by Make buildings from the attributes of OpenStreetMap with tall arched windows, in a churchyard of oaks, birches and pines (`church_trees.geojson`), under a sky with a low golden sun, upright walls as from an architect's camera, surfaces that show what they are made of, and two bounces of light. About ten minutes at quality 64 |
| `fires_now.ographis` | The fires of the last 24 hours from NASA FIRMS, and a dark map of where in the world they burn the most: squares of 200 km in Equal Earth with their fire power added up, the strongest square and 600 km around it, each fire as large as its power. Needs the internet, but no key |
| `tanaka.ographis` | Tanaka contours of the made-up terrain, in land colours as PNG and in grey as GeoTIFF |
| `contours_3d.ographis` | Contour lines of the made-up terrain at their heights, written with Z, and a View of them with the terrain. Click Look at both and tick 3D above the map |
| `house.ographis` | A house from an OBJ file with textures, and its neighbour, the same house as a glTF (.glb), placed on the made-up terrain, rendered in a light studio and on the terrain in the afternoon sun of the spring equinox, and the objects written with Z. An evening by the water on midsummer's day under a few clouds, and a sun study of the white houses at 9, 12 and 15 at the equinox, midsummer and midwinter |
| `extrude_tin.ographis` | Made-up building footprints (`blocks.geojson`) raised by their number of floors with Extrude onto the made-up terrain, a TIN of the terrain around them in 3D and in 2D with slope and aspect, the blocks on the TIN in the afternoon sun, the same at dusk with lit windows, street lamps from `lamps.geojson` and a shallow depth of field, the triangles as GeoPackage and the blocks as glTF |
| `vector_tools.ographis` | Overlaps and gaps between the subregions, the routes merged into a line each with a point every 5 km and moved 1 km to the side, and made-up populations by year turned wide with Pivot and long again with Unpivot |
| `profile_and_volume.ographis` | Four places written as text in different ways (`places_as_text.csv`) made into points, the fourth, in metres, to Failed; a walk between them with its profile over the example terrain every 20 m, as a chart and as a 3D line, and the earth above 100 m within 200 m of the walk, in cubic metres |
| `degrees_minutes_seconds.ographis` | Degrees, minutes and seconds turned into decimal degrees and back. Five lighthouses whose positions are written in five ways (`lighthouses_dms.csv`) read with `from_dms` into decimal degrees, and with Parse coordinates into points; the made-up places in Skövde, in SWEREF 99 TM, written as degrees, minutes and seconds with N, S, E and W by Extract coordinates from point, and by `to_dms` as one text and as degrees and decimal minutes with the letter first |
| `web_map.ographis` | The towns, routes and subregions as a web map, once with Leaflet and once with MapLibre GL: open `out/web_map/index.html` in a browser, click a town for its attributes and turn layers on and off in the legend |
| `share.ographis` | Ways to share what a model made: the made-up places in Skövde drawn on OpenStreetMap (made paler, with a legend; without the internet the map is drawn without it), a report as a web page with the map and a table of the places, a QGIS project with the places coloured by kind, sized by visitors and labelled, an SLD for GeoServer from a style saved in QGIS (`styles/places.qml`), and the made-up blocks raised with Extrude and written as 3D Tiles for Cesium and as CityGML in LoD2 |
| `labels.ographis` | Labels: the towns sized and placed first by population, the routes named along their lines, the subregions in capitals in their middle, and a legend. Made-up places in Skövde (`places.geojson`) with Maki icons from their kind, written in English as in OpenStreetMap or in Swedish, labelled, with a legend of the icons, as PNG and as an A3 PDF |
| `ifc.ographis` | A made-up house in IFC4 (`house/villa.ifc`, made by `tools/make_ifc_example.py`) with walls, openings, windows, a door, a floor slab and a gable roof, property sets and quantities, placed on the made-up terrain by its map conversion: its windows found with Test, its elements in a workbook, a picture in the afternoon sun and the model as glTF |
| `hospital.ographis` | A made-up hospital in IFC4 (`hospital/hospital.ifc`, made by `tools/make_hospital_ifc.py`): a ground floor with emergency, entrance and imaging, and four floors of wards on a grid of columns, with brick exterior walls, partitions, doors to the corridor, windows in openings, 162 rooms as spaces with their departments, a stair, two lifts, beds, floor slabs and a flat roof with a parapet and a plant room, property sets, quantities, materials and colours, placed in Göteborg by its map conversion: its elements sorted in a workbook, a picture in the sun, and a floor plan of level 1 drawn from the walls as seen from a metre above the floor, written to a GeoPackage, and to PostGIS when that node is turned on |
| `blender.ographis` | The made-up terrain as a 3D model with its shaded relief draped over it and a block under it, and the blocks raised on it, as glTF for Blender: named by their id, grouped and given materials by their floors, with a sun on a midsummer evening and a camera, both files around the same origin so that they fit together |
| `diorama.ographis` | Made-up islands off the coast (`islands.geojson`) with land cover named as in Lantmäteriet's and a made-up terrain model (`islands_heights.tif`) for the terraces, made into a diorama and rendered as a toy picture with parallel projection on a see-through background, as PNG, and as glTF for Blender |
| `diorama_vastra_gotaland.ographis` | Västra Götaland as a diorama in a thunderstorm: the land cover of Lantmäteriet's Topografi 250 cut to the county with *Filter by value* and *Clip*, made into four kinds of land and simplified, then made into terraces with forest, houses and sheep and rendered from above. Reads two GeoPackages of Lantmäteriet's open data from Geotorget (a free account) in the folder `lantmateriet`: `mark_sverige.gpkg` and `kommun-lan-rike_aktuell.gpkg` |
| `game_engine.ographis` | The same islands made ready for Unreal Engine: a heightmap of 16 bits in a size Unreal takes, a mask for each kind of land, and IMPORT.txt with the scale and place to set, in `out/game`. Change the engine to Unity or Godot |
| `buildings.ographis` | A made-up village drawn with the attributes of OpenStreetMap, made into buildings by *Make buildings*: houses with gable and hipped roofs in their colours, flats of brick, an office of glass, a church with its tower, a hall of sheet metal and a garage, on the made-up terrain. Rendered as a picture, and written as a walk-through in `out/walk_village` |
| `ar_on_the_table.ographis` | The made-up islands as a diorama, 40 cm across, as *AR on the table*: a folder with a page, the model as glTF and USDZ, a picture and a QR code, and marker.html, which puts them on a printed marker of 10 cm in any browser. Put `out/ar_islands` on GitHub Pages and open it on a phone or a tablet to put the islands on a table |
| `bivariate.ographis` | The made-up districts coloured by two attributes at once, the people and the share over 65, each in thirds: a bivariate map with its square of nine colours as the legend, in teal and pink and in red and blue |
| `walk.ographis` | The made-up terrain and the blocks raised on it as a walk-through in the browser: open `out/walk_blocks/index.html`, click and walk along the street among the blocks, fly with F, and move the sun of midsummer |
| `lollipops.ographis` | The towns raised by the square root of their population with Raise points, as lollipops on the subregions made a floor with Extrude, rendered with parallel projection on a background colour, and the sticks written with their heights to GeoPackage |
| `tiles.ographis` | Three copies of the house as a 3D Tiles tileset (`tiles/`, made by `tools/make_tiles_example.py`), with a name and a year for each, read and placed on the made-up terrain, rendered in the afternoon sun and listed in a workbook |
| `json.ographis` | Open data from Västra Götalandsregionen read as JSON from the web: the hospitals as points from xkoord (north) and ykoord (east) in SWEREF 99 TM, written to GeoPackage, and their addresses as JSON with Build JSON. Needs the internet |
| `chart.ographis` | Two bar charts as PNG and as interactive web pages: the 15 largest towns with two pointed out, and the area of the subregions in km² with a line at the mean; both as slides for PowerPoint after a first slide with a title |
| `statistics.ographis` | The towns in four natural classes by size, a histogram of their sizes and box plots of them in each subregion, a heat map of the inhabitants per km² within 25 km, each subregion's share of the inhabitants and its rank on a dashboard web page with the map and the bars linked, and the growth of three municipalities since 2024 as an index, a small chart for each |
| `map_series.ographis` | A page for each subregion of Västra Götaland in one PDF: centred on it, named by it, the rest paler, the towns as circles by population, nested in the legend, and the land as dots, one for every 10 km²; the same pages also as a GIF, one after another |
| `cartography.ographis` | Commuting between the towns of Västra Götaland (made-up numbers, `commuting.csv`) as flows as wide as their number with an arrow head where they go, on the subregions named in two lines with their area, at 1:1 300 000 on A4 landscape, with a title, an inset of Göteborg, the towns over 50 000 in bold, lines broken under the labels and a grid of degrees, as PNG and PDF |
| `map.ographis` | Draw map with three layers, areas, routes and towns, written as PNG, GeoTIFF and an A4 PDF with a title |
| `geometry_tools.ographis` | The routes cut by subregion with Intersect and their length per subregion, the routes that cross each subregion summarized by Join by location, the towns' subregion and a concave hull around the towns of each, a convex hull around all, and the segments of the routes |
| `point_cloud.ographis` | A made-up point cloud as from a drone, without classes, in `pointcloud/`: the ground found with *Classify ground points*, a terrain and a surface model, the points above 2 m with their height above the ground as LAZ, and the five buildings in `footprints.geojson` measured, with the shapes of their roofs (two gables, a flat roof, a shed and a hipped roof, which is told as other) |
| `splats.ographis` | The made-up drone points made Gaussian splats, flat along roofs, walls and ground, written as SPZ for a viewer of splats and seen in 3D, and the footprints written as OpenUSD with a layer for each shape of roof |
| `raster_tools.ographis` | The raster tools of 0.89 on the made-up terrain: the slope in three classes made into areas, the mean and largest slope by each lake, a raster of the distance to water, what can be seen from two lookouts in `lookouts.csv` (a tower with the eye at 25 m), and the height of the ground at each lookout |
| `rasters.ographis` | The made-up terrain made coarser with Resample raster, cells into one, the terrain less the coarse one with Raster calculator, written as GeoTIFF, and height classes with the most common class in squares of 320 m |
| `formats.ographis` | The formats new in 0.81, from `examples/formats` (made by `tools/make_format_examples.py`): a made-up CAD drawing (`plan.dxf`) with buildings, roads, texts and wells as blocks with ID and depth, the wells picked out with Test by their block and written as FlatGeobuf; the towns as GeoParquet into a workbook; the blocks as a CityJSON city model in LoD2 with gable roofs on the made-up terrain in the afternoon sun; and the same blocks as CityGML in LoD1 written as glTF; and the subregions as vector tiles, from a folder of tiles at zoom 7, put together and reprojected to SWEREF 99 TM (also as `subregions.pmtiles`) |
| `proximity.ographis` | Proximity to care in a made-up town (`analysis/`, made by `tools/make_analysis_example.py`): the streets as a network walked at 5 km/h, the areas within 10, 20 and 30 minutes of the two health centres, the minutes from each square of people to the nearest, the people moved to districts with *Reallocate areas* and the share within 20 minutes in each, three health centres chosen among eight places with *Choose locations*, and a map |
| `analysis.ographis` | The analysis tools of 0.96 on the made-up town: hot spots of people and Moran's I, a walk with a GPS made into tracks and stops with the point where the GPS jumped left out, where it lingered as clusters, the wind drawn as arrows, the hollows of the made-up terrain and the streets in them, and the terrain sorted into kinds of land with *Classify image* |
| `cost_distance.ographis` | Minutes on foot across the made-up terrain, without roads, from the two health centres: the slope as a cost by Tobler's hiking function, *Cost distance*, lines and bands of 15 minutes, and a map |
| `print_map.ographis` | The made-up town as a map for print in A3: relief lit from several directions, roads with an edge and names that bend along them, districts as dash and dot with their names spread out, a scale bar, a north arrow, coordinates in the edge and the source, as a PDF of shapes with coordinates and a layer for each layer, and a PNG |
| `relief_map.ographis` | The made-up terrain as a map of heights in colours with relief lit from several sides, contours every 10 m with the index contours every 50 m heavier and named, in a frame with an index of six squares across and the scale in figures, the register of the names and their squares as CSV, and the same map draped over the terrain in 3D with mist in the valleys |
| `weather_3d.ographis` | The made-up village (`village_names.geojson`, `village_trees.geojson`) in 3D in five kinds of weather and light: falling snow with snow on the roofs and bare trees, a winter night with northern lights, lit windows and street lamps, a thunderstorm with rain and wet streets, an autumn morning with mist, and as a drawing with lines along the edges, each with the names of three places floating over them |
| `jungfrau_aletsch.ographis` | A modern topographic map of the Bernese Alps around the Jungfrau and the Great Aletsch Glacier, on A2, from real data in `jungfrau/`: soft relief over heights in colours of its own from Copernicus DEM, contours every 100 m cut by the glaciers and the rock (blue on ice, grey on rock, brown elsewhere) with numbers that read uphill, slopes from 30° in four classes as on a map for ski touring, glaciers, rock and scree, forest, lakes, rivers, roads with edges, tunnels and bridges, railways, funiculars, cable cars, stations and the border of the cantons from OpenStreetMap. Peaks with their heights, names bending along lakes and glaciers, crevasses on the ice, a height profile from Interlaken up the Jungfrau railway and down the glacier, an overview map with Switzerland standing out, an inset of the valley of Lauterbrunnen, notes, a legend under the map, a scale in figures and a frame with the Swiss coordinates; also as a PDF in printer's inks with bleed and crop marks. The data is made by `tools/make_jungfrau.py`; heights © DLR e.V., © Airbus DS (Copernicus), map data © OpenStreetMap contributors (ODbL) |
| `britain_bedrock.ographis` | The rocks of Great Britain, Northern Ireland and the Isle of Man, in `britain/`, for print on A1, from the bedrock of BGS Geology 625k: each area by the age of its rock in the colours of the International Commission on Stratigraphy, from the Lewisian gneiss of 3 000 million years to the Neogene, with the intrusions by their rock; lavas, granites and limestones in their patterns; dykes; faults, and thrusts with their teeth; soft relief from Copernicus GLO-90; a legend that is a time scale, the eras over their periods; notes on the Moine Thrust, the Great Glen Fault, Siccar Point, the Whin Sill, the Coal Measures, the Jurassic Coast and the Chalk; and a section from Lewis to Kent whose ground is coloured by the rocks it crosses. The letters are Source Sans 3 (`fonts/`, SIL Open Font License). The data is made by `tools/make_britain.py`; contains British Geological Survey materials © UKRI 2026 |
| `britain_bedrock_live.ographis` | The same map as `britain_bedrock.ographis` with no data of its own, read from the web in every run and kept after the first: the bedrock, dykes and faults from the OGC API of the British Geological Survey, the unit of each area worked out from its ages and rock by an expression, made one where it touches and simplified without gaps; the heights from a tile of Copernicus GLO-90 on Amazon S3 for each square degree with land, read where they are at about 500 m, put together and the sea set to 0; the land around and the towns from Natural Earth. The first run takes some minutes. Contains British Geological Survey materials © UKRI 2026 |
| `bruges.ographis` | A detailed map of the old town of Bruges within its ring of canals, from OpenStreetMap, in `bruges/`, for print on A1: every building standing up by its height with its shadow, the towers of the Belfort and the churches above the roofs, churches and landmarks in brick red and named beside them with a thin line, gardens behind the houses, parks, woods and the trees one by one, the canals with their names and fine lines along the quays, streets and squares with theirs, each name once, bridges, the quarters in spaced small capitals, and the town around paler with a shadow falling out from the old town. A cartouche, a compass rose in a corner, an inset of the Markt and the Burg, a legend under the map, squares A to F with an index of the streets and squares printed beside the map and written as CSV. The letters are EB Garamond (`fonts/`, SIL Open Font License). The data is made by `tools/make_brugge.py`; map data © OpenStreetMap contributors (ODbL) |
| `bruges_live.ographis` | The same map as `bruges.ographis` with no data of its own, read in every run from the latest release of Overture Maps, all of it from OpenStreetMap: the old town and its quarters, the buildings with the landmarks and churches found by their names and kinds and a height for each by an expression, the towers taller than their buildings standing on their own, the water, the canals and streets joined piece by piece for their names, parks, gardens, trees, hedges, bridges and railways, all cut to the old town and 120 m around it. The first run takes some minutes; as Overture Maps changes, so does the map a little. Map data © OpenStreetMap contributors (ODbL) |
| `gothenburg.ographis` | A detailed map of Göteborg inom Vallgraven, the old town within its moat, in the manner of `bruges.ographis`, read in every run from the latest release of Overture Maps, all of it from OpenStreetMap: the old town as the part of the town Inom Vallgraven without the river and the moat, every building standing up by its height with its shadow, the landmarks and churches in green copper and named, the ships of the maritime museum in the harbour, the river, the moat and the canals with their names along them and fine lines along the quays, streets with their names, the tram lines, squares, parks and the trees one by one, and the parts of the town around it paler and named. A compass rose, an inset of Gustaf Adolfs torg, squares A to F and an index of the streets and squares; a PDF for A2. The first run takes a minute or so. Map data © OpenStreetMap contributors (ODbL) |
| `isle_of_valda.ographis` | An old map of a made-up island, `valda/`: parchment, the coast with waterlines, the fells as hills seen from the side with hachures in rows on the slopes below, over a soft relief with their heights, forests, woods and marsh in their old symbols, rivers found from the heights by *Catchments and streams*, widening downstream and named after their mouths, roads from the city to each town the way of least cost by *Cost distance*, towns with a castle or a church named in the legend, compass roses with their rhumb lines over the sea, names of the seas and the fells bending along curves, a legend called Explanation, a cartouche with a double edge and a frame with dark and light fields and degrees and minutes. The letters are IM FELL English (`fonts/`, SIL Open Font License). The data is made by `tools/make_valda.py` |
| `lofoten.ographis` | Lofoten in 2D and 3D: Moskenesøya, where peaks over a thousand metres rise straight from the sea, read in every run from the web. The heights of the land from Kartverket's national terrain model in cells of 10 m (a WCS) and the depths of the sea from EMODnet Bathymetry made one grid, coloured from the deep of Vestfjorden to the highest peaks, with soft relief over both, rock walls steeper than 38°, contours on land and under the sea, bare rock, birch woods, scrub and marsh, lakes and streams, roads with their tunnels, trails, ferries, villages, buildings, the named peaks with their heights and the fjords and bays along their lines from Overture Maps. A section from the open sea over Hermannsdalstinden to Vestfjorden, a map of where it is, a note on Moskstraumen, for print on A2; and Reine and the peaks around Reinefjorden in 3D in a low evening sun, the camera looking at Reine. The first run takes some minutes. Heights © Kartverket (CC BY 4.0), depths © EMODnet Bathymetry Consortium, map data © OpenStreetMap contributors (ODbL), land cover ESA WorldCover, Natural Earth |
| `made_up_island.ographis` | An island made up from noise by *Make up terrain*, 30 by 20 km with tops up to 700 m: its heights in colours and the depths of the sea in blues, hachures in rows on its slopes and the coast where the heights are 0. Another seed gives another island |
| `sea_chart.ographis` | The made-up islands as a sea chart of old, in the old topographic style: a sandy land with waterlines out into the sea, contours with every 20 m heavier and named, soundings in fathoms in a honeycomb that grow deeper away from the land, a compass star, the scale in figures and a frame with an index of squares, as PNG and PDF, and the register of the index as CSV |
| `ships.ographis` | Made-up ships in the made-up archipelago, as their AIS comes from a receiver (`made_up_ships.nmea`, made up): collected from the file, saved to a GeoPackage, and played on a chart as arrows by kind with three minutes of their way behind them, and in 3D as ships as long and wide as AIS says among the isles, as MP4 and GIF. The same model collects live AIS with the source set to aisstream.io or a receiver over TCP |
| `retro_computer_map.ographis` | The made-up terrain as on a home computer of the 1980s: coarse pixels of 100 m, ten bands of height in the colours of a 16-colour palette, on a blue screen with a start-up text as the title |
| `village_through_the_year.ographis` | The made-up village in 3D five times, in spring with blossom, on a midsummer evening, on a misty autumn morning, in falling snow and on a winter night under the northern lights, as a slide deck with a slide for each and as PNG |
| `toy_island_night.ographis` | The made-up islands as a toy diorama on a winter night, with snow, lit windows, northern lights and stars, and the kinds of land named over them |
| `finer_cartography.ographis` | Lit contours (Tanaka) over heights in colours; the valley of a made-up river in Swiss relief with hachures, the rivers widening downstream and named with spaced letters, the roads with the signs of their numbers, a bridge, a tunnel and one-way streets, also as a PDF in inks with black printed over the colours; where the old live, the colour by their share and the faintness by how many live there (value by alpha), also as the green-blind see it; and a Dorling cartogram and a tile map of the districts (`made_up_rivers.geojson`, `made_up_roads.geojson`, `made_up_districts.geojson`) |
| `inner_sea_floor.ographis` | The floor of a made-up inland sea in the manner of a bathymetric poster: the depths in blues from pale turquoise to deep navy with relief and the land as paper, the depths as a band of colours in the legend, seamounts and the deepest point with a line of description under each name, the basins in italics and the lands in spaced small capitals, a profile along a dashed line from A to B with the places on it, and a band along the bottom with the sources (`made_up_sea_floor.tif` and the `made_up_sea_*.geojson` files) |
| `clip_by_grid.ographis` | Cuts 3D blocks by the squares of a grid, each square on its own: a block across a line between squares is cut in two and closed with a wall, and each piece gets the number, row and column of its square. The pieces are written to a glTF file for each square and drawn from above in a colour for each row (`blocks.geojson`) |
| `sea_floor_styles.ographis` | The same made-up sea in five manners of bathymetric maps: depths in steps as layers of paper with soft shadows; land and sea in a colour each with strong relief; an atlas map with flat blue steps, cream land and the names of lands and waters; the sea alone in blues over a land of grey relief, with a white coast and a frame of coordinates; and heights and depths in colours with relief (`made_up_sea_floor.tif`, `made_up_sea_waters.geojson` and `made_up_sea_lands.geojson`) |
| `sea_floor_in_3d.ographis` | Two views of a made-up sea floor from the side: a seamount with a crater on its top in the colours of a sonar survey, violet in the deep to red on the top, and a rough sea floor in flat steps of 150 m, as layers cut from card, on a block that casts a soft shadow on a dark blue ground (`made_up_seamount.tif` and `made_up_sea_hills.tif`) |
| `even_finer_cartography.ographis` | An archipelago in depths of blue and heights in green and brown, the names of the islands along their coasts in small caps, a height profile of a trail, a globe in the corner and a frame along the degrees; a valley in texture shading with contour numbers reading uphill, on the sheets of a 10 km grid; districts drawn by hand with the lines of county borders; a village with its houses moved off the road and joined into blocks, on a UTM grid with MGRS names; and the islands as four PDF sheets to put together and as one folded page (`made_up_archipelago.tif`, `made_up_isles.geojson`, `made_up_trail.geojson`, `made_up_houses.geojson`) |
| `finishing_touches.ographis` | Cliffs along the steepest slopes of the made-up terrain and the heights of its twelve most marked tops, checked before print; depths over the sea floor written as on a sea chart, the shallowest in each square rounded down; the districts with their names along every border they share, their shapes simplified to the scale; and long names that make way, on two lines, smaller and shortened, with those left out named in the log (`terrain.tif`, `made_up_sea_floor.tif`, `made_up_districts.geojson`) |
| `winter_village.ographis` | The made-up village in 3D: a frosty morning with rime, icicles, a frozen pond and smoke; sunrise in the mist with rays of sun; an advent evening with candles and stars in the windows, light cones under the lamps and the trails of cars; fireworks on New Year's Eve; a rainbow with the shadows of clouds; an autumn gale; a tilt-shift model village; and a December day from sunrise to sunset as a sheet and a GIF (`village_road.geojson`, `village_pond.geojson`). Each picture takes a while: draft quality is quicker while trying |
| `minecraft_world.ographis` | The made-up village as a world for Minecraft Java Edition, a block for every metre: the terrain model, forest with trees, the roads as wide as their kind and the houses with walls, windows and roofs as high as their floors, and the world seen from above as a picture. Copy `out/minecraft/Made-up village` to `%APPDATA%\.minecraft\saves` to play it. |
| `village_over_time.ographis` | The made-up village grows from 1890 to 2020 with Show over time: each house comes in the year it was built, made up from its id, and every eleventh is pulled down forty years on. On a map of the village and its roads a frame a year, where each fades in over four years, as a GIF and an MP4 with the year as the title; and in 3D every five years, where each rises from the ground, as a draft of the film. |
| `stockholm_is_built.ographis` | The buildings of central Stockholm light up in the year they were built, from 1850 to today, as the year of building (`start_date`) in OpenStreetMap gives it, on a dark city with its water: an MP4 with the year on each frame, one frame a year. The first year in `start_date` is used, so `1925`, `~1890`, `1960s`, `1890..1900` and `2005-06-01` all give one. Fetched from Overpass, so it needs the internet; not every building has a year |
| `landscapes/kinnekulle_soils.ographis` | The soils of Kinnekulle, the table mountain by Lake Vänern, on A3: the soil map of SGU read from its OGC API Features in every run, in groups in SGU's own colours, with patterns for peat, scree, strata and blown sand, over the relief of Copernicus GLO-30; a section through the mountain with its rocks, and notes. Needs the internet |
| `landscapes/kinnekulle_water.ographis` | Where the rain runs around Kinnekulle, light on dark on A3: the streams and catchments worked out by *Catchments and streams* from the Copernicus heights alone, the streams by the land they gather water from and the larger ones glowing, the lakes from ESA WorldCover, the size of each larger catchment. Needs the internet |
| `landscapes/kinnekulle_cover.ographis` | What covers the land around Kinnekulle on A3: ESA WorldCover 2021 at 10 m in colours of its own over the relief, and a ring out on the lake with the share of the land of each class, worked out from its patches with *Pivot*. Needs the internet |
| `landscapes/eye_of_the_sahara.ographis` | The Richat Structure in Mauritania on A3: Sentinel-2 of a few clear winter days from Element 84, put together by their median and made a picture in natural colours with *Picture from bands*, laid on the Copernicus heights with *Shade terrain* so that the rings of quartzite stand up; and the same from the air on a block. Needs the internet |
| `apis/` | Models for common web APIs, all needing the internet: population from SCB (PxWeb, JSON-stat) and Eurostat, inhabitants per municipality from Kolada page by page, events on the roads from Trafikverket with the key in an API connection, a temperature forecast from Open-Meteo as a chart, lakes from an OGC API Features service, a layer of an ArcGIS FeatureServer, Sentinel-2 images over Göteborg from a STAC catalogue, NDVI of a summer around Skövde from Sentinel-2 with the clouds masked, as one picture and one for each month (`sentinel_ndvi.ographis`, which could not be run where it was made: the catalogue could not be reached), addresses made into points with Nominatim at one request a second, unemployment in the NUTS 2 regions of Europe on a map from Eurostat and GISCO, the temperature at every SMHI station the latest hour, tomorrow's highest temperature in six towns from Open-Meteo as a chart, a key figure for the municipalities of Västra Götaland from Kolada as a chart, a city block as 3D Tiles from the samples of Cesium on GitHub, travel times between the towns from an OpenTripPlanner of your own (`otp_travel_times.ographis`, with its address in the variable otp), routes, departures and a count of departures between two stops from the REST API of OpenTripPlanner 2.4 (`otp_routes_and_departures.ographis`), a hundred start points around Göteborg (`gothenburg_starts.csv`, made up) routed by walking and public transport to Drottningtorget on a Wednesday at 07:30 with the GraphQL API of OpenTripPlanner, on a map with the legs coloured by mode (`otp_to_drottningtorget.ographis`), HERE: addresses geocoded, car routes with the delay of the traffic, isolines of 10, 20 and 30 minutes and pharmacies near a point (`here_examples.ographis`), TomTom: car routes in traffic with alternatives, the time to each town and reachable ranges (`tomtom_routing.ographis`), the last two with a key in an API connection, and `bolagsverket_companies.ographis`, name, form, address and industry of companies from the free API for high-value datasets of Bolagsverket (needs a client id and secret in an API connection), `transportstyrelsen_driving_licences.ographis`, holders of driving licences from the register of Transportstyrelsen as published by Trafikanalys, by sex over the years and by county, as charts, `trafikanalys_trains_and_roads.ographis`, trains on time and deaths on the roads from Trafikanalys, as charts, `svk_power_flows.ographis`, the flows of electricity over the borders every 15 minutes of a day from Svenska kraftnät, as charts and CSV (these four were checked against made-up answers, as the services could not be reached where they were made), and `chain.ographis`, a chain that runs three of them in turn with Run model. `vasttrafik_vehicles.ographis`: the buses, trams and boats of Västtrafik in central Göteborg every ten seconds for ten minutes, saved and played on a background map as MP4 (needs an API connection named Västtrafik with the key and secret of Västtrafik's API portal; the address of the positions should be checked against the portal, as it was written without a key at hand). `aisstream_ships.ographis`: the ships off Göteborg from aisstream.io for fifteen minutes, played the same way (needs an API connection named aisstream with its free key). `nvdb_roads_postgis.ographis`: speed limits, functional road classes, forbidden directions (forward and backward), street names, road managers and the type of network of NVDB around Borås from Trafikverket's open API, a thousand at a time with skip and limit in the XML, cut into pieces where any of them changes along the links with Overlay along lines, with the names of NVDB kept, as in its product for transport planning (such as Gatunamn_Namn), into one PostGIS table that is updated by the piece at each run, pieces no longer in NVDB deleted and the road barriers into a table of their own (needs the API connection Trafikverket and a database connection named PostGIS). `matterhorn_ar.ographis`: the Matterhorn fetched with *Fetch a place*, heights from the Copernicus DEM and a cloud-free Sentinel-2 picture of late summer, as a block of terrain 40 cm across in *AR on the table*, for GitHub Pages; the place and the size are variables. `github_statistics.ographis` draws Ographis on GitHub: issues opened and closed per week and open against closed, stars and forks over time, downloads per release, and clones, views and referrers the last 14 days, which need a token in an API connection named GitHub; each run adds the counts to history files, which `github_history.ographis` draws over time. It was tried against a made-up copy of the GitHub API, since GitHub could not be reached where it was made. The services may have changed since they were written |

## Web APIs

- **API connections** are kept under *Edit → Settings → API connections*, like database
  connections: a key in a header or in the address, a key only where `{{key}}` is written
  (as Trafikverket wants it in the XML that is sent), a token, a user and a password, or an
  OAuth2 client with its id, secret and token address (as Lantmäteriet). The model names the
  connection; the key never goes into the model file, and is hidden in messages. A connection
  can be bound to addresses that begin with a given text, so that it is not sent elsewhere.
- **Times** from APIs are written in Swedish time with `format_time(time, format, zone)`:
  ISO 8601 with or without a zone, or seconds or milliseconds since 1970 as ArcGIS gives
  them. `epoch(time)` gives seconds to count with.
- **OpenTripPlanner** of your own: *Every pair* makes the origins and destinations with
  their coordinates in WGS 84, *HTTP request* sends the GraphQL query with POST, eight at a
  time and with the answers kept, *Extract JSON values* takes the duration and the route out,
  and *Geometry from text* makes the route a line from its encoded polyline. A travel time
  surface comes as a GeoTIFF with *The answer* as a file, read by an Input with the answers
  connected to its *Paths*. `date_add` spreads the departures over an hour, and the percentiles of
  *Calculate statistics* sum them up. See `examples/apis/otp_travel_times.ographis`.
  The REST API of OpenTripPlanner 2.4 (`/otp/routers/default/…`) is used in
  `examples/apis/otp_routes_and_departures.ographis`: every stop as a point, a planned trip
  between two coordinates with each leg as a line, all departures of a stop in a day, and
  the departures from one stop that reach another between 09:00 and 14:00, counted. The
  stops, times and server are variables. `examples/apis/otp_to_drottningtorget.ographis`
  routes a table of start points to one stop with planConnection of OpenTripPlanner 2.5 and
  later, explodes the legs of each trip, and draws them with *Filter by value* giving each
  mode a layer of its own colour on Draw map.
  `examples/apis/skovde_restaurants.ographis` counts the restaurants of OpenStreetMap that
  can be reached from Skövde resecentrum on a Tuesday at 07:00 and a Sunday at 22:00, with
  planConnection of OpenTripPlanner 2.10: *Create grid* lays points every 2.5 km over the
  area, *Create duplicate* makes one of each for each occasion, and *HTTP request* asks for
  the quickest trip to each, eight at a time, with the answers kept. The time from leaving
  the start, waiting included, comes from `epoch`; *Interpolate points to raster* and
  *Contour lines* make zones of 15 minutes of it, and the restaurants within them are asked
  for in the same way. *Create duplicate* and *Aggregate* count those within 15, 30 … 90
  minutes. Maps of the zones over OpenFreeMap, side by side and one for each occasion for
  print on A3, and a chart of the counts.
  `examples/apis/weather_coming.ographis` asks Open-Meteo for the forecast of a place every
  50 km over Scandinavia, hour by hour for three days: *Create grid* lays the places,
  *HTTP request* asks for each and *Explode JSON list* makes a feature of each hour. *Interpolate
  points to raster* with *A raster for each* makes a field of the temperature, the pressure
  and the rain for each hour, and *Contour lines* bands, isobars and showers of each. A film
  with a frame for each hour, the time under the title, and a poster of every sixth hour side
  by side. It asks about 950 questions: Open-Meteo's free service allows 10 000 a day.
  `examples/apis/london_edit_by_edit.ographis` fetches the buildings of central London from
  Overpass with *When edited*: a film in which each lights up at the time it was last edited,
  and a poster of them all by the year.
  `examples/apis/heat_of_the_west_coast.ographis` shows how warm the ground of the West Coast
  was on a cloudless day in June, from the thermal band of Landsat: *STAC search* finds the
  scenes on Microsoft Planetary Computer, which signs their addresses, *Scene reader* reads
  `lwir11` scaled to °C, and *Composite over time* takes the median. The roofs of the harbour
  and the warehouses are the hottest, the forests and lakes the coolest. Landsat sees the
  heat in cells of about 100 m: towns, harbours and large roofs, not single buildings.
  `examples/apis/ice_around_antarctica.ographis` makes a row for each month since 1979 with a
  query of DuckDB and reads the map of the sea ice of each from NSIDC's Sea Ice Index with
  *Grids apart*, so that each month is a raster of its own. *Raster calculator* leaves out
  the land and *Contour lines* makes bands of how much of the sea is ice; the usual edge of
  each month in 1981–2010 is read from NSIDC too. A film with a frame for each month and a
  poster of every February, when the ice is least, 48 maps side by side.
  `examples/apis/the_day_the_brunt_broke.ographis` shows the Brunt Ice Shelf before and after
  iceberg A-81 broke off on 22 January 2023, in the radar of Sentinel-1 from Planetary
  Computer, which sees through clouds and the dark: the weeks before in red, those after in
  cyan laid over with *Screen*, so that what is gone is red, what is new cyan and what stayed
  white. It reads some 20 scenes and takes about ten minutes.
  `examples/apis/the_search_for_atlantis.ographis` is an old sea chart of the places where
  Atlantis has been sought, from Thera to Bimini and Old Uppsala, on the coasts, lakes and
  rivers of Natural Earth: parchment, waterlines, compass roses with rhumb lines, a grid in
  degrees in a frame of black and white fields, the seas by their old names, notes in
  parchment and brown ink, and the horrors of the sea after the Carta Marina of Olaus Magnus:
  the whale with two spouts rising at a ship, the serpent coiled about another, a scarred
  sea unicorn with harpoons in it, the sea swine of 1537, a ship going down by the bow, and
  Fauces Orci, the whirlpool where the sea goes down to the underworld. Each is a worn print,
  a picture in `atlantis/art`, black ink on white, used as an icon by an attribute, and each
  of its colours another picture, drawn in a layer under the ink with *Colour by* and
  *Multiply*, as the hand colouring of an old print. Over it all lies the wear of
  centuries, made of noise from *Make up terrain* drawn with *Multiply*: stains, foxing, edges
  darkened by hands, and the folds. Each place has the odds that it is Plato's island, a guess
  for fun that comes to about one in ten in all.
  `examples/apis/the_north_by_night.ographis` draws the lights of the Nordic countries at night
  from NASA's Black Marble, as a background map of tiles from NASA GIBS, with the larger
  cities of Natural Earth. The notes and the scale bar are drawn light on the dark map.
  `examples/apis/stockholm_population_3d.ographis` raises the squares of 1 km of SCB in Greater
  Stockholm as high as the number of people who live in them, read with *Input* from SCB's WFS
  within a rectangle, and renders them in a thunderstorm.
  `examples/apis/cinemas_reach.ographis` measures how long it takes to get to a cinema by
  public transport from where people live in Västra Götaland, on a Friday at 18:00 and a
  Sunday at 14:00. The inhabitants come from the squares of 1 km of SCB, read with *Input*
  from its WFS within a rectangle; *Join by location* gives each square its DeSO and so its
  county and municipality, and *Gather in grid cells* puts them together into cells of 2 km,
  each starting where its inhabitants live on average. *Find nearest* picks the two nearest
  cinemas of OpenStreetMap as the crow flies, *HTTP request* asks planConnection of
  OpenTripPlanner 2.10 for the quickest trip to each, and *Remove duplicates* keeps the one
  reached first. The maps colour the cells with breaks of their own, 15, 30, 45, 60 and 90
  minutes, and No trip for the rest. *Calculate statistics* gives the share of the inhabitants of each
  municipality within 30, 60 and 90 minutes, and the mean time weighted by inhabitants; maps
  of the cells side by side and for print on A3, a table and a chart.
  `examples/apis/cinemas_transit_vs_car.ographis` asks the same trips by car too, with
  `modes: {directOnly: true, direct: [CAR]}`, and maps how many times longer the trip takes
  by public transport: up to 1.5, 1.5–2, 2–3 or over 3. With both models in one folder the
  trips by public transport are asked only once, as the answers are kept in `http-cache`.
- **Service areas on OpenStreetMap**: `examples/apis/osm_service_areas.ographis` fetches
  the streets, paths and schools of the middle of Skövde with *OpenStreetMap download*,
  leaves out motorways, builds a network of them, and draws how far one walks to the
  nearest school in 5, 10 and 15 minutes at 5 km/h. Another rectangle in the two downloads
  makes it for another town; NVDB from Trafikverket can be read in place of the roads, with
  its speed limits for driving.
- **Drive times across Africa**: `examples/apis/africa_drive_times.ographis` draws how far
  one drives from the middle of the capital in each of the ten most populous countries of
  Africa, by the UN World Population Prospects 2024: Nigeria, Ethiopia, Egypt, DR Congo,
  Tanzania, South Africa, Kenya, Sudan, Uganda and Algeria, listed with their capitals and
  coordinate systems in `africa_drive_times/countries.csv`. With *Run for each* it runs two
  models in turn for each country: `roads_of_a_country.ographis` fetches the extract of
  OpenStreetMap from Geofabrik once (some 3.7 GB for all ten), goes through it in parts, keeps
  the roads for cars and the ferries and gives each the speed a car keeps there, slower on
  gravel and earth; `drive_times_of_a_country.ographis` builds the network and draws an area
  for every half hour up to a day with *Service areas* on a dark map with the neighbours,
  lakes, rivers and main roads from Natural Earth and OpenStreetMap, from pale gold by the
  capital to violet a day away. Each country can be run alone with its variables. It was
  tried on a made-up network around Kampala, as Geofabrik could not be reached where it was
  made.
- **The strongest El Niño on record**: `examples/apis/el_nino_2026.ographis` draws how much
  warmer or colder than normal the sea was on a day of December 2026, on a world map in
  Equal Earth with the Pacific in the middle. The day is a file of NOAA's daily sea
  temperatures, OISST v2.1, read from the open data of NOAA on AWS as a NetCDF with the
  variable `anom` as the layer. The land of Natural Earth is cut at 30° west, the edge of
  the map, with Niño 3.4, where the strength of El Niño is measured. Another day is the
  variables `file` and `date`.
- **The fishbones of Rondônia**: `examples/apis/forest_loss_rondonia.ographis` shows the
  forest cleared in Rondônia, Brazil, along roads cut into it in the shape of fishbones, by
  the years it fell, 2001–2025, with the hectares lost each year as a chart and a CSV. The
  year of loss and the tree cover of 2000 are Global Forest Change 2025 v1.13 of Hansen and
  others, read over the web only within the rectangle, a few seconds for some 35 million
  cells of 30 m. *Values from raster* gives the share of each year in the area, and its area
  in the UTM zone turns the shares into hectares. The map is drawn in degrees, near enough
  to true so near the equator, so that each year keeps its cells. Another place is the
  rectangle in degrees, the tile it lies in, such as `00N_070W`, and its UTM zone.
- **Skövde from Lantmäteriet**: `examples/apis/lantmateriet.ographis` fetches heights, a
  photo from above, Topografi 10 and the addresses of the middle of Skövde with *Fetch
  geodata*, one tool for all four, and makes a 3D model for Blender, a picture and a
  GeoPackage. It needs an API connection called Lantmäteriet, of the kind *A user and a
  password*, with the user and password of Geotorget, and the products ordered there. Another
  rectangle in the variable `area` makes it for another place in Sweden.
- **A volcano on Hawaii**: `examples/apis/volcano_hawaii.ographis` fetches Kīlauea with
  *Fetch a place*: heights of 30 m from the Copernicus DEM on Amazon's open data, and a
  picture of the summer from Sentinel-2 at Element 84, the least cloudy put together where
  they are clear, in UTM zone 5. *Terrain model* drapes the picture on the heights for a
  .glb that Blender imports, and *Render 3D scene* draws it. *Lighten 3D model* makes it
  light enough to walk on the volcano in the browser, packed, in `out/volcano_walk`. The
  place and the size are variables: Matterhorn, Isla Isabela or anywhere on Earth.
- **Hunneberg with roads and lakes**: `examples/apis/hunneberg_roads.ographis` fetches
  Hunneberg and Halleberg the same way, and the roads, paths and lakes within the square
  from OpenStreetMap with *OpenStreetMap download*. *Draw map* draws them over the
  picture, the larger roads wider, into a map of some 3 m a pixel, which is draped over the
  terrain for Blender and for *Render 3D scene*.
- **HERE and TomTom**: their keys go in API connections named HERE and TomTom, of the kind
  *A key only where {{key}} is written*. *Geometry from text* reads HERE's flexible polylines,
  as lines for routes and as areas for isolines, and TomTom's lists of points, as lines for
  routes and as areas for reachable ranges. See `examples/apis/here_examples.ographis` and
  `examples/apis/tomtom_routing.ographis`.
- **Swedish public APIs**, one model each, written to try the support for APIs. They were
  run against a made-up copy of each service, since the services could not be reached where
  they were made; the paths marked so in their comments are from the descriptions of the
  services, so check them with *Try one request* first.
  - `ngp_comprehensive_plans.ographis`: the comprehensive plans of Göteborg and Kungsbacka
    from the national geodata platform, one search for each municipality in
    `plan_areas.csv`, with every file of each plan kept (API connection Lantmäteriet).
  - `ngp_detailed_plans.ographis`: the detailed plans of Göteborg and Kungsbacka, one
    search for each rectangle in `detailed_plan_areas.csv`, a feature for each provision,
    those of the neighbours left out by the code of the municipality that made them, and the
    documents of the plans kept when the variable keep_files_in names a folder.
  - `scb_workplaces.ographis`: the workplaces of a municipality from the business register
    of SCB: every variable of every workplace in Sweden, 5 000 to a page by a cursor, and those of the municipality kept, as points where their addresses
    lie (API connection *SCB företagsregister*, a key in the header X-API-Key).
  - `visit_sweden_lodging.ographis`: places to stay from the national API of Visit Sweden,
    linked data in JSON-LD, where the place and its coordinates are found by their `@type`.
  - `goteborg_heights_wcs.ographis`: the heights of central Göteborg from the WCS of the
    City of Gothenburg, read only within a rectangle at 2 m cells, written as a GeoTIFF and
    shaded.
  - `krisinformation_news.ographis`: the news of Krisinformation.se, a row per area.
  - `jobsearch_gothenburg.ographis`: the job ads in Göteborg from JobSearch of
    Arbetsförmedlingen, as points.
  - `police_events.ographis`: the 500 latest events of the police in a county, the name put
    in the address with `url_encode`. The service places every event in the middle of its
    county.
  - `trafa_new_cars.ographis`: new cars per county from Trafikanalys, where each row is a
    list of cells found by their column, as `[Column=reglan].Value`.
  - `transportstyrelsen_vehicles.ographis`: vehicles in traffic per year from the vehicle
    register of Transportstyrelsen, which Trafikanalys publishes, and what the product holds.
  - `boverket_purposes.ographis`: the Ändamålskatalog of Boverket; the address and the key
    come from Boverket's API portal.
  - `skolverket_school_units.ographis`: all of the about 12 000 school units of Skolverket's
    register as points in a GeoPackage, from the details of each, four requests at a time,
    with the coordinates of the visiting address found by `[type=BESOKSADRESS]`.
  - `smhi_warnings.ographis`: the weather warnings of SMHI in force, as areas, read from the
    GeoJSON that *Explode JSON list* keeps whole.
- **Coordinate systems**: every one of the more than 6 000 EPSG systems PROJ knows can be
  searched for by name, code or area under *Search all…* in a coordinate system choice, and
  is shown by its name.
