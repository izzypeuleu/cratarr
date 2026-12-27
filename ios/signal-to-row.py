#!/usr/bin/env python3
"""signal-to-row.py — turn a UI log's findings into ledger rows, and let a row decide the check.

The loop reads every UI log with signal_scan.py, but a signal that is read and never filed is the
same defect as a suite that passes while the app is broken: the verdict dies in a terminal and no
ledger row exists for the next person. This tool makes the filing mechanical.

    python3 signal-to-row.py --check [--logs DIR | --log PATH] [--spec ios/SPEC.md]
    python3 signal-to-row.py --file  [--logs DIR | --log PATH] [--spec ios/SPEC.md]

`--file` appends one row to the `## Logged signals` table in the spec for every signature the log
carries that has no row yet. Filing does NOT silence: a filed-but-unfixed signal still fails
`--check`. That is the point.

`--check` decides: a present signal is RED while its row is `open` or `fixed in <sha>` — it is
still happening — and GREEN once the row says `noise — <reason>`. A present signal with no row at
all is RED. Exit 1 when RED, 0 when green, 2 on a usage or spec error. Exactly one quotable
summary line is always printed, e.g.:

    signal-to-row: 1 unfiled (ax-error), 2 tracked, 12 logs scanned

With neither --logs nor --log, nothing is scanned and the tool exits 0; it never invents a path.
"""
import argparse
import collections
import glob
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from signal_scan import scan  # noqa: E402

SECTION = "## Logged signals"
ROW_RE = re.compile(
    r"^\| (NM-\d+) \| `([^`]*)` \| `([^`]*)` \| `([^`]*)` \| (\d{4}-\d{2}-\d{2}) \| `([^`]*)` \|\s*$",
    re.MULTILINE,
)
NM_ID_RE = re.compile(r"\| NM-(\d+) \|")


def clean_line(line):
    """The line a row quotes: stripped, at most 120 chars, backticks and pipes replaced."""
    t = line.strip().replace("`", "'").replace("|", "/")
    return t[:120]


def section_of(text):
    return re.search(re.escape(SECTION) + r"\n([\s\S]*?)(?=\n## |\n\Z)", text)


def parse_rows(text):
    """The table rows, keyed by signature label."""
    rows = {}
    m = section_of(text)
    if m:
        for mm in ROW_RE.finditer(m.group(1)):
            rows[mm.group(2)] = {"id": mm.group(1), "mark": mm.group(6)}
    return rows


def next_nm_id(text):
    """One past the highest NM id across BOTH NM tables in the file."""
    ids = [int(m.group(1)) for m in NM_ID_RE.finditer(text)]
    return max(ids) + 1 if ids else 1


def verdict(rows, present):
    """RED/GREEN over the present signatures. Returns (unfiled, red, tracked) label lists."""
    unfiled, red, tracked = [], [], []
    for label in present:
        row = rows.get(label)
        if row is None:
            unfiled.append(label)
            red.append(label)
        else:
            tracked.append(label)
            if not row["mark"].startswith("noise — "):
                red.append(label)
    return unfiled, red, tracked


def report(first_by_label, unfiled, red, tracked, nlogs):
    """The detail lines and the one quotable summary line."""
    redset = set(red)
    for label in unfiled:
        logname, line = first_by_label.get(label, ("?", "?"))
        print(f"signal-to-row: unfiled {label}: {line} ({logname})")
    for label in tracked:
        if label in redset:
            print(f"signal-to-row: {label} is open — it is still happening "
                  f"({rows_by_label[label]['id']}: {rows_by_label[label]['mark']})")
    parts = [f"{len(unfiled)} unfiled" + (f" ({', '.join(unfiled)})" if unfiled else ""),
             f"{len(tracked)} tracked", f"{nlogs} logs scanned"]
    print("signal-to-row: " + ", ".join(parts))


rows_by_label = {}


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--file", action="store_true")
    ap.add_argument("--logs")
    ap.add_argument("--log")
    ap.add_argument("--spec", default="ios/SPEC.md")
    args = ap.parse_args(argv)

    if bool(args.check) == bool(args.file):
        print("signal-to-row: pass exactly one of --check or --file", file=sys.stderr)
        return 2
    if args.logs:
        paths = sorted(glob.glob(os.path.join(args.logs, "uitest-*.log")))
    elif args.log:
        paths = [args.log]
    else:
        print("signal-to-row: no log dir (pass --logs); nothing scanned")
        return 0
    try:
        with open(args.spec, "r", encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        print(f"signal-to-row: cannot read the spec at {args.spec}: {e}", file=sys.stderr)
        return 2
    if section_of(text) is None:
        print(f"signal-to-row: {args.spec} has no '{SECTION}' section", file=sys.stderr)
        return 2

    hits = collections.Counter()
    noise = collections.Counter()
    total = 0
    first_by_label = {}
    nlogs = 0
    for path in paths:
        h, fi, n, t = scan(path)
        nlogs += 1
        hits.update(h)
        noise.update(n)
        total += t
        for k, v in fi.items():
            first_by_label.setdefault(k, (os.path.basename(path), v))

    global rows_by_label
    rows_by_label = parse_rows(text)
    unfiled, red, tracked = verdict(rows_by_label, list(hits))

    if args.file:
        nid = next_nm_id(text)
        added = 0
        for label in unfiled:
            logname, line = first_by_label.get(label, ("", ""))
            row = (f"| NM-{nid} | `{label}` | `{clean_line(line)}` | `{logname}` "
                   f"| {time.strftime('%Y-%m-%d')} | `open` |")
            m = section_of(text)
            lines = m.group(1).rstrip("\n").split("\n")
            insert = len(lines)
            while insert > 0 and not lines[insert - 1].startswith("|"):
                insert -= 1  # after the table's last row; any prose below the table stays below it
            lines.insert(insert, row)
            text = text[:m.start(1)] + "\n".join(lines) + "\n" + text[m.end(1):]
            print(f"signal-to-row: filed NM-{nid} for {label} ({logname})")
            added += 1
            nid += 1
        if added:
            with open(args.spec, "w", encoding="utf-8") as f:
                f.write(text)
            rows_by_label = parse_rows(text)
            unfiled, red, tracked = verdict(rows_by_label, list(hits))
        # Filing succeeded; the gate that fails is --check, which uitest.sh runs after the suite.
        report(first_by_label, unfiled, red, tracked, nlogs)
        return 0

    report(first_by_label, unfiled, red, tracked, nlogs)
    return 1 if red else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
