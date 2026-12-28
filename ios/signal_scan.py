#!/usr/bin/env python3
"""signal_scan.py — the scanner behind log-scan.py and signal-to-row.py.

The signatures (SIGNALS), the noise list (NOISE) and the class labels (SIGNAL_CLASSES) live verbatim in `signal_classes.json`
beside this file, so the repo holds the one copy and every tool reads the same table. A noise
line is counted as noise and is never also a signal — the same precedence log-scan.py has always
had — so a tool can swap this module in without changing a verdict.

Importable:

    from signal_scan import scan, summary
    hits, first, noise, total = scan("build/check-CratarrUITests.run.log")
    print(summary(hits, noise, total))

Command line (same output as log-scan.py, so existing notes still read correctly):

    python3 signal_scan.py <log> [--quiet]

Exit 1 when a signal is present, 2 when the log does not exist.
"""
import collections
import json
import os
import re
import sys

_HERE = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(_HERE, "signal_classes.json"), "r", encoding="utf-8") as _f:
    _CLASSES = json.load(_f)

# (label, regex, why it matters). Only lines that mean the PRODUCT did something wrong belong here.
SIGNALS = [(s["label"], s["regex"], s["why"]) for s in _CLASSES["signals"]]

# Labels whose signature is a class (`"class": true`): the one source of truth signal-to-row.py reads.
SIGNAL_CLASSES = {s["label"] for s in _CLASSES["signals"] if s.get("class")}

# Lines that are loud and mean nothing about the product. Counted, never reported.
NOISE = [(n["regex"], n["why"]) for n in _CLASSES["noise"]]

NOISE_RE = [(re.compile(rx), why) for rx, why in NOISE]


def scan(path):
    """Read one log. Returns (hits, first, noise, total): a Counter per signature label, the
    first offending line per label, a Counter per noise reason, and the line count."""
    hits = collections.Counter()
    first = {}
    noise = collections.Counter()
    total = 0
    with open(path, "r", errors="replace") as f:
        for line in f:
            total += 1
            if any(p.search(line) for p, _ in NOISE_RE):
                for p, why in NOISE_RE:
                    if p.search(line):
                        noise[why] += 1
                        break
                continue
            for label, rx, _why in SIGNALS:
                if re.search(rx, line):
                    hits[label] += 1
                    first.setdefault(label, line.strip()[:200])
                    break
    return hits, first, noise, total


def summary(hits, noise, total):
    """The one-line verdict, in log-scan.py's format."""
    sig = sum(hits.values())
    detail = ", ".join(f"{k}×{v}" for k, v in hits.most_common(6))
    return (f"log-scan: {sig} signal(s), {sum(noise.values())} noise line(s), {total} total"
            + (f" [{detail}]" if detail else ""))


def main(argv):
    paths = [a for a in argv if not a.startswith("-")]
    if not paths:
        print("usage: signal_scan.py <logfile> [--quiet]")
        return 2
    path = paths[0]
    quiet = "--quiet" in argv
    try:
        hits, first, noise, total = scan(path)
    except FileNotFoundError:
        print(f"signal-scan: no such log: {path}")
        return 2
    print(summary(hits, noise, total))
    sig = sum(hits.values())
    if sig and not quiet:
        for label, line in first.items():
            print(f"  {label}: {line}")
        print("  A green suite over these lines is not a passing run — file it with signal-to-row.py.")
    return 1 if sig else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
