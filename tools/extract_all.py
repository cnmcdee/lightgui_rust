#!/usr/bin/env python3
"""Regenerate every data table from the C++ sources (data/*.json).

Runs the five extractors in dependency order:
  registry -> palette, props, events, indicators
(palette cross-checks the registry; the others are independent but
run after it for a stable order).

Usage: python3 tools/extract_all.py   (or: make regen)
"""

import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
EXTRACTORS = [
    "extract_registry.py",
    "extract_palette.py",
    "extract_props.py",
    "extract_events.py",
    "extract_indicators.py",
]


def main():
    env = dict(os.environ)
    for name in EXTRACTORS:
        r = subprocess.run([sys.executable, os.path.join(HERE, name)],
                           env=env)
        if r.returncode != 0:
            print("extract_all: %s FAILED" % name, file=sys.stderr)
            return r.returncode
    print("extract_all: all data tables regenerated")
    return 0


if __name__ == "__main__":
    sys.exit(main())
