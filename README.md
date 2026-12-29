# Ographis

Spatial ETL for the desktop, written in Rust. A graphical program where you connect
inputs, tools and outputs on a canvas, and a command line that runs the same
models. No web technology, no cloud, and no licence fee: MIT or Apache 2.0.

```
ographis examples/skaraborg.ographis          the graphical program
og run examples/skaraborg.ographis            the same model from the command line
```

![Ographis with a model that downloads the buildings of Södermalm from OpenStreetMap, gives them heights, extrudes them and renders a 3D picture, shown under the canvas](docs/images/ographis.png)

> **A preview.** Ographis is young and changes between versions. Models are kept working
> as the program changes, but check the results before you rely on them, and tell us what
> breaks in an [issue](https://github.com/gishubio/Ographis/issues).
>
> Ographis is a hobby project, kept up in spare time by one person. Issues and pull requests
> are welcome and read, but an answer may take a while.
>
> Ographis is written by Claude, guided by human GIS expertise. It is not feature complete
> or polished, and parts of it are thinly documented.
>
> **How it is tested.** More than 900 automatic tests, on Linux: whole models, reading and
> writing every format, PostGIS, and the graphical program itself. GitHub runs those of the
> engine and the formats on every push, and all of them run before each release. What they
> do not cover yet:
>
> - Windows, where the program is mostly used, is checked by hand; what has not been checked
>   there is listed in [docs/BUILD-WINDOWS.md](docs/BUILD-WINDOWS.md).
> - The results are not yet compared with independent tools such as GEOS, PostGIS and QGIS,
>   or with cases worked out by a person. That is what version 0.98 is for. Until then,
>   check what matters against a tool you trust.
>
> Ographis is provided "as is". Run and use Ographis at your own risk.

## What it does

- **Reads and writes** GeoPackage, Shapefile, GeoJSON, FlatGeobuf, GeoParquet, CSV, Excel,
  LibreOffice Calc, DXF, GeoTIFF, CityGML, CityJSON, IFC, Revit, OBJ, glTF and 3D Tiles, PostGIS
  and SQL Server, files on the web, WFS, WCS, OGC API Features, ArcGIS FeatureServer, STAC,
  OpenStreetMap, Overture Maps and vector tiles (MBTiles, PMTiles, which it also writes). DWG
  drawings, GPX, geotagged photos and LAS/LAZ point clouds too. The whole list is in [docs/FORMATS.html](docs/FORMATS.html).
- **Over a hundred tools** for attributes, geometry, joins by attribute and by location,
  overlays, rasters and terrain, web APIs with paging, keys and OAuth2, charts, maps and
  3D scenes, terrain and point clouds, LoD2 buildings and terrain models for Blender, road
  networks with service areas, and toy landscapes ("dioramas") made from land cover. See
  [docs/TOOLS.md](docs/TOOLS.md).
- **Outputs** to files and databases, maps and charts as pictures, PDF with layers,
  interactive HTML charts, and PowerPoint and Impress slides.
- **A canvas** where you see the data of each step in a table, on a map and in 3D as the
  model runs, with undo, groups, comments and a recovery of unsaved work.
- **The command line** `og` runs the same models on a schedule (Model → Schedule sets it up
  in the Task Scheduler), with variables, a history and lineage of runs and exit codes.
  See [docs/GUIDE.md](docs/GUIDE.md).
- **For AI assistants**: `og mcp`, a server of the Model Context Protocol through which Claude
  and other assistants describe your data, build a model you watch on the canvas, try it on a
  sample, run it and look at maps of the result, within the folders you allow and without
  ever seeing passwords; an extension for Claude Desktop. Also a reference of every tool as
  JSON, a schema of the model format and `og check`. See [docs/MCP.md](docs/MCP.md) and
  [AGENTS.md](AGENTS.md).

Passwords and API keys are kept in the Windows Credential Manager, not in the model or the
settings file.

## What it can make

Each of these is made by one of the [examples](docs/EXAMPLES.md), named under the picture.
Click a picture to see it in full.

<table>
  <tr>
    <td width="50%"><img src="docs/images/britain_bedrock.webp" alt="The rocks of Britain: the bedrock of Great Britain, Northern Ireland and the Isle of Man coloured by its age, with notes on places such as the Moine Thrust and the Jurassic Coast, and a section from Lewis to Kent"><br><sub>The bedrock of Britain by its age, for print on A1 · <code>britain_bedrock.ographis</code></sub></td>
    <td width="50%"><img src="docs/images/jungfrau_aletsch.webp" alt="A topographic map of the Bernese Alps around the Jungfrau and the Great Aletsch Glacier, with contours, slopes in colour, railways, peaks with heights and a section from Interlaken"><br><sub>The Jungfrau and the Aletsch Glacier, with a section and an inset · <code>jungfrau_aletsch.ographis</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/bruges.webp" alt="A detailed map of the old town of Bruges within its canals, with buildings, landmarks, streets, a grid and an index of the streets"><br><sub>The old town of Bruges with an index of its streets · <code>bruges.ographis</code></sub></td>
    <td><img src="docs/images/globe.webp" alt="The world seen from above Europe, with great circles from Gothenburg to New York, Tokyo and Cape Town"><br><sub>The world seen from above Europe, with great circles · <code>globe.ographis</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/isle_of_valda.webp" alt="A map in the old style of a made-up island, with hills drawn from the side, woods, rivers, towns, compass roses and a decorated border"><br><sub>A made-up island in the old style · <code>isle_of_valda.ographis</code></sub></td>
    <td><img src="docs/images/lofoten_3d.webp" alt="The mountains of Moskenesøya in Lofoten in 3D in a low evening sun, rising straight from the sea"><br><sub>Lofoten in 3D, from the heights of Kartverket and the depths of EMODnet · <code>lofoten.ographis</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/heat_of_the_west_coast.webp" alt="How warm the ground was from Gothenburg to Ringhals on a summer day, from deep blue over the sea to pale yellow over the harbour and the warehouses of Hisingen, with notes and the names of the towns"><br><sub>The heat of the West Coast in the thermal infrared of Landsat · <code>heat_of_the_west_coast.ographis</code></sub></td>
    <td><img src="docs/images/the_north_by_night.webp" alt="The Nordic and Baltic countries at night from space, the cities and the coast of Norrland as points of light, the mountains dark, with notes and the names of the larger cities"><br><sub>The North by night, from NASA's Black Marble · <code>the_north_by_night.ographis</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/ice_around_antarctica.webp" alt="48 small maps of the sea ice around Antarctica, one for each February from 1979 to 2026, in shades of blue by how much of the sea is ice, with the usual edge of 1981–2010 dashed"><br><sub>The sea ice around Antarctica every February since 1979, from NSIDC · <code>ice_around_antarctica.ographis</code></sub></td>
    <td><img src="docs/images/gothenburg_map.webp" alt="A detailed map of the old town of Gothenburg within its moat, with buildings in 2.5D, landmarks, the ships of the maritime museum, an inset, a grid and an index of the streets"><br><sub>Gothenburg within its moat, with an index of its streets · <code>gothenburg.ographis</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/diorama_vastra_gotaland.webp" alt="Västra Götaland as a toy diorama on a green ground, with terraces, forests of small trees, towns, lakes and the sea, lit by lightning"><br><sub>Västra Götaland as a diorama, from Lantmäteriet's Topografi 250 · <code>diorama_vastra_gotaland.ographis</code></sub></td>
    <td><img src="docs/images/stockholm_population_3d.webp" alt="The squares of 1 km of Greater Stockholm raised in grey as high as the number of people living in them, highest in the inner city, in the light of a thunderstorm"><br><sub>The people of Greater Stockholm in 3D, from SCB's open grid · <code>stockholm_population_3d.ographis</code></sub></td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/images/life_expectancy.webp" alt="A world map of life expectancy at birth by country, in seven classes, from the World Bank"><br><sub>Life expectancy at birth, read from the API of the World Bank · <code>life_expectancy.ographis</code></sub></td>
  </tr>
</table>

### In the program

<table>
  <tr>
    <td width="50%"><img src="docs/images/lofoten_2d.webp" alt="Ographis with the Lofoten model: the canvas above, the map of Moskenesøya below and the settings of the labels of the peaks to the right"><br><sub>The map of Lofoten and the labels of its peaks · <code>lofoten.ographis</code></sub></td>
    <td width="50%"><img src="docs/images/gothenburg.webp" alt="Ographis with the map of Gothenburg within its moat, with buildings, landmarks and street names, and the settings of a layer"><br><sub>Gothenburg within its moat, from Overture Maps · <code>gothenburg.ographis</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/lynx_sweden.webp" alt="Ographis with a model that reads observations of lynx from GBIF, counts them in hexagons and draws a map of Sweden"><br><sub>Lynx in Sweden from GBIF, counted in hexagons · <code>lynx_sweden.ographis</code></sub></td>
    <td><img src="docs/images/sea_floor_in_3d.webp" alt="Ographis with a made-up sea floor drawn in 3D in steps of 150 m, on a block that casts a shadow"><br><sub>A sea floor in steps, as layers cut from card · <code>sea_floor_in_3d.ographis</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/winter_village.webp" alt="Ographis with a made-up village in snow in 3D, drawn every hour of a short December day"><br><sub>A village in snow, every hour of a December day · <code>winter_village.ographis</code></sub></td>
    <td><img src="docs/images/extrude_tin.webp" alt="Ographis with blocks extruded on a terrain at dusk, with lit windows and street lamps"><br><sub>Blocks on a terrain at dusk, with lit windows · <code>extrude_tin.ographis</code></sub></td>
  </tr>
</table>

## Getting started

On Windows 11, download `Ographis-<version>-windows.zip` from the
[releases](https://github.com/gishubio/Ographis/releases), unpack the whole of it into a
folder of its own and double-click `ographis.exe`. GDAL and PROJ come with it: nothing else
needs to be installed, neither Rust nor OSGeo4W, and no administrator rights. The program
is not signed, so Windows may ask: click *More info* and *Run anyway*. `READ-ME-FIRST.txt`
in the folder says the same. How to check that a download is ours is in
[CODE_SIGNING.md](CODE_SIGNING.md), and what Ographis sends over the network in
[PRIVACY.md](PRIVACY.md).

To remove Ographis, delete its folder. The settings are kept in `%APPDATA%\Ographis` and the
map tiles it has shown in `%LOCALAPPDATA%\Ographis`; delete those too to leave nothing
behind. Passwords and keys are under *Ographis* in the Windows Credential Manager.

### Building it yourself

On Windows 11, once Rust and GDAL (OSGeo4W) are installed, the program is built and started
like this. The steps are in [docs/BUILD-WINDOWS.md](docs/BUILD-WINDOWS.md).

```
.\build.cmd
.\Ographis.cmd examples\skaraborg.ographis
```

`.\build.cmd -Package` also makes a folder and a zip file in `dist` that runs on a computer
without OSGeo4W. On Linux, `cargo build --release` with GDAL 3.4 or later installed (see `CONTRIBUTING.md`).

### First steps

Open one of the [examples](docs/EXAMPLES.md), press F5 to run it, and click a node to see
what came out of it. A model is a file: save it, run it again from the command line or on a
schedule, and give it to someone else to check how a result was made.

### What the computer needs

Windows 11, 64-bit, on Intel or AMD, with DirectX 12 and at least 8 GB of memory; 16 GB
and four cores or more for point clouds, satellite pictures and large rasters. These are
estimates, not yet measured. See [docs/GUIDE.md](docs/GUIDE.md#what-the-computer-needs).

Ographis was called GeoBobbo up to version 0.74. Models saved as `.json` by GeoBobbo open and
run as they did, and its settings are taken over the first time Ographis starts.

## What is here

| Part | Contents |
| --- | --- |
| `crates/og-engine` | Data model, expression language, node types, model format, execution and the history of runs. CSV and txt, GeoParquet, CityGML and CityJSON, IFC with its advanced breps, OBJ and glTF. No GDAL. |
| `crates/og-gdal` | GeoPackage, Shapefile, GeoJSON, FlatGeobuf, SpatiaLite, DXF, Excel, LibreOffice Calc and GeoTIFF, styled workbooks, files from the web, and reprojection between coordinate systems, through GDAL and PROJ. |
| `crates/og-cli` | The command line `og`. |
| `crates/og-gui` | The graphical program `ographis`, built with egui and egui-snarl. No web technology. |
| `vendor/egui-snarl` | The node canvas library, with a small patch. See `vendor/egui-snarl/OGRAPHIS.md`. |
| `examples/` | Example data and 60 models, also for web APIs in `apis/`; `formats/` holds a CAD drawing, GeoParquet, a city model and vector tiles, and `pointcloud/` a point cloud as from a drone. `house/` holds the example house, which Ographis made itself, as OBJ and as glTF, and `tiles/` three of it as 3D Tiles. |
| `build.cmd`, `build.ps1` | Builds on Windows 11: finds GDAL, builds, writes launchers and runs the build test. With `-Package`, also a folder and a zip file in `dist` that runs on a computer without OSGeo4W, to give to others. |
| `docs/GUIDE.md` | The graphical program, the command line and what to do when something goes wrong. |
| `docs/TOOLS.md` | Every input, tool and output, and the model format. |
| `docs/EXAMPLES.md` | The example models and the web APIs they talk to. |
| `docs/DESIGN.md` | The choices that were made, and the known limitations. |
| `docs/TESTING.md` | What the tests cover. |
| `docs/PERFORMANCE.md` | How long large data takes and how much memory, in four fixed cases, version by version. |
| `docs/BUILD-WINDOWS.md` | Step by step on Windows 11, and what has been checked. |
| `docs/FORMATS.html` | The formats Ographis reads and writes, and whether GDAL or Ographis itself handles each, as written by `og formats --html`. |
| `docs/MCP.md`, `mcp/`, `tools/mcp-eval/` | `og mcp` for assistants: how to start it and what it may do, the manifest of the extension of Claude Desktop and the entry of the MCP registry, and the evaluation against real assistants. |
| `CHANGELOG.md` | What changed in each version. |
| `AGENTS.md`, `docs/nodes.json`, `docs/model.schema.json` | For AI assistants that write models: how, the reference of every node type, and a JSON Schema of the model format. |
| `ARCHITECTURE.md`, `CONTRIBUTING.md` | How the code hangs together, and how to build, test and add a tool. |
| `SECURITY.md` | How to tell about a security hole, and how the libraries Ographis is built from are checked. |
| `.github/` | Templates for issues and pull requests, and a check that builds and tests on Linux. |
| `LICENSE-MIT`, `LICENSE-APACHE` | Ographis's licence: MIT or Apache 2.0, as you choose. |
| `crates/og-gui/assets/brand/`, `tools/make_icons.py` | The icon of Ographis and the picture of its About window, drawn as SVG. The script makes the PNG and the Windows icon from them. |
| `THIRD-PARTY-LICENSES.md`, `tools/third_party.py` | The libraries and the font Ographis is built with, and their licences. The script writes the file again when the dependencies change. |

## Licence

Ographis is licensed under either of the MIT licence (`LICENSE-MIT`) or the Apache License 2.0
(`LICENSE-APACHE`), at your option, as most of the Rust libraries it is built with. Unless
you say otherwise, a contribution you send in is licensed in the same way. The libraries,
the Inter font and GDAL keep their own licences: see `THIRD-PARTY-LICENSES.md`.
