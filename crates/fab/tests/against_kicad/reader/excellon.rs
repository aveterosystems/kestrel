//! Reads an Excellon drill file as holes.

/// One hole or slot, in micrometres with y pointing up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hole {
    pub width: i64,
    pub from: (i64, i64),
    pub to: (i64, i64),
}

#[derive(Default)]
pub struct Drills {
    pub holes: Vec<Hole>,
    /// The comments that are attributes, such as `TF.FileFunction,Plated,1,2,PTH`.
    pub attributes: Vec<String>,
    pub faults: Vec<String>,
}

pub fn read(text: &str) -> Drills {
    let mut out = Drills::default();
    let mut tools = std::collections::HashMap::new();
    let (mut width, mut at, mut down, mut header, mut ended) = (None, (0, 0), false, true, false);
    if !text.starts_with("M48") {
        out.faults.push("no M48".into());
    }
    for line in text.lines().map(str::trim) {
        if ended {
            out.faults.push("something after M30".into());
        }
        if let Some(comment) = line.strip_prefix(';') {
            out.attributes
                .extend(comment.trim().strip_prefix("#@! ").map(str::to_owned));
            continue;
        }
        match line {
            "M48" | "FMAT,2" | "METRIC" | "G90" | "G05" | "" => {}
            "%" => header = false,
            "M15" => down = true,
            "M16" => down = false,
            "M30" => ended = true,
            _ if line.starts_with('T') && header => {
                let (tool, size) = line.split_once('C').unwrap_or((line, ""));
                let size: f64 = size.parse().unwrap_or(f64::NAN);
                tools.insert(tool.to_owned(), (size * 1000.0).round() as i64);
            }
            _ if line.starts_with('T') => width = tools.get(line).copied(),
            _ => {
                let drill = line.starts_with('X');
                let place = line.trim_start_matches("G00").trim_start_matches("G01");
                let Some((x, y)) = place.strip_prefix('X').and_then(|p| p.split_once('Y')) else {
                    out.faults.push(format!("line {line}"));
                    continue;
                };
                let number = |v: &str| (v.parse::<f64>().unwrap_or(f64::NAN) * 1000.0).round() as i64;
                let to = (number(x), number(y));
                let Some(width) = width else {
                    out.faults.push("a hole without a tool".into());
                    continue;
                };
                if drill {
                    out.holes.push(Hole { width, from: to, to });
                } else if down {
                    out.holes.push(Hole {
                        width,
                        from: at.min(to),
                        to: at.max(to),
                    });
                }
                at = to;
            }
        }
    }
    if !ended {
        out.faults.push("no M30".into());
    }
    out.holes.sort();
    out
}

#[test]
fn holes_and_slots_are_read() {
    let text = "M48\n; #@! TF.FileFunction,Plated,1,2,PTH\nFMAT,2\nMETRIC\nT1C0.300\n%\nG90\nG05\nT1\nX1.0Y-2.0\nG00X3.0Y0.0\nM15\nG01X2.0Y0.0\nM16\nG05\nM30\n";
    let drills = read(text);
    assert_eq!(drills.faults, Vec::<String>::new());
    let hole = |from, to| Hole { width: 300, from, to };
    assert_eq!(
        drills.holes,
        [hole((1000, -2000), (1000, -2000)), hole((2000, 0), (3000, 0))]
    );
    assert_eq!(drills.attributes, ["TF.FileFunction,Plated,1,2,PTH"]);
}
