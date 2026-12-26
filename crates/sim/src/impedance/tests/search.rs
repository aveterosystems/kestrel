//! Going back from an impedance to a width or a gap.

use ecad_model::{LayerId, Nm, mm};

use super::behaviour::four_layers;
use super::compare;
use crate::impedance::{
    Arrangement, Limits, Line, find_gap, find_width, find_width_and_gap, impedance_by_width, solve,
};

const TOP: LayerId = LayerId(0);
const SECOND: LayerId = LayerId(1);

fn gap_of(line: &Line) -> Nm {
    match line.arrangement {
        Arrangement::Pair { gap } => gap,
        _ => 0,
    }
}

#[test]
fn a_width_is_found_and_gives_the_impedance_back() {
    let stack = four_layers();
    for ohms in [35.0, 50.0, 75.0] {
        let line = Line::single(TOP, 0, &[SECOND]);
        let found = find_width(&stack, &line, ohms, mm(0.05)..=mm(2.0)).unwrap();
        println!("{ohms} ohms at {:.4} mm", found.line.width as f64 * 1e-6);
        let again = solve(&stack, &found.line.section()).unwrap();
        compare("Impedance of the width found", again.main().impedance, ohms, 0.011);
        assert_eq!(found.answer.main().impedance, again.main().impedance);
    }
}

#[test]
fn pairs_are_found_as_tight_as_the_rules_allow() {
    let stack = four_layers();
    let line = Line::pair(TOP, 0, 0, &[SECOND]);
    let limits = |width: f64| Limits {
        width: mm(width)..=mm(1.0),
        gap: mm(0.1)..=mm(1.0),
    };
    let at_least_gap = find_width_and_gap(&stack, &line, 90.0, &limits(0.075)).unwrap();
    assert_eq!(gap_of(&at_least_gap.line), mm(0.1));
    assert!(at_least_gap.line.width > mm(0.075));
    compare("Pair by its width", at_least_gap.answer.main().impedance, 90.0, 0.011);

    let at_least_width = find_width_and_gap(&stack, &line, 90.0, &limits(0.15)).unwrap();
    assert_eq!(at_least_width.line.width, mm(0.15));
    assert!(gap_of(&at_least_width.line) > mm(0.1));
    compare("Pair by its gap", at_least_width.answer.main().impedance, 90.0, 0.011);
}

#[test]
fn what_cannot_be_reached_is_said() {
    let stack = four_layers();
    let line = Line::single(TOP, 0, &[SECOND]);
    let say = |ohms, limits| find_width(&stack, &line, ohms, limits).unwrap_err().text;
    let text = say(150.0, mm(0.1)..=mm(1.0));
    println!("{text}");
    assert!(text.contains("Can't reach") && text.contains("0.100 to 1.000 mm"));
    assert!(say(50.0, mm(1.0)..=mm(0.1)).contains("smallest first"));
    for ohms in [0.0, -50.0, f64::NAN, f64::INFINITY] {
        assert!(say(ohms, mm(0.1)..=mm(1.0)).contains("greater than 0"));
    }
    let single = Line::single(TOP, mm(0.1), &[SECOND]);
    assert!(
        find_gap(&stack, &single, 50.0, mm(0.1)..=mm(1.0))
            .unwrap_err()
            .text
            .contains("no gap")
    );
}

#[test]
fn a_chart_falls_with_width_and_agrees_with_single_answers() {
    let stack = four_layers();
    let line = Line::pair(TOP, 0, mm(0.1), &[SECOND]);
    let widths: Vec<Nm> = (1..=20).map(|i| mm(0.05 * f64::from(i))).collect();
    let ohms = impedance_by_width(&stack, &line, &widths).unwrap();
    assert!(ohms.windows(2).all(|w| w[1] < w[0]));
    let one = Line {
        width: widths[4],
        ..line
    };
    assert_eq!(ohms[4], solve(&stack, &one.section()).unwrap().main().impedance);
}
