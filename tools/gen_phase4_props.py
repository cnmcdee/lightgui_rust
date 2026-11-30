#!/usr/bin/env python3
# gen_phase4_props.py -- Phase 4 (Inspector properties proposal 2.22 / 4.12)
# Generate the per-widget Inspector property tables for the Stock (37) and
# Instrumentation (66) families from the C++ widget headers, the single
# source of truth for what each widget exposes (getter/setter pass).
# Usage: gen_phase4_props.py <widgets-dir> {report|c|rust|caps}
import re, sys, os, glob, json, collections

MASK64 = (1 << 64) - 1
def demo_level(seed):
    x = (0x9E3779B97F4A7C15 ^ ((seed * 0xBF58476D1CE4E5B9) & MASK64)) & MASK64
    x ^= x >> 12; x &= MASK64
    x ^= (x << 25) & MASK64; x &= MASK64
    x ^= x >> 27; x &= MASK64
    v = (x * 0x2545F4914F6CDD1D) & MASK64
    return (v % 9001) / 100.0 + 5.0

def fmt_num(v):
    if v == int(v): return str(int(v))
    s = ("%.10f" % v).rstrip("0").rstrip(".")
    return s if s else "0"

def fmt_f64(v):
    # Rust float literal: in a const context an integer literal does NOT
    # infer as f64 (E0308), so always emit a '.' (e.g. 100000.0, 0.01).
    s = fmt_num(v)
    return s if ("." in s or "e" in s) else s + ".0"

def srgb_to_rgb(init):
    m = re.match(r"(?:Srgb)?\{([^}]*)\}", init)
    if not m: return None
    parts = [p.strip() for p in m.group(1).split(",")]
    if len(parts) != 3: return None
    return "rgb(%s,%s,%s)" % tuple(parts)

SETTER_RE = re.compile(r"\bvoid\s+(set_\w+)\s*\(([^)]*)\)")
MEMBER_RE = re.compile(r"\b(\w+_)\s*=\s*(\{[^}]*\}|Srgb\{[^}]*\}|-?[0-9]+\.?[0-9]*|true|false|\"[^\"]*\")")
CTOR_LEVEL_RE = re.compile(r"double level\s*=\s*xframe::inst_demo_level\((\d+)\)")
CTOR_VALUE_RE = re.compile(r"value_\s*=\s*xframe::inst_demo_value\(([^,]+),\s*([^,]+),\s*(\d+)\)")

# Setters with no Inspector prop (reason noted each line).
SKIP = {
    "set_bounds", "set_visible", "set_enabled", "set_style_name",
    "set_text",            # -> "text" prop, added to every table separately
    "set_series",          # data source, not a scalar prop (StockChart data-file covers it)
    "set_on_click", "set_on_test",  # callbacks, not props
    "set_dash",            # transient GC line-style call, no stored state; draw() resets it
    "set_bg_color",        # covered by the common "background" prop (canvas + generator
                           # fall back to set_bg_color for these classes; see Phase 4 notes)
    "set_anchor",          # single-index setter; covered by anchor-1/2/3-bar/price
    "set_pivots",          # -> set_anchors3; covered by the anchor props
    "set_high_low",        # writes anchor-1/2-price; covered by the anchor props
    "set_lamp", "set_rgb", # structs; components covered by on/brightness/red-on/...
    # New per-component setters added for Phase 4: covered by the MULTI
    # expansions below (which record these as the emission setters).
    "set_alarm_hi_hi", "set_alarm_hi", "set_alarm_lo", "set_alarm_lo_lo",
    "set_grid_rows", "set_grid_cols", "set_labels_text",
}

# Multi-value setters -> the props they expand to:
# (prop, kind, lo, hi, default-source) where default-source is
# ("member", name) | ("const", value).
MULTI = {
    "set_range": [("minimum", "Double", -100000.0, 100000.0, ("member", "min_")),
                  ("maximum", "Double", -100000.0, 100000.0, ("member", "max_"))],
    "set_y_range": [("y-min", "Double", -1000000.0, 1000000.0, ("member", "y_min_")),
                    ("y-max", "Double", -1000000.0, 1000000.0, ("member", "y_max_"))],
    "set_anchors": [("anchor-1-bar", "Int", 0.0, 100000.0, ("const", "0")),
                    ("anchor-1-price", "Double", -1000000.0, 1000000.0, ("const", "100")),
                    ("anchor-2-bar", "Int", 0.0, 100000.0, ("const", "10")),
                    ("anchor-2-price", "Double", -1000000.0, 1000000.0, ("const", "100")),
                    ("anchor-3-bar", "Int", 0.0, 100000.0, ("const", "20")),
                    ("anchor-3-price", "Double", -1000000.0, 1000000.0, ("const", "100"))],
    "set_alarm_bands": [("alarm-hi-hi", "Double", 0.0, 100.0, ("const", "95")),
                        ("alarm-hi", "Double", 0.0, 100.0, ("const", "80")),
                        ("alarm-lo", "Double", 0.0, 100.0, ("const", "20")),
                        ("alarm-lo-lo", "Double", 0.0, 100.0, ("const", "5"))],
    "set_grid": [("grid-rows", "Int", 1.0, 100.0, ("member", "rows_")),
                 ("grid-cols", "Int", 1.0, 100.0, ("member", "cols_"))],
}
# Single setters whose prop name differs from the mechanical mapping,
# or that carry a fixed range: setter -> (prop, kind, lo, hi).
SPECIAL = {
    "set_color": ("color", "Color", None, None),
    "set_text_color": ("text-color", "Color", None, None),
    "set_level_color": ("level-color", "Color", None, None),
    "set_level": ("level", "Double", 0.0, 100.0),
    "set_on": ("on", "Bool", None, None),
    "set_brightness": ("brightness", "Int", 0.0, 100.0),
    "set_all": ("all-on", "Bool", None, None),
    "set_red": ("red-on", "Bool", None, None),
    "set_green": ("green-on", "Bool", None, None),
    "set_blue": ("blue-on", "Bool", None, None),
    "set_amber": ("amber-on", "Bool", None, None),
    "set_amber_brightness": ("amber-brightness", "Int", 0.0, 100.0),
    "set_green_brightness": ("green-brightness", "Int", 0.0, 100.0),
    "set_red_brightness": ("red-brightness", "Int", 0.0, 100.0),
    "set_view_first": ("view-first", "Double", 0.0, 100000.0),
    "set_view_count": ("view-count", "Double", 0.0, 100000.0),
    "set_auto_y": ("auto-y", "Bool", None, None),
    "set_axis_w": ("axis-width", "Int", 0.0, 1000.0),
    "set_axis_h": ("axis-height", "Int", 0.0, 1000.0),
    "set_line_width": ("line-width", "Int", 0.0, 100.0),
    "set_needle_line_width": ("needle-line-width", "Int", 0.0, 100.0),
    "set_lever_line_width": ("lever-line-width", "Int", 0.0, 100.0),
    "set_pointer_line_width": ("pointer-line-width", "Int", 0.0, 100.0),
    "set_marker_line_width": ("marker-line-width", "Int", 0.0, 100.0),
    "set_decimal_places": ("decimal-places", "Int", 0.0, 2.0),
    "set_symbol": ("symbol", "Str", None, None),
    "set_labels": ("labels", "Str", None, None),
    "set_window": ("window", "Int", 2.0, 100000.0),
    "set_brick_size": ("brick-size", "Double", 0.01, 100000.0),
    "set_bins": ("bins", "Int", 2.0, 100.0),
    "set_base_value": ("base-value", "Double", -1000000.0, 1000000.0),
    "set_baseline": ("baseline", "Double", -1000000.0, 1000000.0),
    "set_flash_rate": ("flash-rate", "Double", 0.0, 1000.0),
    "set_phase": ("phase", "Bool", None, None),
    "set_horizontal": ("horizontal", "Bool", None, None),
    "set_key_in": ("key-in", "Bool", None, None),
    "set_positions": ("positions", "Int", 2.0, 4.0),
    "set_position": ("position", "Int", -1.0, 10.0),
    "set_annotation_text": ("annotation-text", "Str", None, None),
}
# Default source for single setters whose member name differs from set_X -> X_.
# None means the default is computed in default_for (demo value / struct field).
MEMBER_ALIAS = {
    "set_color": "annot_",
    "set_window": "corr_window_",
    "set_annotation_text": "text__",
    "set_positions": "positions_",
    "set_flash_rate": "flash_rate_hz_",
    "set_position": None,  # position_ (most) or pos_ (RockerSwitchDouble); see default_for
    "set_level": None,
    "set_value": None,
    "set_on": None,
    "set_brightness": None,
    "set_all": None, "set_red": None, "set_green": None,
    "set_blue": None, "set_amber": None,
    "set_amber_brightness": None, "set_green_brightness": None,
    "set_red_brightness": None,
}
WIDE_INT = (0.0, 100000.0)
WIDE_DBL = (-1000000.0, 1000000.0)

def mech_prop(setter):
    return setter[4:].replace("_", "-")

def parse_widgets(wdir):
    widgets = {}
    for pat in ("Stock*", "Inst*"):
        for d in sorted(glob.glob(os.path.join(wdir, pat))):
            name = os.path.basename(d)
            if name in ("StockData.h", "InstData.h"):
                continue
            hs = [h for h in glob.glob(os.path.join(d, "*.h"))
                  if not os.path.basename(h).startswith("main_")]
            setters, members, text = {}, {}, ""
            for h in hs:
                txt = open(h, errors="ignore").read()
                for m in SETTER_RE.finditer(txt):
                    setters.setdefault(m.group(1), m.group(2).strip())
                for m in MEMBER_RE.finditer(txt):
                    members.setdefault(m.group(1), m.group(2).strip())
                text += txt
            widgets[name] = {"setters": setters, "members": members, "text": text}
    return widgets

def default_for(widgets, w, setter, sig):
    if setter == "set_level":
        m = CTOR_LEVEL_RE.search(widgets[w]["text"])
        if m:
            return fmt_num(demo_level(int(m.group(1))))
        return "50"
    if setter == "set_value":
        if "string" in sig:
            v = widgets[w]["members"].get("value_", "")
            return v[1:-1] if v.startswith('"') else v
        m = CTOR_VALUE_RE.search(widgets[w]["text"])
        if m:
            lo_s, hi_s, seed = m.group(1), m.group(2), int(m.group(3))
            def resolve_num(s):
                s = s.strip()
                if s in ("min_", "max_"):
                    return float(widgets[w]["members"].get(s, "0"))
                return float(s)
            lo = resolve_num(lo_s)
            if hi_s.strip() == "max_value()":
                km = re.search(r"kDigits\s*=\s*(\d+)", widgets[w]["text"])
                kd = km.group(1) if km else "1"
                dp = widgets[w]["members"].get("decimal_places_", "0")
                hi = (10.0 ** int(float(kd)) - 1.0) / (10.0 ** int(float(dp)))
            else:
                hi = resolve_num(hi_s)
            return fmt_num(lo + demo_level(seed) / 100.0 * (hi - lo))
        v = widgets[w]["members"].get("value_")
        return v if v is not None else "0"
    if setter in ("set_on", "set_all", "set_red", "set_green", "set_blue", "set_amber"):
        return "false"
    if setter in ("set_brightness", "set_amber_brightness",
                  "set_green_brightness", "set_red_brightness"):
        return "100"
    if setter == "set_position":
        for cand in ("position_", "pos_"):
            if cand in widgets[w]["members"]:
                return widgets[w]["members"][cand]
        return "0"
    if setter == "set_labels":
        return "Tech|Tech|Energy"
    member = MEMBER_ALIAS.get(setter, setter[4:] + "_")
    init = widgets[w]["members"].get(member) if member else None
    if init is None:
        return None
    if init.startswith("{") or init.startswith("Srgb{"):
        return srgb_to_rgb(init)
    if init in ("true", "false"):
        return init
    if re.match(r"^-?[0-9.]+$", init):
        return fmt_num(float(init))
    if init.startswith('"'):
        return init[1:-1]
    return init

def kind_of(sig):
    if "Srgb" in sig: return "Color"
    if "bool" in sig: return "Bool"
    if "int" in sig and "double" not in sig and "string" not in sig: return "Int"
    if "double" in sig: return "Double"
    if "string" in sig: return "Str"
    return None

# Emission setter override: for MULTI/special props the setter that the
# generator (and the C live-apply dispatch) must call is NOT the struct
# setter that produced the prop. Anchor/min/max/y-min/y-max props keep
# their group setter as a capability marker; the generator special-cases
# them by prop name (set_anchor(i,...)/set_anchors3, set_range(mn,mx),
# set_y_range(lo,hi)).
EMIT_SETTER = {
    "alarm-hi-hi": "set_alarm_hi_hi", "alarm-hi": "set_alarm_hi",
    "alarm-lo": "set_alarm_lo", "alarm-lo-lo": "set_alarm_lo_lo",
    "grid-rows": "set_grid_rows", "grid-cols": "set_grid_cols",
    "labels": "set_labels_text",
}

def props_for_widget(widgets, w):
    d = widgets[w]
    props = []
    missing = []
    props.append(("text", "Str", None, None, "", "set_text"))
    for setter, sig in sorted(d["setters"].items()):
        if setter in SKIP:
            continue
        if setter in MULTI:
            for (prop, kind, lo, hi, src) in MULTI[setter]:
                if src[0] == "member":
                    init = d["members"].get(src[1])
                    default = fmt_num(float(init)) if init and re.match(r"^-?[0-9.]+$", init) else None
                else:
                    default = src[1]
                if default is None:
                    missing.append((w, prop, "no default for " + src[1]))
                    default = "0"
                props.append((prop, kind, lo, hi, default, EMIT_SETTER.get(prop, setter)))
            continue
        if setter == "set_anchors3":
            continue  # same props as set_anchors
        if setter in SPECIAL:
            prop, kind, lo, hi = SPECIAL[setter]
        else:
            prop = mech_prop(setter)
            kind = kind_of(sig)
            if kind is None:
                missing.append((w, prop, "unmapped signature: " + sig))
                continue
            lo, hi = None, None
            if kind == "Int": lo, hi = WIDE_INT
            if kind == "Double": lo, hi = WIDE_DBL
        default = default_for(widgets, w, setter, sig)
        if default is None:
            missing.append((w, prop, "no default"))
            default = "0" if kind in ("Int", "Double") else ("false" if kind == "Bool" else "")
        if setter == "set_value" and kind == "Double":
            # Spin range is the widget's own [min, max] (its set_value clamps
            # to it); LedDigits use [0, max_value()].
            mn = d["members"].get("min_")
            mx = d["members"].get("max_")
            if mn is not None and mx is not None:
                lo, hi = float(mn), float(mx)
            else:
                km = re.search(r"kDigits\s*=\s*(\d+)", d["text"])
                if km:
                    dp = d["members"].get("decimal_places_", "0")
                    lo, hi = 0.0, (10.0 ** int(km.group(1)) - 1.0) / (10.0 ** int(float(dp)))
        props.append((prop, kind, lo, hi, default, EMIT_SETTER.get(prop, setter)))
    head = props[:1]
    rest = props[1:]
    rest.sort(key=lambda p: (0 if p[1] == "Color" else 1, p[0]))
    return head + rest, missing

# Props handled by dedicated virtuals / apply code, NOT by the named_*
# dispatch in registry.h (their setter needs more than one value, or a
# pair): minimum/maximum -> set_range(mn, mx); y-min/y-max ->
# set_y_range(lo, hi); anchor-*-bar/price -> set_anchor(i, bar, price).
NAMED_SKIP_PROPS = {
    "minimum", "maximum", "y-min", "y-max",
    "anchor-1-bar", "anchor-1-price", "anchor-2-bar", "anchor-2-price",
    "anchor-3-bar", "anchor-3-price",
}

# C++ argument type per Inspector kind (for the registry.h SFINAE traits).
KIND_CTYPE = {"Color": "Srgb", "Double": "double", "Int": "int",
              "Bool": "bool", "Str": "const std::string&"}

def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()

def main():
    wdir, mode = sys.argv[1], sys.argv[2]
    widgets = parse_widgets(wdir)
    all_props, all_missing = {}, []
    for w in sorted(widgets):
        props, missing = props_for_widget(widgets, w)
        all_props[w] = props
        all_missing += missing
    if mode == "report":
        print("widgets: %d" % len(widgets))
        nprops = sum(len(v) for v in all_props.values())
        print("total props: %d (avg %.1f/widget)" % (nprops, nprops / len(widgets)))
        kinds = collections.Counter(p[1] for v in all_props.values() for p in v)
        print("kinds:", dict(kinds))
        print("distinct prop names: %d" % len({p[0] for v in all_props.values() for p in v}))
        print("missing/default problems: %d" % len(all_missing))
        for m in all_missing:
            print("  MISSING", m)
        for sample in ["StockLineChart", "StockCandlestickChart", "InstHorizontalTankLevel",
                       "InstLedRed", "InstSeg14Display1", "StockParallelChannel",
                       "InstStackLight", "InstAnalogGauge", "InstDigitalReadout"]:
            print("--- sample: %s ---" % sample)
            for p in all_props[sample]:
                print("  ", p)
        json.dump({w: [list(p) for p in v] for w, v in all_props.items()},
                  open("/tmp/phase4_props.json", "w"), indent=1, sort_keys=True)
        return
    if mode == "c":
        out = []
        out.append("// ---- Phase 4 (proposal 2.22 / 4.12): Stock + Instrumentation ----")
        out.append("// Generated by tools/gen_phase4_props.py from widgets/components/*/*.h.")
        out.append("// Do not hand-edit: re-run the script after any widget-header change.")
        for w in sorted(all_props):
            var = "phase4_" + snake(w)
            out.append("    static const std::vector<PropDef> %s = {" % var)
            for (prop, kind, lo, hi, default, setter) in all_props[w]:
                if lo is None:
                    out.append('        {"%s", K::%s, "%s"},' % (prop, kind, default))
                else:
                    out.append('        {"%s", K::%s, "%s", %s, %s},' % (
                        prop, kind, default, fmt_num(lo), fmt_num(hi)))
            out.append("    };")
        out.append("    // Dispatch: exact XFrame class names (Stock*/Inst*).")
        for w in sorted(all_props):
            out.append('    if (type == "%s") return phase4_%s;' % (w, snake(w)))
        print("\n".join(out))
        return
    if mode == "rust":
        out = []
        out.append("// ---- Phase 4 (proposal 2.22 / 4.12): Stock + Instrumentation ----")
        out.append("// Generated by tools/gen_phase4_props.py from the C++ widget headers")
        out.append("// (lightgui widgets/components/*/*.h). Do not hand-edit: re-run the")
        out.append("// script after any widget-header change. Defaults are the C++ member")
        out.append("// defaults, so a placed widget is seeded to the same values in both")
        out.append("// designers (Rust seed_defaults applies every non-empty default).")
        for w in sorted(all_props):
            const = "PHASE4_" + snake(w).upper()
            out.append("const %s: &[PropDef] = &[" % const)
            for (prop, kind, lo, hi, default, setter) in all_props[w]:
                if lo is None:
                    out.append('    PropDef::n("%s", K::%s, "%s"),' % (prop, kind, default))
                else:
                    out.append('    PropDef::r("%s", K::%s, "%s", %s, %s),' % (
                        prop, kind, default, fmt_f64(lo), fmt_f64(hi)))
            out.append("];")
        out.append("// Dispatch arms (exact XFrame class names) for props_for's match.")
        for w in sorted(all_props):
            const = "PHASE4_" + snake(w).upper()
            out.append('        "%s" => %s,' % (w, const))
        print("\n".join(out))
        return
    if mode == "caps":
        # Capability table for the generator: class -> (prop, setter) rows the
        # generic Phase-4 emission loop may emit. A prop is emittable only
        # when it is in the widget's Inspector table (same data).
        out = []
        out.append("// Phase 4 capability table (generated by tools/gen_phase4_props.py).")
        out.append("// (prop, setter) rows the generator may emit for a class; the arg")
        out.append("// form comes from the Inspector table's kind for that prop.")
        for w in sorted(all_props):
            rows = []
            for (prop, kind, lo, hi, default, setter) in all_props[w]:
                if prop == "text":
                    continue  # text is emitted by the shared path, not here
                rows.append('{"%s", "%s"}' % (prop, setter))
            out.append('    {"%s", {%s}},' % (w, ", ".join(rows)))
        print("\n".join(out))
        return
    if mode == "caps_rs":
        # Same capability table as "caps", in Rust syntax for
        # crates/lightgui-gen/src/gen.rs (PHASE4_CAPS).
        out = []
        out.append("// Phase 4 capability table (generated by tools/gen_phase4_props.py).")
        out.append("// (prop, setter) rows the generator may emit for a class; the arg")
        out.append("// form comes from the Inspector table's kind for that prop.")
        for w in sorted(all_props):
            rows = []
            for (prop, kind, lo, hi, default, setter) in all_props[w]:
                if prop == "text":
                    continue  # text is emitted by the shared path, not here
                rows.append('("%s", "%s")' % (prop, setter))
            out.append('    ("%s", &[%s]),' % (w, ", ".join(rows)))
        print("\n".join(out))
        return
    if mode == "bg_rs":
        # Same bg list as "bg", in Rust syntax (PHASE4_BG_COLOR).
        out = []
        out.append("// Phase 4: classes with set_bg_color(Srgb) (generated by")
        out.append("// tools/gen_phase4_props.py). The common \"background\"")
        out.append("// prop is emitted through set_bg_color for these.")
        for w in sorted(widgets):
            if "set_bg_color" in widgets[w]["setters"]:
                out.append('    "%s",' % w)
        print("\n".join(out))
        return
    if mode == "registry":
        # Named dispatch for the C++ live-apply path (widgets/common/registry.h):
        # 8 IWidget virtuals + one SFINAE trait per distinct Phase-4 setter +
        # Holder overrides with if-chains over (prop -> setter). The trait
        # signature follows the prop kind. set_value(string) gets its own
        # trait (has_set_value is the double form, Phase 1); set_position(int)
        # reuses has_set_position_int (Phase 3). Props in NAMED_SKIP_PROPS
        # are handled by dedicated virtuals (set_range / set_y_range /
        # set_anchor), not by named dispatch.
        import os
        reg = os.path.join(os.path.dirname(os.path.dirname(wdir)),
                           "widgets", "common", "registry.h")
        reg_text = open(reg).read()
        existing_traits = set(re.findall(r"struct (has_\w+) :", reg_text))
        by_kind = {}   # (prop, kind) -> setter; one setter per (prop, kind)
        conflicts = []
        for w, props in all_props.items():
            for (prop, kind, lo, hi, default, setter) in props:
                if prop in NAMED_SKIP_PROPS or prop == "text":
                    continue
                key = (prop, kind)
                if key in by_kind and by_kind[key] != setter:
                    conflicts.append((key, by_kind[key], setter))
                by_kind[key] = setter
        if conflicts:
            print("CONFLICTS (same prop/kind, different setters):", file=sys.stderr)
            for c in sorted(set(conflicts)):
                print("  ", c, file=sys.stderr)
            sys.exit(3)

        def trait_for(setter, kind):
            if setter == "set_value" and kind == "Str":
                return "has_set_value_str"
            if setter == "set_position" and kind == "Int":
                return "has_set_position_int"
            if setter == "set_value" and kind == "Double":
                return "has_set_value"
            return "has_set_" + setter[4:]

        # Traits to emit: distinct setters, minus ones already in registry.h.
        need = {}  # trait -> (setter, ctype)
        for (prop, kind), setter in sorted(by_kind.items()):
            need[trait_for(setter, kind)] = (setter, KIND_CTYPE[kind])
        need["has_set_bg_color"] = ("set_bg_color", "Srgb")
        need["has_set_anchor"] = ("set_anchor", "int, int, double")
        need["has_set_y_range"] = ("set_y_range", "double, double")
        out = []
        out.append("// ===== Phase 4 IWidget virtuals (insert before get_text) =====")
        out.append("    // Phase 4: Stock/Instrumentation families (proposal 2.22, Flag 12).")
        out.append("    // Named dispatch: the Inspector passes the prop name and the")
        out.append("    // Holder forwards to the widget's real setter. Default no-op,")
        out.append("    // false = no such setter.")
        out.append("    virtual bool set_named_color(const std::string&, Srgb) { return false; }")
        out.append("    virtual bool set_named_double(const std::string&, double) { return false; }")
        out.append("    virtual bool set_named_int(const std::string&, int) { return false; }")
        out.append("    virtual bool set_named_bool(const std::string&, bool) { return false; }")
        out.append("    virtual bool set_named_string(const std::string&, const std::string&) { return false; }")
        out.append("    virtual bool set_y_range(double, double) { return false; }")
        out.append("    virtual bool set_anchor(int, int, double) { return false; }")
        out.append("    virtual bool set_value_str(const std::string&) { return false; }")
        out.append("// ===== Phase 4 detail traits (insert before namespace detail close) =====")
        for trait in sorted(need):
            if trait in existing_traits:
                continue
            setter, ctype = need[trait]
            out.append("template <typename, typename = void>")
            out.append("struct %s : std::false_type {};" % trait)
            out.append("template <typename T>")
            out.append("struct %s<T, std::void_t<decltype(static_cast<void (T::*)(%s)>(&T::%s))>> : std::true_type {};" % (trait, ctype, setter))
        out.append("// ===== Phase 4 Holder overrides (insert before get_text override) =====")
        groups = {"Color": ("set_named_color", "Srgb c", "c"),
                  "Double": ("set_named_double", "double v", "v"),
                  "Int": ("set_named_int", "int v", "v"),
                  "Bool": ("set_named_bool", "bool v", "v"),
                  "Str": ("set_named_string", "const std::string& v", "v")}
        for kind in ("Color", "Double", "Int", "Bool", "Str"):
            vname, arg, var = groups[kind]
            out.append("    bool %s(const std::string& name, %s) override {" % (vname, arg))
            branches = []
            if kind == "Color":
                branches.append(("bg-color", "set_bg_color", "has_set_bg_color"))
            for (prop, k), setter in sorted(by_kind.items()):
                if k == kind:
                    branches.append((prop, setter, trait_for(setter, kind)))
            for prop, setter, trait in branches:
                out.append('        if (name == "%s") {' % prop)
                out.append("            if constexpr (detail::%s<T>::value) {" % trait)
                out.append("                w.%s(%s);" % (setter, var))
                out.append("                return true;")
                out.append("            }")
                out.append("        }")
            out.append("        return false;")
            out.append("    }")
        out.append("    bool set_y_range(double lo, double hi) override {")
        out.append("        if constexpr (detail::has_set_y_range<T>::value) {")
        out.append("            w.set_y_range(lo, hi);")
        out.append("            return true;")
        out.append("        }")
        out.append("        return false;")
        out.append("    }")
        out.append("    bool set_anchor(int i, int bar, double price) override {")
        out.append("        if constexpr (detail::has_set_anchor<T>::value) {")
        out.append("            w.set_anchor(i, bar, price);")
        out.append("            return true;")
        out.append("        }")
        out.append("        return false;")
        out.append("    }")
        out.append("    bool set_value_str(const std::string& v) override {")
        out.append("        if constexpr (detail::has_set_value_str<T>::value) {")
        out.append("            w.set_value(v);")
        out.append("            return true;")
        out.append("        }")
        out.append("        return false;")
        out.append("    }")
        print("\n".join(out))
        return
    if mode == "bg":
        # Classes whose widget has set_bg_color(Srgb): the generator (and
        # the canvas background path) fall back to it for the common
        # "background" prop instead of a style clone.
        out = []
        out.append("// Phase 4: classes with set_bg_color(Srgb) (generated by")
        out.append("// tools/gen_phase4_props.py). The common \"background\"")
        out.append("// prop is emitted through set_bg_color for these.")
        out.append("static const std::vector<std::string> kPhase4BgColor = {")
        for w in sorted(widgets):
            if "set_bg_color" in widgets[w]["setters"]:
                out.append('    "%s",' % w)
        out.append("};")
        print("\n".join(out))
        return
    print("unknown mode: " + mode, file=sys.stderr)
    sys.exit(2)

if __name__ == "__main__":
    main()
