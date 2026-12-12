# Privacy

Ographis collects nothing about you. It has no accounts, no telemetry, no crash reports and
no advertising, and it does not phone home. It sends requests over the network only to read
or write what you ask for: a background map, or the web services, databases and files that a
model names. What those services do with a request is up to them, under their own privacy
policies.

## When Ographis reaches the network

| What | Where | When | What is sent |
| --- | --- | --- | --- |
| The map under the canvas | [OpenStreetMap](https://osmfoundation.org/wiki/Privacy_Policy), `tile.openstreetmap.org`, or a background map of your own | When the map shows data, unless the background is set to *No background* | The tiles of the area shown, with the version of Ographis as user agent |
| A background map in *Draw map* | OpenStreetMap or a background map of your own | When the model runs, if *Background* is *A background map* | The tiles of the map's area |
| Nodes that read or write on the web | The address set in the node, such as a WFS, an API or a download | When the model runs | The request the node is set to make, with the key or login of its connection |
| Database connections | The server of the connection, such as PostGIS or SQL Server | When the model runs | The queries of the node, with the login of the connection |
| Tools with a service of their own | [Lantmäteriet](https://lm.se/en/about-lantmateriet/legal-information/processing-of-personal-data-at-lantmateriet/) (`api.lantmateriet.se`), [Overpass API](https://fossgis.de/arbeitsgruppen/osm-server/nutzungsbedingungen) (`overpass-api.de`), [Nominatim](https://osmfoundation.org/wiki/Privacy_Policy), Copernicus heights on [AWS](https://aws.amazon.com/privacy/), pictures from above through Earth Search by Element 84, Overture Maps on AWS | When the model runs and uses such a tool | The area, the place name or the files the tool asks for |

*Model* → *What leaves the computer…* lists, node by node, every place a model will send
requests to, before it runs. *Model* → *Run offline* stops every request: nodes that would
reach the web or another computer stop with an error, and the map shows only the tiles it
has kept.

## What is kept on your computer

- Settings, connections and recent models: `%APPDATA%\Ographis`.
- Map tiles that have been shown: `%LOCALAPPDATA%\Ographis\tiles`.
- Passwords and API keys: the Windows Credential Manager, never the model or the settings
  file. *Export settings…* writes the settings without them.
- Answers from the web that a model keeps, when it is set to: the `http-cache` folder beside
  the model.

Nothing of this is sent anywhere.

## What you make with Ographis

A web map written by *Web map* loads its map library (Leaflet or MapLibre) from `unpkg.com`
when someone opens it in a browser, and its background tiles from the service it is set to
use. That happens in the browser of whoever opens the page, not in Ographis.

## The MCP server

`og mcp` talks to the AI client that started it, on the same computer, and to nothing else.
The models it runs reach the network as described above.

## Changes

A change to what Ographis sends over the network is written in this file and in the
[CHANGELOG](CHANGELOG.md), in the version that makes it. A check for new versions, if one is
added, will be described here first and can be turned off.
