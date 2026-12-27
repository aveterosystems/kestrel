//! Lists of parts that differ in little: what a line has in common with an earlier one is said once.

/// Stands for what the last line without it says in the same place.
const SAME: &str = "…";
/// What is told to whoever reads such a list.
const MEANING: &str = "… stands for the words of the last line without it.";
/// How many letters have to be saved at one end of a line.
const WORTH: usize = 20;

/// Lines such as `- Diode:SMAJ10A: 400 W, 10 V, SMA`, with whole parts between commas left out at the beginning and the
/// end. The id is always there in full.
pub(super) fn shortened(lines: impl Iterator<Item = String>) -> String {
    let mut full: Vec<String> = Vec::new();
    let mut is_short = false;
    let mut out = Vec::new();
    for line in lines {
        let (id, text) = line.split_once(": ").unwrap_or(("", &line));
        let parts: Vec<&str> = text.split(", ").collect();
        match without_common(&parts, &full) {
            Some(short) if !id.is_empty() => {
                is_short = true;
                out.push(format!("{id}: {short}"));
            }
            _ => {
                full = parts.into_iter().map(str::to_owned).collect();
                out.push(line);
            }
        }
    }
    if is_short {
        out.insert(0, MEANING.to_owned());
    }
    out.join("\n")
}

/// `None` if too little is the same.
fn without_common(parts: &[&str], full: &[String]) -> Option<String> {
    let worth = |count: usize, same: &[&str]| if same.join(", ").len() >= WORTH { count } else { 0 };
    let start = parts.iter().zip(full).take_while(|(a, b)| *a == b).count();
    let start = worth(start, &parts[..start]);
    let most = parts.len().min(full.len()) - start;
    let end = parts.iter().rev().zip(full.iter().rev()).take(most);
    let end = end.take_while(|(a, b)| *a == b).count();
    let end = worth(end, &parts[parts.len() - end..]);
    if start + end == 0 {
        return None;
    }
    let own = &parts[start..parts.len() - end];
    let mut short: Vec<&str> = Vec::new();
    short.extend((start > 0).then_some(SAME));
    short.extend(own);
    short.extend((end > 0 && !(own.is_empty() && start > 0)).then_some(SAME));
    Some(short.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(lines: &[&str]) -> Vec<String> {
        let text = shortened(lines.iter().map(|line| (*line).to_owned()));
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn what_is_the_same_is_said_once() {
        let end = "Single-Side Stable, 16 pins, footprint Relay_SMD:HF3_75ohms";
        let said = list(&[
            &format!("- Relay:HF3-01: AXICOM HF3 relay, 3GHz, 75ohm, 3Vdc, {end}"),
            &format!("- Relay:HF3-02: AXICOM HF3 relay, 3GHz, 75ohm, 4.5Vdc, {end}"),
            &format!("- Relay:HF3-03: AXICOM HF3 relay, 3GHz, 75ohm, 3Vdc, {end}"),
            "- Relay:HF3-51: AXICOM HF3 relay, 3GHz, 50ohm, 3Vdc",
            "- Relay:G5Q-1: Omron G5G relay, 5 pins",
        ]);
        assert_eq!(said[0], MEANING);
        assert_eq!(said[2], "- Relay:HF3-02: …, 4.5Vdc, …");
        assert_eq!(said[3], "- Relay:HF3-03: …");
        assert_eq!(said[4], "- Relay:HF3-51: …, 50ohm, 3Vdc");
        assert_eq!(said[5], "- Relay:G5Q-1: Omron G5G relay, 5 pins");
    }

    #[test]
    fn lines_of_their_own_stay_as_they_are() {
        let lines = ["- Device:R: Resistor, 2 pins", "- Device:C: Capacitor, 2 pins"];
        assert_eq!(list(&lines), lines);
    }
}
