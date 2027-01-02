# Using Ographis

The graphical program, the command line `og`, and what to do when something goes wrong. Back to the [README](../README.md).

## The graphical program

Under the menus is a row of icons for what is done most: *New model*, *Open*, *Save*,
*Run*, *Stop*, *Pause*, *Undo* and *Redo*. Rest the pointer on an icon and its name is shown. The menus look
and work like those of other Windows programs, and File → *Open recent* lists the latest
five models.

| To | Do this |
| --- | --- |
| Read about a tool | Select its node and press F1, or *Help* at the top of its form. Help → *Ographis help* has getting started and a page for every tool, with each setting and the examples that use it |
| Find what went wrong | F8 goes to the next node with an error and Shift+F8 back; a click on the errors at the top goes to the first. Under the error in the form, *Go to …* marks the setting it is about, and *Open the connection …* opens the connection in the settings |
| Add a node | Fold out a list on the left by its arrow and click in it. The lists are folded in from the start, and the search box searches all of them, also by the names the tools had before. The × at the end of a search box empties it. Or right-click the canvas: *Add input*, *Add output*, or *Add tool* with a search box of its own |
| Add a tool by typing | Double-click empty canvas, or press `/` with the pointer over it. Write a few letters of the name, such as `buff`, choose with the arrow keys and press Enter. With nothing written, the tools used last come first |
| Do anything by typing | Press Ctrl+K (or Ctrl+Shift+P), or View → *Commands…*: one search box for every command of the menus, the nodes of the model, the tools to add, the latest models and the examples. Write a few letters, such as `sched`, `buff` or `hospital`, choose with the arrow keys and press Enter. Each command shows its menu and its keys |
| Describe a model for others | File → *Document the model as a web page…*, or `og doc model.ographis`: one page with a picture of the model, what it reads and writes, its variables and connections, and each step in the order the data goes through it, with its comment and settings. Passwords and keys are left out. It opens in the browser, and can be kept beside the model, sent, or put on an intranet |
| Add an input for a file | Drop the file on the window from Explorer. Several files give several inputs |
| Count the departures of public transport | *Departures from GTFS*: the .zip of GTFS, such as GTFS Sverige 2 of Trafiklab, a day and hours of it. *Stops* has the departures of each station, how many an hour, the minutes between them, the first and the last; *Hours* the departures hour by hour; *Stretches* each stretch between two stations with how often the trips go the busier way, for a map of where a bus comes every quarter of an hour; *Routes* each route along its shape. Trips of the day before that run past midnight count too. To read the files themselves as layers, give the GTFS to an Input |
| Read some of the layers in a file | Drop a GeoPackage or a workbook with several layers. A window asks which ones to read, and whether each gets an input of its own or all go into one stream. The ticks are also in the form of the input |
| Read a folder of files as one stream | Drop the folder on the window, or click *Folder…* in an input. The node shows how many files it stands for |
| Read a file from the web | Write its address, `https://…`, as the path of an input |
| Read JSON that is not GeoJSON | Give an input the file or the web address, such as an open data service. The list of records is found by itself, such as the list in `results`, or set *Records at (JSON)*. Objects inside a record become attributes such as `adress.ort` |
| Try a model on part of large data | Set *Largest number of features* in the input, or Model → *Trial run* (Ctrl+Shift+F5): every input reads only the first features, 1000 unless Settings → *General* says otherwise, and the log says it was a trial |
| Read vector tiles | Give an input an .mbtiles or .pmtiles file, a folder of tiles (`z/x/y.pbf`), or a web address with `{z}/{x}/{y}` in it. Choose the zoom level; the pieces of a feature that the tiles cut apart are put together again, unless *Pieces* says keep them. From the web a rectangle to read within is needed |
| Read a zip file | Give the path or the web address of the .zip. When it holds several data files the first is read and the log lists the others; choose another with *File in the zip* |
| Open a model | File → Open, or drop the `.json` file on the window |
| Connect | Drag from an output port to an input port. Drop on empty canvas to type the new node, which is connected at once |
| Put a tool into a connection | Drag the tool onto the connection, which is drawn heavier when the tool is over it, and let go |
| Remove a connection | Click it and press Delete, or right-click it and choose *Delete connection*. Right-click the ring of a port to remove all its connections |
| Move a connection | Drag it from the input it goes to, and drop it on another input. A port is hit a few points outside its ring |
| Switch a connection off | Right-click it and choose *Disable connection*, or click it and use the button in the panel. It is drawn faint and lets nothing through, until it is enabled again |
| Set up database connections | Edit → *Settings…*, or Ctrl+, and *Database connections*: a name, the server, port, database, user and password, and *Test connection*. Inputs and outputs choose a connection by its name; the model keeps only the name |
| Run SQL around a database write | In an Output to PostGIS or SQL Server, *SQL before* and *SQL after*, such as `DELETE FROM {table} WHERE kommun = '1480'` before; `{table}` is the table written. It runs in the same transaction as the write. *Only within* on a database Input reads only what lies in a rectangle chosen on the map |
| Move a password out of a model | A PostGIS input or output with the server written in it has *Save as a connection* under the password. The server, database, user and password become a connection in the settings, and the model keeps only its name |
| Find a setting that is seldom changed | Under *More* at the end of the form. It is open when one of them is set |
| Avoid connections that cross | Right-click the name of a port and choose *Move up* or *Move down*. The port moves with its connections, and its name is marked for a moment |
| Set up a node | Click it. The form appears on the right |
| Switch a node off | Right-click it and choose *Disable*. It does not run and lets nothing through |
| Play an animation | Click a node whose stream has frames, as Animate positions, or a picture with frames, as Draw map or Render 3D scene with *Frames by*. A bar over the map plays and pauses them, steps a frame at a time, drags to a frame and sets how many a second, with the time of each frame. The map and the 3D view stand still while the frames change |
| Let a tool go on past features it cannot handle | Tick *Send what it fails on to Rejected* at the foot of its form. The features it stops on, such as a text in a calculation, go to the new port Rejected with why in rejected_why, and the tool works on the rest. When it stops on every feature, the setup is at fault and the run stops as before |
| Lay out a model so that nothing lies over anything else | *Model → Tidy the layout*. It keeps the order of the nodes and moves them apart only as much as needed; Ctrl+Z puts them back. `og tidy` does the same from the command line, and tells which connections still cross or pass under a node, so that nodes can be moved or the ports of a node turned around to part them |
| Make a node wider or narrower | Drag its right edge, between its ports: its settings are written at that width, on fewer lines or more. The width is kept in the model. *As wide as it needs* in the menu of the node lets it go back |
| Comment a node | Write in *Comment* in its form. The comment is shown in a box above the node, with a thin line to it. Drag the box to move it and an edge or a corner to resize it, down to the width of its longest word. It starts as high as its text. It follows when the node is moved |
| Add a free-standing note | Edit → Add a note, or *Note* in the list on the left. Write the text in the panel on the right. Drag any edge or corner of the note to make it larger or smaller, as with the comment of a node |
| Open a link in a comment or a note | Click it. Addresses that start with `https://`, `http://` or `www.` are underlined and open in the browser |
| Select several nodes | Drag a box on empty canvas. Shift + click or Shift + drag adds, Ctrl + click removes, Ctrl+A selects all, Esc none |
| Move nodes | Drag a node. Selected nodes move together, and a group box follows when all that lies in it is selected |
| Move everything | Ctrl+A and drag a node. Nodes, notes and group boxes all go along |
| Take back a change | Ctrl+Z, and Ctrl+Y to do it again. Everything that changes the model can be taken back: moving, adding, deleting, connecting and settings |
| Copy group boxes | Select all that a box holds, or everything, and copy. The box goes along, also to another window |
| Shape a connection | The secondary button on a connection: *Add bend point*. Drag the point where you want the connection to go; it is drawn as a smooth curve through its points. The secondary button on a point removes it. The points are saved with the model |
| Look at data in 3D | Tick *3D* above the map under the canvas. Features with heights, and a terrain model read as a grid, are drawn from an angle, coloured by the height. Drag to turn, drag with the secondary button to move, scroll to zoom; *heights ×* draws them taller for flat land  A click on a feature, such as a wall of a building, picks it, and its row is chosen in the table; a click beside them lets go. *Zoom to data*, or a double click, shows all of it again. The surfaces are drawn with a depth buffer, so what is nearer always covers what is behind. Ctrl and a click picks several |
| Copy values from the table | The secondary button on a value under the canvas: *Copy value*, *Copy row* (with the names, for a spreadsheet) or *Copy column* |
| Read only a part | *Read* on Input: *Only within a rectangle*, with its sides and its coordinate system. Each side is a number or a variable, such as `$(xmin)`; models that read within the variables before 0.75 get them written in the sides. A GeoPackage is then read through its spatial index, which is quick also for all of NVDB |
| Read a 3D model | Point Input to an .obj, .gltf or .glb file. The materials and textures of an OBJ (.mtl and pictures) are read from beside it; a .glb holds its own, and a .gltf has them beside it or inside it. glTF is read through the nodes of its scene, each placed by its transform, with its materials: the base colour and its texture, how metallic and rough it is, and see-through parts. Neither format says where it stands, so the input has the units (glTF is in metres; an OBJ more than 200 across is taken as centimetres), which axis is up (y for glTF, z for OBJ, unless you say otherwise), the origin as east, north and height, and how far it is turned. Each object of the file becomes a feature with its faces as a MultiPolygon Z, its main material and its height; the model itself goes along for the 3D view and Render 3D scene. A model without a coordinate system is drawn in the map in its own units, without a background map |
| Cut connections | Hold Ctrl and draw a line across them with the right button. They are removed when the button is let go, as one step to undo |
| Connect several nodes | Select them and press F: the first output of each goes into the first free input of the next, from left to right |
| Lift a node out | Drag it with Alt held: its connections go, and what came in goes on to where it went |
| Fold a node | The arrow in its header folds it to its title, and opens it again. It stays folded in the file |
| See how long each step took | After a run each node shows its time under its lower right corner, with how it went and whether it is cached. The one that took most of the run stands out in orange. What a run tells is shown under the node, so the nodes keep their size and place |
| See what a port gives | After a run the shape of an output port tells: a circle for features, a square for a raster or a picture, a triangle for a 3D model, a star for a point cloud |
| Gather wires | Add a *Junction*, under Workflow, and lead the wires to it, or drop it on a wire. What comes in goes out as it is, to as many tools as you connect: many wires into one, or one stream out to many, so that a model with many connections is easier to follow. It is drawn small and without words; point at it for its name, and click beside its output pin to see what passes. A layer of a map led through a junction keeps its look, as long as the junction has that one wire in |
| Group nodes | Select them and press Ctrl+G. Drag the box by its name and the nodes in it follow. Resize it by any edge or corner. Ten colours to choose from in its panel, or one of its own from the square beside them |
| Make a tool of your own | Select the nodes and choose *Make into a tool* in their menu, or *Make a tool* in the panel. They become one node, with what came in and went out as its ports. Double-click it, or press Enter, to go inside and change it; *Back* above the canvas, or Escape, goes out again. *Unpack* in its panel or menu puts the nodes back in a group box. A group box stays only a box: a tool is made only when asked |
| Gather points in grid cells | *Gather in grid cells*: squares or hexagons of a size, a cell wherever there are points, with their number and figures such as `people: sum`. Squares start at multiples of the size, so 1 000 m fits the population squares of SCB. *Cells for each* splits a cell on a border into one for each municipality, and *Middle weighed by* gives each cell the middle of its people on *Middles*, a good start for travel times |
| Sum the length of roads in each municipality | *Sum line lengths in areas*: the municipalities on *Areas*, the roads on *Lines*. Choose the kind of road under *For each* to get a length for each kind |
| Set up a group | Click its name. Name, colour and the lock are in the panel on the right. Unlocked, the box moves without the nodes |
| Duplicate or delete | Ctrl+D and Delete act on the selection. So does a right-click on a node |
| Copy nodes to another model | Ctrl+C copies the selected nodes with the connections between them, Ctrl+X cuts them, and Ctrl+V pastes them where the pointer is, in this window or another window of Ographis. Paths are made whole when copied, so they still point to the same files. Also in the Edit menu, and Paste in the menu of the canvas |
| Move the canvas | Hold Space and drag, drag with the middle mouse button, or drag the scrollbars at the right and the bottom edge |
| Start | The start screen lists the latest models and examples to open with a click. Help → *Start screen* shows it again |
| Line nodes up | Select several and choose Edit → *Align*, or *Align* on the menu of a node: left, centre, right, top, middle, bottom, or spread them out evenly across or down |
| Describe the model | Model → *Description…*. The text is shown in a plate on the canvas, which can be hidden, and under the title in a picture of the model |
| Copy the model as a picture | Edit → *Copy the model as a picture*, or Ctrl+Shift+C, and paste it into a document or an e-mail |
| Zoom | Scroll. The canvas goes from a tenth to one and a half times the size, so even a large model can be seen whole. *Zoom to fit*, or Home, shows all nodes |
| Run | The Run button or F5. The run has a thread of its own, and the counts on the ports fill in node by node while it goes on; from 100 000 they are written short, as *120 k*, and in full when pointed at. Dots move along the connections of the node at work. With *Reuse what has not changed* (Model menu, on for new models) only what has changed since the last run is run again, and outputs are always written |
| Run everything again | Model → *Run everything again*, or Ctrl+F5: reads every file and asks every service again, whatever is kept from the last run |
| Stop a run | The Stop button, Model → Stop, or Shift+F5. What has finished keeps its results, the node at work is broken off where it can be, and the rest is marked as stopped in the log. A tool at a step that cannot be broken off is left to finish on its own after three seconds: the run ends at once, and what the tool gives later is not used |
| Pause a run | The Pause button, Model → Pause, or F6. The run waits before the next node, and within reading, web requests and drawing a map. The same button, now *Resume*, or F6 again, lets it go on |
| Use the menus from the keyboard | Alt and the first letter, such as Alt+F for File, or F10. The arrows up and down move in the menu, left and right go to the menu beside it, Enter chooses and Esc closes. With a menu open, pointing at another opens that one |
| Run part of a model | Right-click a node. *Run to here* runs the node and what it needs, and nothing after it. *Run from here* runs the node and everything after it, with what comes before taken from the cache. It needs Model → *Reuse what has not changed*, which is saved with the model. With the cache on, a node whose result is kept has a small cylinder in its title: filled while the result is up to date, an outline when the node or something before it has changed since |
| Draw a map | Connect the streams to *Layers* of *Draw map*. Each is a layer, listed in its form with fill, line, width and point size. The arrows change the order, or drag a layer by its handle ⠿; the top row is drawn on top. A click on a colour opens the colour picker, with its code to type as in QGIS, such as `#80d3ff` (or `#80d3ff80` with how opaque it is). The secondary button on a colour, or on its name, copies it, and on another pastes it; the code is also put on the clipboard. Escape closes the picker. Connect an output to write the map as PNG, JPG, WebP or GeoTIFF, or click the node to see it on the map under the canvas |
| Show values on a map | Fold out *Values* under a layer of Draw map. *Size by* makes points larger with a number, by area. *Colour by* colours points, lines or areas by classes of a number (equal intervals, as many in each, natural breaks, or breaks of your own such as 15, 30, 45, 60, with a class up to the first and one over the last) on a colour ramp, or by a text, a colour each. *Unit* is written after the numbers in the legend, as in 15 – 30 min, and *No value* names the features without one, gives them a colour, or leaves them out. Areas coloured by a number are a choropleth map. *Order* draws the largest underneath, or the smallest. *Gather points within* draws points closer than a number of pixels as one, with their number in it. *Legend* puts a key in a corner of the map |
| Make points from coordinates in a table | *Create points from x and y*: choose the two attributes and the coordinate system |
| See data | Click a node or an output port. Table and map appear at the bottom |
| Shade terrain or see it in 3D | Read the terrain model with *Cells as* set to *Heights or other values on a grid*, and connect it to *Heights* of Shade terrain or Quick terrain view, or to *Terrain* of Render 3D scene. A map from Draw map in the same coordinate system goes to *Map*. A grid is shown on the map under the canvas as grey relief |
| Measure the terrain | Read the terrain model as a grid and connect it to *Slope and aspect*, *Visible area*, *Values from raster*, which also gives statistics over areas. *Reclassify raster* and *Raster to areas* make classes and areas of the result. See `examples/raster_tools.ographis` |
| Work with a point cloud | Read the LAS or LAZ file. *Classify ground points* finds the ground in a cloud without classes, *Filter point cloud* keeps classes, returns and areas, *Height above ground* measures trees and roofs, *Building heights from points* measures buildings and their roofs, and *Point cloud to raster* makes terrain and surface models. An output writes points with heights as .las or .laz again. See `examples/point_cloud.ographis` |
| Draw a raster on a map | Connect it to *Layers* of *Draw map*. Its row then says *Draw as*: a colour ramp, a colour for each value, or grey relief. For each value tick whether it is drawn, choose its colour and give it a name for the legend, such as *Seen*; *Opacity* lets the map under it show |
| Fetch open map data | *Overture Maps download* within a rectangle, or *OpenStreetMap download*. Both need the internet |
| Drop files where you want them | An input for a dropped file is put where it was dropped on the canvas. Several files go one below the other |
| Find rows | Write in *Filter* above the table: a word finds the rows that have it in any value, and an expression such as `population > 10000` or `= name LIKE 'S%'` the rows where it is true. The header says how many of all are shown; the map and the statistics follow |
| Work the canvas from the keyboard | Tab and Shift+Tab go from node to node, in reading order. The arrows move the selected nodes, further with Shift. Enter puts the keyboard in the form of the node. Ctrl+L connects the selected node to a port chosen by typing a part of its name, and Ctrl+F finds a node by its name or tool |
| See the whole model | The small map in the lower right corner of the canvas shows all the nodes and the part that is seen; click or drag on it to go there. View → *Map of the model* hides it |
| Make everything larger | Ctrl and + or −, Ctrl+0 for 100 %. The size is kept, and set under Settings → *General* too |
| Keep motion down | Settings → *General* → *Reduce motion*: no moving dots on the connections while a model runs, and no sliding panels |
| Be told when a long run is done | Settings → *General* → *Tell me when a run that took longer than … seconds has finished*: a notice from Windows, and the button of the program in the taskbar flashes. Off from the start |
| Run a model at set times | Save it, then Model → *Schedule…*: every day, every weekday, a day each week or month, or every few hours, at a time. The task is made in the Task Scheduler of Windows, under *Ographis*, and runs while you are logged in. *Remove it* takes it away again. On Linux and macOS the same gives a line for crontab |
| Write values in an expression | After an attribute and `=`, `<>` or `IN (` and a quote, as `kind = '`, the values of the attribute in the latest run are suggested |
| Write an expression | Begin a word: attributes of the stream and functions that begin with it are suggested under the field. Tab or Enter takes one, Escape closes the list. Settings → *General* can turn the suggestions off |
| Sort the table | Click the name of a column. A second click sorts the other way, a third gives the order of the stream back |
| See the attributes after a step | Click *▸ n attributes* under the node. View → *Show the attributes on all nodes* folds out all of them |
| Find an input or an output | *Data sets* at the top left lists what is read and written. Click a name to select the node |
| Change what is read or written | Click the name under *Data sets* and change the path under it, or click *…* to choose a file |
| See a file in Explorer | Right-click an input or an output, on the canvas or under *Data sets*, and choose *Show in folder* |
| See statistics of the data | Click *Statistics* above the table. For each attribute: how many have a value and how many are empty, how many different values, the smallest and the largest, and for numbers the mean and the sum |
| Change the order under Data sets | Drag a name up or down |
| Know which file or layer a feature came from | Tick *Add the file name as an attribute* or *Add the layer name as an attribute* in the input. The attribute gets a name, which can be changed |
| Find a feature | Click a row in the table or the feature on the map. Page Up and Page Down move a page of rows at a time. Once the table is clicked, the arrow keys are its own: up and down pick the row before or after, left and right scroll the attributes to the side, as do the buttons ◀ ▶ beside the filter. A click on the canvas gives the arrow keys back to the nodes |
| Pick several | Ctrl and a click adds a row or a feature on the map to those picked, or takes it away; Shift and a click picks every row between. The map shows them all, and the menu of a value copies them for a spreadsheet |
| Save | The Save button, the File menu, or Ctrl+S |
| See the version | Help → About Ographis, which also says when the program was built |
| See how the program is worked | With nothing selected, the panel on the right says what the program is for and which formats it reads and writes. Help → Tips and shortcuts has the rest |
| Read a GeoTIFF, PNG, JPG or WebP | Drop it on the window. Choose in the input whether the cells become points, squares or one outline, or are read as an image to be shown or written as a picture |
| Give a workbook a look | Choose Excel or LibreOffice Calc in the output. Font, bold and locked top row, and colours are set in its form |
| Send features to different outputs by value | *Filter by value*: choose the attribute, write the values or click *Use the values in the data*. Each value gets an output |
| Use the same value in many settings | Model → *Variables…*. Write `$(name)` in any setting, and the value is put in its place when the model runs |
| Be asked for a value at each run | Tick *Ask* beside the variable. Run then asks for it first, with the value offered, and keeps what is given for the next time |
| Take a setting from the data | Write `$(node.attribute)` in a setting, such as `population > $(limits.least)`: the value of the attribute in the first feature that the node with that id gives. The node runs after it, as if connected |
| See what goes through a connection | Point at it: how many features, of which kind, the coordinate system and the attributes, from the latest run. A connection drawn in orange goes between ports that do not fit, such as features into a tool that needs a raster; `og check` says the same |
| Copy from the log | Mark text in the Log tab with the mouse, also across lines, and copy it with Ctrl+C. *Copy log* copies all of it. A click on a line about a node selects the node |
| Pick attributes in a new tool | Connect it after a tool that has run: its attributes can be picked at once, without running again |
| Name a layer in the legend | Write the name in the row of the layer in Draw map. Empty gives the name of the stream |
| Put OpenStreetMap under a map | Set *Background* of Draw map to *A background map*, and choose which: OpenStreetMap, OpenFreeMap, or one of your own. *Paler by %* at 30 to 50 lets the layers stand out. A picture of one's own goes under it in the same way, in its place when it has a world file |
| Make a web map | Choose *Web map with Leaflet or MapLibre* as the format of an Output, and connect the streams to *Layers*. Open index.html in the folder in a browser. Set the look of each layer as in Draw map; the legend turns them on and off and a click shows the attributes. For large layers choose MapLibre: they go as PMTiles, and the folder is then to be put on a web server, or opened through one such as `python -m http.server` |
| Go on in QGIS | Choose *QGIS project with its layers* as the format of an Output, and connect the streams to *Layers*. The project opens in QGIS with the layers in the order and with the colours, classes and labels of the form, and the data in a GeoPackage beside it |
| Run a file larger than the memory | Keep *Read in parts* of the input at *Auto*, use tools that take one feature at a time after it, and write GeoPackage or CSV. The log says when the file goes through in chunks. A tool such as Sort or Dissolve needs all at once and makes the input read it whole |
| Use a style from QGIS | Save it in QGIS (Layer Properties → Style → Save Style, as .qml) and choose it under *QGIS style* in the row of the layer in Draw map. It is read at each run, so a change made in QGIS follows; the log says what of it Ographis cannot draw |
| Give GeoServer the look of a layer | Choose *SLD styles for GeoServer* as the format of an Output, connect the streams to *Layers* and give a folder. Each layer gets a .sld named after it, to upload under Styles in GeoServer |
| Print a map | Draw it with *Draw map* (a scale bar, a north arrow and a grid are in its form) and write it with an Output to a `.pdf`. The PDF is of shapes, sharp at any size, placed on the map in QGIS and with a layer for each layer of the map, named as in the form. *A map as: a picture of pixels* gives the PDF of pixels instead. See `examples/print_map.ographis` |
| Give a map a ready look | Choose *Style* in Draw map: Light, Dark, Old topographic or Print in black and white. The layers keep their own hues in it. A pattern and an opacity for a layer are under its colours |
| Put a small map in the corner | *Overview map* in Draw map, and connect the outline of the county or the country to *Overview*. Without it, the overview shows the map from further away |
| A label of two lines | Write it in *Label* of the layer with Shift+Enter between the lines, an attribute or an expression on each, such as `upper(name)` and then `format_number(area_km2) || ' km²'` |
| Print at a fixed scale | Set *Size* in Draw map to *At a scale on a paper*, the scale, such as 50000, and the paper, such as A3 landscape. The map is centred on the data, and a warning says if the data reaches further than the paper |
| Title, logo and an enlarged part | *Title* and *Subtitle* in Draw map go at the top left; *Logo* is a PNG or JPG in a corner, a share of the width. *Inset of* is an expression, such as `name = 'Göteborg'`: what it picks out is drawn larger in a corner, with a frame on the map where it is |
| Draw flows | Connect a table with from, to and a number to *Flows* of *Flow lines*, and the places, such as towns, to *Places*. In Draw map, *Size by* the number makes them as wide as they are, and *arrows* under the line of the layer puts a head where they go. See `examples/cartography.ographis` |
| A railway or a tramway | *line* under the layer in Draw map: *Railway* draws it black and white in turn, *Tram, with ticks* with short marks across. The width sets how heavy |
| A map per municipality | *A page for each feature, named by* in Draw map, and an attribute of the layer, such as kommunnamn: a PDF of a page for each, or a PNG each named by it. See `examples/map_series.ographis` |
| The same map for each year | *A map for each value of* in Draw map, and the attribute, such as year: the maps side by side at one scale, with one legend |
| Make one county stand out | *The map is about* in Draw map, such as `lan = 'Västra Götaland'`: the rest is paler. *Around the areas* gives a shadow or lines along the coast |
| Two values on one map | *Colour by* one attribute *and by* another: a square of nine colours, explained in the legend |
| The same look on every map | *Save as a template…* at the top of Draw map, then *Template* in the other maps: what they do not set themselves comes from the .ogmap file |
| Pictures of your own on a map, such as sea monsters | Draw each in an SVG file beside the model, in one colour with what is to stay empty left out, or as a picture in PNG or JPEG, black on white, such as a scan of an old print, and give its path as the *Icon*, or in an attribute named in *or by*, such as `art/leviathan.png`. A picture covers as much as it is dark. It is drawn in the fill colour of the layer, edged in its line colour, at the size of its points. For a picture in several colours, draw each colour in a file of its own and lay them in a layer under the ink, coloured by an attribute, with *Multiply*. See `examples/apis/the_search_for_atlantis.ographis` |
| Notes in colours of their own | *Box behind the notes* and *Ink of the notes* in Draw map, such as #f3e8cd and #3b2a1a for parchment and brown ink on an old map |
| A PDF for a printer | In the PDF writer: *Printing profile (ICC)*, the profile the printer names, such as PSO Coated v3, gives a PDF/X-4 whose colours are the inks of that press, greys and black in black ink only; *Colours* with black printed over the colours; *Bleed in mm* and *Crop marks*. *Proof picture* writes a PNG of the map as it will look in print, and the writer warns of colours the press cannot give as they are |
| A printed map with a frame | *Frame* under *Grid and coordinates*, with a grid: the coordinates go in the margin outside the frame. *Bleed in mm* and *Crop marks* in the PDF writer are for a printer |
| Relief under coloured areas | A layer of shading under the areas, and *laid on* *Multiply* for the areas: the shading shows through the colours |
| Only the county, no rectangle | *The map is about* the county, and *The rest* *Left out* |
| A note with an arrow on the map | *Notes on the map*: one to a line, east, north and the text |
| Find a setting in Draw map | The settings are in sections that fold, such as *Size and paper* and *Overview map and inset*: a click on the name opens one. Those with something set are open |
| A title that stands out from the map | *Box behind the title* in a colour, such as #ffffffdd for a little see-through white, and *Edge of the box*. *Font* takes a TTF or an OTF, such as one from C:\Windows\Fonts, and the sizes and colours are beside it |
| Put the title in the middle | *Title in the* under *Title, logo and source*: *Upper middle* centres it over the map |
| Legend and overview map in the same corner | Choose the same corner for both: they are stacked, the one over the other, and beside each other when there is no room. *Upper middle* and *Lower middle* are places too |
| An overview map in the colours of the map | *Overview areas*, *Overview lines*, *Overview frame* and *Where the map is* in Draw map, as colours such as #e4e2dc |
| Show small roads only close up | *drawn from 1:* under the layer: 50000 draws it at 1:50 000 and closer |
| Keep labels clear of lines | *Lines break under labels* in Draw map. Small areas get their name beside them with a line under *Labels* → *beside, with a line*, and long roads their name again under *along lines every* |
| Read a Google sheet | Paste its address as the file of an Input. A sheet shared with a link is read at once; for a private one, make an API connection of the kind *A Google service account*, read its key file, share the sheet with the address it shows, and choose the connection |
| Write to a Google sheet | Choose *Google Sheets* as the format of an Output, paste the address of the sheet as the file, name the sheet, and choose an API connection with a Google service account that the sheet is shared with as an editor |
| Write JSON for a web service | Choose *JSON* as the format of an Output. *Build JSON* with *Make* set to lists gathers features, such as the rooms of each storey, into one object each first |
| Begin in my own folder | Settings → *General* → *Start folder*: Open and Save as begin there, and a model that is not saved yet reads and writes its files there. Without one, the folder of the model last used |
| Read XML | Choose the file in an Input. The elements that come again become features; *Records at* takes a path such as Fastigheter.Fastighet when there are several lists. *Extract XML values* picks values out of XML in an attribute, such as the answer of a web service |
| Read a Revit project | Choose the .rvt file in an Input. It is made IFC by rvt-rs and read as IFC is; the log says how well its release of Revit is read. Give the origin to place it on the map |
| Check an IFC model against requirements | Connect the Input with the IFC file to *Check against IDS* and choose the IDS file. *Failed* gets what each object lacks |
| Hand data to web developers | Tick *Schema and TypeScript types* in an Output to GeoJSON or JSON: name.schema.json and name.d.ts come beside the file |
| Drive times for a whole country | Read the extract of the country from Geofabrik as roads, through *Build network* into *Service areas* with the limits as often as you like, such as every half hour, the outline as *Shape* and *Roads out* set to None, which saves the memory of millions of pieces of road. `examples/apis/africa_drive_times.ographis` does it for ten countries |
| A world map with the Pacific in the middle | *Coordinate system* of *Draw map* EPSG:8859, Equal Earth Asia-Pacific, whose middle is 150° east. Cut land and other areas at 30° west, the edge of the map, in two: from -29.99 east and from -30.01 west, or they are drawn across the map. Sea temperatures and other grids from 0 to 360° need nothing. See `examples/apis/el_nino_2026.ographis` |
| How much forest was lost, year by year | Global Forest Change of Hansen and others: the tiles `lossyear` and `treecover2000`, read with *Input* over the web within a rectangle, so only that part is fetched. *Raster calculator* makes classes, *Values from raster* with the share of each class gives the share lost each year, and *Unpivot* a row for each year to draw as bars. See `examples/apis/forest_loss_rondonia.ographis` |
| Route by the rules of the road | In *Shortest route* and *Service areas*, set *Rules of the road* to OpenStreetMap or NVDB and choose how you travel: one-way streets, roundabouts and speed limits follow from the data |
| Keep a record of the requests | Give *HTTP request* a file in *Write every request to*, such as requests.log |
| See what a web service answers | *Try one request* at the top of the form of *HTTP request* sends only the first request and shows the status, the headers and the JSON as a tree. Click a value to make it *Cursor at*, *Next page at* or *Items at*, or to take it out with a new *Extract JSON values* after the node. An address built from attributes is built from the first feature of the latest run |
| Take my settings to another computer | Settings → *General* → *Export settings…* writes the connections, background maps and settings to a file without passwords and keys. *Import settings…* on the other computer; then write the passwords under their tabs |
| Send an error to someone | *Copy* under the error in the form of the node copies it with the name of the node; right-click the message under the canvas for the same |
| Check an API connection | Settings → *API connections* → *Test the connection*: fetches a new token for OAuth2 and Google, and asks the *Test address*, or else the address the connection is for. It says what went wrong, such as a key that was not accepted |
| Bring a real place into a game | *Real place for a game engine*: the terrain model on Heights, land cover on Areas, trees and buildings on Instances, roads on Roads. Read IMPORT.txt in the folder for the settings of the import |
| Hand a model to Houdini, Blender or Omniverse | An Output to .usda or .usdz; *Layers by* for a file per kind, *Variants by* for alternatives |
| Let an assistant do the work | Start `og mcp --folder <your folder>` from Claude Desktop, Claude Code or an editor, or install the extension `.mcpb`. Ask in your own words; the model is built on the canvas, tried on a sample and run when you agree. See `docs/MCP.md` |
| Fetch heights, photos, laser data, addresses or map features from Lantmäteriet | *Fetch geodata*: choose the product and draw the area with *Choose on the map*, or connect an area to Extent. Order the products on Geotorget, and make an API connection of the kind *A user and a password* with the user and password of Geotorget. See `examples/apis/lantmateriet.ographis` |
| See any place on Earth in 3D | *Fetch a place* with a name or latitude, longitude and a size: Heights and Image to *Terrain to 3D model*, and on to Render 3D scene or a glTF for Blender. See `examples/apis/volcano_hawaii.ographis` |
| Lay roads, lakes or other features over a terrain | Draw them over the picture with *Draw map*: the picture as the bottom layer, the features above, a margin of 0 and a width of some thousand pixels. The map goes to *Picture* of *Terrain to 3D model*, or to *Map* of Render 3D scene with the heights on *Terrain*. See `examples/apis/hunneberg_roads.ographis` |
| Walk through a model in the browser | An Output with the format *3D walk-through*: open index.html in the folder it writes. Click to look around, W A S D to walk, F to fly where you look, E for the attributes of what is in the middle; the date and time move the sun. See `examples/walk.ographis` |
| Make buildings that look real | *Make buildings* on footprints from OpenStreetMap, Overture or the property map, with a terrain model on Terrain. The height, storeys, roof shape and colours are taken from their attributes; set *Storeys when not known* and *Roof when not known* for the others. See `examples/buildings.ographis` |
| Put a model on a table in AR | An Output with the format *AR on the table*, *Size on the table* such as 50 cm and *Address on the web* where the folder will be, such as `https://name.github.io/models/house/`. Put the folder there, on GitHub Pages or another web server with https, and open the page on a phone or a tablet: *View on the table* puts the model on a table through the camera, by AR Quick Look on iPhone and iPad and Scene Viewer on Android. On a computer the page shows a QR code to scan. See `examples/ar_on_the_table.ographis` |
| Put a model on a printed marker | *Printed marker* in *AR on the table*, such as 10 cm: print marker.svg at 100 %, open marker.html in the folder on the web and point the phone at the marker. It works in Firefox on Android and on iPhones too |
| Map two attributes at once | In *Draw map*, *Color by* one attribute *and by* another: each in thirds, in a square of nine colours, with the square as the legend; *Colours* chooses teal and pink, red and blue, gold and purple, or blue and green. See `examples/bivariate.ographis` |
| Make a model light enough for the web | *Lighten 3D model* with *Triangles at most*, then *Packed* in the Output to glTF, 3D Tiles or the walk-through. 3D Tiles are coarser further away by themselves |
| Hand a drawing to CAD | An Output to .dxf or .dwg. Give the template drawing of the client in *Template drawing*, and the CAD layer, colour, line type and block by attributes; points become blocks with their attributes filled in |
| Print a model in 3D | An Output to .stl or .3mf, with *Scale* as 1000 for 1:1000, or empty to fill a plate of 180 mm. Terrain with a block under it, from *Terrain to 3D model*, prints as a solid |
| Read heights from SRTM, DTED or an ASCII grid | Give the .hgt, .dt1 or .asc file to an Input with *Cells* as a grid of heights |
| Put a scan of splats on the map | Read the .ply or .spz in an Input, set *Upwards in the scene*, *Metres for a unit of the scene* and the origin, then see it in 3D, alone or in a View with buildings and roads |
| Make splats of a point cloud | *Make Gaussian splats*, then an Output to .ply or .spz, or the 3D view |
| Colour a map in good classes | *Classify values* with natural breaks, then *Draw map* coloured by `class` with the legend from `class_label` |
| Compare municipalities side by side | *Draw chart* with *One chart for each* as the municipality: a small chart for each, on one scale |
| Show how a number is spread | *Draw chart* as a histogram, or as box plots with a group under *Names* |
| See if two numbers go together | *Draw chart* as a scatter plot with a trend line, which tells R²; *Linear regression* for the coefficients and the residual of each feature, to draw on a map |
| Show growth since a year | *Change over time* with the year as the time and the municipality under *For each*, then *Draw chart* of the index as lines |
| Give rates per 1 000 inhabitants without telling anyone apart | *Rates* with *Hide fewer cases than* 5, and *Smoothed rate* for small municipalities; with a row per age group, *Standardised* compares areas of different ages |
| Show where many live | *Heat map* of the points, weighed by the inhabitants, then an Output to GeoTIFF or *Draw map* |
| Share a map and a chart that go together | *Dashboard web page*: one .html with the map and the bars, linked by the pointer |
| Put latitude and longitude on a map in SWEREF 99 TM | *Grid* in *Draw map*: *Latitude and longitude, in degrees*. The lines curve as they do on the map, with their degrees in the edge |
| Put pies on a map | Tick the attributes under *Charts* of the layer in *Draw map*, with *Size by* the total. Each can have a colour of its own beside it. *Ring with shares* is a pie with a hole, with the name and share of each slice written beside it |
| Write a report | Connect maps, charts and tables to *Sections* of *Report*, in the order they are to come, and name the tools as the sections should be called. Write a text first and last, and choose a web page or a PDF |
| Choose where to fetch OpenStreetMap or Overture | Click *Choose on the map* beside the rectangle, click two corners on the map and press Enter |
| Read a large point cloud | Drop the LAS or LAZ on the window: every point is read. Filter it by class, thin it or make a raster of it before tools that are not for point clouds, which get every point as a feature |
| Make NDVI of a summer | STAC search with the area and the months → Read satellite bands (red, nir, scl) → Mask clouds → Spectral index → Composite over time. See `examples/apis/sentinel_ndvi.ographis` |
| See a satellite picture in its colours | Read satellite bands (red, green, blue) → Composite over time → *Picture from bands*. False colours with nir as red, green from red and blue from green. The picture goes on a map, and laid on the terrain with *Shade terrain*. See `examples/landscapes/eye_of_the_sahara.ographis` |
| Make a field for each hour of a forecast | *Interpolate points to raster* with *A raster for each* set to the hour: a raster for each, on the same cells. *Contour lines* makes lines or areas of each, with the hour in `time`, and *Draw map* with *Frames by* `time` a film of them. See `examples/apis/weather_coming.ographis` |
| See how warm the ground is | STAC search on Planetary Computer for `landsat-c2-l2` → *Scene reader* of `lwir11` with scale 0.00341802 and offset −124.15 for °C → Composite over time. See `examples/apis/heat_of_the_west_coast.ographis` |
| Read a raster for each month | Make a row for each with its path, such as with a query of DuckDB in *Read* and no path, then *Read* with *Paths* and *Grids apart, named by* the month: rasters over time, which *Raster calculator*, *Contour lines* and *Draw map* with *Frames by* `time` work on. See `examples/apis/ice_around_antarctica.ographis` |
| See what changed between two dates in radar | Two STAC searches of `sentinel-1-rtc`, each read and made into decibels with *Raster calculator* `10*log10(A)`, drawn in red and in cyan with *Screen*. See `examples/apis/the_day_the_brunt_broke.ographis` |
| Draw on tiles of your own | *Background map* *One of my own, or an address* in *Draw map*, with `{z}`, `{x}` and `{y}` in it, such as NASA's Black Marble from GIBS. See `examples/apis/the_north_by_night.ographis` |
| See when OpenStreetMap was last edited | *When edited* in *OpenStreetMap download*: each feature gets `edited`, `edited_year`, `version` and `changeset`. Who edited it is not fetched. See `examples/apis/london_edit_by_edit.ographis` |
| Find overlaps and gaps between areas | *Check topology*, and *Eliminate slivers* for the thin bits an overlay leaves |
| Turn a table with a column for each year into a row for each year | *Unpivot*, and *Pivot* the other way |
| Remove several values | In *Filter by value*, tick them in the list and click *Remove the ticked*, or *Keep only the ticked* |
| Follow a long run | The Log tab fills in while the model runs. A large file is reported every tenth read, and so is a status line at the top right |
| See what was written | Each output says in the log how many features it wrote, to which file, and the end of the log lists them all again |
| Write a file, layer or sheet for each value | Put an attribute or an expression in braces in the file name or the layer of an output: `out/{municipality}.gpkg` writes a GeoPackage per municipality, the layer `{municipality}` a table or a sheet for each in one file, and `stops_{now('%Y-%m-%d')}.xlsx` the date of the run in the name. Characters a file name cannot have become `_`, and an empty value is called `empty` |
| Add to a table, a sheet or a file that is there | Set *If it is already there* in the output to *Add the features to it* |
| Keep, rename, remove or order attributes | *Manage attributes* lists every attribute that comes in, with Keep, Rename or Remove, its type, and arrows for the order. Choose another type, and the values are made into it; those that cannot be are left empty. New attributes are added under the list, with a value, or empty, of a type you choose. Tick several, or all with the box at the top, and keep, remove or give them a type at once |
| Read the files a stream names | Connect the stream to *Paths* of an Input, and choose the attribute with the paths under *Paths from*, such as _file from HTTP request with the answers as files. Each file is read, with the attributes of the row that named it |

Attribute lists and the checking of expressions rely on the latest run. So run the
model once before you set up nodes further down the chain.

The map shows OpenStreetMap as a background when the server can be reached, and otherwise a
grid with coordinates in the model's own system. OpenFreeMap, a lighter map that leaves more
room for the data, is chosen above the map, or under Settings → General as the map to start
with; Ographis draws it from vector tiles. Other background maps are added in
Settings → *Background maps*: XYZ tiles, WMS or WMTS, with a user and password or a key
when the service needs one (kept in Windows' Credential Manager, as database passwords
are), and chosen above the map. *Labels* above the map writes the values of an attribute
by the features. Right-click the map to copy the coordinates of the point, in the system of
the data or as latitude and longitude. *Measure* above the map, or the same menu, measures a
distance or an area: click the points, and Escape ends. Measures are on the ellipsoid when the data has a coordinate system.
A grid of values is shown in colours: a colour for each value when there are few whole
values, as for classes or what is seen, and otherwise a ramp from yellow to blue over grey
relief. Every feature is drawn.
When up to 40,000 features are in view they are drawn as shapes: click one to find its row
in the table. When more are in view they are drawn into an image in the background, which
takes a moment for millions, and the map says so. Zoom in to see them one by one. The tiles are cached on disk. The
system proxy and certificates are used. A tile server of your own is given with the
environment variable `OGRAPHIS_TILE_URL`, in the form `https://…/{z}/{x}/{y}.png`.

The program is light from the start. Settings → *General* → *Theme* makes it dark, or makes it follow the light or dark mode of Windows, at once. It uses Segoe UI on Windows.

The program closes at once also after a run with millions of features. The memory is
handed back to the system as the program ends, rather than freed piece by piece, and the
result of an earlier run is freed beside the window when a new run starts.

## Commands

```
og run <model.json | folder> [--var name=value] [--log file] [--inspect node[:port]] [--rows N] [--sample N]
       [--keep-logs N] [--no-history] [--no-lock] [--lock-hours H] [--recursive] [--quiet] [--report file]
                                       runs a model, or every model in a folder, with the log as it goes
og history <model> [--last N] [--unlock]
                                       the latest runs of a model, and its lock
og info <file>                         layers, counts, coordinate system, attributes
og nodes [--json]                      node types, parameters and expression functions; --json for programs
og check <model | folder>              checks a model without running it: types, ports, settings, expressions
og check-ifc <file.ifc | folder> [--schema-only] [--json]
                                       IFC files against the specification of their version: syntax, schema, rules
og check-ids <file.ids> <file.ifc>... [--json] [--bcf file.bcf]
                                       IFC files against an IDS: each specification met or not, the objects that
                                       fail and why, and those objects as BCF topics
og schema                              a JSON Schema of the model format
og connections                         the database connections of the settings, without passwords
og picture <model> <file.png|.jpg|.webp|.pdf>
                                       the model drawn as on the canvas, for documentation
og tidy <model> [out]                  the model laid out so that nothing lies over anything else,
                                       and the connections that cross or pass under a node
og doc <model> [file.html]             the model described as one web page
og formats [--html file]               the formats read and written, and whether GDAL or Ographis handles them
og doctor                              tests GDAL and PROJ in the installation
og report [model] [file.zip]           a zip with the versions, the system, the model without its
                                       passwords and keys, and the latest log, to attach to an issue
```

File → *Save the model as a picture…* draws the open model to PNG, JPEG, WebP or PDF in the
same way: its nodes with how they are set up, the connections, group boxes, comments and
notes. `docs/FORMATS.html`, and `FORMATS.html` in the packed folder, list the formats.

A model made in the window runs the same way from the command line, without the window,
for example from a script or the Task Scheduler of Windows. Model → *Copy command line*
puts the command for the open model on the clipboard, with its variables:

```
"C:\Ographis\og.cmd" run "C:\GIS\models\health centres.json" --var year=2026 --log C:\GIS\logs\runs.log
```

- `--var name=value` gives a variable of the model another value for this run.
- `--sample N` is a trial run: every input reads only its first N features.
- `--log file` adds every line of the log, with the date and time, to the end of the file.
  The folder is made if it is not there.
- A folder runs every model (`.ographis` or `.json`) in it, in the order of their names,
  and ends with a line for each: OK, WARNINGS or ERRORS, and the time it took, and then
  what went wrong in each, node by node: the errors and warnings, without the rest of the
  logs, and without the nodes that were only skipped because of an error before them.
- `--recursive` runs the models in the folders in it too, but not in the folders of runs
  (`.runs`), of results (`out`) or hidden ones.
- `--quiet` prints only a line for each model as it is done, with how far it has come.
- `--report file` writes the summary to a file, by its extension: `.md` for Markdown,
  `.html` for a web page, `.json` for a program. Before a release, every model in a folder
  can so be checked in one go:

  ```
  og run examples --recursive --quiet --no-history --report check.html
  ```
- The exit code says how it went: 0 all went well, 3 the run finished with warnings, 1 a
  node failed or the model could not be read, 4 the model was running already, 2 the
  command is written wrong. For a folder it is the worst of the models. A script or a
  scheduled task can act on it, for example send an e-mail when it is not 0.

### Run history, logs and the lock

Every run, from the command line and from the program, is kept in a folder beside the
model, named after it: `house.ographis` keeps its runs in `house.runs`.

- `history.csv` has a line per run: when it started, how many seconds it took, how it went
  (ok, warnings, errors or stopped), the number of nodes, warnings and errors, how many
  features and files the outputs wrote, whether it ran from `og` or the program, the user
  and the computer, the name of its log and the first error or warning. Semicolons, so
  that it opens in Excel as it is.
- `logs/2026-10-22_183000.log` is the whole log of a run from the command line, line by
  line with the time. Logs older than 30 days are removed when a model runs;
  `--keep-logs N` keeps them N days, and `--keep-logs 0` keeps them all.
- `lock` is there while the model runs, with the process, the computer, the user and when
  it started. A second run of the same model, from a scheduled task that starts again
  before the first has finished or from the program, does not start: `og run` ends with
  exit code 4 and RUNNING, and the program says who is running it. A lock whose process
  has ended on the same computer, or that is older than 24 hours (`--lock-hours`), is
  counted as left by a crash and taken over. `og history <model> --unlock` or *Remove
  lock* in the program removes one by hand. `--no-lock` runs regardless.
- `--no-history` keeps neither the line nor the log, for example in a test.

- `lineage/2026-10-30-18-30-00.json` is the **lineage** of each run: where the data came from
  and where it went. The model with a fingerprint of its file, each input with its files
  (path, size, time of change and a fingerprint) or web address (without what follows `?`,
  where keys are often written) or table, and how many features it gave; each output with the
  files or table it wrote, how many features, and which inputs it was made from; the order
  the nodes ran in, the variables (passwords left out), the version of Ographis, the user and
  the computer. They go after 30 days, as the logs do.

`og history <model>` shows the latest runs (`--last N`, 20 to begin with), and whether it
is running now. In the program, Model → *Run history…* shows the same for the open model,
with a button for the log and the lineage of each run and one to open the folder.

## What the computer needs

**These are estimates.** They come from what has been measured along the way, not from
tests made for the purpose, and will be replaced when such tests are in place.

| | Least | Recommended |
| --- | --- | --- |
| System | Windows 11, 64-bit, Intel or AMD | The same |
| Memory | 8 GB | 16 GB or more for point clouds, satellite pictures and large rasters |
| Processor | Two cores | Four or more: shadows, sunlight, interpolation and point clouds use them all |
| Graphics | DirectX 12, also built into the processor | The same |
| Screen | 1280 × 720; the window is at least 960 × 600 | 1920 × 1080 or more |

- **Windows 10** probably works but has not been tried. **Windows on ARM**, such as
  Snapdragon, has no build of its own. On Linux the program is built from the source.
- **Without DirectX 12**, as in some remote desktops, the program can draw with OpenGL or
  Vulkan instead: set `WGPU_BACKEND` to `opengl` or `vulkan` before starting.
- **Memory follows the data.** Features and rasters are held in memory while a model runs;
  point clouds are kept compactly, at about 30 bytes a point. What has been measured:

  | Data | Memory |
  | --- | --- |
  | A point cloud of 4 million points, ground, heights and a raster | about 700 MB for the whole run |
  | The example for OpenTripPlanner, 15 000 stops | about 0.5 GB |
  | A satellite picture of 10 × 10 km at 10 m, three bands | about 12 MB a picture |
  | The largest raster allowed, 40 million cells | about 160 MB a band |

  Not yet measured: very large vector data, such as all of Sweden from OpenStreetMap. A
  GeoPackage of some 400 MB has been read, but made the window slow. The log tells how much
  memory a node keeps when it is over half a gigabyte.
- **Disk:** the program with GDAL, PROJ and their data takes about 250 MB unpacked (240 MB for
  0.93; the zip file is about 80 MB), and the results of the models come on top. Building it from the
  source takes many gigabytes for the `target` folder.

## When something goes wrong

Help → *Report a problem…* writes a report with the version, the system and the errors of the
latest run, to read through and send as an issue on GitHub. *Save a zip to attach* packs the
report with the model, without its passwords and keys; `og report model.ographis` does the
same from the command line. Help → *Check for updates* asks
GitHub whether a newer version is out.


- **A fault in a tool** stops only that node. It gets an error that says so, and the rest of
  the model runs as usual: no work is lost, and the program goes on.
- **Every fault is written** to `crash-log.txt` in the folder for settings
  (`%APPDATA%\Ographis` on Windows), with the version, where in the code it happened and how
  it got there. Send it in with a report. The log keeps about the last megabyte.
- **The log of every run** of a saved model is written as the run goes, line by line, in
  the folder beside the model named after it: `house.ographis` has `house.runs\logs`, with
  `history.csv` beside it. Should the program stop in the middle of a run, the last lines
  tell how far it came. A program stopped by the system, such as when the memory runs out,
  has no time to write `crash-log.txt`, so the log of the run is where to look.
- **A window that stops answering** for more than 0.7 s says so in the log afterwards, with
  the part of the window that took the time, such as *data, map and log* or *the canvas*.
  Send that line along with what you did.
- **Changes that are not saved** are kept every half minute in the folder `recovery` among the
  settings. If Ographis stops without being closed, by a fault, a power cut or a restart for
  updates, it offers them the next time it starts: *Restore* opens them as a model with
  changes not saved, in the file they came from, and *Throw away* lets go of them. Several
  Ographis windows at once each keep their own.

## AI assistants

An AI assistant can write a model from a description of the task. [`AGENTS.md`](../AGENTS.md)
tells it how: the node types are looked up in [`nodes.json`](nodes.json) (or `og nodes
--json`), and the model is checked with `og check`, which names what is wrong and what would
be right, until it says OK. [`model.schema.json`](model.schema.json) lets an editor check a
model as it is written.
