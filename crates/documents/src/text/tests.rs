use crate::made::{GO_ON, Made, texts};

fn read(content: &str) -> String {
    Made::new(&[content])
        .open()
        .unwrap()
        .text(1, &GO_ON)
        .unwrap()
        .plain()
        .to_owned()
}

#[test]
fn a_table_keeps_its_rows_and_its_columns() {
    let table = [
        (300.0, 700.0, 9.0, "MIN"),
        (350.0, 700.0, 9.0, "MAX"),
        (400.0, 700.0, 9.0, "UNIT"),
        (50.0, 685.0, 9.0, "VIN"),
        (300.0, 685.0, 9.0, "-0.3"),
        (350.0, 685.0, 9.0, "20"),
        (400.0, 685.0, 9.0, "V"),
        (50.0, 670.0, 9.0, "Sink current"),
        // Only a maximum, which can be seen by its place alone.
        (350.0, 671.0, 9.0, "10"),
        (400.0, 670.0, 9.0, "mA"),
    ];
    let text = read(&texts(&table));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert_eq!(
        lines[1].split_whitespace().collect::<Vec<_>>(),
        ["VIN", "-0.3", "20", "V"]
    );
    assert_eq!(
        lines[2].split_whitespace().collect::<Vec<_>>(),
        ["Sink", "current", "10", "mA"]
    );
    let place = |line: usize, word: &str| lines[line].find(word).unwrap();
    assert_eq!(
        (place(0, "MAX"), place(0, "MAX")),
        (place(1, "20"), place(2, "10")),
        "{text}"
    );
    // The gap of 200 points between the name and the figures is worth no more than a few blanks.
    assert!(!text.contains(&" ".repeat(20)), "{text}");
}

#[test]
fn two_columns_are_read_one_after_the_other() {
    let mut page = vec![(
        50.0,
        780.0,
        16.0,
        "A heading that goes across the whole width of the page",
    )];
    let left = "the left column has these words number";
    let right = "the right column has other words number";
    let rows: Vec<(f64, String, String)> = (0..10)
        .map(|n| {
            (
                740.0 - 12.0 * f64::from(n),
                format!("{left} {n}"),
                format!("{right} {n}"),
            )
        })
        .collect();
    for (y, left, right) in &rows {
        page.extend([(50.0, *y, 10.0, left.as_str()), (310.0, *y, 10.0, right.as_str())]);
    }
    let text = read(&texts(&page));
    let place = |words: &str| text.find(words).unwrap_or_else(|| panic!("{words}: {text}"));
    assert!(place("whole width") < place("left column has these words number 0"));
    assert!(place("left column has these words number 9") < place("right column has other words number 0"));
}

#[test]
fn raised_and_lowered_letters_belong_to_their_word() {
    // A V with its IN below the line, and I2C with a raised 2 between two letters.
    let page = [
        (50.0, 700.0, 10.0, "V"),
        (57.0, 698.0, 7.0, "IN"),
        (68.0, 700.0, 10.0, "= 5 V"),
        (50.0, 600.0, 10.0, "I"),
        (53.0, 604.0, 7.0, "2"),
        (57.5, 600.0, 10.0, "C bus"),
    ];
    assert_eq!(read(&texts(&page)), "VIN = 5 V\n\nI2C bus");
}

#[test]
fn letters_drawn_twice_count_once_and_turned_ones_come_last() {
    let mut page = texts(&[(50.0, 700.0, 10.0, "Bold"), (50.3, 700.0, 10.0, "Bold")]);
    page += "BT /F 10 Tf 0 1 -1 0 30 300 Tm (Efficiency) Tj ET\n";
    assert_eq!(read(&page), "Bold\n\n[Turned on the page:]\n\nEfficiency");
}

#[test]
fn hidden_words_are_only_read_where_nothing_is_shown() {
    let hidden = "BT 3 Tr /F 10 Tf 50 700 Td (Recognised) Tj 0 Tr ET\n";
    assert_eq!(read(hidden), "Recognised");
    assert_eq!(
        read(&(hidden.to_owned() + &texts(&[(50.0, 500.0, 10.0, "Printed")]))),
        "Printed"
    );
}

#[test]
fn signs_get_the_letters_everyone_uses() {
    let plain = |text: &str| {
        let mut to = String::new();
        text.chars().for_each(|c| super::plain(c, &mut to));
        to
    };
    assert_eq!(
        plain("10 µF, 5 k\u{F057}, \u{F0B1}2 \u{F0B0}C, eﬃciency"),
        "10 μF, 5 kΩ, ±2 °C, efficiency"
    );
    // One that turns the direction of what follows, and a sign that nobody can name.
    assert_eq!(plain("a\u{202E}b\u{F001}"), "ab�");
}
