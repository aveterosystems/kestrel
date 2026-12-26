//! Selecting in an editor of a library part: by a click or a box on its drawing, with Shift to add or take away, and
//! by a row of the browser.

/// Selects what was found, or with `add` adds what is not selected and takes away what is.
pub(crate) fn select<I: PartialEq>(selection: &mut Vec<I>, found: Vec<I>, add: bool) {
    if !add {
        *selection = found;
        return;
    }
    for item in found {
        match selection.iter().position(|i| *i == item) {
            Some(at) => _ = selection.remove(at),
            None => selection.push(item),
        }
    }
}

/// Selects a thing from its row, or with `add` puts it in or takes it out of the selection.
pub(crate) fn choose_row<I: PartialEq>(selection: &mut Vec<I>, item: I, add: bool) {
    match selection.iter().position(|i| *i == item) {
        Some(at) if add => drop(selection.remove(at)),
        None if add => selection.push(item),
        _ => *selection = vec![item],
    }
}

/// Whether a thing is selected, and whether it is the first of those, which carries the browser's sliding highlight.
pub(crate) fn row_state<I: PartialEq>(selection: &[I], item: &I) -> (bool, bool) {
    (selection.contains(item), selection.first() == Some(item))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_adds_and_takes_away_and_a_plain_click_replaces() {
        let mut selection = vec![1, 2];
        select(&mut selection, vec![2, 3], true);
        assert_eq!(selection, [1, 3]);
        select(&mut selection, vec![4], false);
        assert_eq!(selection, [4]);
        choose_row(&mut selection, 5, true);
        choose_row(&mut selection, 4, true);
        assert_eq!(selection, [5]);
        choose_row(&mut selection, 6, false);
        assert_eq!((selection.clone(), row_state(&selection, &6)), (vec![6], (true, true)));
    }
}
