//! Letters that fonts call by names of their own, as everyone else writes them.

/// Fonts for signs keep them at places of their own, F000 to F0FF. These are the ones of the Symbol font that matter
/// for units and limits.
const SYMBOL: &[(u32, char)] = &[
    (0xF02B, '+'),
    (0xF02D, '−'),
    (0xF044, 'Δ'),
    (0xF053, 'Σ'),
    (0xF057, 'Ω'),
    (0xF061, 'α'),
    (0xF062, 'β'),
    (0xF064, 'δ'),
    (0xF065, 'ε'),
    (0xF068, 'η'),
    (0xF06C, 'λ'),
    (0xF06D, 'μ'),
    (0xF070, 'π'),
    (0xF071, 'θ'),
    (0xF074, 'τ'),
    (0xF077, 'ω'),
    (0xF0A3, '≤'),
    (0xF0A5, '∞'),
    (0xF0A7, '▪'),
    (0xF0AE, '→'),
    (0xF0B0, '°'),
    (0xF0B1, '±'),
    (0xF0B3, '≥'),
    (0xF0B4, '×'),
    (0xF0B7, '•'),
    (0xF0B8, '÷'),
    (0xF0B9, '≠'),
    (0xF0BB, '≈'),
    (0xF0D6, '√'),
];

/// What a letter is written as here. Nothing for signs that only a layout program needs.
pub(crate) fn plain(letter: char, to: &mut String) {
    match letter {
        'ﬀ' => to.push_str("ff"),
        'ﬁ' => to.push_str("fi"),
        'ﬂ' => to.push_str("fl"),
        'ﬃ' => to.push_str("ffi"),
        'ﬄ' => to.push_str("ffl"),
        // The micro sign and the ohm sign, which stand for the Greek letters.
        'µ' => to.push('μ'),
        '\u{2126}' => to.push('Ω'),
        '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}' => {}
        // Turns the direction of what follows, which can make a text look like another one.
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => {}
        '\u{F000}'..='\u{F0FF}' => to.push(symbol(letter)),
        c if c.is_whitespace() || c.is_control() => to.push(' '),
        c => to.push(c),
    }
}

fn symbol(letter: char) -> char {
    let place = u32::from(letter);
    let known = SYMBOL.iter().find(|(own, _)| *own == place);
    // Most others are at the place of the same letter in ASCII.
    let ascii = char::from_u32(place - 0xF000).filter(char::is_ascii_graphic);
    known.map(|(_, sign)| *sign).or(ascii).unwrap_or('�')
}
