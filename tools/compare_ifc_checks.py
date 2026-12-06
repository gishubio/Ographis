#!/usr/bin/env python3
"""Compares the IFC check of Ographis with that of ifcopenshell, on files broken on purpose,
so that both are known to find the same: the rules of the schema, record by record.

    pip install ifcopenshell pytest
    python3 tools/compare_ifc_checks.py target/debug/og [files.ifc ...]

Without files, the example IFC files are used. Each is copied a few times with things broken
in it, the same each run: values emptied, references pointed elsewhere, numbers made wrong,
records taken out, GlobalIds copied. A record that breaks the schema is left out of the
comparison of rules, as what its rules come to then differs between checkers and says
nothing. Exits with 1 when the two find different rules broken elsewhere.
"""

import json
import pathlib
import random
import re
import subprocess
import sys
import tempfile

import ifcopenshell.validate  # noqa: F401, to fail early when it is not installed

root = pathlib.Path(__file__).resolve().parent.parent
og = sys.argv[1] if len(sys.argv) > 1 else str(root / "target" / "debug" / "og")
sources = [pathlib.Path(a) for a in sys.argv[2:]] or sorted((root / "examples").rglob("*.ifc"))


def split_args(rec):
    """The top-level values of a record, as text."""
    inner = rec[rec.index("(") + 1 : rec.rindex(")")]
    out, depth, cur, quoted = [], 0, "", False
    for ch in inner:
        if quoted:
            cur += ch
            quoted = ch != "'"
            continue
        if ch == "'":
            quoted = True
        elif ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        elif ch == "," and depth == 0:
            out.append(cur)
            cur = ""
            continue
        cur += ch
    out.append(cur)
    return out


def broken_copies(src, folder, n, seed):
    text = src.read_text(errors="replace")
    head, data = text.split("DATA;", 1)
    body, tail = data.rsplit("ENDSEC;", 1)
    recs = re.findall(r"(#\d+\s*=\s*[A-Z0-9_]+\((?:[^;']|'(?:[^']|'')*')*\);)", body, re.S)
    ids = [int(re.match(r"#(\d+)", r).group(1)) for r in recs]
    out = []
    for k in range(n):
        r = random.Random(seed * 1000 + k)
        new = list(recs)
        for _ in range(r.randint(5, 25)):
            i = r.randrange(len(new))
            if not new[i]:
                continue
            args = split_args(new[i])
            what = r.random()
            if what < 0.2:
                args[r.randrange(len(args))] = "$"
            elif what < 0.35:
                refs = [a for a, x in enumerate(args) if re.fullmatch(r"\s*#\d+\s*", x)]
                if refs:
                    args[r.choice(refs)] = f"#{r.choice(ids)}"
            elif what < 0.45:
                enums = [a for a, x in enumerate(args) if re.fullmatch(r"\s*\.[A-Z_]+\.\s*", x)]
                if enums:
                    args[r.choice(enums)] = r.choice([".NOTDEFINED.", ".USERDEFINED.", ".T.", ".WRONG."])
            elif what < 0.6:
                nums = [a for a, x in enumerate(args) if re.fullmatch(r"\s*-?\d+\.?\d*(E-?\d+)?\s*", x)]
                lists = [a for a, x in enumerate(args) if x.strip().startswith("(") and re.search(r"\d", x)]
                if nums:
                    args[r.choice(nums)] = r.choice(["0.", "-1.", "0", "-5", "1.E10"])
                elif lists:
                    args[r.choice(lists)] = r.choice(["(0.,0.,0.)", "(0.,0.)", "()", "(1.,2.,3.,4.)"])
            elif what < 0.7:
                new[i] = ""
                continue
            elif what < 0.8:
                named = [x for x in new if re.match(r"#\d+\s*=\s*IFC\w+\('", x)]
                if named and args[0].startswith("'"):
                    args[0] = split_args(r.choice(named))[0]
            elif what < 0.9:
                if r.random() < 0.5:
                    args.append("$")
                elif len(args) > 1:
                    args.pop()
            else:
                strings = [a for a, x in enumerate(args) if x.startswith("'")]
                if strings:
                    args[r.choice(strings)] = "''"
            new[i] = new[i][: new[i].index("(") + 1] + ",".join(args) + ");"
        path = folder / f"{src.stem}-{seed}-{k}.ifc"
        path.write_text(head + "DATA;\n" + "\n".join(x for x in new if x) + "\nENDSEC;" + tail)
        out.append(path)
    return out


def ours(path):
    found = json.loads(subprocess.run([og, "check-ifc", str(path), "--json"], capture_output=True, text=True).stdout or "[]")
    # GlobalIds that are copied or malformed, ifcopenshell tells as broken records.
    record = ("Schema", "Syntax", "IfcRoot.UR1", "IfcGloballyUniqueId.Format")
    broken = {x["id"] for x in found if x["rule"] in record}
    rules = {(x["id"], x["rule"]) for x in found if x["level"] == "error" and x["rule"] not in record and "." in x["rule"]}
    return broken, rules


RUN_THEIRS = """
import json, sys, ifcopenshell.validate
log = ifcopenshell.validate.json_logger()
ifcopenshell.validate.validate(sys.argv[1], log, express_rules=True)
print(json.dumps([{k: str(v) for k, v in s.items()} for s in log.statements]))
"""


def theirs(path):
    # On its own, as ifcopenshell can fail hard on a broken file.
    run = subprocess.run([sys.executable, "-c", RUN_THEIRS, str(path)], capture_output=True, text=True)
    if run.returncode != 0:
        return None
    broken, rules = set(), set()
    for s in json.loads(run.stdout):
        s = {k: (None if v == "None" else v) for k, v in s.items()}
        m = re.match(r"#(\d+)", str(s.get("instance", "")))
        i = int(m.group(1)) if m else None
        msg, rule = str(s.get("message", "")), s.get("attribute")
        if "Violated by" in msg and rule and re.fullmatch(r"\w+\.\w+", rule):
            # Only a rule that came out false: not one that failed to run.
            verdict = msg.split("Violated by:", 1)[1].strip().splitlines()[0]
            if verdict.startswith(("False", "(", "((")):
                rules.add((i, rule))
            else:
                # A rule that could not be run, as on a value that is not set: left out.
                broken.add(i)
        elif s.get("type") == "global_rule":
            rules.add((None, f"{rule}.WR1"))
        else:
            broken.add(i)
    return broken, rules


different = 0
with tempfile.TemporaryDirectory() as tmp:
    files = []
    for src in sources:
        files += broken_copies(src, pathlib.Path(tmp), 4, 7)
    for f in files:
        ob, orules = ours(f)
        t_found = theirs(f)
        if t_found is None:
            print(f"{f.name}: ifcopenshell could not check it, left out")
            continue
        tb, trules = t_found
        # Records that break the schema for either are left out, and those that point to them:
        # what a rule comes to on a broken value differs between checkers and says nothing.
        skip = ob | tb
        text = f.read_text(errors="replace")
        for m in re.finditer(r"^#(\d+)\s*=(.*)$", text, re.M):
            if any(int(r) in skip for r in re.findall(r"#(\d+)", m.group(2))):
                skip.add(int(m.group(1)))
        o = {x for x in orules if x[0] not in skip and x[0] is not None}
        t = {x for x in trules if x[0] not in skip and x[0] is not None}
        if o != t:
            different += 1
            print(f"{f.name}: only Ographis {sorted(o - t)[:5]}, only ifcopenshell {sorted(t - o)[:5]}")
        else:
            print(f"{f.name}: the same, {len(o)} rules broken")
print("The checks find the same." if not different else f"{different} of {len(files)} files differ.")
sys.exit(1 if different else 0)
