#!/usr/bin/env python3
"""Writes ographis.cdx.json: the software bill of materials (SBOM) of Ographis, in CycloneDX
1.6. It lists what the programs are built from on Windows (each crate with its version,
licence, checksum and the crates it uses) and what else is shipped with them: the fonts, the
web libraries of AR on the table and the grids of the geoid.
Only the crates cargo builds are listed, by the features that are on: an optional dependency
that a crate only names, as flate2 names sirocco, is left out.

Run it from the top folder after the dependencies change, beside tools/third_party.py:

    python tools/sbom.py            writes ographis.cdx.json
    python tools/sbom.py --check    says whether ographis.cdx.json is up to date and valid

GDAL, PROJ and the libraries they bring are not in Cargo.lock. build.ps1 -Package adds those
it puts in the folder, with their versions from OSGeo4W, and writes the SBOM of the release
beside the zip file.

With cyclonedx-python-lib installed (pip install "cyclonedx-python-lib[json-validation]")
the file is also checked against the schema of CycloneDX 1.6.
"""

import hashlib
import json
import os
import subprocess
import sys

TARGET = "x86_64-pc-windows-msvc"
OUT = "ographis.cdx.json"
REPO = "https://github.com/gishubio/Ographis"

# Crates that give their licence only as a file: the licence that file holds.
LICENCE_IN_FILE = {"color-rs2": "Apache-2.0"}

# What is shipped beside the crates: the name, its version, its licence, a package URL if it
# has one, the files in the repository it is, and a word on what it is.
SHIPPED = [
    {
        "type": "file",
        "name": "Inter",
        "version": "4.0",
        "licenses": [{"license": {"id": "OFL-1.1"}}],
        "files": ["crates/og-engine/fonts/Inter-Regular.otf", "crates/og-engine/fonts/Inter-SemiBold.otf"],
        "description": "The font of charts and maps, built into the programs",
        "website": "https://rsms.me/inter/",
    },
    {
        "type": "file",
        "name": "Hack",
        "version": "3.003",
        "licenses": [{"expression": "MIT AND Bitstream-Vera"}],
        "files": ["crates/og-engine/fonts/Hack-Regular.ttf"],
        "description": "The font of code and numbers, built into the programs",
        "website": "https://sourcefoundry.org/hack/",
    },
    {
        "type": "library",
        "group": "@google",
        "name": "model-viewer",
        "version": "4.4.0",
        "purl": "pkg:npm/%40google/model-viewer@4.4.0",
        "licenses": [{"expression": "Apache-2.0 AND MIT AND BSD-3-Clause"}],
        "files": ["crates/og-engine/assets/model-viewer/model-viewer.min.js"],
        "description": "Written by AR on the table into its folder; three.js (MIT) and Lit (BSD-3-Clause) are built in",
        "website": "https://modelviewer.dev/",
    },
    {
        "type": "library",
        "name": "three",
        "version": "r164",
        "purl": "pkg:npm/three",
        "licenses": [{"license": {"id": "MIT"}}],
        "files": [
            "crates/og-engine/assets/ar-marker/three.module.min.js",
            "crates/og-engine/assets/ar-marker/GLTFLoader.js",
            "crates/og-engine/assets/ar-marker/BufferGeometryUtils.js",
        ],
        "description": "three.js with its glTF loader, written by AR on the table for the page on a printed marker",
        "website": "https://threejs.org/",
    },
    {
        "type": "library",
        "name": "AR.js",
        "version": "3.4.8",
        "purl": "pkg:github/AR-js-org/AR.js@3.4.8",
        "licenses": [{"license": {"id": "MIT"}}],
        "files": [
            "crates/og-engine/assets/ar-marker/ar-threex.mjs",
            "crates/og-engine/assets/ar-marker/camera_para.dat",
            "crates/og-engine/assets/ar-marker/patt.hiro",
            "crates/og-engine/assets/ar-marker/hiro.png",
        ],
        "description": "With its Hiro marker and the parameters of a camera, written by AR on the table for the page on a printed marker",
        "website": "https://ar-js-org.github.io/AR.js-Docs/",
    },
    {
        "type": "data",
        "name": "SWEN17_RH2000",
        "version": "2017",
        "licenses": [{"license": {"id": "CC0-1.0"}}],
        "files": ["data/proj-grids/se_lantmateriet_SWEN17_RH2000.tif"],
        "description": "The geoid of Sweden from Lantmäteriet, through PROJ-data, for Change height system",
        "website": "https://github.com/OSGeo/PROJ-data",
    },
    {
        "type": "data",
        "name": "HREF2018B_NN2000",
        "version": "2018B",
        "licenses": [{"license": {"id": "CC-BY-4.0"}}],
        "files": ["data/proj-grids/no_kv_HREF2018B_NN2000_EUREF89.tif"],
        "description": "The geoid of Norway for NN2000, © Kartverket, through PROJ-data, for Change height system",
        "website": "https://github.com/OSGeo/PROJ-data",
    },
    {
        "type": "data",
        "name": "EGM96",
        "version": "15",
        "licenses": [{"license": {"name": "Public domain"}}],
        "files": ["data/proj-grids/us_nga_egm96_15.tif"],
        "description": "The geoid of the world from NGA, through PROJ-data, for Change height system",
        "website": "https://github.com/OSGeo/PROJ-data",
    },
]


def main():
    check = "--check" in sys.argv[1:]
    bom = build()
    text = json.dumps(bom, indent=2, ensure_ascii=False) + "\n"
    problems = validate(text)
    if check:
        try:
            with open(OUT, encoding="utf-8") as f:
                old = f.read()
        except FileNotFoundError:
            old = ""
        if old != text:
            problems.append(f"{OUT} is not up to date: run python tools/sbom.py")
        for p in problems:
            print(p, file=sys.stderr)
        if problems:
            sys.exit(1)
        print(f"{OUT} is up to date, {len(bom['components'])} components")
        return
    for p in problems:
        print(p, file=sys.stderr)
    if problems:
        sys.exit(1)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"{OUT}: {len(bom['components'])} components")


def compiled(packages, edges):
    """The packages cargo builds for TARGET along these kinds of dependencies ("normal" or
    "normal,build"), as package ids. cargo metadata also lists optional dependencies that a
    crate only names, as flate2 names sirocco for a feature that nothing turns on; cargo tree
    follows the features that are on, so what it lists is what goes into the programs."""
    out = subprocess.check_output(
        ["cargo", "tree", "--locked", "--workspace", "--target", TARGET, "-e", edges, "--prefix", "none", "-f", "{p}"],
        encoding="utf-8",
    )
    ids = {(p["name"], p["version"]): pid for pid, p in packages.items()}
    found = set()
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[1].startswith("v"):
            pid = ids.get((parts[0], parts[1][1:]))
            if pid:
                found.add(pid)
    return found


def build():
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
            # Cargo writes UTF-8 whatever the code page of Windows is.
            encoding="utf-8",
        )
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    ours = set(meta["workspace_members"])
    sums = checksums()

    # What the programs are made of: our crates along normal dependencies. What only builds
    # them (build scripts and what they use) is listed too, but as not in the programs.
    def reach(kinds):
        found, todo = set(), list(ours)
        while todo:
            pid = todo.pop()
            if pid in found:
                continue
            found.add(pid)
            for dep in nodes[pid]["deps"]:
                if any(k["kind"] in kinds for k in dep["dep_kinds"]):
                    todo.append(dep["pkg"])
        return found

    shipped = reach((None,)) & compiled(packages, "normal")
    built = reach((None, "build")) & compiled(packages, "normal,build")
    version = next(packages[p]["version"] for p in ours if packages[p]["name"] == "og-gui")

    def ref(pid):
        p = packages[pid]
        return f"{p['name']}@{p['version']}"

    components = []
    for pid in sorted(built, key=lambda i: (packages[i]["name"].lower(), packages[i]["version"])):
        components.append(crate(packages[pid], pid in ours, pid in shipped, sums))
    for s in SHIPPED:
        components.append(asset(s))

    dependencies = [{"ref": "ographis", "dependsOn": sorted(ref(p) for p in ours if packages[p]["name"] in ("og-gui", "og-cli"))}]
    for pid in sorted(built, key=ref):
        deps = sorted({ref(d["pkg"]) for d in nodes[pid]["deps"] if d["pkg"] in built and any(k["kind"] in (None, "build") for k in d["dep_kinds"])})
        dependencies.append({"ref": ref(pid), "dependsOn": deps})

    return {
        "$schema": "http://cyclonedx.org/schema/bom-1.6.schema.json",
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "tools": {"components": [{"type": "application", "name": "tools/sbom.py", "description": "Made from cargo metadata, cargo tree and Cargo.lock"}]},
            "component": {
                "type": "application",
                "bom-ref": "ographis",
                "name": "Ographis",
                "version": version,
                "description": "Spatial ETL for the desktop: inputs, tools and outputs that you connect on a canvas",
                "licenses": [{"expression": "MIT OR Apache-2.0"}],
                "purl": f"pkg:github/gishubio/Ographis@{version}",
                "externalReferences": [{"type": "vcs", "url": REPO}],
            },
            "properties": [{"name": "ographis:target", "value": TARGET}],
        },
        "components": components,
        "dependencies": dependencies,
    }


def crate(p, ours, shipped, sums):
    c = {
        "type": "application" if any(t["kind"] == ["bin"] for t in p["targets"]) and ours else "library",
        "bom-ref": f"{p['name']}@{p['version']}",
        "name": p["name"],
        "version": p["version"],
    }
    if p.get("description"):
        c["description"] = " ".join(p["description"].split())
    if not shipped:
        # Only used to build the programs: not in them.
        c["scope"] = "excluded"
    lic = licence(p)
    if lic:
        c["licenses"] = [{"expression": lic}]
    src = p.get("source") or ""
    if ours:
        c["purl"] = f"pkg:cargo/{p['name']}@{p['version']}?vcs_url=git%2B{REPO.replace(':', '%3A')}"
    elif src.startswith("registry+"):
        c["purl"] = f"pkg:cargo/{p['name']}@{p['version']}"
        s = sums.get((p["name"], p["version"]))
        if s:
            c["hashes"] = [{"alg": "SHA-256", "content": s}]
    elif src.startswith("git+"):
        c["purl"] = f"pkg:cargo/{p['name']}@{p['version']}?vcs_url={src.replace(':', '%3A')}"
    else:
        # A crate kept in the repository, changed for Ographis (vendor/).
        c["purl"] = f"pkg:cargo/{p['name']}@{p['version']}"
        c["properties"] = [{"name": "ographis:vendored", "value": "vendor/" + os.path.basename(os.path.dirname(p["manifest_path"]))}]
    refs = []
    if p.get("repository"):
        refs.append({"type": "vcs", "url": p["repository"]})
    if p.get("homepage") and p.get("homepage") != p.get("repository"):
        refs.append({"type": "website", "url": p["homepage"]})
    if refs:
        c["externalReferences"] = refs
    return c


def licence(p):
    """The licence of a crate as an SPDX expression: the old way with / is OR."""
    lic = p.get("license") or LICENCE_IN_FILE.get(p["name"])
    if not lic:
        return None
    return " OR ".join(part.strip() for part in lic.split("/")) if "/" in lic else lic


def asset(s):
    c = {"type": s["type"], "bom-ref": f"{s['name']}@{s['version']}", "name": s["name"], "version": s["version"]}
    if s.get("group"):
        c["group"] = s["group"]
    c["description"] = s["description"]
    c["licenses"] = s["licenses"]
    if s.get("purl"):
        c["purl"] = s["purl"]
    # The files as they are in the repository, each with its checksum.
    h = hashlib.sha256()
    for f in s["files"]:
        with open(f, "rb") as fh:
            h.update(hashlib.sha256(fh.read()).hexdigest().encode())
    c["hashes"] = [{"alg": "SHA-256", "content": h.hexdigest()}] if len(s["files"]) > 1 else [{"alg": "SHA-256", "content": sha256(s["files"][0])}]
    c["externalReferences"] = [{"type": "website", "url": s["website"]}]
    c["properties"] = [{"name": "ographis:file", "value": f} for f in s["files"]]
    return c


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def checksums():
    """The checksums of crates.io in Cargo.lock, by name and version."""
    sums, name, version = {}, None, None
    with open("Cargo.lock", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line == "[[package]]":
                name = version = None
            elif line.startswith("name = "):
                name = line[7:].strip('"')
            elif line.startswith("version = "):
                version = line[10:].strip('"')
            elif line.startswith("checksum = ") and name and version:
                sums[(name, version)] = line[11:].strip('"')
    return sums


def validate(text):
    """What the schema of CycloneDX 1.6 finds wrong, if the library is there to ask."""
    try:
        from cyclonedx.schema import SchemaVersion
        from cyclonedx.validation.json import JsonStrictValidator
    except ImportError:
        print("cyclonedx-python-lib is not installed: the schema is not checked", file=sys.stderr)
        return []
    error = JsonStrictValidator(SchemaVersion.V1_6).validate_str(text)
    return [f"Not valid CycloneDX 1.6: {error}"] if error else []


if __name__ == "__main__":
    main()
