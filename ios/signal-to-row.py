#!/usr/bin/env python3
"""signal-to-row.py — turn a UI log's findings into ledger rows, and let a row decide the check.

The loop reads every UI log with signal_scan.py, but a signal that is read and never filed is the
same defect as a suite that passes while the app is broken: the verdict dies in a terminal and no
ledger row exists for the next person. This tool makes the filing mechanical.

    python3 signal-to-row.py --check [--logs DIR | --log PATH] [--spec PATH]
    python3 signal-to-row.py --file  [--logs DIR | --log PATH] [--spec PATH]

`--spec` defaults to `SPEC.md` beside this file, so the tool works from any working directory.

`--file` appends one row to the `## Logged signals` table in the spec for every signature the log
carries that has no row yet. Filing does NOT silence: a filed-but-unfixed signal still fails
`--check`. That is the point.

`--check` decides a present signal:

  `open`              RED — it is still happening.
  `fixed in <sha>`    RED only when a log NEWER than the one the row names still carries it. The log
                      that found a fixed defect is history; a later one is a recurrence.
  `noise — <reason>`  GREEN — it was measured and explained. A signal whose entry carries
                      `"class": true` in signal_classes.json refuses the mark and stays RED: the
                      ledger keys rows by label, so a noise mark on the class would silence every
                      match of the broad signature for good.
  anything else       RED, and the report says the mark is unrecognised: a typo may never read green.
  no row at all       RED, and `--file` is what closes that.

A `--logs` dir that is not a directory, a `--log` that does not exist, and a table naming one signature
twice are all usage or spec errors: exit 2 with a message naming the path or the signature.

Exit 1 when RED, 0 when green, 2 on a usage or spec error. Exactly one quotable summary line is always
printed, e.g.:

    signal-to-row: 1 unfiled (ax-error), 2 tracked, 12 logs scanned

With neither --logs nor --log, nothing is scanned and the tool exits 0; it never invents a path.
"""
import argparse
import collections
import glob
import json
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from signal_scan import scan  # noqa: E402

SECTION = "## Logged signals"
CLASSES_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "signal_classes.json")


def class_labels(path=CLASSES_PATH):
    """The labels whose entries carry `"class": true` — broad signatures a `noise` row may never close.

    Reading lazily (not at import) lets main report a missing or broken file as a spec error
    instead of a traceback.
    """
    with open(path, "r", encoding="utf-8") as f:
        classes = json.load(f)
    return {s["label"] for s in classes["signals"] if s.get("class")}


ROW_RE = re.compile(
    r"^\| (NM-\d+) \| `([^`]*)` \| `([^`]*)` \| `([^`]*)` \| (\d{4}-\d{2}-\d{2}) \| `([^`]*)` \|\s*$",
    re.MULTILINE,
)
NM_ID_RE = re.compile(r"\| NM-(\d+) \|")
LOG_EPOCH_RE = re.compile(r"uitest-(\d+)\.log$")


def clean_line(line):
    """The line a row quotes: stripped, at most 120 chars, backticks and pipes replaced."""
    t = line.strip().replace("`", "'").replace("|", "/")
    return t[:120]


def epoch_of(path):
    """A run log's own epoch, from its name; a log named otherwise falls back to its mtime."""
    m = LOG_EPOCH_RE.search(os.path.basename(path))
    if m:
        return int(m.group(1))
    return int(os.path.getmtime(path))


def section_of(text):
    return re.search(re.escape(SECTION) + r"\n([\s\S]*?)(?=\n## |\n\Z)", text)


def parse_rows(text):
    """The table rows, keyed by signature label, each with the epoch of the log it was filed from.

    A label named twice is a spec error, so the duplicates come back too and main refuses the
    table: keyed by label, a silent later-row-wins would let one of two marks disappear.
    """
    rows = {}
    dups = []
    m = section_of(text)
    if m:
        for mm in ROW_RE.finditer(m.group(1)):
            log = mm.group(4)
            em = LOG_EPOCH_RE.search(log)
            label = mm.group(2)
            if label in rows:
                dups.append(label)
                continue
            rows[label] = {
                "id": mm.group(1),
                "mark": mm.group(6),
                "log": log,
                "log_epoch": int(em.group(1)) if em else None,
            }
    return rows, dups


def next_nm_id(text):
    """One past the highest NM id across BOTH NM tables in the file."""
    ids = [int(m.group(1)) for m in NM_ID_RE.finditer(text)]
    return max(ids) + 1 if ids else 1


NOISE_MARK = "noise — "
FIXED_MARK_RE = re.compile(r"^fixed in [0-9a-f]{7,40}$")


def mark_shape(mark):
    """The one accepted shape, or 'bad' for anything else: fail closed on a typo."""
    if mark == "open":
        return "open"
    if mark.startswith(NOISE_MARK):
        return "noise"
    if FIXED_MARK_RE.match(mark):
        return "fixed"
    return "bad"


def verdict(rows, present, newest, classes=frozenset()):
    """RED/GREEN over the present signatures. Returns (unfiled, red, tracked) label lists.

    `newest` maps a label to the newest log epoch that carries it, so a `fixed in <sha>` row can tell
    history from a recurrence without trusting a clock. A label in `classes` carries `"class": true`
    in signal_classes.json: its `noise — …` mark is refused — the ledger keys rows by label, so a
    noise mark on the class would silence every match of the broad signature for good.
    """
    unfiled, red, tracked = [], [], []
    for label in present:
        row = rows.get(label)
        if row is None:
            unfiled.append(label)
            red.append(label)
            continue
        tracked.append(label)
        shape = mark_shape(row["mark"])
        if shape == "noise" and label in classes:
            red.append(label)
            continue
        if shape == "noise":
            continue
        if shape == "fixed":
            # `fixed in <sha>`: red only when a log newer than the row's own still carries it.
            filed_at = row["log_epoch"]
            if filed_at is not None and newest.get(label, 0) <= filed_at:
                continue
        # `open` and an unrecognised mark fall straight red — a typo may never read green.
        red.append(label)
    return unfiled, red, tracked


def report(rows, first_by_label, unfiled, red, tracked, nlogs, classes=frozenset()):
    """The detail lines and the one quotable summary line."""
    redset = set(red)
    for label in unfiled:
        logname, line = first_by_label.get(label, ("?", "?"))
        print(f"signal-to-row: unfiled {label}: {line} ({logname})")
    for label in tracked:
        if label in redset:
            row = rows[label]
            shape = mark_shape(row["mark"])
            if shape == "bad":
                print(f"signal-to-row: {label} carries an unrecognised mark ({row['id']}: {row['mark']})")
            elif shape == "noise" and label in classes:
                print(
                    f"signal-to-row: {label} is a class signature, so its `noise` mark is refused "
                    f"({row['id']}: {row['mark']}) — a noise row would silence every page error"
                )
            else:
                print(f"signal-to-row: {label} is still happening ({row['id']}: {row['mark']}, log {row['log']})")
    parts = [
        f"{len(unfiled)} unfiled" + (f" ({', '.join(unfiled)})" if unfiled else ""),
        f"{len(tracked)} tracked",
        f"{nlogs} logs scanned",
    ]
    print("signal-to-row: " + ", ".join(parts))


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--file", action="store_true")
    ap.add_argument("--logs")
    ap.add_argument("--log")
    ap.add_argument("--spec", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "SPEC.md"))
    args = ap.parse_args(argv)

    if bool(args.check) == bool(args.file):
        print("signal-to-row: pass exactly one of --check or --file", file=sys.stderr)
        return 2
    if args.logs:
        if not os.path.isdir(args.logs):
            print(f"signal-to-row: no such log dir: {args.logs}", file=sys.stderr)
            return 2
        paths = sorted(glob.glob(os.path.join(args.logs, "uitest-*.log")))
    elif args.log:
        if not os.path.isfile(args.log):
            print(f"signal-to-row: no such log: {args.log}", file=sys.stderr)
            return 2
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
    try:
        classes = class_labels()
    except (OSError, ValueError, KeyError) as e:
        print(f"signal-to-row: cannot read the signal classes at {CLASSES_PATH}: {e}", file=sys.stderr)
        return 2
    rows, dups = parse_rows(text)
    if dups:
        for label in sorted(set(dups)):
            print(f"signal-to-row: {os.path.basename(args.spec)} names {label} twice in Logged signals", file=sys.stderr)
        return 2

    hits = collections.Counter()
    noise = collections.Counter()
    total = 0
    first_by_label = {}
    newest = {}
    nlogs = 0
    for path in paths:
        h, fi, n, t = scan(path)
        nlogs += 1
        hits.update(h)
        noise.update(n)
        total += t
        epoch = epoch_of(path)
        for label, line in fi.items():
            first_by_label.setdefault(label, (os.path.basename(path), line))
            newest[label] = max(newest.get(label, epoch), epoch)

    rows = parse_rows(text)[0]
    unfiled, red, tracked = verdict(rows, list(hits), newest, classes)

    if args.file and unfiled:
        nid = next_nm_id(text)
        for label in unfiled:
            logname, line = first_by_label.get(label, ("", ""))
            row = (
                f"| NM-{nid} | `{label}` | `{clean_line(line)}` | `{logname}` "
                f"| {time.strftime('%Y-%m-%d')} | `open` |"
            )
            m = section_of(text)
            lines = m.group(1).rstrip("\n").split("\n")
            insert = len(lines)
            while insert > 0 and not lines[insert - 1].startswith("|"):
                insert -= 1  # after the table's last row; any prose below the table stays below it
            lines.insert(insert, row)
            text = text[:m.start(1)] + "\n".join(lines) + "\n" + text[m.end(1):]
            print(f"signal-to-row: filed NM-{nid} for {label} ({logname})")
            nid += 1
        with open(args.spec, "w", encoding="utf-8") as f:
            f.write(text)
        rows, _ = parse_rows(text)
        unfiled, red, tracked = verdict(rows, list(hits), newest, classes)

    report(rows, first_by_label, unfiled, red, tracked, nlogs, classes)
    # Filing succeeded; the gate that fails afterwards is --check, which uitest.sh runs per suite.
    if args.file:
        return 0
    return 1 if red else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
