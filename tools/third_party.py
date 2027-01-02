#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES.md: the libraries that are built into Ographis on Windows,
each with its licence and the licence texts it comes with, and what else is shipped.

Run it from the top folder after the dependencies change:

    python tools/third_party.py

It asks cargo which crates the programs use on Windows (not those only used by the tests,
nor optional dependencies that no feature turns on),
and reads their licence files from where cargo keeps the sources.
"""

import json
import os
import subprocess
import sys

sys.dont_write_bytecode = True  # no __pycache__ in tools/ from the import below
import sbom  # noqa: E402

TARGET = "x86_64-pc-windows-msvc"
OUT = "THIRD-PARTY-LICENSES.md"
LICENCE_FILES = ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE", "OFL")


def main():
    meta = json.loads(
        subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET], text=True)
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    ours = set(meta["workspace_members"])

    # What the programs need: from our crates along normal and build dependencies.
    wanted, todo = set(), list(ours)
    while todo:
        pid = todo.pop()
        if pid in wanted:
            continue
        wanted.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] in (None, "build") for k in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    # Only what cargo builds: not the optional dependencies that a crate only names.
    wanted &= sbom.compiled(packages, "normal,build")
    crates = sorted((packages[p] for p in wanted - ours), key=lambda p: (p["name"].lower(), p["version"]))

    lines = [
        "# Third-party licences",
        "",
        "Ographis is licensed under MIT OR Apache-2.0 (see LICENSE-MIT and LICENSE-APACHE).",
        "It is built with the libraries below, and ships the font and the programs listed after them.",
        "This file is made by `tools/third_party.py`; do not edit it by hand.",
        "",
        "## Also shipped",
        "",
        "- **Inter** (the font of charts and maps), © The Inter Project Authors, under the SIL Open Font",
        "  License 1.1. The licence is in `crates/og-engine/fonts/OFL.txt` and below.",
        "- **IM FELL English** and **IM FELL English SC** (the letters of the example map",
        "  `examples/isle_of_valda.ographis`), © 2010 Igino Marini, under the SIL Open Font License 1.1.",
        "  The licence is in `examples/fonts/OFL.txt`.",
        "- **EB Garamond** (the letters of the example map `examples/bruges.ographis`), © 2017 The EB",
        "  Garamond Project Authors, under the SIL Open Font License 1.1. The licence is in",
        "  `examples/fonts/OFL-EBGaramond.txt`.",
        "- **Source Sans 3** (the letters of the example map `examples/britain_bedrock.ographis`), © 2010-2020",
        "  Adobe, with Reserved Font Name 'Source', under the SIL Open Font License 1.1. The licence is in",
        "  `examples/fonts/OFL-SourceSans3.txt`.",
        "- **The data of the example map `examples/britain_bedrock.ographis`**, in `examples/britain/`, made",
        "  by `tools/make_britain.py`: the bedrock, dykes and faults of BGS Geology 625k (DiGMapGB-625),",
        "  under the Open Government Licence (https://www.nationalarchives.gov.uk/doc/open-government-licence/):",
        "  contains British Geological Survey materials © UKRI 2026; heights from Copernicus DEM GLO-90,",
        "  produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH",
        "  2014-2018, provided under COPERNICUS by the European Union and ESA; the land around and the",
        "  towns from Natural Earth, in the public domain.",
        "- **The data of the example map `examples/bruges.ographis`**, in `examples/bruges/`, made by",
        "  `tools/make_brugge.py`: from OpenStreetMap through Overture Maps, © OpenStreetMap contributors,",
        "  under the Open Database License 1.0 (https://opendatacommons.org/licenses/odbl/1-0/).",
        "- **The data of the example map `examples/jungfrau_aletsch.ographis`**, in `examples/jungfrau/`,",
        "  made by `tools/make_jungfrau.py`: heights from Copernicus DEM GLO-30, produced using Copernicus",
        "  WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided under",
        "  COPERNICUS by the European Union and ESA; the rest from OpenStreetMap through Overture Maps,",
        "  © OpenStreetMap contributors, under the Open Database License 1.0",
        "  (https://opendatacommons.org/licenses/odbl/1-0/); the countries of its overview map from",
        "  Natural Earth, in the public domain.",
        "- **GDAL and PROJ**, with the libraries they bring, when they are shipped with the program on",
        "  Windows. GDAL is under the MIT licence, PROJ under the MIT licence; the libraries that a GDAL",
        "  build includes have their own licences, which go with that build.",
        "- **Grids of the geoid** in `data/proj-grids`, from PROJ-data: SWEN17_RH2000 from Lantmäteriet",
        "  under CC0, HREF2018B for NN2000 from Kartverket under CC BY 4.0 (© Kartverket), and EGM96",
        "  from NGA, in the public domain. See `data/proj-grids/README.md`.",
        "- **<model-viewer>** 4.4.0 from Google, under the Apache License 2.0, with three.js (MIT) and",
        "  Lit (BSD-3-Clause) built in, in `crates/og-engine/assets/model-viewer`. *AR on the table*",
        "  writes it into its folder, with its licence beside it; the notices of all three are in the file.",
        "- **three.js** 0.164 (MIT) with its glTF loader, and **AR.js** 3.4.8 (MIT) with its Hiro marker",
        "  and the parameters of a camera, in `crates/og-engine/assets/ar-marker`. *AR on the table*",
        "  writes them into its folder for the page on a printed marker, with their licences beside them.",
        "- **Map tiles** are not shipped: the background map is fetched from OpenStreetMap,",
        "  © OpenStreetMap contributors, under the Open Database Licence, and the map says so.",
        "",
        f"## Crates ({len(crates)})",
        "",
        "| Crate | Version | Licence | Source |",
        "|---|---|---|---|",
    ]
    for p in crates:
        src = p.get("repository") or ("vendor/" + p["name"] if p["source"] is None else "")
        lines.append(f"| {p['name']} | {p['version']} | {p.get('license') or 'see below'} | {src} |")
    lines.append("")

    font = os.path.join("crates", "og-engine", "fonts", "OFL.txt")
    lines += ["## Inter", "", "```", read(font).rstrip(), "```", ""]

    lines += ["## Licence texts", ""]
    missing = []
    for p in crates:
        folder = os.path.dirname(p["manifest_path"])
        files = sorted(f for f in os.listdir(folder) if f.upper().startswith(LICENCE_FILES) and os.path.isfile(os.path.join(folder, f)))
        # Fonts and other files inside a crate often bring their licences in their folder.
        fonts = os.path.join(folder, "fonts")
        if os.path.isdir(fonts):
            files += sorted(os.path.join("fonts", f) for f in os.listdir(fonts) if f.lower().endswith(".txt"))
        lines.append(f"### {p['name']} {p['version']}")
        lines.append("")
        if p.get("license_file"):
            files = sorted(set(files) | {os.path.relpath(os.path.join(folder, p["license_file"]), folder)})
        if not files:
            missing.append(p["name"])
            lines += [f"Licensed under {p.get('license')}. The crate comes without a licence file; the standard texts are at the end.", ""]
            continue
        for f in files:
            lines += [f"`{f}`", "", "```", read(os.path.join(folder, f)).rstrip(), "```", ""]
    lines += [
        "## Standard licence texts",
        "",
        "For the crates above that come without licence files. The copyright holders are the authors",
        "named in each crate.",
        "",
        "### MIT",
        "",
        "```",
        read("LICENSE-MIT").split("\n", 3)[3].strip(),
        "```",
        "",
        "### Apache-2.0",
        "",
        "```",
        read("LICENSE-APACHE").rstrip(),
        "```",
        "",
    ]
    with open(OUT, "w", encoding="utf-8", newline="\n") as out:
        out.write("\n".join(lines))
    print(f"{OUT}: {len(crates)} crates", file=sys.stderr)
    if missing:
        print("Without a licence file: " + ", ".join(missing), file=sys.stderr)


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read().replace("```", "'''")


if __name__ == "__main__":
    main()
