//! A small table of figures before and after something was done.

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};

use super::rows::{cells, grey};
use crate::theme::Theme;

/// How wide a column of figures is.
const FIGURE: f32 = 54.;

/// A figure before and after.
pub(crate) struct Compared {
    pub name: SharedString,
    pub before: Option<f64>,
    pub after: Option<f64>,
    pub digits: usize,
    /// Less is better. Otherwise it is neither good nor bad.
    pub is_fault: bool,
    /// More than this fails, however it was before.
    pub limit: Option<f64>,
}

/// One line for each figure, under two titles. A fault that got less is green, and one that got more is red,
/// as is one over its limit.
pub(crate) fn compared(titles: [&'static str; 2], rows: Vec<Compared>, theme: &Theme) -> Vec<AnyElement> {
    let rows: Vec<AnyElement> = rows
        .into_iter()
        .filter(|row| row.before.or(row.after).is_some())
        .map(|row| line(row, theme))
        .collect();
    if rows.is_empty() {
        return rows;
    }
    let titles = cells(vec![
        (0., div().into_any_element()),
        (-FIGURE, grey(titles[0], theme)),
        (-FIGURE, grey(titles[1], theme)),
    ]);
    std::iter::once(titles.into_any_element()).chain(rows).collect()
}

fn line(row: Compared, theme: &Theme) -> AnyElement {
    let show = |figure: f64| format!("{figure:.*}", row.digits);
    let (before, after) = (row.before.map(show), row.after.map(show));
    // By what is shown, so that no figure is coloured for a change nobody can read.
    let ink = match (row.before, row.after) {
        (_, Some(is)) if row.limit.is_some_and(|limit| is > limit) => theme.err,
        (Some(was), Some(is)) if row.is_fault && before != after && is < was => theme.ok,
        (Some(was), Some(is)) if row.is_fault && before != after && is > was => theme.err,
        _ => theme.ink,
    };
    let name = div().truncate().text_color(theme.ink3).child(row.name);
    let after = after.unwrap_or_else(|| "–".to_owned());
    cells(vec![
        (0., name.into_any_element()),
        (-FIGURE, div().child(before.unwrap_or_default()).into_any_element()),
        (-FIGURE, div().text_color(ink).child(after).into_any_element()),
    ])
    .into_any_element()
}
