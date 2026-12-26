"""What one measured temperature does for the others, on every board in docs/SIMULATION.md that was measured more than once.

    cargo test --release -p ecad-sim --test measured -- --ignored --nocapture --test-threads=1 > measured.log
    python3 crates/sim/tests/after_one_reading.py measured.log

For each board it takes the hottest case as the reading, and corrects the other cases by the formula of
`src/heat/readings.rs`. Those are other places on the board, or the same place with another load or other air. The figures
of the hottest cases themselves are left out, since they were given. It shares no code with the crate.

A case is inside its range when the range and the limit of the measurement itself, 2 °C or 2 %, together reach from one
figure to the other. Both have to count when a model is held against a measurement (ASME V&V 20). The last column
but one leaves it out.
"""

import math
import re
import sys
from collections import defaultdict

READ = 2.0, 0.02  # °C and the share of it, whichever is more
ROOM = 20.0  # °C, near enough to turn a rise into what the camera or thermocouple shows

BOARD = {  # which board a case is on, for the sources that measured one more than once
    "Chalmers": lambda case: "one",
    "Eveloy, large board": lambda case: "one",
    "Utah State": lambda case: "one",
    "onsemi AND8222": lambda case: "one",
    "Brooks and Adam": lambda case: case.split(",")[0],
    "Eveloy, small board": lambda case: case.split(",")[0],
    "IPC-2152": lambda case: case.split(",")[0],
    "Nokia": lambda case: case.split(",")[1].strip(),
    "Semikron": lambda case: case.split(",")[0],
}


def part(source, case):
    """The part whose inside was measured. For the only source with places round a part, that."""
    if source == "Eveloy, large board":
        return (re.match(r"only (\w)", case) or re.match(r"(\w)", case))[1]
    if source in ("Nokia", "Eveloy, small board"):
        return "the part"
    if source == "Utah State" and "resistor" not in case:
        return None
    return case.split(",")[0] if source == "Utah State" else "the board round it"


def boards(lines):
    cases, shares = [], {}
    for line in lines:
        if found := re.search(r"SHARES \| ([^|]+) \| ([^|]+) \| \[(.*)\]", line):
            shares[found[1], found[2]] = [float(x) for x in found[3].split(",")]
        elif found := re.match(r"\| ([^|]+) \| ([^|]+) \| ([\d.]+) K \| ([\d.]+) ± ([\d.]+) K", line):
            cases.append((found[1], found[2], *map(float, found.groups()[2:])))
    out = defaultdict(list)
    for source, case, measured, ours, within in cases:
        if source in BOARD:
            out[source, BOARD[source](case)].append((part(source, case), measured, ours, within, shares[source, case]))
    return {name: rows for name, rows in out.items() if len(rows) > 1}


def may_be_off(rise):
    return max(READ[0], READ[1] * (ROOM + rise))


def corrected(reading, row):
    """The rise of a place and the share by which it may be off, or nothing when the reading fits no board like it."""
    place, measured, ours, _, given = reading
    noise = (may_be_off(measured) / ours) ** 2
    total = sum(s * s for s in given) + noise
    off = math.log(measured / ours)
    if abs(off) > 2 * math.sqrt(total):
        return None
    alike = float(place is not None and place == row[0])
    if place == "the board round it":
        alike = min(ours, row[2]) / max(ours, row[2])
    both = sum(a * b for a, b in zip(given[:5], row[4])) + alike * given[5] * row[4][5]
    left = sum(s * s for s in row[4]) - both * both / total
    return row[2] * math.exp(both / total * off), 2 * math.sqrt(max(left, 0.0))


def main():
    found = boards(open(sys.argv[1], encoding="utf-8"))
    sources = defaultdict(list)
    for (source, _), rows in found.items():
        reading = max(rows, key=lambda row: row[1])
        for row in rows:
            if row is not reading:
                before = (row[2], row[3] / row[2])
                sources[source].append((row[1], before, corrected(reading, row) or before))
    print("| Source | Cases | Within 10 % | Mean error | Over 10 % too cool | Inside its range | The same, had it been measured exactly | Range |")
    print("|---|---|---|---|---|---|---|---|")
    for name, rows in [*sources.items(), ("All", [row for rows in sources.values() for row in rows])]:
        cells = []
        for judge, form in [
            (lambda m, r, w: abs(r / m - 1) <= 0.1, "{:.0%}"),
            (lambda m, r, w: abs(r / m - 1), "{:.1%}"),
            (lambda m, r, w: r / m < 0.9, "{:.0%}"),
            (lambda m, r, w: abs(m - r) <= math.hypot(r * w, may_be_off(m)), "{:.0%}"),
            (lambda m, r, w: abs(m - r) <= r * w, "{:.0%}"),
            (lambda m, r, w: w, "±{:.0%}"),
        ]:
            before, after = (sum(judge(row[0], *row[i]) for row in rows) / len(rows) for i in (1, 2))
            cells.append(f"{form.format(before)} → {form.format(after)}")
        print(f"| {name} | {len(rows)} | {' | '.join(cells)} |")


main()
