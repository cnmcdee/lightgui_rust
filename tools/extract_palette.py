#!/usr/bin/env python3
"""Extract the combined 600-entry palette into data/palette.json.

Sources (read-only, /opt/lightgui):
  - src/xframe_palette.h — the 562 XFrame widgets in section order,
    each with its registry index (the index the palette -> layout
    selection file carries)
  - src/model.h (kTypes) — the 38 LightGUI designer types (the palette
    buttons in ui/designer.ui, ids pal_button ... pal_plot)
  - data/registry.json  — the registry this palette must agree with
    (run tools/extract_registry.py first)

The combined palette is what LIGHTGUI_PALETTE_SELFTEST drives: 38
LightGUI buttons each add one widget, 562 XFrame buttons each write
name+index to the selection file. Total 600.

Usage: python3 tools/extract_palette.py
"""

import json
import os
import re
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import (DATA_DIR, ExtractError, fail, load_json, parse_ktypes,
                    provenance, read_source, write_json)

PALETTE_H = "src/xframe_palette.h"
GENERATOR = "python3 tools/extract_palette.py"


def parse_xframe_palette():
    text = read_source(PALETTE_H)
    m = re.search(r"kXFramePaletteCount\s*=\s*(\d+)", text)
    declared = int(m.group(1)) if m else None
    entries = re.findall(
        r'\{\s*"([^"]+)",\s*"([^"]+)",\s*(\d+)\s*\}', text)
    if not entries:
        fail("no palette entries parsed from %s" % PALETTE_H)
    return declared, [{"name": n, "section": s, "registry_index": int(i)}
                      for n, s, i in entries]


def build():
    declared, xframe = parse_xframe_palette()
    if declared is not None and declared != len(xframe):
        fail("kXFramePaletteCount=%s but %d entries parsed"
             % (declared, len(xframe)))

    # Cross-check against the registry (the authority for names/sections).
    reg_path = os.path.join(DATA_DIR, "registry.json")
    if not os.path.isfile(reg_path):
        fail("data/registry.json not found — run extract_registry.py first")
    reg = load_json(reg_path)
    by_name = {w["name"]: w for w in reg["widgets"]}
    if set(by_name) != set(e["name"] for e in xframe):
        fail("palette name set != registry name set")
    if len(set(e["name"] for e in xframe)) != len(xframe):
        fail("duplicate names in xframe palette")
    for e in xframe:
        w = by_name[e["name"]]
        if e["registry_index"] != w["index"]:
            fail("palette index mismatch for %s: palette=%d registry=%d"
                 % (e["name"], e["registry_index"], w["index"]))
        if e["section"] != w["section"]:
            fail("palette section mismatch for %s: palette=%r registry=%r"
                 % (e["name"], e["section"], w["section"]))
    # Palette order is section order (SECTIONS order, then the order
    # sections.py lists names within the section). Verify the section
    # sequence is non-decreasing in section index.
    sec_order = [s["name"] for s in reg["sections"]]
    idx_seq = [sec_order.index(e["section"]) for e in xframe]
    if idx_seq != sorted(idx_seq):
        fail("xframe palette is not in section order")

    lightgui = parse_ktypes()
    if len(lightgui) != 38:
        fail("expected 38 LightGUI types in kTypes, got %d" % len(lightgui))

    sec_counts = Counter(e["section"] for e in xframe)
    sections = [{"name": s["name"], "count": sec_counts.get(s["name"], 0)}
                for s in reg["sections"]]

    return {
        "_provenance": provenance(
            [PALETTE_H, "src/model.h", "data/registry.json"], GENERATOR),
        "total": len(lightgui) + len(xframe),
        "lightgui_count": len(lightgui),
        "xframe_count": len(xframe),
        "sections": sections,
        "lightgui": lightgui,
        "xframe": xframe,
    }


def main():
    try:
        data = build()
    except ExtractError as e:
        print("extract_palette: ERROR: %s" % e, file=sys.stderr)
        return 1
    write_json(os.path.join(DATA_DIR, "palette.json"), data)
    print("palette: %d entries (%d LightGUI + %d XFrame)"
          % (data["total"], data["lightgui_count"], data["xframe_count"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
