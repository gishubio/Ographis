#!/usr/bin/env python3
"""Checks IFC files against the schema and its rules with ifcopenshell, as FME and other
programs read them strictly.

    pip install ifcopenshell pytest
    python3 tools/check_ifc.py                          # every .ifc under examples
    python3 tools/check_ifc.py some/file.ifc folder     # files, and every .ifc in folders
    python3 tools/check_ifc.py folder --csv report.csv  # a row for each remark, too

Exits with 1 when a file has a remark or cannot be read, so that the check of each push
turns red.
"""

import argparse
import csv
import pathlib
import sys

import ifcopenshell
import ifcopenshell.validate

root = pathlib.Path(__file__).resolve().parent.parent
parser = argparse.ArgumentParser(description="Checks IFC files against the schema and its rules.")
parser.add_argument("paths", nargs="*", help="IFC files, or folders to look through, subfolders too")
parser.add_argument("--csv", help="Also write a row for each remark to this CSV file")
args = parser.parse_args()

files = []
for a in args.paths or [root / "examples"]:
    p = pathlib.Path(a)
    if p.is_dir():
        files += sorted(f for f in p.rglob("*") if f.suffix.lower() == ".ifc")
    elif p.is_file():
        files.append(p)
    else:
        sys.exit(f"{p} is not there.")
if not files:
    sys.exit("No IFC files to check.")


def kind(r):
    """The rule by its name, or else the first line of the message that says what it is."""
    lines = [x for x in str(r.get("message", "?")).splitlines() if x.strip() and not x.startswith((" ", "#", "On instance"))]
    return r.get("attribute") or (lines[0].rstrip(":") if lines else "?")


rows = []
bad = 0
for n, path in enumerate(files, 1):
    name = path.relative_to(root) if path.resolve().is_relative_to(root) else path
    logger = ifcopenshell.validate.json_logger()
    try:
        ifcopenshell.validate.validate(str(path), logger, express_rules=True)
    except ModuleNotFoundError as e:
        # Not the file: a module that ifcopenshell needs for the rules, such as pytest.
        sys.exit(f"ifcopenshell needs the module {e.name}: pip install {e.name.lstrip('_')}")
    except Exception as e:  # a file that cannot be read at all
        bad += 1
        print(f"[{n}/{len(files)}] {name}: could not be read: {e}")
        rows.append([str(name), "error", "could not be read", "", str(e)])
        continue
    remarks = logger.statements
    if not remarks:
        print(f"[{n}/{len(files)}] {name}: ok")
        continue
    bad += 1
    print(f"[{n}/{len(files)}] {name}: {len(remarks)} remarks")
    # How many of each kind, with one instance, enough to see what is wrong.
    kinds = {}
    for r in remarks:
        what = kind(r)
        kinds.setdefault(what, [0, r.get("instance", "")])[0] += 1
        rows.append([str(name), r.get("level", ""), what, str(r.get("instance", "")), str(r.get("message", "")).strip()])
    for what, (count, instance) in sorted(kinds.items(), key=lambda k: -k[1][0]):
        print(f"    {count} × {what}, such as {str(instance)[:120]}")

print(f"{len(files) - bad} of {len(files)} files without remarks.")
if args.csv:
    with open(args.csv, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["file", "level", "rule", "instance", "message"])
        w.writerows(rows)
    print(f"{len(rows)} remarks written to {args.csv}.")
sys.exit(1 if bad else 0)
