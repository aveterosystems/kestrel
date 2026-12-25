use super::evaluate;

/// From KiCad's own `qa/tests/common/text_eval`.
#[test]
fn sums_give_what_they_give_in_kicad() {
    for (text, shown) in [
        ("Text @{2 + 3} more text", "Text 5 more text"),
        ("@{17 % 5}", "2"),
        ("@{2 + 3 * 4}", "14"),
        ("@{(2 + 3) * 4}", "20"),
        ("@{2^3^2}", "512"),
        ("@{-5}", "-5"),
        ("@{10.5 / 2}", "5.25"),
        ("@{2 + 2} and @{3 * 3}", "4 and 9"),
        ("@{\"Count: \" + 42}", "Count: 42"),
        ("@{round(3.14159, 2)}", "3.14"),
        ("@{min(5, 3, 8, 1)}", "1"),
        ("@{max(abs(-5), sqrt(16), floor(3.7))}", "5"),
        ("@{avg(2, 4, 6)}", "4"),
        ("@{upper(\"hello world\")}", "HELLO WORLD"),
        ("@{concat(\"Count: \", 42, \" items\")}", "Count: 42 items"),
        ("@{beforefirst(\"hello.world.txt\", \".\")}", "hello"),
        ("@{beforelast(\"hello.world.txt\", \".\")}", "hello.world"),
        ("@{afterfirst(\"hello.world.txt\", \".\")}", "world.txt"),
        ("@{afterlast(\"hello.world.txt\", \".\")}", "txt"),
        ("@{format(3.14159, 3)}", "3.142"),
        ("@{currency(999.99, \"€\")}", "€999.99"),
        ("@{if(10 > 5, \"greater\", \"not greater\")}", "greater"),
        ("@{1 + 2 - 4 * 20 / 2}", "-37"),
        ("@{-(1 + (2 - 4)) * 20.8 / 2}", "10.4"),
        ("@{1.5 + 0.2 + 0.1}", "1.8"),
        ("@{330R/2}", "165"),
        ("@{3k3/2}", "1650"),
        ("@{3M3}", "3300000"),
        ("@{4F7}", "4.7"),
        ("@{3E3}", "3000"),
        ("@{1in + 10mil}", "25.654"),
    ] {
        assert_eq!(evaluate(text), shown, "{text}");
    }
}

#[test]
fn what_makes_no_sense_stays_as_written() {
    for text in [
        "@{}",
        "@{2 +}",
        "@{(2 + 3}",
        "@{2 + 3)}",
        "@{1 / 0}",
        "@{1 % 0}",
        "@{sqrt(-1)}",
        "@{abs(1, 2)}",
        "@{unknown(1)}",
        "@{1 $ 2}",
        "@{1 + ${unknown}}",
        "@{\"open}",
        "@{2 + 3",
        "a@b.c {x}",
    ] {
        assert_eq!(evaluate(text), text);
    }
    assert_eq!(evaluate("@{ @{1 + 1}"), "@{ 2");
    let deep = format!("@{{{}1{}}}", "(".repeat(100_000), ")".repeat(100_000));
    assert_eq!(evaluate(&deep), deep);
}

#[test]
fn numbers_have_no_more_digits_than_they_need() {
    for (text, shown) in [
        ("@{0.1 + 0.2 - 0.3}", "0"),
        ("@{1 / 3}", "0.3333333333333333"),
        ("@{1 / 30000}", "3.3333333333333335e-05"),
        ("@{10^16 * 1.5}", "1.5e+16"),
    ] {
        assert_eq!(evaluate(text), shown, "{text}");
    }
}
