"""Turns the package sizes that KiCad's footprint library was made from into the input of `ecad-make`.

Usage: python3 -I scripts/package-sizes.py <kicad-footprint-generator> > sizes.json     (needs PyYAML)

One entry for each package: its family, the name of its footprint, and its sizes. What our engine has no way to say
is written with the reason instead, so that the comparison can count it.
"""

import json
import pathlib
import re
import sys

import yaml

data = pathlib.Path(sys.argv[1]) / "data"


def size(what, name=None):
    """As text that `Size` reads: least/usual/most."""
    if name is not None:
        parts = {end: what.get(f"{name}_{end}") for end in ("min", "max", "tol")}
        if any(part is not None for part in parts.values()):
            what = {"minimum": parts["min"], "maximum": parts["max"], "tolerance": parts["tol"], "nominal": what.get(name)}
        else:
            what = what[name]
    if not isinstance(what, dict):
        text = str(what).replace(" ", "").replace("...", "..")
        under_first = re.fullmatch(r"([\d.]+)(-[\d.]+)(\+[\d.]+)", text)
        return under_first[1] + under_first[3] + under_first[2] if under_first else text.replace("..", "/")
    usual, least, most, off = (what.get(key) for key in ("nominal", "minimum", "maximum", "tolerance"))
    if usual is None:
        usual = least if most is None else most if least is None else (least + most) / 2
    if least is None or most is None:
        low, high = off if isinstance(off, list) else (off or 0, off or 0)
        if high < 0:
            low, high = high, low
        least, most = usual - abs(low), usual + abs(high)
    return f"{least:.4f}/{usual:.4f}/{most:.4f}"


def pair(what, name):
    x, y = f"{name}_x", f"{name}_y"
    first = size(what, x)
    return [first, size(what, y) if any(key.startswith(y) for key in what) else first]


# Set by hand in the generator, against its own formula, or a shape that ours doesn't make.
BY_HAND = {
    "pad_overrides": "pads set one by one",
    "heel_reduction": "heel set by hand",
    "edge_heel_reduction": "heel set by hand",
    "pad_to_pad_min_x_overwrite": "gap set by hand",
    "pad_to_pad_max_x_overwrite": "span set by hand",
    "pad_size_y_overwrite": "width set by hand",
    "hidden_pins": "numbers kept for absent pins",
    "force_small_pitch_ipc_definition": "table set by hand",
    "lead_shape_custom": "leads of their own shape",
    "secondary_layouts": "two grids in one",
    "staggered": "staggered balls",
    "pad_numbers": "numbers set by hand",
}


def sides(what, family):
    for key, why in BY_HAND.items():
        if key in what:
            raise ValueError(why)
    if str(what.get("lead_shape")) in ("cshaped", "custom") or family == "soj":
        raise ValueError("leads bent under the body")
    columns, rows = what.get("num_pins_x", 0), what.get("num_pins_y", 0)
    package = {
        "body": pair(what, "body_size"),
        "sides": [rows, columns, rows, columns],
        "pitch": what["pitch"],
        "density": {"least": "least", "most": "most"}.get(what.get("ipc_density"), "nominal"),
        "missing": [str(pin) for pin in what.get("deleted_pins", [])],
    }
    if "pad_width" in what:
        x, y = (what.get(f"pad_center_to_center_{axis}", 0) for axis in "xy")
        package["land"] = {"length": what["pad_length"], "width": what["pad_width"], "apart": [x or y, y or x]}
    else:
        for ours, theirs in (("lead_length", "lead_len"), ("lead_width", "lead_width")):
            split = [f"{theirs}_H", f"{theirs}_V"]
            package[ours] = [size(what, key) for key in split] if split[0] in what else size(what, theirs)
    if "overall_size_x" in what or "overall_size_y" in what:
        package["style"] = "flat_lead" if what.get("lead_type") == "flat_lead" else "gull_wing"
        package["span"] = pair(what, "overall_size") if "overall_size_x" in what else [size(what, "overall_size_y")] * 2
    else:
        package["style"] = "no_lead"
        if any(key.startswith(("lead_center", "lead_inside", "body_to_inside")) for key in what):
            raise ValueError("leads given by their middle or inner end")
        if "lead_to_edge" in what:
            package["edge"] = size(what, "lead_to_edge")
        elif what.get("ipc_class") == "qfn_pull_back":
            raise ValueError("pulled back without saying how far")
    if what.get("suffix") == "_ClockwisePinNumbering":
        package |= {"clockwise": True, "first": 6}
    if "EP_size_x" in what or "EP_size_x_overwrite" in what:
        axes = [size(what[key]) if (key := f"EP_size_{axis}_overwrite") in what else size(what, f"EP_size_{axis}") for axis in "xy"]
        at = [what.get(f"EP_center_{axis}", 0) for axis in "xy"]
        package["exposed"] = {"size": axes, "at": [a["nominal"] if isinstance(a, dict) else a for a in at]}
    return package


LETTERS = "ABCDEFGHJKLMNPRTUVWY"


def row_name(row):
    return (LETTERS[row // 20 - 1] if row >= 20 else "") + LETTERS[row % 20]


def balls(what, _family):
    for key in ("secondary_layouts", "staggered", "first_ball", "area_skips", "pad_numbers", "offset_x", "offset_y"):
        if key in what:
            raise ValueError("balls off the grid or numbered from elsewhere")
    missing = [str(ball).upper() for ball in what.get("pad_skips", [])]
    for row, skipped in enumerate(what.get("row_skips", [])):
        for column in skipped:
            span = range(column[0], column[1]) if isinstance(column, list) else [column]
            missing += [f"{row_name(row)}{n}" for n in span]
    package = {
        "style": "balls",
        "body": pair(what, "body_size"),
        "columns": what["layout_x"],
        "rows": what["layout_y"],
        "pitch": what.get("pitch_y", what.get("pitch")),
        "column_pitch": what.get("pitch_x", what.get("pitch")),
        "missing": missing,
    }
    if what.get("ball_type") == "non-collapsible":
        package["style"] = "lands"
    if "pad_diameter" in what or "pad_size" in what:
        wide = what.get("pad_diameter", what.get("pad_size"))
        if isinstance(wide, list):
            raise ValueError("pads that aren't round")
        package["land"] = {"length": wide, "width": wide}
    else:
        package["lead_width"] = size(what, "ball_diameter")
    return package


def whole(parts, what):
    """With what it takes over from another package."""
    return {**whole(parts, parts[what["inherit"]]), **what} if "inherit" in what else what


def packages(folder, build, families):
    for path in sorted((data / "package" / folder).glob("*.yaml")):
        if path.name.startswith("cq_"):
            continue
        parts = yaml.safe_load(path.read_text())
        defaults = parts.pop("default_parameters", {})
        for name, what in parts.items():
            if not isinstance(what, dict) or name.startswith("defaults"):
                continue
            what = {**defaults, **whole(parts, what)}
            entry = {"family": families(path.stem), "names": [name]}
            try:
                entry["package"] = build(what, path.stem)
            except (KeyError, ValueError) as why:
                entry["skipped"] = str(why)
            yield entry


def gull_wings(stem):
    return "QFP" if "qfp" in stem else "SOIC, SSOP, TSSOP" if "so" in stem and "tsop-" not in stem and stem not in ("sot", "tsot") else "TSOP" if "tsop" in stem else "SOT-23 and alike"


# The definitions of `src/generators/SMD_2terminal_chip_molded/part_definitions.yaml`: prefix, files and kind.
CHIPS = [
    ("R", ["resistor_chip", "resistor_chip_smaller_0603", "resistor_chip_wide_body", "default_chip_smaller_0402"], "chip"),
    ("C", ["capacitor_chip", "capacitor_chip_smaller_0603", "default_chip_smaller_0402"], "chip"),
    ("L", ["default_chip", "default_chip_smaller_0603", "default_chip_smaller_0402", "inductor"], "chip"),
    ("D", ["default_chip", "default_chip_smaller_0603", "default_chip_smaller_0402", "diode"], "chip"),
    ("LED", ["default_chip", "default_chip_smaller_0603", "default_chip_smaller_0402"], "chip"),
    ("CP", ["capacitor_tantalum"], "folded"),
]


def chips():
    for prefix, files, style in CHIPS:
        found = {}
        for file in files:
            found.update(yaml.safe_load((data / "SMD_2terminal_chip_molded" / f"{file}.yaml").read_text()))
        for what in found.values():
            metric = what["code_metric"]
            name = f"{prefix}_{what.get('code_imperial')}_{metric}Metric"
            if style == "folded":
                name = f"CP_EIA-{metric}_{what['code_letter']}"
            entry = {"family": "Tantalum" if style == "folded" else "Chips", "names": [name]}
            if "terminator_spacing" in what:
                yield {**entry, "skipped": "ends given by the gap between them"}
                continue
            entry["package"] = {
                "style": style,
                "body": [size(what["body_length"]), size(what["body_width"])],
                "lead_length": size(what["terminal_length"]),
            }
            if "terminal_width" in what:
                entry["package"]["lead_width"] = size(what["terminal_width"])
            yield entry


def through_hole():
    """From the pins themselves: 0.64 mm square ones at 2.54 mm, by the usual drawings, and so on."""
    for pitch, square in ((2.54, 0.64), (2.0, 0.5), (1.27, 0.4)):
        for columns in (1, 2):
            for rows in range(2, 41):
                yield {
                    "family": "Pin headers",
                    "names": [f"PinHeader_{columns}x{rows:02}_P{pitch:.2f}mm_Vertical"],
                    "package": {"style": "holes", "columns": columns, "rows": rows, "pitch": pitch, "lead_width": round(square * 2**0.5, 3)},
                }
    # JEDEC MS-001: leads 0.36 to 0.56 mm wide and 0.2 to 0.36 thick.
    for apart in (7.62, 10.16, 15.24):
        for pins in range(4, 66, 2):
            yield {
                "family": "DIP",
                "names": [f"DIP-{pins}_W{apart:.2f}mm"],
                "package": {"style": "holes", "around": True, "columns": 2, "rows": pins // 2, "pitch": 2.54, "column_pitch": apart, "lead_width": 0.6},
            }


def no_leads(stem):
    return "LGA and others without leads" if not stem.startswith(("qfn", "dfn")) else "DFN, SON" if stem.startswith("dfn") else "QFN"


entries = [
    *chips(),
    *packages("gullwing", sides, gull_wings),
    *packages("no_lead", sides, no_leads),
    *packages("grid_array", balls, lambda stem: "BGA, CSP"),
    *through_hole(),
]
json.dump(entries, sys.stdout, indent=1)
