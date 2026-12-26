"""Draws the diagrams of docs/SIMULATION.md into docs/images, for light and dark pages.

    python3 scripts/heat-diagrams.py

Our figures are read from the page's own table, so run it again whenever that changes.
"""
import pathlib, re

ROOT = pathlib.Path(__file__).resolve().parent.parent
FONT = "-apple-system,BlinkMacSystemFont,'Segoe UI','Noto Sans',Helvetica,Arial,sans-serif"
COLOURS = {
    "light": dict(page="#ffffff", ink="#1f2328", quiet="#59636e", band="#eef1f4", ours="#2a78d6", theirs="#818b98",
                  heat="#c2410c", body="#d5dae0", metal="#d9a441", board="#dcebd9", chip="#59636e"),
    "dark": dict(page="#0d1117", ink="#f0f6fc", quiet="#9198a1", band="#1b212a", ours="#4c94ee", theirs="#7d8590",
                 heat="#ff8a4c", body="#343c47", metal="#b98a32", board="#20352a", chip="#9198a1"),
}

LARGE, SMALL = "Eveloy, large board", "Eveloy, small board"


def letters(which, case):
    return [(LARGE, case.format(letter)) for letter in which]


# How many kelvin the others were off, as their authors give it, in the order of the cases. Flotherm on the boards of
# Eveloy: her thesis (https://doras.dcu.ie/17432/), tables 5.2, 5.5, 5.6, 6.1, 6.2, 7.1 to 7.3 and 7.6. The SO-8 in
# still air: Lohan and others, 1999. TRM: https://www.adam-research.de/pdfs/TRM_CaseStudy2.pdf.
GROUPS = [
    ("Large board, still air",
     letters("CFGHIJKM", "only {} of 15 on, still air") + letters("ABCDEFGHIJKLMNO", "{}, 15 on, still air"),
     {"Flotherm": [1.9, 1.9, 4.1, 2.9, 1.6, .1, 1.5, 1.5, 4.8, 5.4, 5.3, 5.6, 5.3, 4.7, 4.1, 5.2, 7.4, 2.1, 3.9, 3.4,
                   5.5, 4.9, 3.4]}),
    ("Large board, one part on, wind",
     letters("H", "{} alone, 2 m/s") + letters("H", "{} alone, 4 m/s")
     + letters("AFGHIJK", "only {} of 15 on, 2 m/s") + letters("AFGHIJK", "only {} of 15 on, 4 m/s"),
     {"Flotherm, laminar": [5.1, 4.9, 7.7, 7.3, 7.1, 4.8, 4.3, -.9, 6.9, 9.3, 8.7, 6.7, 3.9, 4.7, .4, 8.6],
      "Flotherm, k-ε": [4.9, 5.3, 6.3, 6.1, 6.6, 5.1, 4.3, -.8, 5.6, 6.6, 6.6, 6.3, 3.7, 4.9, .4, 6.7],
      "Flotherm, LVEL": [2.2, 3.1, 3.1, 2.9, 2.8, 1.4, 1.7, -2.9, 2.3, 4.5, 4.3, 3.5, 1.7, 3.0, -1.2, 4.2]}),
    ("Large board, all 15 on, wind", letters("ABCDEFGHIJKLNO", "{}, 15 on, 4 m/s"),
     {"Flotherm, laminar": [8.8, 8.9, 8.4, 7.4, 5.5, 7.9, 8.8, 7.3, 8.8, 4.5, 8.6, 8.0, 7.7, 5.5],
      "Flotherm, k-ε": [6.0, 6.9, 5.5, 4.7, 4.0, 5.4, 7.7, 5.7, 7.2, 2.9, 6.3, 7.2, 6.7, 4.6],
      "Flotherm, LVEL": [3.7, 2.1, 0, -.7, -2.1, 2.8, 2.2, -.2, .8, -3.3, 3.5, 1.4, 1.4, -1.4]}),
    ("Small board, one part (its copper is inferred)",
     [(SMALL, "design II, " + air) for air in ("still air", "1 m/s", "2 m/s", "4 m/s")]
     + [(SMALL, "design III, " + air) for air in ("still air", "2 m/s", "4 m/s")],
     {"Flotherm": [-2.3, -2.1, -1.7, 2.0, -1.9, -2.0, 2.1]}),
    ("SO-8 alone, still air and wind",
     [("Nokia", f"SO-8, {layers}, 0.5 W{air}") for layers in ("1 layer", "4 layers")
      for air in ("", ", 2 m/s", ", 5 m/s")] + [("Nokia", "SO-8, 8 layers, 0.5 W")],
     {"Flotherm": [-3.1, -5.0, -3.6, 3.2, 6.2, 1.6, 1.5]}),
    ("208 leads alone, 2 m/s", [("Eveloy, 208 leads", "208 leads, 2 m/s")], {"Flotherm": [-1.0]}),
    ("Tracks of Brooks and Adam",
     [("Brooks and Adam", f"{mil} mil, {place}, {amps} A")
      for mil, amps in ((27, "4.75"), (27, "6.65"), (200, "4.75"), (200, "8.55")) for place in ("track", "via")],
     {"TRM, tuned to them": [6, 5.5, 4, 3, -.5, -.5, -.5, .5]}),
]


def table():
    """Measured and calculated rise of every case on the page."""
    rows = {}
    for line in (ROOT / "docs/SIMULATION.md").read_text().splitlines():
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if line.startswith("| ") and len(cells) == 5 and "±" in cells[3]:
            rows[cells[0], cells[1]] = float(cells[2].split()[0]), float(cells[3].split()[0])
    return rows


def text(x, y, words, fill, size=13, anchor="start", weight=400):
    return f'<text x="{x:g}" y="{y:g}" fill="{fill}" font-size="{size}" text-anchor="{anchor}" font-weight="{weight}">{words}</text>'


def svg(width, height, label, parts, c):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" '
            f'font-family="{FONT}" role="img" aria-label="{label}">'
            f'<rect width="{width}" height="{height}" fill="{c["page"]}"/>' + "".join(parts) + "</svg>\n")


def compared(c):
    """One dot for each measured case, ours above those of the other programs."""
    rows = table()
    left, right, width = 170, 690, 760
    at = lambda percent: left + (percent + 30) / 60 * (right - left)
    out, y = [text(8, 20, "Each dot is one measured case. Left is too cool, right too hot. The band is the 10 % target.",
                   c["quiet"]), text(width - 8, 40, "average size of the error", c["quiet"], 11, "end")], 34
    for name, cases, others in GROUPS:
        y += 24
        out.append(text(8, y, name, c["ink"], weight=600))
        out.append(text(width - 8, y, f"{len(cases)} case{'s' * (len(cases) > 1)}", c["quiet"], 11, "end"))
        measured = [rows[case][0] for case in cases]
        lines = {"Kestrel": [(rows[case][1] / rows[case][0] - 1) * 100 for case in cases]}
        for who, off in others.items():
            assert len(off) == len(cases), name
            lines[who] = [kelvin / rise * 100 for kelvin, rise in zip(off, measured)]
        y += 8
        out.append(f'<rect x="{at(-10):g}" y="{y}" width="{at(10) - at(-10):g}" height="{22 * len(lines)}" fill="{c["band"]}"/>')
        out.append(f'<path d="M{at(0):g} {y}v{22 * len(lines)}" stroke="{c["quiet"]}"/>')
        for who, errors in lines.items():
            ours = who == "Kestrel"
            ink, weight = (c["ink"], 600) if ours else (c["quiet"], 400)
            out.append(text(8, y + 15.5, who, ink, weight=weight))
            out += [f'<circle cx="{at(e):.1f}" cy="{y + 11}" r="4.5" fill="{c["ours" if ours else "theirs"]}" '
                    f'stroke="{c["page"]}"/>' for e in errors]
            mean = sum(map(abs, errors)) / len(errors)
            out.append(text(width - 8, y + 15.5, f"{mean:.0f} %", ink, anchor="end", weight=weight))
            y += 22
    y += 18
    for percent in (-20, -10, 0, 10, 20):
        words = f"{percent:+d} %".replace("-", "−") if percent else "0"
        out.append(text(at(percent), y, words, c["quiet"], 11, "middle"))
    return svg(width, y + 12, "Error of Kestrel, Flotherm and TRM on measured boards", out, c)


def ways(c):
    """A part on a board, cut open, with every way its heat takes."""
    def box(x, y, w, h, fill, round=0):
        return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{round}" fill="{fill}"/>'

    def arrow(path):
        return f'<path d="{path}" fill="none" stroke="{c["heat"]}" stroke-width="2.5" marker-end="url(#tip)"/>'

    lead = lambda side: (f'<path d="M{380 + side * 118} 118h{side * 26}v54.5h{side * 40}" fill="none" '
                         f'stroke="{c["metal"]}" stroke-width="9" stroke-linejoin="round"/>')
    out = [
        f'<defs><marker id="tip" viewBox="0 0 8 8" refX="6" refY="4" markerWidth="5" markerHeight="5" orient="auto">'
        f'<path d="M0 0L8 4L0 8z" fill="{c["heat"]}"/></marker></defs>',
        box(60, 184, 640, 44, c["board"]), box(60, 177, 260, 7, c["metal"]), box(440, 177, 260, 7, c["metal"]),
        box(60, 228, 640, 7, c["metal"]),
        lead(-1), lead(1),
        box(260, 78, 240, 84, c["body"], 5), box(345, 112, 70, 14, c["chip"], 2),
        text(380, 104, "chip", c["ink"], 12, "middle"),
        arrow("M320 72V46"), arrow("M380 72V46"), arrow("M440 72V46"),
        text(380, 32, "from the top, to the air and as radiation", c["ink"], anchor="middle"),
        arrow("M256 94H214"), arrow("M504 94H546"), text(206, 98, "from the sides", c["ink"], anchor="end"),
        arrow("M340 119H268"), arrow("M420 119H492"), text(550, 140, "through the leads", c["ink"]),
        arrow("M380 130V182"), text(389, 175, "across the gap", c["ink"], 11),
        arrow("M176 168H112"), arrow("M584 168H648"), text(92, 156, "along the copper", c["ink"]),
        arrow("M330 190V222"), arrow("M430 190V222"), text(442, 211, "through the laminate", c["ink"]),
        arrow("M80 172V136"), arrow("M680 172V136"),
        arrow("M80 240V266"), arrow("M380 240V266"), arrow("M680 240V266"),
        text(380, 288, "from both faces of the board to the air, which gets warmer on its way over the board", c["ink"],
             anchor="middle"),
    ]
    return svg(760, 304, "The ways heat takes from a chip through its part and the board to the air", out, c)


for shade, colours in COLOURS.items():
    for name, draw in (("heat-compared", compared), ("heat-ways", ways)):
        (ROOT / f"docs/images/{name}-{shade}.svg").write_text(draw(colours))
